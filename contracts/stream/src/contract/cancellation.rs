//! Cancellation settlement and preview helpers.

use soroban_sdk::{Env, Vec};

use crate::error::StreamError;
use crate::events;
use crate::storage;
use crate::types::Stream;
use crate::vesting::{self, Settlement};

use super::batch::{authorize_once, check_batch_size};
use super::token::transfer;

/// Settle an already-authorized cancellation and return the sender refund.
fn settle_cancel(env: &Env, id: u64, mut stream: Stream) -> Result<i128, StreamError> {
    if stream.cancelled {
        return Err(StreamError::AlreadyCancelled);
    }

    let now = env.ledger().timestamp();
    if now >= stream.end_time {
        return Err(StreamError::StreamAlreadyCompleted);
    }

    let vested = stream.vested_amount(now);
    let settlement = vesting::settlement(stream.total_amount, vested, stream.withdrawn);

    // Freeze the stream at the vested amount. With the total reduced to what
    // has vested and the window closed at `now`, no further tokens vest, but
    // the recipient can still withdraw their accrued share.
    stream.total_amount = vested;
    stream.start_time = stream.start_time.min(now);
    stream.cliff_time = stream.cliff_time.min(now);
    stream.end_time = now;
    stream.cancelled = true;
    storage::set_stream(env, id, &stream);

    if settlement.refund > 0 {
        transfer(
            env,
            &stream.token,
            &env.current_contract_address(),
            &stream.sender,
            settlement.refund,
        );
    }

    events::publish_cancelled(
        env,
        &stream.sender,
        id,
        settlement.recipient_remaining,
        settlement.refund,
    );

    Ok(settlement.refund)
}

/// Cancel a single stream after checking its sender's authorization.
pub(super) fn cancel(env: &Env, id: u64) -> Result<i128, StreamError> {
    let stream = storage::get_stream(env, id).ok_or(StreamError::StreamNotFound)?;
    stream.sender.require_auth();
    settle_cancel(env, id, stream)
}

/// Cancel every stream in `ids` in request order, authorizing each distinct
/// sender once and returning refunds in input order.
pub(super) fn cancel_many(env: &Env, ids: Vec<u64>) -> Result<Vec<i128>, StreamError> {
    check_batch_size(&ids)?;

    let mut authorized_senders = Vec::new(env);
    let mut refunds = Vec::new(env);
    let mut seen_ids = Vec::new(env);

    for id in ids {
        if seen_ids.iter().any(|seen| seen == id) {
            refunds.push_back(0);
            continue;
        }
        seen_ids.push_back(id);

        let stream = storage::get_stream(env, id).ok_or(StreamError::StreamNotFound)?;
        authorize_once(&mut authorized_senders, &stream.sender);
        let refund = settle_cancel(env, id, stream)?;
        refunds.push_back(refund);
    }

    Ok(refunds)
}

/// Preview the settlement for cancelling a stream at `timestamp`.
pub(super) fn cancel_preview(
    env: &Env,
    id: u64,
    timestamp: u64,
) -> Result<Settlement, StreamError> {
    let stream = storage::get_stream_readonly(env, id).ok_or(StreamError::StreamNotFound)?;
    if stream.cancelled {
        return Err(StreamError::AlreadyCancelled);
    }

    if timestamp >= stream.end_time {
        return Err(StreamError::StreamAlreadyCompleted);
    }

    let vested = stream.vested_amount(timestamp);
    Ok(vesting::settlement(
        stream.total_amount,
        vested,
        stream.withdrawn,
    ))
}
