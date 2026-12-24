#![cfg(test)]

use soroban_sdk::{
    contract, contractimpl,
    testutils::{Address as _, Ledger as _},
    Address, Env, String,
};

use crate::contract::{StreamContract, StreamContractClient};
use crate::StreamInput;

use super::helpers::StreamTest;

/// A hostile token that attempts to re-enter the stream contract during transfer.
#[contract]
struct ReentrantToken;

#[contractimpl]
impl ReentrantToken {
    /// Standard token transfer that attempts to re-enter the stream contract.
    pub fn transfer(env: Env, from: Address, _to: Address, _amount: i128) {
        from.require_auth();

        // Store call context to detect re-entrancy attempt.
        let key = String::from_str(&env, "reentrancy_target");
        if let Some(stream_contract) = env.storage().temporary().get::<_, Address>(&key) {
            // Attempt to re-enter: try to withdraw or cancel during the transfer.
            let stream_client = StreamContractClient::new(&env, &stream_contract);

            // Try to call withdraw on stream id 0.
            stream_client.withdraw(&0);
        }

        // Complete the actual transfer (simplified - just for testing).
        // In a real token this would move balances, but for this test
        // we only care about the re-entrancy behavior.
    }

    pub fn set_reentrancy_target(env: Env, stream_contract: Address) {
        let key = String::from_str(&env, "reentrancy_target");
        env.storage().temporary().set(&key, &stream_contract);
        env.storage().temporary().extend_ttl(&key, 100_000, 100_000);
    }
}

/// Soroban normally rejects direct re-entry into a contract already on the call
/// stack. This test verifies what happens when a token attempts to call back
/// into the stream contract during a transfer.
///
/// The threat model states: "Soroban rejects direct re-entry into a contract
/// already on the call stack. A token whose `transfer` attempts to call back
/// into this contract [...] fails with a host `InvalidAction` error."
#[test]
#[should_panic(expected = "HostError: Error(Context, InvalidAction)")]
fn token_reentrancy_during_withdraw_is_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    // Register the stream contract and hostile token.
    let stream_contract_id = env.register(StreamContract, ());
    let stream_contract = StreamContractClient::new(&env, &stream_contract_id);

    let hostile_token_id = env.register(ReentrantToken, ());
    let hostile_token_address = hostile_token_id.clone();
    let hostile_token_client = ReentrantTokenClient::new(&env, &hostile_token_id);

    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(100);

    // Create a stream using the hostile token.
    // This succeeds because the transfer happens before state is written.
    let id = stream_contract.create_stream(
        &sender,
        &recipient,
        &hostile_token_address,
        &1_000,
        &100,
        &1_100,
        &100,
    );

    // Enable the callback only after the initial funding transfer succeeds.
    hostile_token_client.set_reentrancy_target(&stream_contract_id);

    // Advance time so some tokens vest.
    env.ledger().set_timestamp(600);

    // Attempt to withdraw. The hostile token's transfer will try to call back
    // into the stream contract's withdraw method during the transfer.
    // Soroban should reject this re-entrancy with InvalidAction.
    let _ = stream_contract.withdraw(&id);
}

/// Similar test for cancel operation - token attempts re-entry during the refund transfer.
#[test]
#[should_panic(expected = "HostError: Error(Context, InvalidAction)")]
fn token_reentrancy_during_cancel_is_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let stream_contract_id = env.register(StreamContract, ());
    let stream_contract = StreamContractClient::new(&env, &stream_contract_id);

    let hostile_token_id = env.register(ReentrantToken, ());
    let hostile_token_address = hostile_token_id.clone();
    let hostile_token_client = ReentrantTokenClient::new(&env, &hostile_token_id);

    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(100);

    let id = stream_contract.create_stream(
        &sender,
        &recipient,
        &hostile_token_address,
        &1_000,
        &100,
        &1_100,
        &100,
    );

    // Enable the callback only after the initial funding transfer succeeds.
    hostile_token_client.set_reentrancy_target(&stream_contract_id);

    env.ledger().set_timestamp(600);

    // Attempt to cancel. The hostile token's transfer (for the refund) will
    // try to call back into the stream contract during the transfer.
    let _ = stream_contract.cancel(&id);
}

#[test]
fn token_reentrancy_during_topup_is_rejected_without_changing_total() {
    let env = Env::default();
    env.mock_all_auths();

    let stream_contract_id = env.register(StreamContract, ());
    let stream_contract = StreamContractClient::new(&env, &stream_contract_id);
    let hostile_token_id = env.register(ReentrantToken, ());
    let hostile_token_client = ReentrantTokenClient::new(&env, &hostile_token_id);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(100);
    let id = stream_contract.create_stream(
        &sender,
        &recipient,
        &hostile_token_id,
        &1_000,
        &100,
        &1_100,
        &100,
    );
    hostile_token_client.set_reentrancy_target(&stream_contract_id);

    let before = stream_contract.get_stream(&id);
    assert!(stream_contract.try_topup_stream(&id, &500).is_err());
    assert_eq!(stream_contract.get_stream(&id), before);
}

/// Test that uses a standard token to verify normal operation still works.
/// This confirms the re-entrancy protection doesn't break legitimate use.
#[test]
fn normal_token_withdraw_and_cancel_work() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);

    let id = t.contract.create_stream(
        &t.sender,
        &t.recipient,
        &t.token_address,
        &1_000,
        &100,
        &1_100,
        &100,
    );

    t.set_time(600);

    // Normal withdraw succeeds.
    let withdrawn = t.contract.withdraw(&id);
    assert_eq!(withdrawn, 500);
    assert_eq!(t.token.balance(&t.recipient), 500);

    // Normal cancel succeeds.
    let refund = t.contract.cancel(&id);
    assert_eq!(refund, 500);
    assert_eq!(t.token.balance(&t.sender), 500);

    // Verify no double-counting: contract balance is now zero.
    assert_eq!(t.token.balance(&t.contract.address), 0);
}

#[test]
fn token_reentrancy_during_withdraw_to_is_rejected() {
    let env = Env::default();
    env.mock_all_auths();
    let stream_id = env.register(StreamContract, ());
    let stream = StreamContractClient::new(&env, &stream_id);
    let token_id = env.register(ReentrantToken, ());
    let token = ReentrantTokenClient::new(&env, &token_id);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);
    let destination = Address::generate(&env);

    env.ledger().set_timestamp(100);
    let id = stream.create_stream(&sender, &recipient, &token_id, &1_000, &100, &1_100, &100);
    token.set_reentrancy_target(&stream_id);
    env.ledger().set_timestamp(600);

    assert!(stream.try_withdraw_to(&id, &destination, &100).is_err());
    assert_eq!(stream.get_stream(&id).withdrawn, 0);
}

#[test]
fn token_reentrancy_during_withdraw_many_is_rejected() {
    let env = Env::default();
    env.mock_all_auths();
    let stream_id = env.register(StreamContract, ());
    let stream = StreamContractClient::new(&env, &stream_id);
    let token_id = env.register(ReentrantToken, ());
    let token = ReentrantTokenClient::new(&env, &token_id);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(100);
    let id = stream.create_stream(&sender, &recipient, &token_id, &1_000, &100, &1_100, &100);
    token.set_reentrancy_target(&stream_id);
    env.ledger().set_timestamp(600);

    assert!(stream
        .try_withdraw_many(&soroban_sdk::vec![&env, id])
        .is_err());
    assert_eq!(stream.get_stream(&id).withdrawn, 0);
}

#[test]
fn token_reentrancy_during_create_stream_is_rejected_without_state() {
    let env = Env::default();
    env.mock_all_auths();
    let stream_id = env.register(StreamContract, ());
    let stream = StreamContractClient::new(&env, &stream_id);
    let token_id = env.register(ReentrantToken, ());
    let token = ReentrantTokenClient::new(&env, &token_id);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(100);
    token.set_reentrancy_target(&stream_id);
    assert!(stream
        .try_create_stream(&sender, &recipient, &token_id, &1_000, &100, &1_100, &100)
        .is_err());
    assert_eq!(stream.stream_count(), 0);
}

#[test]
fn token_reentrancy_during_create_streams_is_rejected_without_state() {
    let env = Env::default();
    env.mock_all_auths();
    let stream_id = env.register(StreamContract, ());
    let stream = StreamContractClient::new(&env, &stream_id);
    let token_id = env.register(ReentrantToken, ());
    let token = ReentrantTokenClient::new(&env, &token_id);
    let sender = Address::generate(&env);
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(100);
    token.set_reentrancy_target(&stream_id);
    let entries = soroban_sdk::vec![
        &env,
        StreamInput {
            recipient,
            total_amount: 1_000,
            start_time: 100,
            end_time: 1_100,
            cliff_time: 100,
            reference: soroban_sdk::Bytes::new(&env),
        },
    ];
    assert!(stream
        .try_create_streams(&sender, &token_id, &entries)
        .is_err());
    assert_eq!(stream.stream_count(), 0);
}

/// A token whose payouts can be switched off after the funding transfer, to
/// model a transfer that panics in the middle of a batch.
#[contract]
struct BlockableToken;

#[contractimpl]
impl BlockableToken {
    pub fn mint(env: Env, to: Address, amount: i128) {
        let balance: i128 = env.storage().persistent().get(&to).unwrap_or(0);
        env.storage().persistent().set(&to, &(balance + amount));
    }

    pub fn balance(env: Env, id: Address) -> i128 {
        env.storage().persistent().get(&id).unwrap_or(0)
    }

    pub fn block(env: Env) {
        env.storage()
            .instance()
            .set(&soroban_sdk::symbol_short!("blocked"), &true);
    }

    pub fn transfer(env: Env, from: Address, to: Address, amount: i128) {
        from.require_auth();
        let blocked: bool = env
            .storage()
            .instance()
            .get(&soroban_sdk::symbol_short!("blocked"))
            .unwrap_or(false);
        if blocked {
            panic!("transfer blocked");
        }
        let from_balance: i128 = env.storage().persistent().get(&from).unwrap_or(0);
        assert!(from_balance >= amount, "insufficient balance");
        env.storage()
            .persistent()
            .set(&from, &(from_balance - amount));
        let to_balance: i128 = env.storage().persistent().get(&to).unwrap_or(0);
        env.storage().persistent().set(&to, &(to_balance + amount));
    }
}

/// A payout that panics on the second stream of a batch rolls back the whole
/// call: the first stream keeps its old `withdrawn`, no tokens move and no
/// event is published.
#[test]
fn withdraw_many_with_a_failing_payout_rolls_back_the_whole_batch() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let paid = t.open_default_stream(1_000);

    let blockable = t.env.register(BlockableToken, ());
    let blockable_client = BlockableTokenClient::new(&t.env, &blockable);
    blockable_client.mint(&t.sender, &1_000);
    let failing = t.contract.create_stream(
        &t.sender,
        &t.recipient,
        &blockable,
        &1_000,
        &100,
        &1_100,
        &100,
    );
    blockable_client.block();

    t.set_time(600);
    let paid_before = t.contract.get_stream(&paid);
    let failing_before = t.contract.get_stream(&failing);

    assert!(t
        .contract
        .try_withdraw_many(&soroban_sdk::vec![&t.env, paid, failing])
        .is_err());

    assert_eq!(t.contract.get_stream(&paid), paid_before);
    assert_eq!(t.contract.get_stream(&failing), failing_before);
    assert_eq!(t.token.balance(&t.recipient), 0);
    assert_eq!(t.token.balance(&t.contract.address), 1_000);
    assert_eq!(blockable_client.balance(&t.recipient), 0);
    assert_eq!(blockable_client.balance(&t.contract.address), 1_000);
    assert_eq!(t.event_publishers(), soroban_sdk::vec![&t.env]);
}
