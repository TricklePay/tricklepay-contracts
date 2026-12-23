//! Stream creation validation and effects.

use soroban_sdk::{Address, Bytes, Env, Vec};

use crate::constants::{MAX_AMOUNT, MAX_BATCH_SIZE, MAX_REFERENCE_LENGTH};
use crate::error::StreamError;
use crate::events;
use crate::storage;
use crate::types::{Stream, StreamInput};

use super::reject_contract_address;
use super::token::transfer;

/// Participant rules applied to stream creation entry points.
#[derive(Clone, Copy)]
struct ParticipantRules {
    reject_token_as_sender: bool,
    reject_recipient_as_sender: bool,
    reject_recipient_as_token: bool,
}

impl ParticipantRules {
    const SINGLE_STREAM: Self = Self {
        reject_token_as_sender: false,
        reject_recipient_as_sender: false,
        reject_recipient_as_token: false,
    };

    /// Batch creation matches `create_stream`: only the stream contract's own
    /// address is rejected, so self-streams and token contracts as
    /// participants are allowed.
    const BATCH_STREAM: Self = Self::SINGLE_STREAM;
}

/// Fields and ordering shared by every stream creation entry point.
struct CreationFields<'a> {
    sender: &'a Address,
    recipient: &'a Address,
    token: &'a Address,
    total_amount: i128,
    start_time: u64,
    end_time: u64,
    cliff_time: u64,
}

impl CreationFields<'_> {
    fn validate(
        &self,
        env: &Env,
        now: u64,
        participant_rules: ParticipantRules,
    ) -> Result<(), StreamError> {
        reject_contract_address(env, &[self.sender, self.recipient, self.token])?;
        if (participant_rules.reject_token_as_sender && self.token == self.sender)
            || (participant_rules.reject_recipient_as_sender && self.recipient == self.sender)
            || (participant_rules.reject_recipient_as_token && self.recipient == self.token)
        {
            return Err(StreamError::InvalidParticipant);
        }
        if self.total_amount <= 0 {
            return Err(StreamError::InvalidAmount);
        }
        if self.total_amount > MAX_AMOUNT {
            return Err(StreamError::AmountTooLarge);
        }
        if self.start_time >= self.end_time {
            return Err(StreamError::InvalidTimeRange);
        }
        if self.cliff_time < self.start_time || self.cliff_time > self.end_time {
            return Err(StreamError::InvalidCliff);
        }
        if self.end_time <= now {
            return Err(StreamError::StreamWindowInPast);
        }
        Ok(())
    }
}

/// Validate a single stream request, pull the deposit, and persist the record.
///
/// The caller is responsible for authorizing `sender` before invoking this
/// helper. Passing `None` for `reference` preserves the `create_stream`
/// behaviour of storing an empty reference.
// The internal helper mirrors the public creation entry points, whose fields
// are all distinct ABI parameters.
#[allow(clippy::too_many_arguments)]
pub(super) fn create_stream(
    env: &Env,
    sender: Address,
    recipient: Address,
    token: Address,
    total_amount: i128,
    start_time: u64,
    end_time: u64,
    cliff_time: u64,
    reference: Option<Bytes>,
) -> Result<u64, StreamError> {
    if let Some(reference) = reference.as_ref() {
        if reference.len() > MAX_REFERENCE_LENGTH {
            return Err(StreamError::ReferenceTooLong);
        }
    }

    let created_at = env.ledger().timestamp();
    CreationFields {
        sender: &sender,
        recipient: &recipient,
        token: &token,
        total_amount,
        start_time,
        end_time,
        cliff_time,
    }
    .validate(env, created_at, ParticipantRules::SINGLE_STREAM)?;

    let id = storage::stream_count(env);
    let next_id = id.checked_add(1).ok_or(StreamError::StreamCountExhausted)?;

    transfer(
        env,
        &token,
        &sender,
        &env.current_contract_address(),
        total_amount,
    );

    let stream = Stream::new(
        sender,
        recipient,
        token,
        total_amount,
        start_time,
        end_time,
        cliff_time,
        created_at,
        reference.unwrap_or_else(|| Bytes::new(env)),
    );
    storage::set_stream(env, id, &stream);
    storage::set_stream_count(env, next_id);
    storage::extend_instance_ttl(env);

    events::publish_created(env, id, &stream);

    Ok(id)
}

/// Validate a batch of stream requests, pull one combined deposit, and store
/// every resulting stream in input order.
pub(super) fn create_streams(
    env: &Env,
    sender: Address,
    token: Address,
    entries: Vec<StreamInput>,
) -> Result<Vec<u64>, StreamError> {
    if entries.is_empty() {
        return Err(StreamError::EmptyBatch);
    }
    if entries.len() > MAX_BATCH_SIZE {
        return Err(StreamError::BatchTooLarge);
    }

    let now = env.ledger().timestamp();
    for entry in entries.iter() {
        if entry.reference.len() > MAX_REFERENCE_LENGTH {
            return Err(StreamError::ReferenceTooLong);
        }
        CreationFields {
            sender: &sender,
            recipient: &entry.recipient,
            token: &token,
            total_amount: entry.total_amount,
            start_time: entry.start_time,
            end_time: entry.end_time,
            cliff_time: entry.cliff_time,
        }
        .validate(env, now, ParticipantRules::BATCH_STREAM)?;
    }

    // Combined amount. This runs only after every entry is valid, so an entry
    // error wins when both an invalid entry and an oversized total apply.
    let mut total: i128 = 0;
    for entry in entries.iter() {
        total = total
            .checked_add(entry.total_amount)
            .ok_or(StreamError::AmountTooLarge)?;
        if total > MAX_AMOUNT {
            return Err(StreamError::AmountTooLarge);
        }
    }

    let start_id = storage::stream_count(env);
    let next_id = start_id
        .checked_add(u64::from(entries.len()))
        .ok_or(StreamError::StreamCountExhausted)?;

    transfer(env, &token, &sender, &env.current_contract_address(), total);

    let mut ids = Vec::new(env);
    for (offset, entry) in entries.iter().enumerate() {
        let id = start_id + offset as u64;
        let stream = Stream::new(
            sender.clone(),
            entry.recipient,
            token.clone(),
            entry.total_amount,
            entry.start_time,
            entry.end_time,
            entry.cliff_time,
            now,
            entry.reference,
        );
        storage::set_stream(env, id, &stream);
        events::publish_created(env, id, &stream);
        ids.push_back(id);
    }
    storage::set_stream_count(env, next_id);
    storage::extend_instance_ttl(env);

    Ok(ids)
}
