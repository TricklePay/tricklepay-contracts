//! Withdrawal validation, settlement, and batch payout helpers.

use soroban_sdk::{Address, Env, Vec};

use crate::error::StreamError;
use crate::events;
use crate::storage;
use crate::vesting;

use super::batch::{authorize_once, check_batch_size};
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
