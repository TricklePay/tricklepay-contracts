//! Shared batch limits and authorization deduplication.

use soroban_sdk::{Address, Vec};

use crate::constants::MAX_BATCH_SIZE;
use crate::error::StreamError;

/// Reject a batch of stream ids larger than [`MAX_BATCH_SIZE`].
pub(super) fn check_batch_size(ids: &Vec<u64>) -> Result<(), StreamError> {
    if ids.len() > MAX_BATCH_SIZE {
        return Err(StreamError::BatchTooLarge);
    }
    Ok(())
}

/// Require authorization from `address` if it has not already been recorded
/// in `authorized`, so repeated appearances in one batch authorize once.
pub(crate) fn authorize_once(authorized: &mut Vec<Address>, address: &Address) {
    for seen in authorized.iter() {
        if seen == *address {
            return;
        }
    }
    address.require_auth();
    authorized.push_back(address.clone());
}
