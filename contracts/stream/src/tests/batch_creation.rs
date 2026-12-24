#![cfg(test)]

use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger as _},
    vec, Address, Bytes, Env, Event, Vec,
};

use crate::contract::{StreamContract, StreamContractClient};
use crate::events::Created;
use crate::{StreamError, StreamInput, MAX_AMOUNT, MAX_BATCH_SIZE};

use super::helpers::{
    FeeOnTransferToken, FeeOnTransferTokenClient, MockTokenWithDecimals,
    MockTokenWithDecimalsClient, StreamTest, END, START,
};

fn entry(
    env: &Env,
    recipient: Address,
    total_amount: i128,
    start_time: u64,
    end_time: u64,
    cliff_time: u64,
) -> StreamInput {
    entry_with_reference(
        recipient,
        total_amount,
        start_time,
        end_time,
        cliff_time,
        Bytes::new(env),
    )
}

fn entry_with_reference(
    recipient: Address,
    total_amount: i128,
    start_time: u64,
    end_time: u64,
    cliff_time: u64,
    reference: Bytes,
) -> StreamInput {
    StreamInput {
        recipient,
        total_amount,
        start_time,
        end_time,
        cliff_time,
        reference,
    }
}

fn single(env: &Env, input: StreamInput) -> Vec<StreamInput> {
    let mut entries = Vec::new(env);
    entries.push_back(input);
    entries
}

/// `create_streams` stores one stream per entry, returns their ids in input
/// order, and funds the whole batch with a single transfer.
#[test]
fn create_streams_stores_each_entry_and_moves_the_total_once() {
    let t = StreamTest::setup(3_000);
    t.set_time(START);

    let second = Address::generate(&t.env);
    let third = Address::generate(&t.env);
    let mut entries = Vec::new(&t.env);
    entries.push_back(entry(&t.env, t.recipient.clone(), 1_000, START, END, START));
    entries.push_back(entry(&t.env, second.clone(), 1_500, START, END, 400));
    entries.push_back(entry(&t.env, third.clone(), 500, 200, 700, 200));

    let ids = t
        .contract
        .create_streams(&t.sender, &t.token_address, &entries);

    assert_eq!(ids.len(), 3);
    assert_eq!(ids.get(0), Some(0));
    assert_eq!(ids.get(1), Some(1));
    assert_eq!(ids.get(2), Some(2));

    // One token transfer, then one Created event per stream in input order.
    // This is asserted before any further contract call, because events only
    // report the most recent invocation.
    assert_eq!(
        t.event_publishers(),
        vec![
            &t.env,
            t.token_address.clone(),
            t.contract.address.clone(),
            t.contract.address.clone(),
            t.contract.address.clone(),
        ]
    );

    assert_eq!(t.contract.stream_count(), 3);

    // One transfer carried the combined 3,000 into the contract.
    assert_eq!(t.token.balance(&t.sender), 0);
    assert_eq!(t.token.balance(&t.contract.address), 3_000);

    let first = t.contract.get_stream(&0);
    assert_eq!(first.sender, t.sender);
    assert_eq!(first.recipient, t.recipient);
    assert_eq!(first.token, t.token_address);
    assert_eq!(first.total_amount, 1_000);
    assert_eq!(first.start_time, START);
    assert_eq!(first.end_time, END);
    assert_eq!(first.cliff_time, START);
    assert_eq!(first.created_at, START);

    let second_stream = t.contract.get_stream(&1);
    assert_eq!(second_stream.recipient, second);
    assert_eq!(second_stream.total_amount, 1_500);
    assert_eq!(second_stream.cliff_time, 400);
    assert_eq!(second_stream.created_at, START);

    let third_stream = t.contract.get_stream(&2);
    assert_eq!(third_stream.recipient, third);
    assert_eq!(third_stream.total_amount, 500);
    assert_eq!(third_stream.start_time, 200);
    assert_eq!(third_stream.end_time, 700);
    assert_eq!(third_stream.created_at, START);
}

/// Each batch entry stores and publishes its own reference while empty
/// references remain valid for callers that do not tag a stream.
#[test]
fn create_streams_stores_each_entry_reference_and_publishes_it() {
    let t = StreamTest::setup(3_000);
    t.set_time(START);

    let second = Address::generate(&t.env);
    let third = Address::generate(&t.env);
    let empty = Bytes::new(&t.env);
    let invoice = Bytes::from_slice(&t.env, b"INV-2026-0042");
    let maximum = Bytes::from_slice(&t.env, &[0xab; 64]);
    let mut entries = Vec::new(&t.env);
    entries.push_back(entry_with_reference(
        t.recipient.clone(),
        1_000,
        START,
        END,
        START,
        empty.clone(),
    ));
    entries.push_back(entry_with_reference(
        second.clone(),
        1_000,
        START,
        END,
        START,
        invoice.clone(),
    ));
    entries.push_back(entry_with_reference(
        third.clone(),
        1_000,
        START,
        END,
        START,
        maximum.clone(),
    ));

    let ids = t
        .contract
        .create_streams(&t.sender, &t.token_address, &entries);

    let all_events = t.env.events().all();
    let events = all_events.events();
    for (index, (id, recipient, reference)) in [
        (0u64, t.recipient.clone(), empty.clone()),
        (1u64, second, invoice.clone()),
        (2u64, third, maximum.clone()),
    ]
    .into_iter()
    .enumerate()
    {
        let expected = Created {
            sender: t.sender.clone(),
            recipient,
            id,
            token: t.token_address.clone(),
            total_amount: 1_000,
            start_time: START,
            end_time: END,
            cliff_time: START,
            created_at: START,
            reference,
        }
        .to_xdr(&t.env, &t.contract.address);
        assert_eq!(events.get(index + 2), Some(&expected));
    }

    assert_eq!(t.contract.get_stream(&ids.get(0).unwrap()).reference, empty);
    assert_eq!(
        t.contract.get_stream(&ids.get(1).unwrap()).reference,
        invoice
    );
    assert_eq!(
        t.contract.get_stream(&ids.get(2).unwrap()).reference,
        maximum
    );
}

/// A reference over `MAX_REFERENCE_LENGTH` rejects the whole batch before any
/// stream is written or tokens move.
#[test]
fn create_streams_rejects_a_too_long_reference_atomically() {
    let t = StreamTest::setup(3_000);
    t.set_time(START);
    let too_long = Bytes::from_slice(&t.env, &[0xcd; 65]);

    let mut entries = Vec::new(&t.env);
    entries.push_back(entry(&t.env, t.recipient.clone(), 1_000, START, END, START));
    entries.push_back(entry_with_reference(
        Address::generate(&t.env),
        1_000,
        START,
        END,
        START,
        too_long,
    ));
    entries.push_back(entry(
        &t.env,
        Address::generate(&t.env),
        1_000,
        START,
        END,
        START,
    ));

    let result = t
        .contract
        .try_create_streams(&t.sender, &t.token_address, &entries);

    assert_eq!(result, Err(Ok(StreamError::ReferenceTooLong)));
    t.assert_nothing_happened(3_000);
    assert_eq!(t.event_publishers(), vec![&t.env]);
    assert!(!t.contract.stream_exists(&0));
}

/// Batch creation preserves base-unit amounts for tokens with different decimals.
#[test]
fn create_streams_with_0_and_18_decimal_tokens_uses_base_units() {
    let t = StreamTest::setup(0);
    t.set_time(START);

    let token_0_id = t.env.register(MockTokenWithDecimals, ());
    let token_0 = MockTokenWithDecimalsClient::new(&t.env, &token_0_id);
    token_0.initialize(&0);
    assert_eq!(token_0.decimals(), 0);

    let token_18_id = t.env.register(MockTokenWithDecimals, ());
    let token_18 = MockTokenWithDecimalsClient::new(&t.env, &token_18_id);
    token_18.initialize(&18);
    assert_eq!(token_18.decimals(), 18);
    token_0.reset_decimals_read();
    token_18.reset_decimals_read();

    let amounts_0 = [100_i128, 25_i128];
    let total_0 = amounts_0.iter().sum::<i128>();
    token_0.mint(&t.sender, &total_0);
    let entries_0 = vec![
        &t.env,
        entry(&t.env, t.recipient.clone(), amounts_0[0], START, END, START),
        entry(
            &t.env,
            Address::generate(&t.env),
            amounts_0[1],
            START,
            END,
            START,
        ),
    ];
    let ids_0 = t
        .contract
        .create_streams(&t.sender, &token_0_id, &entries_0);

    let amounts_18 = [
        1_000_000_000_000_000_000_i128,
        4_000_000_000_000_000_000_i128,
    ];
    let total_18 = amounts_18.iter().sum::<i128>();
    token_18.mint(&t.sender, &total_18);
    let entries_18 = vec![
        &t.env,
        entry(
            &t.env,
            t.recipient.clone(),
            amounts_18[0],
            START,
            END,
            START,
        ),
        entry(
            &t.env,
            Address::generate(&t.env),
            amounts_18[1],
            START,
            END,
            START,
        ),
    ];
    let ids_18 = t
        .contract
        .create_streams(&t.sender, &token_18_id, &entries_18);

    assert_eq!(ids_0, vec![&t.env, 0, 1]);
    assert_eq!(ids_18, vec![&t.env, 2, 3]);
    for (index, amount) in amounts_0.iter().enumerate() {
        let stream = t.contract.get_stream(&u64::try_from(index).unwrap());
        assert_eq!(stream.token, token_0_id);
        assert_eq!(stream.total_amount, *amount);
    }
    for (index, amount) in amounts_18.iter().enumerate() {
        let stream = t.contract.get_stream(&(u64::try_from(index).unwrap() + 2));
        assert_eq!(stream.token, token_18_id);
        assert_eq!(stream.total_amount, *amount);
    }
    assert_eq!(token_0.balance(&t.sender), 0);
    assert_eq!(token_0.balance(&t.contract.address), total_0);
    assert_eq!(token_18.balance(&t.sender), 0);
    assert_eq!(token_18.balance(&t.contract.address), total_18);
    assert!(!token_0.decimals_were_read());
    assert!(!token_18.decimals_were_read());

    let over_ceiling = vec![
        &t.env,
        entry(&t.env, t.recipient.clone(), MAX_AMOUNT, START, END, START),
        entry(&t.env, Address::generate(&t.env), 1, START, END, START),
    ];
    assert_eq!(
        t.contract
            .try_create_streams(&t.sender, &token_18_id, &over_ceiling),
        Err(Ok(StreamError::AmountTooLarge))
    );
    assert_eq!(t.contract.stream_count(), 4);
    assert_eq!(token_18.balance(&t.sender), 0);
    assert_eq!(token_18.balance(&t.contract.address), total_18);
}

/// Batch creation preserves input id order and emits one recipient-indexed
/// Created event per entry after the single funding transfer.
#[test]
fn create_streams_emits_ordered_created_events_with_matching_recipients() {
    let t = StreamTest::setup(2_000);
    t.set_time(START);
    let second = Address::generate(&t.env);
    let mut entries = Vec::new(&t.env);
    entries.push_back(entry(&t.env, t.recipient.clone(), 750, START, END, START));
    entries.push_back(entry(&t.env, second.clone(), 1_250, START, END, START));

    let ids = t
        .contract
        .create_streams(&t.sender, &t.token_address, &entries);
    assert_eq!(ids.get(0), Some(0));
    assert_eq!(ids.get(1), Some(1));
    assert_eq!(
        t.event_publishers(),
        vec![
            &t.env,
            t.token_address.clone(),
            t.contract.address.clone(),
            t.contract.address.clone(),
        ]
    );

    let published = t.env.events().all();
    let events = published.events();
    assert_eq!(
        events.get(1).cloned(),
        Some(
            Created {
                sender: t.sender.clone(),
                recipient: t.recipient.clone(),
                id: 0,
                token: t.token_address.clone(),
                total_amount: 750,
                start_time: START,
                end_time: END,
                cliff_time: START,
                created_at: START,
                reference: soroban_sdk::Bytes::new(&t.env),
            }
            .to_xdr(&t.env, &t.contract.address),
        )
    );
    assert_eq!(
        events.get(2).cloned(),
        Some(
            Created {
                sender: t.sender.clone(),
                recipient: second,
                id: 1,
                token: t.token_address.clone(),
                total_amount: 1_250,
                start_time: START,
                end_time: END,
                cliff_time: START,
                created_at: START,
                reference: soroban_sdk::Bytes::new(&t.env),
            }
            .to_xdr(&t.env, &t.contract.address),
        )
    );
}

/// Batch funding is completed before the first `Created` event is published.
#[test]
fn create_streams_emits_created_after_the_funding_transfer() {
    let t = StreamTest::setup(2);
    t.set_time(START);
    let entries = single(
        &t.env,
        entry(&t.env, t.recipient.clone(), 2, START, END, START),
    );

    t.contract
        .create_streams(&t.sender, &t.token_address, &entries);

    assert_eq!(
        t.event_publishers(),
        vec![&t.env, t.token_address.clone(), t.contract.address.clone(),]
    );
}

/// Failed batch funding publishes neither token nor stream events.
#[test]
fn create_streams_with_failed_funding_publishes_no_events() {
    let t = StreamTest::setup(1);
    t.set_time(START);
    let entries = single(
        &t.env,
        entry(&t.env, t.recipient.clone(), 2, START, END, START),
    );

    assert!(t
        .contract
        .try_create_streams(&t.sender, &t.token_address, &entries)
        .is_err());
    assert!(t.event_publishers().is_empty());
}

/// Twenty payroll streams can be paid together after their end time.
#[test]
fn create_streams_batch_of_twenty_can_be_paid_withdraw_many() {
    let t = StreamTest::setup(2_000);
    t.set_time(START);

    let mut recipients = Vec::new(&t.env);
    let mut entries = Vec::new(&t.env);
    for _ in 0..20 {
        let recipient = Address::generate(&t.env);
        recipients.push_back(recipient.clone());
        entries.push_back(entry(&t.env, recipient, 100, START, END, START));
    }

    let ids = t
        .contract
        .create_streams(&t.sender, &t.token_address, &entries);
    assert_eq!(ids.len(), 20);
    assert_eq!(t.token.balance(&t.contract.address), 2_000);

    t.set_time(END);
    let amounts = t.contract.withdraw_many(&ids);
    assert_eq!(amounts.len(), 20);
    for amount in amounts.iter() {
        assert_eq!(amount, 100);
    }

    for recipient in recipients.iter() {
        assert_eq!(t.token.balance(&recipient), 100);
    }
    assert_eq!(t.token.balance(&t.contract.address), 0);

    let publishers = t.event_publishers();
    assert_eq!(publishers.len(), 40);
    for index in 0..20 {
        assert_eq!(publishers.get(index * 2), Some(t.token_address.clone()));
        assert_eq!(
            publishers.get(index * 2 + 1),
            Some(t.contract.address.clone())
        );
    }
}

/// The batch works at exactly `MAX_BATCH_SIZE` entries, allocating ids
/// consecutively and creating each stream.
#[test]
fn create_streams_accepts_the_maximum_batch_size() {
    let t = StreamTest::setup(MAX_BATCH_SIZE as i128);
    t.set_time(START);

    let mut entries = Vec::new(&t.env);
    for _ in 0..MAX_BATCH_SIZE {
        entries.push_back(entry(
            &t.env,
            Address::generate(&t.env),
            1,
            START,
            END,
            START,
        ));
    }

    let ids = t
        .contract
        .create_streams(&t.sender, &t.token_address, &entries);

    assert_eq!(ids.len(), MAX_BATCH_SIZE);
    assert_eq!(t.contract.stream_count(), u64::from(MAX_BATCH_SIZE));
    for index in 0..MAX_BATCH_SIZE {
        assert_eq!(ids.get(index), Some(u64::from(index)));
        assert!(t.contract.stream_exists(&u64::from(index)));
    }
    assert_eq!(t.token.balance(&t.contract.address), MAX_BATCH_SIZE as i128);
}

/// An empty batch is rejected with `EmptyBatch` and changes nothing.
#[test]
fn create_streams_rejects_an_empty_batch() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);

    let entries = Vec::new(&t.env);
    let result = t
        .contract
        .try_create_streams(&t.sender, &t.token_address, &entries);

    assert_eq!(result, Err(Ok(StreamError::EmptyBatch)));
    t.assert_nothing_happened(1_000);
}

/// A fee-on-transfer token underfunds the batch while each stream is credited
/// with its requested amount; the later withdrawal exposes the shortfall.
#[test]
fn create_streams_with_fee_on_transfer_token_underfunds_batch_escrow() {
    let env = soroban_sdk::Env::default();
    env.mock_all_auths();
    let stream_id = env.register(crate::contract::StreamContract, ());
    let stream = crate::contract::StreamContractClient::new(&env, &stream_id);
    let token_id = env.register(FeeOnTransferToken, ());
    let token = FeeOnTransferTokenClient::new(&env, &token_id);
    let sender = Address::generate(&env);
    let first = Address::generate(&env);
    let second = Address::generate(&env);
    let third = Address::generate(&env);
    token.initialize(&1_000, &None);
    token.mint(&sender, &3_000);
    env.ledger().set_timestamp(100);

    let mut entries = Vec::new(&env);
    for recipient in [first, second, third] {
        entries.push_back(entry(&env, recipient, 1_000, START, END, START));
    }
    let ids = stream.create_streams(&sender, &token_id, &entries);
    assert_eq!(ids.len(), 3);
    assert_eq!(stream.get_stream(&0).total_amount, 1_000);
    assert_eq!(stream.get_stream(&1).total_amount, 1_000);
    assert_eq!(stream.get_stream(&2).total_amount, 1_000);
    assert_eq!(token.balance(&stream_id), 2_700);

    env.ledger().set_timestamp(1_100);
    assert!(stream
        .try_withdraw_many(&soroban_sdk::vec![&env, 0, 1, 2])
        .is_err());
    assert_eq!(stream.get_stream(&0).withdrawn, 0);
    assert_eq!(stream.get_stream(&1).withdrawn, 0);
    assert_eq!(stream.get_stream(&2).withdrawn, 0);
    assert_eq!(token.balance(&stream_id), 2_700);
}

/// A batch above `MAX_BATCH_SIZE` is rejected with `BatchTooLarge` before any
/// entry is examined.
#[test]
fn create_streams_rejects_an_oversized_batch() {
    let t = StreamTest::setup(MAX_BATCH_SIZE as i128 + 1);
    t.set_time(START);

    let mut entries = Vec::new(&t.env);
    for _ in 0..=MAX_BATCH_SIZE {
        entries.push_back(entry(
            &t.env,
            Address::generate(&t.env),
            1,
            START,
            END,
            START,
        ));
    }

    let result = t
        .contract
        .try_create_streams(&t.sender, &t.token_address, &entries);

    assert_eq!(result, Err(Ok(StreamError::BatchTooLarge)));
    t.assert_nothing_happened(MAX_BATCH_SIZE as i128 + 1);
}

/// A single invalid entry rejects the entire batch: no stream is stored, no id
/// is consumed, and no tokens move.
#[test]
fn create_streams_rejects_the_whole_batch_on_one_invalid_entry() {
    let t = StreamTest::setup(3_000);
    t.set_time(START);

    let mut entries = Vec::new(&t.env);
    entries.push_back(entry(&t.env, t.recipient.clone(), 1_000, START, END, START));
    entries.push_back(entry(
        &t.env,
        Address::generate(&t.env),
        0,
        START,
        END,
        START,
    ));
    entries.push_back(entry(
        &t.env,
        Address::generate(&t.env),
        1_000,
        START,
        END,
        START,
    ));

    let result = t
        .contract
        .try_create_streams(&t.sender, &t.token_address, &entries);

    assert_eq!(result, Err(Ok(StreamError::InvalidAmount)));
    t.assert_nothing_happened(3_000);
    assert!(!t.contract.stream_exists(&0));
}

/// Both creation entry points reject only the stream contract itself as a
/// participant.
#[test]
fn create_streams_rejects_the_same_contract_participants_as_create_stream() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);

    let recipient_entries = single(
        &t.env,
        entry(&t.env, t.recipient.clone(), 1_000, START, END, START),
    );

    let single_result = t.contract.try_create_stream(
        &t.contract.address,
        &t.recipient,
        &t.token_address,
        &1_000,
        &START,
        &END,
        &START,
    );
    let batch_result =
        t.contract
            .try_create_streams(&t.contract.address, &t.token_address, &recipient_entries);
    assert_eq!(single_result, Err(Ok(StreamError::InvalidParticipant)));
    assert_eq!(batch_result, Err(Ok(StreamError::InvalidParticipant)));

    let single_result = t.contract.try_create_stream(
        &t.sender,
        &t.recipient,
        &t.contract.address,
        &1_000,
        &START,
        &END,
        &START,
    );
    let batch_result =
        t.contract
            .try_create_streams(&t.sender, &t.contract.address, &recipient_entries);
    assert_eq!(single_result, Err(Ok(StreamError::InvalidParticipant)));
    assert_eq!(batch_result, Err(Ok(StreamError::InvalidParticipant)));

    let contract_entries = single(
        &t.env,
        entry(&t.env, t.contract.address.clone(), 1_000, START, END, START),
    );
    let single_result = t.contract.try_create_stream(
        &t.sender,
        &t.contract.address,
        &t.token_address,
        &1_000,
        &START,
        &END,
        &START,
    );
    let batch_result =
        t.contract
            .try_create_streams(&t.sender, &t.token_address, &contract_entries);
    assert_eq!(single_result, Err(Ok(StreamError::InvalidParticipant)));
    assert_eq!(batch_result, Err(Ok(StreamError::InvalidParticipant)));

    t.assert_nothing_happened(1_000);
}

/// A self-stream is accepted by both creation entry points and produces the
/// same stored record.
#[test]
fn create_streams_accepts_self_stream_like_create_stream() {
    let t = StreamTest::setup(2_000);
    t.set_time(START);

    let single_id = t.contract.create_stream(
        &t.sender,
        &t.sender,
        &t.token_address,
        &1_000,
        &START,
        &END,
        &START,
    );
    let entries = single(
        &t.env,
        entry(&t.env, t.sender.clone(), 1_000, START, END, START),
    );
    let batch_ids = t
        .contract
        .create_streams(&t.sender, &t.token_address, &entries);

    assert_eq!(single_id, 0);
    assert_eq!(batch_ids.get(0), Some(1));
    assert_eq!(t.contract.get_stream(&single_id), t.contract.get_stream(&1));
    assert_eq!(t.contract.get_stream(&single_id).sender, t.sender);
    assert_eq!(t.contract.get_stream(&single_id).recipient, t.sender);
    assert_eq!(t.token.balance(&t.contract.address), 2_000);
}

/// A token contract may be the recipient through both creation entry points.
#[test]
fn create_streams_accepts_token_as_recipient_like_create_stream() {
    let t = StreamTest::setup(2_000);
    t.set_time(START);

    let single_id = t.contract.create_stream(
        &t.sender,
        &t.token_address,
        &t.token_address,
        &1_000,
        &START,
        &END,
        &START,
    );
    let entries = single(
        &t.env,
        entry(&t.env, t.token_address.clone(), 1_000, START, END, START),
    );
    let batch_ids = t
        .contract
        .create_streams(&t.sender, &t.token_address, &entries);

    assert_eq!(single_id, 0);
    assert_eq!(batch_ids.get(0), Some(1));
    assert_eq!(t.contract.get_stream(&single_id), t.contract.get_stream(&1));
    assert_eq!(t.contract.get_stream(&single_id).recipient, t.token_address);
    assert_eq!(t.token.balance(&t.contract.address), 2_000);
}

/// A token contract may be the sender through both creation entry points.
#[test]
fn create_streams_accepts_token_as_sender_like_create_stream() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(START);

    let contract_id = env.register(StreamContract, ());
    let contract = StreamContractClient::new(&env, &contract_id);
    let token_address = env.register(MockTokenWithDecimals, ());
    let token = MockTokenWithDecimalsClient::new(&env, &token_address);
    token.mint(&token_address, &2_000);
    let recipient = Address::generate(&env);

    let single_id = contract.create_stream(
        &token_address,
        &recipient,
        &token_address,
        &1_000,
        &START,
        &END,
        &START,
    );
    let mut entries = Vec::new(&env);
    entries.push_back(entry(&env, recipient.clone(), 1_000, START, END, START));
    let batch_ids = contract.create_streams(&token_address, &token_address, &entries);

    assert_eq!(single_id, 0);
    assert_eq!(batch_ids.get(0), Some(1));
    assert_eq!(contract.get_stream(&single_id), contract.get_stream(&1));
    assert_eq!(contract.get_stream(&single_id).sender, token_address);
    assert_eq!(contract.get_stream(&single_id).token, token_address);
    assert_eq!(token.balance(&token_address), 0);
    assert_eq!(token.balance(&contract_id), 2_000);
}

/// Per-entry amount, schedule, and cliff rules match `create_stream`.
#[test]
fn create_streams_rejects_invalid_entry_amounts_and_schedules() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);

    let amount_too_large = single(
        &t.env,
        entry(
            &t.env,
            t.recipient.clone(),
            MAX_AMOUNT + 1,
            START,
            END,
            START,
        ),
    );
    assert_eq!(
        t.contract
            .try_create_streams(&t.sender, &t.token_address, &amount_too_large),
        Err(Ok(StreamError::AmountTooLarge))
    );

    let bad_range = single(
        &t.env,
        entry(&t.env, t.recipient.clone(), 1_000, END, START, START),
    );
    assert_eq!(
        t.contract
            .try_create_streams(&t.sender, &t.token_address, &bad_range),
        Err(Ok(StreamError::InvalidTimeRange))
    );

    let bad_cliff = single(
        &t.env,
        entry(&t.env, t.recipient.clone(), 1_000, START, END, END + 1),
    );
    assert_eq!(
        t.contract
            .try_create_streams(&t.sender, &t.token_address, &bad_cliff),
        Err(Ok(StreamError::InvalidCliff))
    );

    let past_window = single(
        &t.env,
        entry(&t.env, t.recipient.clone(), 1_000, 10, 50, 10),
    );
    assert_eq!(
        t.contract
            .try_create_streams(&t.sender, &t.token_address, &past_window),
        Err(Ok(StreamError::StreamWindowInPast))
    );

    t.assert_nothing_happened(1_000);
}

/// The combined amount must respect `MAX_AMOUNT` even when every entry is
/// individually within the ceiling.
#[test]
fn create_streams_rejects_a_combined_amount_above_max() {
    let t = StreamTest::setup(1);
    t.set_time(START);

    let mut entries = Vec::new(&t.env);
    entries.push_back(entry(
        &t.env,
        Address::generate(&t.env),
        MAX_AMOUNT,
        START,
        END,
        START,
    ));
    entries.push_back(entry(
        &t.env,
        Address::generate(&t.env),
        MAX_AMOUNT,
        START,
        END,
        START,
    ));

    let result = t
        .contract
        .try_create_streams(&t.sender, &t.token_address, &entries);

    assert_eq!(result, Err(Ok(StreamError::AmountTooLarge)));
    t.assert_nothing_happened(1);
}

/// Every entry is validated before the combined amount, so an entry error wins
/// even when earlier valid entries would push the total above `MAX_AMOUNT`.
#[test]
fn create_streams_reports_entry_errors_before_combined_amount() {
    let t = StreamTest::setup(1);
    t.set_time(START);

    let mut entries = Vec::new(&t.env);
    entries.push_back(entry(
        &t.env,
        Address::generate(&t.env),
        MAX_AMOUNT,
        START,
        END,
        START,
    ));
    entries.push_back(entry(
        &t.env,
        Address::generate(&t.env),
        MAX_AMOUNT,
        START,
        END,
        START,
    ));
    entries.push_back(entry(
        &t.env,
        Address::generate(&t.env),
        0,
        START,
        END,
        START,
    ));

    let result = t
        .contract
        .try_create_streams(&t.sender, &t.token_address, &entries);

    assert_eq!(result, Err(Ok(StreamError::InvalidAmount)));
    t.assert_nothing_happened(1);
}

/// The id counter must be able to allocate every entry without wrapping.
#[test]
fn create_streams_rejects_an_exhausted_counter() {
    let t = StreamTest::setup(2_000);
    t.set_time(START);
    t.set_stream_count(u64::MAX - 1);

    let mut entries = Vec::new(&t.env);
    entries.push_back(entry(
        &t.env,
        Address::generate(&t.env),
        1_000,
        START,
        END,
        START,
    ));
    entries.push_back(entry(
        &t.env,
        Address::generate(&t.env),
        1_000,
        START,
        END,
        START,
    ));

    let result = t
        .contract
        .try_create_streams(&t.sender, &t.token_address, &entries);
    assert_eq!(result, Err(Ok(StreamError::StreamCountExhausted)));
    assert_eq!(t.contract.stream_count(), u64::MAX - 1);
    assert_eq!(t.token.balance(&t.sender), 2_000);
    assert_eq!(t.token.balance(&t.contract.address), 0);
}

/// Validation failures publish no token transfer or Created events.
#[test]
fn rejected_create_streams_publish_no_events_or_state_changes() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let mut entries = Vec::new(&t.env);
    entries.push_back(entry(&t.env, t.recipient.clone(), 0, START, END, START));

    assert_eq!(
        t.contract
            .try_create_streams(&t.sender, &t.token_address, &entries),
        Err(Ok(StreamError::InvalidAmount))
    );
    assert_eq!(t.event_publishers(), vec![&t.env]);
    assert_eq!(t.contract.stream_count(), 0);
    assert_eq!(t.token.balance(&t.sender), 1_000);
    assert_eq!(t.token.balance(&t.contract.address), 0);

    t.set_stream_count(u64::MAX);
    let mut valid_entries = Vec::new(&t.env);
    valid_entries.push_back(entry(&t.env, t.recipient.clone(), 1_000, START, END, START));
    assert_eq!(
        t.contract
            .try_create_streams(&t.sender, &t.token_address, &valid_entries),
        Err(Ok(StreamError::StreamCountExhausted))
    );
    assert_eq!(t.event_publishers(), vec![&t.env]);
    assert_eq!(t.contract.stream_count(), u64::MAX);
    assert_eq!(t.token.balance(&t.sender), 1_000);
    assert_eq!(t.token.balance(&t.contract.address), 0);
}

/// The last batch that exactly fills the id space is accepted.
#[test]
fn create_streams_accepts_the_final_ids_then_refuses_the_next() {
    let t = StreamTest::setup(2_000);
    t.set_time(START);
    t.set_stream_count(u64::MAX - 2);

    let mut entries = Vec::new(&t.env);
    entries.push_back(entry(
        &t.env,
        Address::generate(&t.env),
        1_000,
        START,
        END,
        START,
    ));
    entries.push_back(entry(
        &t.env,
        Address::generate(&t.env),
        1_000,
        START,
        END,
        START,
    ));

    let ids = t
        .contract
        .create_streams(&t.sender, &t.token_address, &entries);
    assert_eq!(ids.get(0), Some(u64::MAX - 2));
    assert_eq!(ids.get(1), Some(u64::MAX - 1));
    assert_eq!(t.contract.stream_count(), u64::MAX);

    let result = t
        .contract
        .try_create_streams(&t.sender, &t.token_address, &entries);
    assert_eq!(result, Err(Ok(StreamError::StreamCountExhausted)));
    assert_eq!(t.token.balance(&t.contract.address), 2_000);
}

/// Validation follows input order: the first invalid entry determines the
/// error.
#[test]
fn create_streams_reports_the_first_failing_entry_in_input_order() {
    let t = StreamTest::setup(2_000);
    t.set_time(START);

    let mut entries = Vec::new(&t.env);
    entries.push_back(entry(&t.env, t.recipient.clone(), 1_000, END, START, START));
    entries.push_back(entry(
        &t.env,
        Address::generate(&t.env),
        0,
        START,
        END,
        START,
    ));

    let result = t
        .contract
        .try_create_streams(&t.sender, &t.token_address, &entries);
    assert_eq!(result, Err(Ok(StreamError::InvalidTimeRange)));
    t.assert_nothing_happened(2_000);
}

/// Two payroll entries for the same recipient remain independent streams:
/// both can be withdrawn, and cancelling one does not change the other.
#[test]
fn create_streams_allows_duplicate_recipients_without_shared_state() {
    let t = StreamTest::setup(2_000);
    t.set_time(START);

    let mut entries = Vec::new(&t.env);
    entries.push_back(entry(&t.env, t.recipient.clone(), 1_000, START, END, START));
    entries.push_back(entry(&t.env, t.recipient.clone(), 1_000, START, END, START));
    let ids = t
        .contract
        .create_streams(&t.sender, &t.token_address, &entries);

    assert_eq!(ids.get(0), Some(0));
    assert_eq!(ids.get(1), Some(1));

    t.set_time(600);
    assert_eq!(
        t.contract.withdraw_many(&soroban_sdk::vec![&t.env, 0, 1]),
        soroban_sdk::vec![&t.env, 500, 500]
    );
    assert_eq!(t.token.balance(&t.recipient), 1_000);

    let second_before = t.contract.get_stream(&1);
    t.contract.cancel(&0);
    let second_after = t.contract.get_stream(&1);
    assert_eq!(second_after, second_before);
    assert!(!second_after.cancelled);
}

#[test]
fn get_streams_preserves_batch_metadata_in_requested_order() {
    let t = StreamTest::setup(1_000);
    let created_at = START - 10;
    t.set_time(created_at);
    let entries = vec![
        &t.env,
        entry(&t.env, t.recipient.clone(), 300, START, END, START),
        entry(&t.env, Address::generate(&t.env), 700, START + 30, END, END),
    ];
    let ids = t
        .contract
        .create_streams(&t.sender, &t.token_address, &entries);
    t.set_time(END);
    let records =
        t.contract
            .get_streams(&vec![&t.env, ids.get(1).unwrap(), 99, ids.get(0).unwrap()]);
    assert_eq!(records.len(), 3);
    assert_eq!(records.get(1), Some(None));
    for (index, amount) in [(0, 700), (2, 300)] {
        let stream = records.get(index).unwrap().unwrap();
        assert_eq!(stream.total_amount, amount);
        assert_eq!(stream.created_at, created_at);
        assert!(stream.reference.is_empty());
    }
}

mod differential {
    use super::*;
    use proptest::prelude::*;
    use soroban_sdk::xdr::ToXdr;

    // Generate only the common domain of both entry points. Even a full
    // batch stays under the aggregate cap, which has no single-call analogue.
    type Spec = (bool, i128, u64, u64, u64);

    fn specs() -> impl Strategy<Value = std::vec::Vec<Spec>> {
        prop::collection::vec(
            (
                any::<bool>(),
                1..=MAX_AMOUNT / i128::from(MAX_BATCH_SIZE),
                0..=500u64,
                1..=5000u64,
                0..=5000u64,
            ),
            1..=MAX_BATCH_SIZE as usize,
        )
    }

    fn inputs(t: &StreamTest, specs: &[Spec]) -> Vec<StreamInput> {
        let other = Address::generate(&t.env);
        let mut entries = Vec::new(&t.env);
        for &(first, amount, delay, duration, cliff) in specs {
            let recipient = if first { &t.recipient } else { &other };
            let start = START + delay;
            entries.push_back(entry(
                &t.env,
                recipient.clone(),
                amount,
                start,
                start + duration,
                start + cliff.min(duration),
            ));
        }
        entries
    }

    fn encoded(bytes: soroban_sdk::Bytes) -> std::vec::Vec<u8> {
        let mut buf = std::vec![0; bytes.len() as usize];
        bytes.copy_into_slice(&mut buf);
        buf
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(50))]

        #[test]
        fn batch_matches_repeated_single_creations(rows in specs()) {
            let total = rows.iter().map(|row| row.1).sum();
            let batch = StreamTest::setup(total);
            let singles = StreamTest::setup(total);
            batch.set_time(START);
            singles.set_time(START);
            let ids = batch.contract.create_streams(&batch.sender, &batch.token_address, &inputs(&batch, &rows));
            prop_assert_eq!(ids.len() as usize, rows.len());
            for (id, item) in ids.iter().zip(inputs(&singles, &rows).iter()) {
                let single_id = singles.contract.create_stream(
                    &singles.sender, &item.recipient, &singles.token_address, &item.total_amount,
                    &item.start_time, &item.end_time, &item.cliff_time,
                );
                prop_assert_eq!(id, single_id);
                // Each fixture generates addresses in the same sequence. Compare
                // the complete serialized records, never host-local object handles.
                let left = batch.contract.get_stream(&id).to_xdr(&batch.env);
                let right = singles.contract.get_stream(&single_id).to_xdr(&singles.env);
                prop_assert_eq!(encoded(left), encoded(right));
            }
            for t in [&batch, &singles] {
                prop_assert_eq!(t.token.balance(&t.sender), 0);
                prop_assert_eq!(t.token.balance(&t.contract.address), total);
            }
        }

        #[test]
        fn first_invalid_entry_determines_batch_error(
            prefix in 0..MAX_BATCH_SIZE - 1, first in 0..5usize, gap in 1..5usize,
        ) {
            let t = StreamTest::setup(1_000);
            t.set_time(START);
            let invalid = [
                entry(&t.env, t.recipient.clone(), 0, START, END, START),
                entry(&t.env, t.recipient.clone(), MAX_AMOUNT + 1, START, END, START),
                entry(&t.env, t.recipient.clone(), 1, END, END, END),
                entry(&t.env, t.recipient.clone(), 1, START, END, START - 1),
                entry(&t.env, t.recipient.clone(), 1, 0, START, 0),
            ];
            let bad = &invalid[first];
            let Err(Ok(expected)) = t.contract.try_create_stream(
                &t.sender, &bad.recipient, &t.token_address, &bad.total_amount,
                &bad.start_time, &bad.end_time, &bad.cliff_time,
            ) else { panic!("invalid single stream must return a contract error") };
            let mut entries = Vec::new(&t.env);
            for _ in 0..prefix {
                entries.push_back(entry(&t.env, t.recipient.clone(), 1, START, END, START));
            }
            entries.push_back(bad.clone());
            entries.push_back(invalid[(first + gap) % invalid.len()].clone());
            prop_assert_eq!(t.contract.try_create_streams(&t.sender, &t.token_address, &entries), Err(Ok(expected)));
            t.assert_nothing_happened(1_000);
        }
    }

    // ADR "Batch creation rejects overlapping participants": single streams
    // allow self-streams and token recipients. Shared sender == token is also
    // batch-only invalid and covered by create_streams_rejects_invalid_shared_participants.
    #[test]
    fn overlapping_recipients_are_an_explicit_exception() {
        for token_recipient in [false, true] {
            let t = StreamTest::setup(1);
            t.set_time(START);
            let recipient = if token_recipient {
                &t.token_address
            } else {
                &t.sender
            };
            let entries = single(
                &t.env,
                entry(&t.env, recipient.clone(), 1, START, END, START),
            );
            assert_eq!(
                t.contract
                    .try_create_streams(&t.sender, &t.token_address, &entries),
                Err(Ok(StreamError::InvalidParticipant))
            );
            t.assert_nothing_happened(1);
            assert_eq!(
                t.contract.create_stream(
                    &t.sender,
                    recipient,
                    &t.token_address,
                    &1,
                    &START,
                    &END,
                    &START
                ),
                0
            );
        }
    }
}
