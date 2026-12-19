#![cfg(test)]

//! Every `StreamError` variant must be returned by at least one test.
//!
//! `RETURNED_BY` names, for each variant, a test that asserts the contract
//! returns it. A variant added to the enum fails
//! `every_error_variant_has_a_test_that_returns_it` until it gets a row here;
//! a variant that no test can return is reported with its code.

use crate::StreamError;

const SOURCES: &[&str] = &[
    include_str!("batch_creation.rs"),
    include_str!("cancellation.rs"),
    include_str!("creation.rs"),
    include_str!("events.rs"),
    include_str!("recipient_transfer.rs"),
];

/// A variant and the test that returns it; `None` marks a variant with no test.
const RETURNED_BY: &[(StreamError, Option<&str>)] = &[
    (
        StreamError::StreamNotFound,
        Some("transferring_a_missing_stream_returns_stream_not_found"),
    ),
    (
        StreamError::InvalidTimeRange,
        Some("create_stream_rejects_invalid_parameters"),
    ),
    (
        StreamError::InvalidAmount,
        Some("create_streams_rejects_the_whole_batch_on_one_invalid_entry"),
    ),
    (
        StreamError::InvalidCliff,
        Some("create_stream_rejects_invalid_parameters"),
    ),
    (
        StreamError::AlreadyCancelled,
        Some("cancel_preview_matches_cancel_without_writing_or_publishing"),
    ),
    (
        StreamError::NothingToWithdraw,
        Some("rejected_withdraw_publishes_no_events"),
    ),
    (
        StreamError::InsufficientBalance,
        Some("rejected_withdraw_to_publishes_no_events"),
    ),
    (
        StreamError::StreamAlreadyCompleted,
        Some("cancel_on_stream_at_end_time_is_rejected"),
    ),
    (
        StreamError::AmountTooLarge,
        Some("create_stream_rejects_amount_above_max"),
    ),
    (
        StreamError::StreamWindowInPast,
        Some("create_stream_rejects_end_time_in_the_past"),
    ),
    (
        StreamError::StreamCountExhausted,
        Some("rejected_create_on_exhausted_counter_publishes_no_events"),
    ),
    (
        StreamError::InvalidParticipant,
        Some("rejected_create_publishes_no_events"),
    ),
    (
        StreamError::BatchTooLarge,
        Some("create_streams_rejects_an_oversized_batch"),
    ),
    (
        StreamError::EmptyBatch,
        Some("create_streams_rejects_an_empty_batch"),
    ),
    (
        StreamError::ReferenceTooLong,
        Some("reference_length_is_bounded_without_changing_storage_or_tokens_on_rejection"),
    ),
];

#[test]
fn every_error_variant_has_a_test_that_returns_it() {
    for &variant in StreamError::ALL {
        let row = RETURNED_BY.iter().find(|(listed, _)| *listed == variant);
        let Some((_, test)) = row else {
            panic!(
                "StreamError::{} (code {}) has no row in RETURNED_BY: add the test that returns it",
                variant.name(),
                variant as u32
            );
        };
        let Some(test) = test else {
            panic!(
                "StreamError::{} (code {}) is unreachable: no test returns it",
                variant.name(),
                variant as u32
            );
        };
        let declaration = std::format!("fn {test}(");
        assert!(
            SOURCES.iter().any(|source| source.contains(&declaration)),
            "the test `{test}` listed for StreamError::{} (code {}) does not exist",
            variant.name(),
            variant as u32
        );
    }
    assert_eq!(
        RETURNED_BY.len(),
        StreamError::ALL.len(),
        "RETURNED_BY lists a variant that is not in StreamError::ALL"
    );
}
