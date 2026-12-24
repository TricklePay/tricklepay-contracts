//! Withdrawal validation, settlement, and batch payout helpers.

use soroban_sdk::{Address, Env, Vec};

use crate::error::StreamError;
use crate::events;
use crate::storage;
use crate::vesting;

use super::batch::{authorize_once, check_batch_size};
use super::reject_contract_address;
use super::token::transfer;

/// Shared body of `withdraw`, `withdraw_amount`, and `withdraw_to`.
///
/// `select` receives the withdrawable balance and returns the amount to send,
/// or the error to reject with. The payout goes to `destination`, or to the
/// stream's recipient when it is `None`.
pub(super) fn withdraw_with(
    env: &Env,
    id: u64,
    destination: Option<&Address>,
    select: impl FnOnce(i128) -> Result<i128, StreamError>,
) -> Result<i128, StreamError> {
    let mut stream = storage::get_stream(env, id).ok_or(StreamError::StreamNotFound)?;
    stream.recipient.require_auth();

    let vested = stream.vested_amount(env.ledger().timestamp());
    let amount = select(vesting::withdrawable_amount(vested, stream.withdrawn))?;

    stream.withdrawn += amount;
    storage::set_stream(env, id, &stream);

    let destination = destination.unwrap_or(&stream.recipient);
    transfer(
        env,
        &stream.token,
        &env.current_contract_address(),
        destination,
        amount,
    );

    events::publish_withdrawn(env, &stream.recipient, id, amount, destination);

    Ok(amount)
}

/// Pay every stream in `ids` in request order, authorizing each distinct
/// recipient once.
pub(super) fn withdraw_many(env: &Env, ids: Vec<u64>) -> Result<Vec<i128>, StreamError> {
    if ids.is_empty() {
        return Err(StreamError::EmptyBatch);
    }
    check_batch_size(&ids)?;

    let now = env.ledger().timestamp();
    let mut authorized_recipients = Vec::new(env);
    let mut amounts = Vec::new(env);
    let mut paid_any = false;

    for id in ids {
        let mut stream = storage::get_stream(env, id).ok_or(StreamError::StreamNotFound)?;

        authorize_once(&mut authorized_recipients, &stream.recipient);

        let vested = stream.vested_amount(now);
        let amount = vesting::withdrawable_amount(vested, stream.withdrawn);
        amounts.push_back(amount);

        if amount > 0 {
            stream.withdrawn += amount;
            storage::set_stream(env, id, &stream);
            transfer(
                env,
                &stream.token,
                &env.current_contract_address(),
                &stream.recipient,
                amount,
            );
            events::publish_withdrawn(env, &stream.recipient, id, amount, &stream.recipient);
            paid_any = true;
        }
    }

    if !paid_any {
        return Err(StreamError::NothingToWithdraw);
    }
    Ok(amounts)
}

/// Pay the full withdrawable balance of every stream in `ids` to one
/// destination. Every distinct recipient authorizes once and all streams must
/// use the same token.
pub(super) fn withdraw_many_to(
    env: &Env,
    ids: Vec<u64>,
    destination: Address,
) -> Result<i128, StreamError> {
    check_batch_size(&ids)?;
    reject_contract_address(env, &[&destination])?;

    let now = env.ledger().timestamp();
    let mut token: Option<Address> = None;
    let mut authorized = Vec::new(env);
    let mut total = 0i128;
    let mut payouts = Vec::new(env);

    for id in ids.iter() {
        let stream = storage::get_stream(env, id).ok_or(StreamError::StreamNotFound)?;
        if let Some(expected) = token.as_ref() {
            if expected != &stream.token {
                return Err(StreamError::TokenMismatch);
            }
        } else {
            token = Some(stream.token.clone());
        }
        authorize_once(&mut authorized, &stream.recipient);

        let amount = vesting::withdrawable_amount(stream.vested_amount(now), stream.withdrawn);
        total = total
            .checked_add(amount)
            .ok_or(StreamError::AmountTooLarge)?;
        payouts.push_back((id, amount));
    }

    if total == 0 {
        return Err(StreamError::NothingToWithdraw);
    }

    let token = token.ok_or(StreamError::StreamNotFound)?;
    for (id, amount) in payouts.iter() {
        if amount == 0 {
            continue;
        }
        let mut stream = storage::get_stream(env, id).ok_or(StreamError::StreamNotFound)?;
        stream.withdrawn += amount;
        storage::set_stream(env, id, &stream);
        transfer(
            env,
            &token,
            &env.current_contract_address(),
            &destination,
            amount,
        );
        events::publish_withdrawn(env, &stream.recipient, id, amount, &destination);
    }
    Ok(total)
}
