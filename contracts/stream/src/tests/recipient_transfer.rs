#![cfg(test)]

use proptest::prelude::*;
use soroban_sdk::testutils::{Address as _, MockAuth, MockAuthInvoke};
use soroban_sdk::{vec, Address, Event, IntoVal};

use crate::events::{Cancelled, RecipientTransferred, Withdrawn};
use crate::storage::DataKey;
use crate::vesting::Settlement;
use crate::{StreamError, StreamStatus};

use super::helpers::{StreamTest, END, MIDPOINT, START};

/// The new recipient gains the right to withdraw and the old recipient loses it.
#[test]
fn transfer_moves_withdrawal_rights_to_the_new_recipient() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);
    let new_recipient = Address::generate(&t.env);

    t.set_time(MIDPOINT);
    t.contract.transfer_recipient(&id, &new_recipient);

    assert_eq!(t.contract.get_stream(&id).recipient, new_recipient);
    assert_eq!(t.contract.withdrawable(&id), 500);

    let withdraw_invoke = MockAuthInvoke {
        contract: &t.contract.address,
        fn_name: "withdraw",
        args: vec![&t.env, id.into_val(&t.env)],
        sub_invokes: &[],
    };
    t.env
        .set_auths(&[t.auth_entry(&t.recipient, &withdraw_invoke)]);
    assert!(t.contract.try_withdraw(&id).is_err());

    t.env.mock_all_auths();
    assert_eq!(t.contract.withdraw(&id), 500);
    assert_eq!(t.token.balance(&new_recipient), 500);
    assert_eq!(t.token.balance(&t.recipient), 0);
}

/// A smart-wallet recipient approves a transfer, and its authorization invocation
/// records the expected contract call.
#[test]
fn custom_account_recipient_can_authorize_transfer() {
    use super::helpers::{CustomAccountContract, CustomAccountContractClient};

    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let custom_recipient = t.env.register(CustomAccountContract, ());
    CustomAccountContractClient::new(&t.env, &custom_recipient).set_allowed(&true);
    let id = t.contract.create_stream(
        &t.sender,
        &custom_recipient,
        &t.token_address,
        &1_000,
        &START,
        &END,
        &START,
    );
    let new_recipient = Address::generate(&t.env);
    let transfer = MockAuthInvoke {
        contract: &t.contract.address,
        fn_name: "transfer_recipient",
        args: vec![
            &t.env,
            id.into_val(&t.env),
            new_recipient.clone().into_val(&t.env),
        ],
        sub_invokes: &[],
    };
    t.env
        .set_auths(&[t.auth_entry(&custom_recipient, &transfer)]);

    t.contract.transfer_recipient(&id, &new_recipient);

    assert_eq!(t.contract.get_stream(&id).recipient, new_recipient);
    let expected_auth_entry = t.auth_entry(&custom_recipient, &transfer);
    assert_eq!(
        t.env.auths(),
        [(
            custom_recipient.clone(),
            soroban_sdk::testutils::AuthorizedInvocation::from_xdr(
                &t.env,
                &expected_auth_entry.root_invocation,
            ),
        )],
        "the current custom-account recipient must authorize this transfer call"
    );
    t.assert_latest_stream_event_topics(
        RecipientTransferred {
            old_recipient: custom_recipient,
            new_recipient,
            stream_id: id,
        }
        .to_xdr(&t.env, &t.contract.address),
    );
}

/// A smart-wallet recipient that denies a transfer leaves the stream and events unchanged.
#[test]
fn custom_account_recipient_denial_leaves_transfer_unchanged() {
    use super::helpers::{CustomAccountContract, CustomAccountContractClient};

    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let custom_recipient = t.env.register(CustomAccountContract, ());
    CustomAccountContractClient::new(&t.env, &custom_recipient).set_allowed(&false);
    let id = t.contract.create_stream(
        &t.sender,
        &custom_recipient,
        &t.token_address,
        &1_000,
        &START,
        &END,
        &START,
    );
    let new_recipient = Address::generate(&t.env);
    let stream_before = t.contract.get_stream(&id);
    let contract_balance_before = t.token.balance(&t.contract.address);
    let transfer = MockAuthInvoke {
        contract: &t.contract.address,
        fn_name: "transfer_recipient",
        args: vec![
            &t.env,
            id.into_val(&t.env),
            new_recipient.clone().into_val(&t.env),
        ],
        sub_invokes: &[],
    };
    t.env
        .set_auths(&[t.auth_entry(&custom_recipient, &transfer)]);

    assert!(t
        .contract
        .try_transfer_recipient(&id, &new_recipient)
        .is_err());

    assert_eq!(t.contract.get_stream(&id), stream_before);
    assert_eq!(
        t.token.balance(&t.contract.address),
        contract_balance_before
    );
    assert!(t.event_publishers().is_empty());
    t.assert_no_stream_event_topics(
        RecipientTransferred {
            old_recipient: custom_recipient,
            new_recipient,
            stream_id: id,
        }
        .to_xdr(&t.env, &t.contract.address),
    );
}

/// Only the current recipient may transfer; the sender's authorization is not enough.
#[test]
fn sender_cannot_transfer_recipient_rights() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);
    let new_recipient = Address::generate(&t.env);
    let before = t.contract.get_stream(&id);

    let transfer_invoke = MockAuthInvoke {
        contract: &t.contract.address,
        fn_name: "transfer_recipient",
        args: vec![&t.env, id.into_val(&t.env), new_recipient.into_val(&t.env)],
        sub_invokes: &[],
    };
    t.env
        .set_auths(&[t.auth_entry(&t.sender, &transfer_invoke)]);

    assert!(t
        .contract
        .try_transfer_recipient(&id, &new_recipient)
        .is_err());
    assert_eq!(t.contract.get_stream(&id), before);
}

/// A call with no authorization at all is rejected before any state changes.
#[test]
fn unauthorized_transfer_leaves_stream_unchanged_and_emits_no_event() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);
    let new_recipient = Address::generate(&t.env);
    let before = t.contract.get_stream(&id);

    t.env.set_auths(&[]);
    assert!(t
        .contract
        .try_transfer_recipient(&id, &new_recipient)
        .is_err());

    assert_eq!(t.contract.get_stream(&id), before);
    t.assert_no_stream_event_topics(
        RecipientTransferred {
            old_recipient: t.recipient.clone(),
            new_recipient: new_recipient.clone(),
            stream_id: id,
        }
        .to_xdr(&t.env, &t.contract.address),
    );
}

/// A missing stream id is reported before authorization, so callers can tell it
/// apart from an authorization failure.
#[test]
fn transferring_a_missing_stream_returns_stream_not_found() {
    let t = StreamTest::setup(1_000);
    let new_recipient = Address::generate(&t.env);

    t.env.set_auths(&[]);
    assert_eq!(
        t.contract.try_transfer_recipient(&999, &new_recipient),
        Err(Ok(StreamError::StreamNotFound))
    );
}

/// The contract rejects transfers to itself and no-op transfers to the current
/// recipient without changing state.
#[test]
fn invalid_new_recipients_are_rejected() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);
    let before = t.contract.get_stream(&id);

    assert_eq!(
        t.contract.try_transfer_recipient(&id, &t.contract.address),
        Err(Ok(StreamError::InvalidParticipant))
    );
    assert_eq!(
        t.contract.try_transfer_recipient(&id, &t.recipient.clone()),
        Err(Ok(StreamError::InvalidParticipant))
    );

    assert_eq!(t.contract.get_stream(&id), before);
    assert_eq!(t.contract.stream_count(), 1);
}

/// Transferring to the sender is allowed: the sender simply becomes the
/// recipient.
#[test]
fn transferring_to_the_sender_is_allowed() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);

    t.contract.transfer_recipient(&id, &t.sender);

    assert_eq!(t.contract.get_stream(&id).recipient, t.sender);
    t.set_time(END);
    assert_eq!(t.contract.withdraw(&id), 1_000);
    assert_eq!(t.token.balance(&t.sender), 1_000);
}

/// Repeated transfers form an ownership chain and only the latest recipient can
/// withdraw. Transferring back restores the original recipient's rights.
#[test]
fn recipient_can_be_transferred_repeatedly_and_back() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);
    let first = Address::generate(&t.env);
    let second = Address::generate(&t.env);

    t.contract.transfer_recipient(&id, &first);
    t.contract.transfer_recipient(&id, &second);
    assert_eq!(t.contract.get_stream(&id).recipient, second);

    let withdraw_invoke = MockAuthInvoke {
        contract: &t.contract.address,
        fn_name: "withdraw",
        args: vec![&t.env, id.into_val(&t.env)],
        sub_invokes: &[],
    };
    t.env.set_auths(&[t.auth_entry(&first, &withdraw_invoke)]);
    assert!(t.contract.try_withdraw(&id).is_err());

    t.env.mock_all_auths();
    t.contract.transfer_recipient(&id, &t.recipient);
    assert_eq!(t.contract.get_stream(&id).recipient, t.recipient);

    t.set_time(MIDPOINT);
    assert_eq!(t.contract.withdraw(&id), 500);
    assert_eq!(t.token.balance(&t.recipient), 500);
    assert_eq!(t.token.balance(&first), 0);
    assert_eq!(t.token.balance(&second), 0);
}

/// A partial withdrawal by the old recipient is preserved; the new recipient can
/// only withdraw what has vested since, and the total stays unchanged.
#[test]
fn withdrawn_amount_is_preserved_across_transfer() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);
    let new_recipient = Address::generate(&t.env);

    t.set_time(MIDPOINT);
    assert_eq!(t.contract.withdraw_amount(&id, &200), 200);
    t.contract.transfer_recipient(&id, &new_recipient);

    t.set_time(END);
    assert_eq!(t.contract.get_stream(&id).withdrawn, 200);
    assert_eq!(t.contract.withdraw(&id), 800);

    assert_eq!(t.token.balance(&t.recipient), 200);
    assert_eq!(t.token.balance(&new_recipient), 800);
    assert_eq!(t.token.balance(&t.contract.address), 0);
}

/// A transfer moves no tokens and changes no schedule or withdrawal fields, so
/// the escrow balance remains `total_amount - withdrawn`.
#[test]
fn transfer_does_not_move_tokens_or_change_the_schedule() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);
    let new_recipient = Address::generate(&t.env);

    t.set_time(MIDPOINT);
    assert_eq!(t.contract.withdraw_amount(&id, &125), 125);

    let before = t.contract.get_stream(&id);
    let sender_balance = t.token.balance(&t.sender);
    let recipient_balance = t.token.balance(&t.recipient);
    let contract_balance = t.token.balance(&t.contract.address);
    let withdrawable = t.contract.withdrawable(&id);

    t.contract.transfer_recipient(&id, &new_recipient);

    let after = t.contract.get_stream(&id);
    assert_eq!(after.recipient, new_recipient);
    assert_eq!(after.sender, before.sender);
    assert_eq!(after.token, before.token);
    assert_eq!(after.total_amount, before.total_amount);
    assert_eq!(after.withdrawn, before.withdrawn);
    assert_eq!(after.start_time, before.start_time);
    assert_eq!(after.end_time, before.end_time);
    assert_eq!(after.cliff_time, before.cliff_time);
    assert_eq!(after.cancelled, before.cancelled);
    assert_eq!(after.created_at, before.created_at);

    assert_eq!(t.token.balance(&t.sender), sender_balance);
    assert_eq!(t.token.balance(&t.recipient), recipient_balance);
    assert_eq!(t.token.balance(&t.contract.address), contract_balance);
    assert_eq!(t.contract.withdrawable(&id), withdrawable);
    assert_eq!(
        contract_balance,
        after.total_amount - after.withdrawn,
        "escrow invariant must hold after a transfer"
    );
}

/// Cancellation freezes the vested amount for whoever is the recipient at that
/// moment, and a cancelled stream can still be transferred so the new recipient
/// can withdraw that frozen amount.
#[test]
fn cancelled_stream_can_be_transferred_and_new_recipient_can_withdraw() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);
    let new_recipient = Address::generate(&t.env);

    t.set_time(MIDPOINT);
    assert_eq!(t.contract.cancel(&id), 500);
    assert_eq!(t.contract.status(&id), StreamStatus::Cancelled);

    t.contract.transfer_recipient(&id, &new_recipient);
    assert_eq!(t.contract.get_stream(&id).recipient, new_recipient);

    t.env.mock_all_auths();
    assert_eq!(t.contract.withdraw(&id), 500);
    assert_eq!(t.token.balance(&new_recipient), 500);
    assert_eq!(t.token.balance(&t.recipient), 0);
    assert_eq!(t.token.balance(&t.contract.address), 0);
}

/// A fully withdrawn stream can still be transferred, but the new recipient
/// finds nothing left to withdraw.
#[test]
fn fully_withdrawn_stream_can_be_transferred() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);
    let new_recipient = Address::generate(&t.env);

    t.set_time(END);
    assert_eq!(t.contract.withdraw(&id), 1_000);
    t.contract.transfer_recipient(&id, &new_recipient);

    assert_eq!(t.contract.get_stream(&id).recipient, new_recipient);
    assert_eq!(
        t.contract.try_withdraw(&id),
        Err(Ok(StreamError::NothingToWithdraw))
    );
}

/// The event names both sides as topics and carries the stream id as data, and
/// a transfer publishes no token event because no tokens move.
#[test]
fn transfer_emits_recipient_transferred_event_only() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);
    let new_recipient = Address::generate(&t.env);

    t.contract.transfer_recipient(&id, &new_recipient);

    t.assert_latest_stream_event_topics(
        RecipientTransferred {
            old_recipient: t.recipient.clone(),
            new_recipient,
            stream_id: id,
        }
        .to_xdr(&t.env, &t.contract.address),
    );
    assert_eq!(
        t.event_publishers(),
        vec![&t.env, t.contract.address.clone()]
    );
}

/// A rejected transfer publishes no `RecipientTransferred` event.
#[test]
fn rejected_transfer_emits_no_event() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);
    let before = t.contract.get_stream(&id);

    assert_eq!(
        t.contract.try_transfer_recipient(&id, &t.recipient.clone()),
        Err(Ok(StreamError::InvalidParticipant))
    );

    t.assert_no_stream_event_topics(
        RecipientTransferred {
            old_recipient: t.recipient.clone(),
            new_recipient: t.recipient.clone(),
            stream_id: id,
        }
        .to_xdr(&t.env, &t.contract.address),
    );
    assert_eq!(t.contract.get_stream(&id), before);
}

#[test]
fn cancel_after_transfer_refunds_sender_and_only_new_recipient_can_claim_remainder() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);
    let next = Address::generate(&t.env);

    t.set_time(MIDPOINT);
    assert_eq!(t.contract.withdraw_amount(&id, &125), 125);
    t.contract.transfer_recipient(&id, &next);
    let preview = t.contract.cancel_preview(&id, &MIDPOINT);
    assert_eq!((preview.refund, preview.recipient_remaining), (500, 375));
    assert_eq!(t.contract.cancel(&id), preview.refund);
    assert_eq!(t.token.balance(&t.sender), preview.refund);

    t.set_time(END);
    assert_eq!(t.contract.withdrawable(&id), preview.recipient_remaining);
    let withdraw = MockAuthInvoke {
        contract: &t.contract.address,
        fn_name: "withdraw",
        args: vec![&t.env, id.into_val(&t.env)],
        sub_invokes: &[],
    };
    t.env.mock_auths(&[MockAuth {
        address: &t.recipient,
        invoke: &withdraw,
    }]);
    assert!(t.contract.try_withdraw(&id).is_err());
    t.env.mock_auths(&[MockAuth {
        address: &next,
        invoke: &withdraw,
    }]);
    assert_eq!(t.contract.withdraw(&id), preview.recipient_remaining);
    assert_eq!(t.token.balance(&t.recipient), 125);
    assert_eq!(t.token.balance(&next), preview.recipient_remaining);
    assert_eq!(t.token.balance(&t.contract.address), 0);
}

#[test]
fn cancel_preview_after_transfer_matches_cancel_and_is_read_only() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);

    t.set_time(MIDPOINT);
    assert_eq!(t.contract.withdraw_amount(&id, &200), 200);
    let new_recipient = Address::generate(&t.env);
    t.set_time(700);
    t.contract.transfer_recipient(&id, &new_recipient);

    let stream_before = t.persistent_stream(&DataKey::Stream(id));
    let ttl_before = t.stream_ttl(id);

    let before_transfer_preview = t.contract.cancel_preview(&id, &MIDPOINT);
    assert_eq!(
        before_transfer_preview,
        Settlement {
            refund: 500,
            recipient_remaining: 300,
        }
    );
    assert_eq!(
        t.persistent_stream(&DataKey::Stream(id)),
        stream_before.clone()
    );
    assert_eq!(t.stream_ttl(id), ttl_before);
    assert!(t.event_publishers().is_empty());

    t.set_time(800);
    let preview = t.contract.cancel_preview(&id, &800);
    assert_eq!(
        preview,
        Settlement {
            refund: 300,
            recipient_remaining: 500,
        }
    );
    assert_eq!(t.persistent_stream(&DataKey::Stream(id)), stream_before);
    assert_eq!(t.stream_ttl(id), ttl_before);
    assert!(t.event_publishers().is_empty());

    let sender_balance_before = t.token.balance(&t.sender);
    assert_eq!(t.contract.cancel(&id), preview.refund);
    assert_eq!(
        t.token.balance(&t.sender) - sender_balance_before,
        preview.refund
    );
    t.assert_latest_stream_event_topics(
        Cancelled {
            sender: t.sender.clone(),
            id,
            recipient_amount: preview.recipient_remaining,
            sender_refund: preview.refund,
        }
        .to_xdr(&t.env, &t.contract.address),
    );
    let cancelled_stream = t.contract.get_stream(&id);
    assert!(cancelled_stream.cancelled);
    assert_eq!(cancelled_stream.recipient, new_recipient);
    assert_eq!(cancelled_stream.total_amount, 700);
    assert_eq!(cancelled_stream.withdrawn, 200);
    assert_eq!(cancelled_stream.end_time, 800);
}

#[test]
fn withdraw_many_after_transfer_requires_the_current_recipient() {
    let t = StreamTest::setup(2_000);
    t.set_time(START);
    let unchanged_id = t.open_default_stream(600);
    let transferred_id = t.open_default_stream(1_400);
    let new_recipient = Address::generate(&t.env);
    t.contract
        .transfer_recipient(&transferred_id, &new_recipient);
    t.set_time(MIDPOINT);

    // The original recipient still authorizes the unchanged stream in the batch.
    let ids = vec![&t.env, unchanged_id, transferred_id];
    let invoke = MockAuthInvoke {
        contract: &t.contract.address,
        fn_name: "withdraw_many",
        args: vec![&t.env, ids.clone().into_val(&t.env)],
        sub_invokes: &[],
    };
    let original_auth = MockAuth {
        address: &t.recipient,
        invoke: &invoke,
    };
    t.env.mock_auths(core::slice::from_ref(&original_auth));
    assert!(t.contract.try_withdraw_many(&ids).is_err());
    assert_eq!(t.contract.get_stream(&unchanged_id).withdrawn, 0);
    assert_eq!(t.contract.get_stream(&transferred_id).withdrawn, 0);
    assert_eq!(t.token.balance(&t.contract.address), 2_000);

    t.env.mock_auths(&[
        original_auth,
        MockAuth {
            address: &new_recipient,
            invoke: &invoke,
        },
    ]);
    assert_eq!(t.contract.withdraw_many(&ids), vec![&t.env, 300, 700]);
    assert_eq!(t.token.balance(&t.recipient), 300);
    assert_eq!(t.token.balance(&new_recipient), 700);
}

#[test]
fn withdraw_to_after_transfer_can_pay_the_old_recipient_as_destination() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);
    let new_recipient = Address::generate(&t.env);
    t.contract.transfer_recipient(&id, &new_recipient);
    t.set_time(MIDPOINT);

    let amount = 250_i128;
    let invoke = MockAuthInvoke {
        contract: &t.contract.address,
        fn_name: "withdraw_to",
        args: vec![
            &t.env,
            id.into_val(&t.env),
            t.recipient.clone().into_val(&t.env),
            amount.into_val(&t.env),
        ],
        sub_invokes: &[],
    };
    t.env.mock_auths(&[MockAuth {
        address: &t.recipient,
        invoke: &invoke,
    }]);
    assert!(t
        .contract
        .try_withdraw_to(&id, &t.recipient, &amount)
        .is_err());
    assert_eq!(t.contract.get_stream(&id).withdrawn, 0);
    assert_eq!(t.token.balance(&t.recipient), 0);

    t.env.mock_auths(&[MockAuth {
        address: &new_recipient,
        invoke: &invoke,
    }]);
    assert_eq!(t.contract.withdraw_to(&id, &t.recipient, &amount), amount);
    t.assert_latest_stream_event_topics(
        Withdrawn {
            recipient: new_recipient.clone(),
            id,
            amount,
            destination: t.recipient.clone(),
        }
        .to_xdr(&t.env, &t.contract.address),
    );
    assert_eq!(t.token.balance(&t.recipient), amount);
    assert_eq!(t.token.balance(&new_recipient), 0);
    assert_eq!(t.contract.get_stream(&id).withdrawn, amount);
}

#[test]
fn sender_can_top_up_after_transfer_and_tokens_vest_to_the_new_recipient() {
    let t = StreamTest::setup(1_500);
    t.set_time(START);
    let id = t.open_default_stream(1_000);
    let new_recipient = Address::generate(&t.env);
    t.contract.transfer_recipient(&id, &new_recipient);
    t.set_time(MIDPOINT);

    let added = 500_i128;
    let transfer = MockAuthInvoke {
        contract: &t.token_address,
        fn_name: "transfer",
        args: vec![
            &t.env,
            t.sender.clone().into_val(&t.env),
            t.contract.address.clone().into_val(&t.env),
            added.into_val(&t.env),
        ],
        sub_invokes: &[],
    };
    let topup = MockAuthInvoke {
        contract: &t.contract.address,
        fn_name: "topup_stream",
        args: vec![&t.env, id.into_val(&t.env), added.into_val(&t.env)],
        sub_invokes: core::slice::from_ref(&transfer),
    };
    t.env.mock_auths(&[MockAuth {
        address: &t.recipient,
        invoke: &topup,
    }]);
    assert!(t.contract.try_topup_stream(&id, &added).is_err());
    assert_eq!(t.contract.get_stream(&id).total_amount, 1_000);
    assert_eq!(t.token.balance(&t.sender), added);

    t.env.mock_auths(&[MockAuth {
        address: &t.sender,
        invoke: &topup,
    }]);
    t.contract.topup_stream(&id, &added);
    let stream = t.contract.get_stream(&id);
    assert_eq!(stream.total_amount, 1_500);
    assert_eq!(stream.recipient, new_recipient);
    assert_eq!(t.contract.withdrawable(&id), 750);
    assert_eq!(t.token.balance(&t.sender), 0);

    t.set_time(END);
    let withdraw = MockAuthInvoke {
        contract: &t.contract.address,
        fn_name: "withdraw",
        args: vec![&t.env, id.into_val(&t.env)],
        sub_invokes: &[],
    };
    t.env.mock_auths(&[MockAuth {
        address: &t.recipient,
        invoke: &withdraw,
    }]);
    assert!(t.contract.try_withdraw(&id).is_err());
    assert_eq!(t.contract.get_stream(&id).withdrawn, 0);

    t.env.mock_auths(&[MockAuth {
        address: &new_recipient,
        invoke: &withdraw,
    }]);
    assert_eq!(t.contract.withdraw(&id), 1_500);
    assert_eq!(t.token.balance(&new_recipient), 1_500);
    assert_eq!(t.token.balance(&t.recipient), 0);
    assert_eq!(t.token.balance(&t.contract.address), 0);
}

/// After a transfer only the new recipient can use `withdraw_amount`.
#[test]
fn withdraw_amount_after_transfer_pays_only_the_new_recipient() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);
    let new_recipient = Address::generate(&t.env);

    t.set_time(MIDPOINT);
    t.contract.transfer_recipient(&id, &new_recipient);

    // The old recipient's authorization alone is rejected.
    let old_invoke = MockAuthInvoke {
        contract: &t.contract.address,
        fn_name: "withdraw_amount",
        args: vec![&t.env, id.into_val(&t.env), 200i128.into_val(&t.env)],
        sub_invokes: &[],
    };
    t.env.set_auths(&[t.auth_entry(&t.recipient, &old_invoke)]);
    assert!(t.contract.try_withdraw_amount(&id, &200).is_err());
    assert_eq!(t.contract.get_stream(&id).withdrawn, 0);

    // The new recipient can take a partial amount.
    t.env.mock_all_auths();
    assert_eq!(t.contract.withdraw_amount(&id, &200), 200);
    assert_eq!(t.token.balance(&new_recipient), 200);
    assert_eq!(t.token.balance(&t.recipient), 0);

    // The remaining balance is what is still vested and unpaid.
    assert_eq!(t.contract.get_stream(&id).withdrawn, 200);
    assert_eq!(t.contract.withdrawable(&id), 300);

    t.assert_latest_stream_event_topics(
        Withdrawn {
            recipient: new_recipient.clone(),
            id,
            amount: 200,
            destination: new_recipient.clone(),
        }
        .to_xdr(&t.env, &t.contract.address),
    );
}

proptest! {
    /// Issue #819 — transferring a recipient changes ownership only. Amount
    /// views, status, and all other stream record fields remain unchanged,
    /// including for cancelled and completed streams.
    #[test]
    fn recipient_transfer_preserves_amount_views_and_status(
        total in 1i128..=10_000i128,
        duration in 1u64..=1_000u64,
        offset in 0u64..=999u64,
        state in 0u8..=2u8,
    ) {
        prop_assume!(offset < duration);

        let t = StreamTest::setup(total);
        t.set_time(START);
        let end = START + duration;
        let id = t.contract.create_stream(
            &t.sender,
            &t.recipient,
            &t.token_address,
            &total,
            &START,
            &end,
            &START,
        );
        let now = if state == 1 {
            START + duration / 2
        } else if state == 2 {
            end
        } else {
            START + offset
        };
        t.set_time(now);

        if state == 1 {
            t.contract.cancel(&id);
        }

        let before = t.contract.get_stream(&id);
        let vested_before = t.contract.vested(&id);
        let withdrawable_before = t.contract.withdrawable(&id);
        let locked_before = t.contract.locked(&id);
        let status_before = t.contract.status(&id);
        let new_recipient = Address::generate(&t.env);

        t.contract.transfer_recipient(&id, &new_recipient);

        let mut after = t.contract.get_stream(&id);
        prop_assert_eq!(after.recipient, new_recipient);
        after.recipient = before.recipient.clone();
        prop_assert_eq!(after, before);
        prop_assert_eq!(t.contract.vested(&id), vested_before);
        prop_assert_eq!(t.contract.withdrawable(&id), withdrawable_before);
        prop_assert_eq!(t.contract.locked(&id), locked_before);
        prop_assert_eq!(t.contract.status(&id), status_before);
    }
}
