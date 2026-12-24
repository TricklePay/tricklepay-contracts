#![no_std]
// Deny unsafe code rather than forbid because the `#[contract]` macro on
// `StreamContract` generates code under `#[allow(unsafe_code)]`, which causes
// compiler error E0453 when forbidden.
#![deny(unsafe_code)]

//! TricklePay stream contract.
//!
//! This contract implements a linear token streaming and vesting mechanism on
//! Soroban (Stellar). A sender deposits tokens upfront into the contract to
//! create a stream for a recipient. Tokens vest continuously and linearly over
//! time from `start_time` to `end_time`, subject to an optional `cliff_time`.
//!
//! # Core Streaming Model
//!
//! - **Upfront Deposit & Guarantee**: When [`StreamContract::create_stream`] is called,
//!   the full `total_amount` is transferred from the sender into the contract.
//!   This guarantees that funds are fully backed for the life of the stream.
//! - **Linear Vesting**: Tokens vest linearly across the duration `[start_time, end_time]`.
//!   Before `start_time` or `cliff_time`, no tokens are vested. Once `cliff_time` passes,
//!   tokens accrued since `start_time` become available for withdrawal.
//! - **Withdrawals**: The recipient can claim accrued vested tokens at any time
//!   via [`StreamContract::withdraw`] (full withdrawable balance) or
//!   [`StreamContract::withdraw_amount`] (partial withdrawal).
//! - **Cancellation**: The sender can cancel an active stream prior to `end_time` using
//!   [`StreamContract::cancel`]. The unvested remainder of funds is refunded to the sender,
//!   while all tokens vested up to the cancellation timestamp remain claimable by the recipient.
//!
//! # Public Entry Points
//!
//! Contract interaction occurs through [`StreamContract`]:
//!
//! - **Stream Lifecycle**:
//!   - [`StreamContract::create_stream`]: Open a new token stream with schedule & cliff parameters.
//!   - [`StreamContract::transfer_recipient`]: Reassign a stream's receiving rights to a new address.
//!   - [`StreamContract::topup_stream`]: Deposit additional tokens into an existing active or pending stream.
//!   - [`StreamContract::topup_stream_extend`]: Deposit additional tokens while preserving the rate by extending the end time.
//!   - [`StreamContract::topup_preview`]: Preview an extending top-up without changing state.
//!   - [`StreamContract::withdraw_many_to`]: Withdraw several streams to one destination.
//!   - [`StreamContract::cancel_preview`]: Preview the settlement for a cancellation.
//!   - [`StreamContract::withdraw`]: Pull all currently withdrawable vested tokens.
//!   - [`StreamContract::withdraw_amount`]: Pull a specific portion of vested tokens.
//!   - [`StreamContract::cancel`]: Stop an active stream early and receive a refund of unvested tokens.
//! - **State & Balance Queries**:
//!   - [`StreamContract::get_stream`]: Fetch full stream metadata and state.
//!   - [`StreamContract::get_streams`]: Fetch multiple streams in one read.
//!   - [`StreamContract::stream_exists`]: Check whether a stream record exists.
//!   - [`StreamContract::withdrawable`]: Query tokens vested but not yet withdrawn.
//!   - [`StreamContract::vested`]: Query total tokens vested since creation.
//!   - [`StreamContract::vested_at`]: Project vested tokens at a chosen timestamp.
//!   - [`StreamContract::locked`]: Query unvested tokens still held by the contract.
//!   - [`StreamContract::progress`]: Query vesting progress in basis points (0–10000).
//!   - [`StreamContract::status`]: Query current lifecycle status ([`StreamStatus`]).
//!   - [`StreamContract::stream_count`]: Query total number of streams created.
//!   - [`StreamContract::max_amount`]: Query the maximum accepted stream amount.
//!
//! For calculation details on linear vesting, see the [`vesting`] module, and
//! for the lifecycle status rules see the [`status`] module.

#[cfg(test)]
extern crate std;

pub mod constants;
mod contract;
mod error;
mod events;
pub mod status;
mod storage;
mod types;
pub mod vesting;

#[cfg(test)]
mod tests;

pub use constants::{BPS_SCALE, MAX_AMOUNT, MAX_BATCH_SIZE, MAX_REFERENCE_LENGTH};
pub use contract::{StreamContract, StreamContractClient};
pub use error::StreamError;
pub use types::{Stream, StreamInput, StreamStatus, TopupPreview};

use soroban_sdk::contractmeta;

// Embed contract metadata for on-chain inspection via stellar contract info meta
contractmeta!(key = "version", val = env!("CARGO_PKG_VERSION"));

contractmeta!(
    key = "repository",
    val = "https://github.com/TricklePay/tricklepay-contracts"
);
