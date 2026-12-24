//! Read-only stream views.

use soroban_sdk::{Env, Vec};

use crate::constants::{BPS_SCALE, MAX_AMOUNT};
use crate::error::StreamError;
use crate::status;
use crate::storage;
use crate::types::{Stream, StreamStatus};
use crate::vesting;

use super::batch::check_batch_size;

/// Return the stream with `id`, or `StreamNotFound`.
pub(super) fn get_stream(env: &Env, id: u64) -> Result<Stream, StreamError> {
    storage::get_stream(env, id).ok_or(StreamError::StreamNotFound)
}

/// Fetch several streams in request order, returning `None` for unknown ids.
pub(super) fn get_streams(env: &Env, ids: Vec<u64>) -> Result<Vec<Option<Stream>>, StreamError> {
    check_batch_size(&ids)?;

    let mut streams = Vec::new(env);
    for id in ids {
        streams.push_back(storage::get_stream_readonly(env, id));
    }
    Ok(streams)
}

/// Whether a stream record exists for `id`.
pub(super) fn stream_exists(env: &Env, id: u64) -> bool {
    storage::has_stream(env, id)
}

/// Return the vested balance not yet withdrawn.
pub(super) fn withdrawable(env: &Env, id: u64) -> Result<i128, StreamError> {
    let stream = storage::get_stream(env, id).ok_or(StreamError::StreamNotFound)?;
    let vested = stream.vested_amount(env.ledger().timestamp());
    Ok(vesting::withdrawable_amount(vested, stream.withdrawn))
}

/// Return withdrawable balances in request order, or `0` for unknown ids.
pub(super) fn withdrawable_many(env: &Env, ids: Vec<u64>) -> Result<Vec<i128>, StreamError> {
    check_batch_size(&ids)?;

    let now = env.ledger().timestamp();
    let mut amounts = Vec::new(env);
    for id in ids {
        let amount = match storage::get_stream_readonly(env, id) {
            Some(stream) => {
                let vested = stream.vested_amount(now);
                vesting::withdrawable_amount(vested, stream.withdrawn)
            }
            None => 0,
        };
        amounts.push_back(amount);
    }
    Ok(amounts)
}

/// Return the integer number of token base units vested per second.
pub(super) fn rate_per_second(env: &Env, id: u64) -> Result<i128, StreamError> {
    let stream = storage::get_stream(env, id).ok_or(StreamError::StreamNotFound)?;
    if stream.cancelled {
        return Ok(0);
    }
    let duration = i128::from(stream.end_time - stream.start_time);
    Ok(stream.total_amount / duration)
}

/// Return the total amount vested at the current ledger time.
pub(super) fn vested(env: &Env, id: u64) -> Result<i128, StreamError> {
    let stream = storage::get_stream(env, id).ok_or(StreamError::StreamNotFound)?;
    Ok(stream.vested_amount(env.ledger().timestamp()))
}

/// Return the total amount vested at `timestamp`.
pub(super) fn vested_at(env: &Env, id: u64, timestamp: u64) -> Result<i128, StreamError> {
    let stream = storage::get_stream(env, id).ok_or(StreamError::StreamNotFound)?;
    Ok(stream.vested_amount(timestamp))
}

/// Return the amount not yet vested.
pub(super) fn locked(env: &Env, id: u64) -> Result<i128, StreamError> {
    let stream = storage::get_stream(env, id).ok_or(StreamError::StreamNotFound)?;
    let vested = stream.vested_amount(env.ledger().timestamp());
    Ok((stream.total_amount - vested).max(0))
}

/// Return seconds until the stream ends.
pub(super) fn remaining_time(env: &Env, id: u64) -> Result<u64, StreamError> {
    let stream = storage::get_stream(env, id).ok_or(StreamError::StreamNotFound)?;
    if stream.cancelled {
        return Ok(0);
    }
    Ok(stream.end_time.saturating_sub(env.ledger().timestamp()))
}

/// Return vesting progress in basis points.
pub(super) fn progress(env: &Env, id: u64) -> Result<u32, StreamError> {
    let stream = storage::get_stream(env, id).ok_or(StreamError::StreamNotFound)?;
    if stream.total_amount == 0 {
        return Ok(BPS_SCALE);
    }
    let vested = stream.vested_amount(env.ledger().timestamp());
    let scale = i128::from(BPS_SCALE);
    let progress = vested * scale / stream.total_amount;
    // The clamp keeps the value in 0..=BPS_SCALE, which always fits in u32.
    Ok(u32::try_from(progress.clamp(0, scale)).expect("clamped progress fits in u32"))
}

/// Return the lifecycle status derived from the stream and ledger time.
pub(super) fn status(env: &Env, id: u64) -> Result<StreamStatus, StreamError> {
    let stream = storage::get_stream(env, id).ok_or(StreamError::StreamNotFound)?;
    Ok(status::stream_status(&stream, env.ledger().timestamp()))
}

/// Return the number of streams created so far.
pub(super) fn stream_count(env: &Env) -> u64 {
    storage::stream_count(env)
}

/// Return the maximum amount accepted by `create_stream`.
pub(super) fn max_amount() -> i128 {
    MAX_AMOUNT
}
