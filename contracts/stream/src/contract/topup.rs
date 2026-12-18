//! Stream top-up helper.

use soroban_sdk::Env;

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
