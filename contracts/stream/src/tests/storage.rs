#![cfg(test)]

use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    Address, Bytes, Vec,
};

use crate::storage::{DataKey, BUMP_THRESHOLD, ENTRY_TTL};
use crate::{StreamError, StreamInput};

use super::helpers::StreamTest;

// --- Storage key encoding ---------------------------------------------------
//
// `DataKey` is the only thing standing between a stream record and the wrong
// slot in storage. `StreamCount` and `Stream(id)` must encode to different
// keys, every id must encode to its own key across the whole `u64` range, and
// the two live in different storage types. None of that is checked by the
// entry points, which report `StreamNotFound` whether a key is missing or
// merely holds something unexpected — so these tests read the raw keys.

/// Each stream id encodes to its own persistent key. Three streams written in
/// a row occupy `Stream(0)`, `Stream(1)` and `Stream(2)` and do not overwrite
/// one another; the id one past the last is absent rather than aliasing.
#[test]
fn stream_ids_map_to_distinct_persistent_keys() {
    let t = StreamTest::setup(6_000);
    t.set_time(100);

    // Distinct amounts so an aliased key shows up as a wrong value, not just a
    // wrong count.
    let first = t.open_default_stream(1_000);
    assert_eq!(t.contract.stream_count(), 1);
    assert_eq!(t.contract.get_stream(&first).total_amount, 1_000);

    let second = t.open_default_stream(2_000);
    assert_eq!(t.contract.stream_count(), 2);
    assert_eq!(t.contract.get_stream(&second).total_amount, 2_000);

    let third = t.open_default_stream(3_000);
    assert_eq!(t.contract.stream_count(), 3);
    assert_eq!(t.contract.get_stream(&third).total_amount, 3_000);
    assert_eq!((first, second, third), (0, 1, 2));

    assert!(t.persistent_has(&DataKey::Stream(0)));
    assert!(t.persistent_has(&DataKey::Stream(1)));
    assert!(t.persistent_has(&DataKey::Stream(2)));
    assert!(!t.persistent_has(&DataKey::Stream(3)));

    // Each key holds its own record.
    assert_eq!(
        t.persistent_stream(&DataKey::Stream(0))
            .unwrap()
            .total_amount,
        1_000
    );
    assert_eq!(
        t.persistent_stream(&DataKey::Stream(1))
            .unwrap()
            .total_amount,
        2_000
    );
    assert_eq!(
        t.persistent_stream(&DataKey::Stream(2))
            .unwrap()
            .total_amount,
        3_000
    );
}

/// `StreamCount` and `Stream(0)` must not share a key or storage type.
#[test]
fn stream_count_and_stream_zero_do_not_share_a_key() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    t.open_default_stream(1_000);

    assert!(t.instance_has(&DataKey::StreamCount));
    assert!(!t.persistent_has(&DataKey::StreamCount));

    assert!(t.persistent_has(&DataKey::Stream(0)));
    assert!(!t.instance_has(&DataKey::Stream(0)));

    assert_eq!(t.contract.stream_count(), 1);
}

/// Key encoding holds at the top of the id range too.
#[test]
fn boundary_stream_ids_encode_to_their_own_keys() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    t.set_stream_count(u64::MAX - 1);

    let id = t.open_default_stream(1_000);
    assert_eq!(id, u64::MAX - 1);

    assert!(t.persistent_has(&DataKey::Stream(u64::MAX - 1)));
    assert!(!t.persistent_has(&DataKey::Stream(u64::MAX)));
    assert!(!t.persistent_has(&DataKey::Stream(0)));

    assert_eq!(
        t.persistent_stream(&DataKey::Stream(u64::MAX - 1))
            .unwrap()
            .total_amount,
        1_000
    );
}

/// A stream round-trips through its key unchanged.
#[test]
fn stream_records_round_trip_under_their_key() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);

    let id = t.contract.create_stream(
        &t.sender,
        &t.recipient,
        &t.token_address,
        &1_000,
        &200,
        &1_200,
        &400,
    );

    let stored = t.persistent_stream(&DataKey::Stream(id)).unwrap();
    assert_eq!(stored, t.contract.get_stream(&id));

    assert_eq!(stored.start_time, 200);
    assert_eq!(stored.cliff_time, 400);
    assert_eq!(stored.end_time, 1_200);
    assert_eq!(stored.withdrawn, 0);
    assert!(!stored.cancelled);
}

/// Issue #363 — validation must not rewrite any part of the accepted schedule
/// before it is persisted. This catches accidental normalization of timestamps
/// or cliff boundaries between validation and storage.
#[test]
fn schedule_is_stored_exactly_as_validated() {
    let t = StreamTest::setup(1_000);
    t.set_time(1_000);

    let start_time = 1_234;
    let end_time = 9_876;
    let cliff_time = 5_678;
    let id = t.contract.create_stream(
        &t.sender,
        &t.recipient,
        &t.token_address,
        &1_000,
        &start_time,
        &end_time,
        &cliff_time,
    );

    let stored = t.persistent_stream(&DataKey::Stream(id)).unwrap();
    assert_eq!(stored.start_time, start_time);
    assert_eq!(stored.end_time, end_time);
    assert_eq!(stored.cliff_time, cliff_time);
}

/// A creation rejected because the contract's own address was passed as
/// `recipient` writes no key at all. The participant checks run before the
/// transfer and before storage, so `Stream(0)` stays empty and the id is not
/// consumed.
#[test]
fn rejected_create_writes_no_storage_key() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);

    let contract_address = t.contract.address.clone();
    t.assert_create_stream_error(
        &t.sender,
        &contract_address,
        &t.token_address,
        1_000,
        StreamError::InvalidParticipant,
    );

    assert!(!t.persistent_has(&DataKey::Stream(0)));
    t.assert_nothing_happened(1_000);
}

// ── Persistent entry TTL ─────────────────────────────────────────────────────

/// A freshly created stream starts with the full `ENTRY_TTL` window.
#[test]
fn create_stream_gives_the_record_the_full_entry_ttl() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);

    let default_ttl = t.env.ledger().get().min_persistent_entry_ttl;
    assert!(default_ttl < ENTRY_TTL);

    let id = t.open_default_stream(1_000);
    assert_eq!(t.stream_ttl(id), ENTRY_TTL);
}

/// Every record in a batch receives the full persistent TTL, and batch
/// creation refreshes the instance entry once for the shared stream counter.
#[test]
fn create_streams_restores_every_entry_and_instance_ttl() {
    let t = StreamTest::setup(2_000);
    t.set_time(100);

    let decayed_sequence = ENTRY_TTL - BUMP_THRESHOLD + 1;
    t.set_sequence(decayed_sequence);
    assert!(t.instance_ttl() < BUMP_THRESHOLD);

    let mut entries = Vec::new(&t.env);
    entries.push_back(StreamInput {
        recipient: t.recipient.clone(),
        total_amount: 1_000,
        start_time: 100,
        end_time: 1_100,
        cliff_time: 100,
        reference: Bytes::new(&t.env),
    });
    entries.push_back(StreamInput {
        recipient: Address::generate(&t.env),
        total_amount: 1_000,
        start_time: 100,
        end_time: 1_100,
        cliff_time: 100,
        reference: Bytes::new(&t.env),
    });

    let ids = t
        .contract
        .create_streams(&t.sender, &t.token_address, &entries);

    assert_eq!(ids.len(), 2);
    assert_eq!(t.stream_ttl(ids.get(0).unwrap()), ENTRY_TTL);
    assert_eq!(t.stream_ttl(ids.get(1).unwrap()), ENTRY_TTL);
    assert_eq!(t.instance_ttl(), ENTRY_TTL);
}

/// The entry's remaining life decays one ledger at a time.
#[test]
fn a_stream_entry_ttl_decays_with_the_ledger_sequence() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);

    let elapsed = 1_000;
    t.set_sequence(elapsed);
    assert_eq!(t.stream_ttl(id), ENTRY_TTL - elapsed);
}

/// Reading a stream below `BUMP_THRESHOLD` restores the full window.
#[test]
fn reading_a_stream_below_the_threshold_restores_the_full_ttl() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);

    let elapsed = ENTRY_TTL - BUMP_THRESHOLD + 1;
    t.set_sequence(elapsed);
    assert!(ENTRY_TTL - elapsed < BUMP_THRESHOLD);

    t.contract.get_stream(&id);
    assert_eq!(t.stream_ttl(id), ENTRY_TTL);
}

/// A read above the threshold does nothing to the TTL.
#[test]
fn reading_a_stream_above_the_threshold_leaves_the_ttl_alone() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);

    let elapsed = ENTRY_TTL - BUMP_THRESHOLD - 1;
    t.set_sequence(elapsed);
    assert!(ENTRY_TTL - elapsed > BUMP_THRESHOLD);

    t.contract.get_stream(&id);
    assert_eq!(t.stream_ttl(id), ENTRY_TTL - elapsed);
}

/// Issue #433: the module docs used to claim a 24-day touch cadence kept a
/// stream alive. It does not. A touch only re-extends an entry when fewer than
/// `BUMP_THRESHOLD` ledgers remain; a cadence shorter than that but longer than
/// `ENTRY_TTL - BUMP_THRESHOLD` lands above the threshold every time, so the
/// countdown is untouched and the entry expires on its original schedule.
#[test]
fn a_touch_above_the_threshold_does_not_postpone_expiry() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);

    // Twenty days ≈ 345_600 ledgers at a five-second close, which is closer
    // together than the old "24-day window" advice and still leaves ~172_800
    // ledgers, well above `BUMP_THRESHOLD`.
    let twenty_days = 345_600;
    t.set_sequence(twenty_days);
    let remaining = t.stream_ttl(id);
    assert_eq!(remaining, ENTRY_TTL - twenty_days);
    assert!(remaining > BUMP_THRESHOLD);

    // The touch is a no-op: the countdown is exactly what it was before.
    t.contract.get_stream(&id);
    assert_eq!(t.stream_ttl(id), remaining);

    // Only once the remaining life falls below the threshold does a touch
    // reset it — the guarantee the docs now state.
    t.set_sequence(ENTRY_TTL - BUMP_THRESHOLD + 1);
    assert!(t.stream_ttl(id) < BUMP_THRESHOLD);
    t.contract.get_stream(&id);
    assert_eq!(t.stream_ttl(id), ENTRY_TTL);
}

/// Withdrawing restores a decayed stream entry TTL.
#[test]
fn withdrawing_restores_a_decayed_stream_ttl() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);

    let elapsed = ENTRY_TTL - BUMP_THRESHOLD + 1;
    t.set_sequence(elapsed);

    t.set_time(600);
    assert_eq!(t.contract.withdraw(&id), 500);

    assert_eq!(t.stream_ttl(id), ENTRY_TTL);
    assert_eq!(t.contract.get_stream(&id).withdrawn, 500);
}

/// Withdrawing to a destination restores a decayed stream entry TTL.
#[test]
fn withdraw_to_restores_a_decayed_stream_ttl() {
    use soroban_sdk::testutils::Address as _;

    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);

    let elapsed = ENTRY_TTL - BUMP_THRESHOLD + 1;
    t.set_sequence(elapsed);
    assert!(t.stream_ttl(id) < BUMP_THRESHOLD);

    let destination = soroban_sdk::Address::generate(&t.env);
    t.set_time(600);
    assert_eq!(t.contract.withdraw_to(&id, &destination, &300), 300);

    assert_eq!(t.stream_ttl(id), ENTRY_TTL);
    assert_eq!(t.contract.get_stream(&id).withdrawn, 300);
}

/// Batch withdrawal restores every paid stream's decayed TTL while leaving
/// unvested skipped streams untouched.
#[test]
fn withdraw_many_restores_paid_streams_and_leaves_skipped_untouched() {
    let t = StreamTest::setup(3_000);
    t.set_time(100);
    let paid_a = t.open_default_stream(1_000);
    let paid_b = t.open_default_stream(1_000);

    let decay_step = ENTRY_TTL - BUMP_THRESHOLD - 100;
    t.set_sequence(decay_step);

    // Open a third stream whose schedule has not started yet at t = 600,
    // keeping its remaining TTL above BUMP_THRESHOLD when the batch runs.
    let skipped = t.contract.create_stream(
        &t.sender,
        &t.recipient,
        &t.token_address,
        &1_000,
        &2_000,
        &3_000,
        &2_000,
    );

    t.set_sequence(decay_step + 101);
    assert!(t.stream_ttl(paid_a) < BUMP_THRESHOLD);
    assert!(t.stream_ttl(paid_b) < BUMP_THRESHOLD);
    let skipped_ttl_before = t.stream_ttl(skipped);
    assert_eq!(skipped_ttl_before, ENTRY_TTL - 101);
    assert!(skipped_ttl_before > BUMP_THRESHOLD);

    t.set_time(600);
    let amounts = t
        .contract
        .withdraw_many(&soroban_sdk::vec![&t.env, paid_a, skipped, paid_b]);
    assert_eq!(amounts, soroban_sdk::vec![&t.env, 500, 0, 500]);

    assert_eq!(t.stream_ttl(paid_a), ENTRY_TTL);
    assert_eq!(t.stream_ttl(paid_b), ENTRY_TTL);
    assert_eq!(t.stream_ttl(skipped), skipped_ttl_before);
}

/// Cancelling restores a decayed stream entry TTL.
#[test]
fn cancelling_restores_a_decayed_stream_ttl() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);

    let elapsed = ENTRY_TTL - BUMP_THRESHOLD + 1;
    t.set_sequence(elapsed);

    t.set_time(600);
    assert_eq!(t.contract.cancel(&id), 500);

    assert_eq!(t.stream_ttl(id), ENTRY_TTL);
    assert_eq!(t.contract.withdrawable(&id), 500);
}

/// A cancelled stream still holds the recipient's accrued balance, so a
/// plain read of it — not just the write inside `cancel` itself — must keep
/// refreshing the entry, or the record could be archived out from under a
/// recipient who has not yet come back to withdraw (issue #314).
#[test]
fn reading_a_cancelled_stream_below_the_threshold_restores_its_ttl() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);

    t.set_time(600);
    assert_eq!(t.contract.cancel(&id), 500);
    // cancel() itself writes, which already refreshes the entry.
    assert_eq!(t.stream_ttl(id), ENTRY_TTL);

    // Let the now-cancelled entry decay again.
    let elapsed = ENTRY_TTL - BUMP_THRESHOLD + 1;
    t.set_sequence(elapsed);
    assert!(ENTRY_TTL - elapsed < BUMP_THRESHOLD);

    // A plain view call on the cancelled stream still bumps it.
    let stream = t.contract.get_stream(&id);
    assert!(stream.cancelled);
    assert_eq!(t.stream_ttl(id), ENTRY_TTL);

    // The stream keeps answering well past where it would have been
    // archived without that bump.
    t.set_sequence(elapsed + ENTRY_TTL - BUMP_THRESHOLD + 1);
    assert!(t.contract.get_stream(&id).cancelled);
}

/// Views authorize nothing, write nothing, and move no tokens, so two
/// consecutive reads of a stream nobody has touched must be byte-identical.
/// A refresh that mutated a field (rather than only the entry's TTL) would
/// show up here (issue #317).
#[test]
fn reading_a_stream_twice_returns_identical_data() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);

    let first = t.contract.get_stream(&id);
    let second = t.contract.get_stream(&id);

    assert_eq!(first, second);
}

/// Touching one stream does not extend another.
#[test]
fn bumping_one_stream_does_not_extend_another() {
    let t = StreamTest::setup(2_000);
    t.set_time(100);
    let busy = t.open_default_stream(1_000);
    let idle = t.open_default_stream(1_000);

    let elapsed = ENTRY_TTL - BUMP_THRESHOLD + 1;
    t.set_sequence(elapsed);

    t.contract.get_stream(&busy);

    assert_eq!(t.stream_ttl(busy), ENTRY_TTL);
    assert_eq!(t.stream_ttl(idle), ENTRY_TTL - elapsed);
}

/// Transferring a decayed stream rewrites and refreshes that stream record,
/// but does not touch the separate instance entry holding the stream counter.
#[test]
fn transfer_recipient_restores_entry_ttl_without_extending_instance_ttl() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);
    let new_recipient = Address::generate(&t.env);

    let elapsed = ENTRY_TTL - BUMP_THRESHOLD + 1;
    t.set_sequence(elapsed);
    assert!(t.stream_ttl(id) < BUMP_THRESHOLD);
    let instance_ttl_before = t.instance_ttl();

    t.contract.transfer_recipient(&id, &new_recipient);

    assert_eq!(t.stream_ttl(id), ENTRY_TTL);
    assert_eq!(t.instance_ttl(), instance_ttl_before);

    // A rejected no-op transfer must not refresh the entry it only inspected.
    t.set_sequence(elapsed * 2);
    let entry_ttl_before_rejection = t.stream_ttl(id);
    let instance_ttl_before_rejection = t.instance_ttl();
    assert!(entry_ttl_before_rejection < BUMP_THRESHOLD);
    assert_eq!(
        t.contract.try_transfer_recipient(&id, &new_recipient),
        Err(Ok(StreamError::InvalidParticipant))
    );
    assert_eq!(t.stream_ttl(id), entry_ttl_before_rejection);
    assert_eq!(t.instance_ttl(), instance_ttl_before_rejection);
}

/// Repeated bumps keep a stream entry alive indefinitely.
#[test]
fn repeated_bumps_keep_a_stream_entry_alive_indefinitely() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);

    let step = ENTRY_TTL - BUMP_THRESHOLD + 1;
    for cycle in 1..=3u32 {
        t.set_sequence(step * cycle);
        t.contract.get_stream(&id);
        assert_eq!(t.stream_ttl(id), ENTRY_TTL);
    }

    assert!(step * 3 > ENTRY_TTL);
    assert_eq!(t.contract.get_stream(&id).total_amount, 1_000);
}

/// `get_streams` uses `storage::get_stream_readonly` and does not extend a
/// stream's persistent TTL against decay, even when remaining TTL falls below
/// `BUMP_THRESHOLD`.
#[test]
fn get_streams_does_not_postpone_ttl_decay() {
    let t = StreamTest::setup(2_000);
    t.set_time(100);
    let id1 = t.open_default_stream(1_000);
    let id2 = t.open_default_stream(1_000);

    // Let the entries decay below BUMP_THRESHOLD.
    let elapsed = ENTRY_TTL - BUMP_THRESHOLD + 1;
    t.set_sequence(elapsed);

    let remaining_before = t.stream_ttl(id1);
    assert_eq!(remaining_before, ENTRY_TTL - elapsed);
    assert!(remaining_before < BUMP_THRESHOLD);

    // Batch read does not extend TTL.
    let streams = t.contract.get_streams(&soroban_sdk::vec![&t.env, id1, id2]);
    assert_eq!(streams.len(), 2);
    assert_eq!(t.stream_ttl(id1), remaining_before);
    assert_eq!(t.stream_ttl(id2), remaining_before);

    // Further sequence advance demonstrates TTL continues decaying towards expiration.
    t.set_sequence(elapsed + 100);
    let streams_later = t.contract.get_streams(&soroban_sdk::vec![&t.env, id1]);
    assert_eq!(streams_later.len(), 1);
    assert_eq!(t.stream_ttl(id1), remaining_before - 100);

    // In contrast, an individual view call resets it back to ENTRY_TTL.
    t.contract.get_stream(&id1);
    assert_eq!(t.stream_ttl(id1), ENTRY_TTL);
    // id2 was not touched by get_stream, so it remains decayed.
    assert_eq!(t.stream_ttl(id2), remaining_before - 100);
}

// ── Instance TTL ─────────────────────────────────────────────────────────────

/// `create_stream` extends the instance TTL.
#[test]
fn create_stream_extends_the_instance_ttl() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);

    let default_ttl = t.instance_ttl();
    assert!(default_ttl < ENTRY_TTL);

    t.open_default_stream(1_000);
    assert_eq!(t.instance_ttl(), ENTRY_TTL);
}

/// The stream count survives a ledger advance past the default TTL.
#[test]
fn stream_count_survives_a_ledger_advance_past_the_default_ttl() {
    let t = StreamTest::setup(2_000);
    t.set_time(100);
    let first = t.open_default_stream(1_000);

    let default_ttl = t.env.ledger().get().min_persistent_entry_ttl;
    let advanced_to = default_ttl * 2;
    t.set_sequence(advanced_to);

    assert_eq!(t.instance_ttl(), ENTRY_TTL - advanced_to);
    assert_eq!(t.contract.stream_count(), 1);

    let second = t.open_default_stream(1_000);
    assert_eq!(second, first + 1);
    assert_eq!(t.contract.stream_count(), 2);
    assert_eq!(t.contract.get_stream(&first).total_amount, 1_000);
}

/// Creating a stream lifts the instance to the full `ENTRY_TTL` window.
#[test]
fn create_stream_lifts_the_instance_to_the_full_entry_ttl() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);

    let default_ttl = t.instance_ttl();
    assert!(default_ttl < ENTRY_TTL);

    let id = t.open_default_stream(1_000);

    assert_eq!(t.instance_ttl(), ENTRY_TTL);
    assert_eq!(t.stream_ttl(id), ENTRY_TTL);
}

/// The instance TTL decays one ledger at a time.
#[test]
fn the_instance_ttl_decays_with_the_ledger_sequence() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    t.open_default_stream(1_000);

    let elapsed = 1_000;
    t.set_sequence(elapsed);
    assert_eq!(t.instance_ttl(), ENTRY_TTL - elapsed);
}

/// A later creation restores a decayed instance to the full window.
#[test]
fn a_later_create_restores_a_decayed_instance_ttl() {
    let t = StreamTest::setup(2_000);
    t.set_time(100);
    t.open_default_stream(1_000);

    let elapsed = ENTRY_TTL - BUMP_THRESHOLD + 1;
    t.set_sequence(elapsed);
    assert_eq!(t.instance_ttl(), ENTRY_TTL - elapsed);

    t.open_default_stream(1_000);
    assert_eq!(t.instance_ttl(), ENTRY_TTL);
}

/// Reference-bearing creation refreshes both the new record and the shared
/// instance counter just like ordinary stream creation.
#[test]
fn create_stream_with_reference_restores_instance_and_entry_ttl() {
    let t = StreamTest::setup(2_000);
    t.set_time(100);
    t.open_default_stream(1_000);

    let elapsed = ENTRY_TTL - BUMP_THRESHOLD + 1;
    t.set_sequence(elapsed);
    assert_eq!(t.instance_ttl(), ENTRY_TTL - elapsed);

    let reference = Bytes::from_slice(&t.env, b"invoice-806");
    let id = t.contract.create_stream_with_reference(
        &t.sender,
        &t.recipient,
        &t.token_address,
        &1_000,
        &100,
        &1_100,
        &100,
        &reference,
    );

    assert_eq!(t.instance_ttl(), ENTRY_TTL);
    assert_eq!(t.stream_ttl(id), ENTRY_TTL);
    assert_eq!(t.contract.get_stream(&id).reference, reference);
}

/// View calls do not extend the instance TTL.
#[test]
fn view_calls_do_not_extend_the_instance_ttl() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);

    let elapsed = ENTRY_TTL - BUMP_THRESHOLD + 1;
    t.set_sequence(elapsed);
    t.set_time(600);

    t.contract.get_stream(&id);
    t.contract.withdrawable(&id);
    t.contract.stream_count();
    assert_eq!(t.stream_ttl(id), ENTRY_TTL);

    assert_eq!(t.instance_ttl(), ENTRY_TTL - elapsed);
}

/// Withdrawing and cancelling do not extend the instance TTL.
#[test]
fn withdraw_and_cancel_do_not_extend_the_instance_ttl() {
    let t = StreamTest::setup(2_000);
    t.set_time(100);
    let first = t.open_default_stream(1_000);
    let second = t.open_default_stream(1_000);

    let elapsed = ENTRY_TTL - BUMP_THRESHOLD + 1;
    t.set_sequence(elapsed);
    t.set_time(600);

    t.contract.withdraw(&first);
    t.contract.cancel(&second);

    assert_eq!(t.instance_ttl(), ENTRY_TTL - elapsed);
}

/// `topup_stream` extends a decayed instance TTL back to `ENTRY_TTL`.
#[test]
fn topup_stream_extends_the_instance_ttl() {
    let t = StreamTest::setup(2_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);

    let elapsed = ENTRY_TTL - BUMP_THRESHOLD + 1;
    t.set_sequence(elapsed);
    t.set_time(600);

    assert_eq!(t.instance_ttl(), ENTRY_TTL - elapsed);

    t.contract.topup_stream(&id, &500);

    assert_eq!(t.instance_ttl(), ENTRY_TTL);
}

/// Repeated creates keep the instance alive indefinitely.
#[test]
fn repeated_creates_keep_the_instance_alive_indefinitely() {
    let t = StreamTest::setup(5_000);
    t.set_time(100);
    t.open_default_stream(1_000);

    let step = ENTRY_TTL - BUMP_THRESHOLD + 1;
    for cycle in 1..=3u32 {
        t.set_sequence(step * cycle);
        t.open_default_stream(1_000);
        assert_eq!(t.instance_ttl(), ENTRY_TTL);
    }

    assert!(step * 3 > ENTRY_TTL);
    assert_eq!(t.contract.stream_count(), 4);
    assert_eq!(t.open_default_stream(1_000), 4);
}

/// Ids never restart after a long idle gap.
#[test]
fn ids_never_restart_after_a_long_idle_gap() {
    let t = StreamTest::setup(2_000);
    t.set_time(100);
    let first = t.open_default_stream(1_000);
    assert_eq!(first, 0);

    let elapsed = ENTRY_TTL - BUMP_THRESHOLD + 1;
    t.set_sequence(elapsed);

    let second = t.open_default_stream(1_000);
    assert_eq!(second, 1);
    assert_eq!(t.contract.stream_count(), 2);

    assert!(t.persistent_has(&DataKey::Stream(0)));
    assert!(t.persistent_has(&DataKey::Stream(1)));
    assert_eq!(t.contract.get_stream(&first).total_amount, 1_000);
}

/// Topping up a stream restores both the stream entry TTL and the instance TTL.
#[test]
fn topup_restores_decayed_stream_and_instance_ttls() {
    let t = StreamTest::setup(2_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);

    let elapsed = ENTRY_TTL - BUMP_THRESHOLD + 1;
    t.set_sequence(elapsed);
    assert_eq!(t.stream_ttl(id), ENTRY_TTL - elapsed);
    assert_eq!(t.instance_ttl(), ENTRY_TTL - elapsed);

    t.set_time(600);
    t.contract.topup_stream(&id, &500);

    assert_eq!(t.stream_ttl(id), ENTRY_TTL);
    assert_eq!(t.instance_ttl(), ENTRY_TTL);
    assert_eq!(t.contract.get_stream(&id).total_amount, 1_500);
}

// ── Single-stream views and TTL ──────────────────────────────────────────────

/// A stream whose entry has decayed just below `BUMP_THRESHOLD`.
fn decayed_stream() -> (StreamTest<'static>, u64) {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);
    t.set_sequence(ENTRY_TTL - BUMP_THRESHOLD + 1);
    assert!(t.stream_ttl(id) < BUMP_THRESHOLD);
    (t, id)
}

#[test]
fn rate_per_second_restores_a_decayed_stream_ttl() {
    let (t, id) = decayed_stream();
    assert_eq!(t.contract.rate_per_second(&id), 1);
    assert_eq!(t.stream_ttl(id), ENTRY_TTL);
}

#[test]
fn remaining_time_restores_a_decayed_stream_ttl() {
    let (t, id) = decayed_stream();
    t.set_time(600);
    assert_eq!(t.contract.remaining_time(&id), 500);
    assert_eq!(t.stream_ttl(id), ENTRY_TTL);
}

#[test]
fn vested_at_restores_a_decayed_stream_ttl() {
    let (t, id) = decayed_stream();
    assert_eq!(t.contract.vested_at(&id, &600), 500);
    assert_eq!(t.stream_ttl(id), ENTRY_TTL);
}

#[test]
fn locked_restores_a_decayed_stream_ttl() {
    let (t, id) = decayed_stream();
    t.set_time(600);
    assert_eq!(t.contract.locked(&id), 500);
    assert_eq!(t.stream_ttl(id), ENTRY_TTL);
}

#[test]
fn progress_restores_a_decayed_stream_ttl() {
    let (t, id) = decayed_stream();
    t.set_time(600);
    assert_eq!(t.contract.progress(&id), 5_000);
    assert_eq!(t.stream_ttl(id), ENTRY_TTL);
}

#[test]
fn status_restores_a_decayed_stream_ttl() {
    let (t, id) = decayed_stream();
    t.set_time(600);
    assert_eq!(t.contract.status(&id), crate::StreamStatus::Streaming);
    assert_eq!(t.stream_ttl(id), ENTRY_TTL);
}

/// The read-only batch view is the counter-example: it must not extend the
/// TTL, as the table in the storage module docs states.
#[test]
fn withdrawable_many_does_not_extend_a_decayed_stream_ttl() {
    let (t, id) = decayed_stream();
    let before = t.stream_ttl(id);
    t.set_time(600);
    let amounts = t.contract.withdrawable_many(&soroban_sdk::vec![&t.env, id]);
    assert_eq!(amounts, soroban_sdk::vec![&t.env, 500]);
    assert_eq!(t.stream_ttl(id), before);
}

/// `stream_exists` reads presence only, so a decayed entry stays decayed, for
/// an open and for a cancelled stream alike.
#[test]
fn stream_exists_does_not_postpone_ttl_decay() {
    let (t, id) = decayed_stream();
    let before = t.stream_ttl(id);

    assert!(t.contract.stream_exists(&id));
    assert!(!t.contract.stream_exists(&(id + 1)));
    assert_eq!(t.stream_ttl(id), before);
}

#[test]
fn stream_exists_on_a_cancelled_stream_does_not_postpone_ttl_decay() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);
    t.set_time(600);
    t.contract.cancel(&id);

    t.set_sequence(ENTRY_TTL - BUMP_THRESHOLD + 1);
    let before = t.stream_ttl(id);
    assert!(before < BUMP_THRESHOLD);

    assert!(t.contract.stream_exists(&id));
    assert_eq!(t.stream_ttl(id), before);
}
