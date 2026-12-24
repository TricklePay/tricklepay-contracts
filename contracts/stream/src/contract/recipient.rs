//! Recipient transfer helper.

use soroban_sdk::{Address, Env};

use crate::error::StreamError;
use crate::events;
use crate::storage;

use super::reject_contract_address;

/// Transfer the right to receive a stream to `new_recipient`.
pub(super) fn transfer_recipient(
    env: &Env,
    id: u64,
    new_recipient: Address,
) -> Result<(), StreamError> {
    let mut stream = storage::get_stream_readonly(env, id).ok_or(StreamError::StreamNotFound)?;
    stream.recipient.require_auth();

    reject_contract_address(env, &[&new_recipient])?;
    if new_recipient == stream.recipient {
        return Err(StreamError::InvalidParticipant);
    }

    let old_recipient = stream.recipient.clone();
    stream.recipient = new_recipient.clone();
    storage::set_stream(env, id, &stream);

    events::publish_recipient_transferred(env, &old_recipient, &new_recipient, id);

    Ok(())
}
