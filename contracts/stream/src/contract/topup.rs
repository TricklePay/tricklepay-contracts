//! Stream top-up helper.

use soroban_sdk::Env;

use crate::types::{Stream, TopupPreview};
use crate::vesting;

use crate::constants::MAX_AMOUNT;
use crate::error::StreamError;
use crate::events;
use crate::storage;

use super::token::transfer;

/// Add tokens to an existing stream while preserving its end time.
pub(super) fn topup_stream(env: &Env, id: u64, added_amount: i128) -> Result<(), StreamError> {
    if added_amount <= 0 {
        return Err(StreamError::InvalidAmount);
    }

    let mut stream = storage::get_stream(env, id).ok_or(StreamError::StreamNotFound)?;
    stream.sender.require_auth();

    if stream.cancelled {
        return Err(StreamError::AlreadyCancelled);
    }

    let now = env.ledger().timestamp();
    if now >= stream.end_time {
        return Err(StreamError::StreamAlreadyCompleted);
    }

    let new_total = stream
        .total_amount
        .checked_add(added_amount)
        .ok_or(StreamError::AmountTooLarge)?;

    if new_total > MAX_AMOUNT {
        return Err(StreamError::AmountTooLarge);
    }

    transfer(
        env,
        &stream.token,
        &stream.sender,
        &env.current_contract_address(),
        added_amount,
    );

    stream.total_amount = new_total;
    storage::set_stream(env, id, &stream);
    storage::extend_instance_ttl(env);

    events::publish_topped_up(
        env,
        &stream.sender,
        id,
        added_amount,
        new_total,
        stream.end_time,
    );

    Ok(())
}

/// Add funds while preserving the existing rate by extending `end_time`.
pub(super) fn topup_stream_extend(
    env: &Env,
    id: u64,
    added_amount: i128,
) -> Result<u64, StreamError> {
    let mut stream = storage::get_stream(env, id).ok_or(StreamError::StreamNotFound)?;
    stream.sender.require_auth();

    let now = env.ledger().timestamp();
    if stream.cancelled || now >= stream.end_time {
        return Err(StreamError::TopupAfterCompletion);
    }

    let preview = topup_extension_preview(&stream, added_amount, now)?;
    transfer(
        env,
        &stream.token,
        &stream.sender,
        &env.current_contract_address(),
        added_amount,
    );

    stream.total_amount = preview.new_total_amount;
    stream.end_time = preview.new_end_time;
    storage::set_stream(env, id, &stream);
    storage::extend_instance_ttl(env);

    events::publish_topped_up(
        env,
        &stream.sender,
        id,
        added_amount,
        preview.new_total_amount,
        preview.new_end_time,
    );

    Ok(preview.new_end_time)
}

/// Preview an extending top-up without modifying storage or balances.
pub(super) fn topup_preview(
    env: &Env,
    id: u64,
    added_amount: i128,
) -> Result<TopupPreview, StreamError> {
    let stream = storage::get_stream(env, id).ok_or(StreamError::StreamNotFound)?;
    let now = env.ledger().timestamp();
    if stream.cancelled || now >= stream.end_time {
        return Err(StreamError::TopupAfterCompletion);
    }
    topup_extension_preview(&stream, added_amount, now)
}

fn topup_extension_preview(
    stream: &Stream,
    added_amount: i128,
    now: u64,
) -> Result<TopupPreview, StreamError> {
    if added_amount <= 0 {
        return Err(StreamError::InvalidAmount);
    }
    let new_total = stream
        .total_amount
        .checked_add(added_amount)
        .ok_or(StreamError::AmountTooLarge)?;
    if new_total > MAX_AMOUNT {
        return Err(StreamError::AmountTooLarge);
    }

    let duration = stream.end_time - stream.start_time;
    let numerator = new_total
        .checked_mul(i128::from(duration))
        .ok_or(StreamError::AmountTooLarge)?;
    let rounded = numerator
        .checked_add(stream.total_amount - 1)
        .ok_or(StreamError::AmountTooLarge)?;
    let new_duration =
        u64::try_from(rounded / stream.total_amount).map_err(|_| StreamError::AmountTooLarge)?;
    let new_end_time = stream
        .start_time
        .checked_add(new_duration)
        .ok_or(StreamError::AmountTooLarge)?;

    Ok(TopupPreview {
        new_total_amount: new_total,
        new_end_time,
        rate_numerator: stream.total_amount,
        rate_denominator: duration,
        vested_amount: vesting::vested_amount(
            new_total,
            stream.start_time,
            new_end_time,
            stream.cliff_time,
            now,
        ),
    })
}
