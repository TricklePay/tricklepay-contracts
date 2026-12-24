//! Persistent storage keys and time-to-live management.
//!
//! # Overview
//!
//! This module is the single source of truth for every ledger entry the
//! contract touches. All reads and writes go through the helpers here so that
//! TTL management is handled in one place and entry points never call the SDK
//! storage API directly.
//!
//! The contract keeps exactly two kinds of entry:
//!
//! | Key | Storage kind | Purpose |
//! |-----|-------------|---------|
//! | [`DataKey::StreamCount`] | Instance | Monotonic id counter |
//! | [`DataKey::Stream`]`(id)` | Persistent | One full [`crate::types::Stream`] record |
//!
//! # Keys
//!
//! **`StreamCount`** lives in *instance* storage alongside the contract's
//! WASM. It is a single `u64` whose current value is the id to assign to the
//! next stream. Because instance storage is not bumped by read-only contract
//! calls, it is extended explicitly inside `create_stream` and `topup_stream`;
//! a contract that is only queried and never funded will run its instance down
//! over time.
//!
//! **`Stream(id)`** entries live in *persistent* storage, one per stream,
//! keyed by the numeric id. Each entry holds the full [`crate::types::Stream`]
//! struct: participants, token, schedule, withdrawn amount, and cancelled flag.
//! The entry is re-extended on a read or write only when fewer than
//! [`BUMP_THRESHOLD`] ledgers remain, so the countdown resets when a touch
//! lands inside the entry's final window — not on every access. Ids are never
//! reused.
//!
//! # Lifetimes
//!
//! Both entry kinds share the same TTL constants:
//!
//! - [`ENTRY_TTL`] — `518_400` ledgers (≈ 30 days at a 5-second ledger close).
//!   This is the target lifetime to which an entry is extended when bumped.
//! - [`BUMP_THRESHOLD`] — `103_680` ledgers (≈ 6 days; one fifth of
//!   `ENTRY_TTL`). An entry is only re-extended when its remaining TTL falls
//!   below this mark, so a frequently accessed entry is not charged for a bump
//!   on every call.
//!
//! Because an access re-extends an entry only while fewer than
//! [`BUMP_THRESHOLD`] ledgers remain, a touch above the threshold is a no-op,
//! not a renewal: reading a stream that still has, say, twenty days of life
//! left does nothing to postpone its expiry. The guarantee that follows from
//! the constants is therefore **an access at least once per [`BUMP_THRESHOLD`]
//! ledgers (≈ 6 days)**, so that some touch always lands inside the final
//! `BUMP_THRESHOLD`-ledger window before the entry would expire and resets it
//! to [`ENTRY_TTL`]. A stream that is abandoned for longer than `ENTRY_TTL`
//! ledgers will be archived by the network; it must be restored off-chain
//! before the contract can use it again.
//!
//! # Read Operations and Storage TTL
//!
//! Not every contract read extends a stream entry's persistent TTL. The contract
//! deliberately distinguishes between individual stream queries and read-only
//! views (such as batch reads and simulation previews):
//!
//! | Function | Access helper | Extends TTL? | Rationale |
//! | :--- | :--- | :--- | :--- |
//! | `get_stream` | [`get_stream`] | **Yes** (if < [`BUMP_THRESHOLD`]) | Individual stream lookup by participant; keeps active stream alive. |
//! | `withdrawable` | [`get_stream`] | **Yes** (if < [`BUMP_THRESHOLD`]) | Standard withdrawal polling by recipient. |
//! | `vested` | [`get_stream`] | **Yes** (if < [`BUMP_THRESHOLD`]) | Real-time vesting calculation for individual stream. |
//! | `vested_at` | [`get_stream`] | **Yes** (if < [`BUMP_THRESHOLD`]) | Schedule projection for individual stream. |
//! | `locked` | [`get_stream`] | **Yes** (if < [`BUMP_THRESHOLD`]) | Unvested balance query for individual stream. |
//! | `progress` | [`get_stream`] | **Yes** (if < [`BUMP_THRESHOLD`]) | Progress indicator query for individual stream. |
//! | `status` | [`get_stream`] | **Yes** (if < [`BUMP_THRESHOLD`]) | Status enum derivation for individual stream. |
//! | `cancel_preview` | [`get_stream_readonly`] | **No** | Off-chain simulation preview; side-effect-free, emits no writes. |
//! | `get_streams` | [`get_stream_readonly`] | **No** | Batch dashboard/indexer queries; avoids multi-entry write fees and keeps dormant streams expiring. |
//! | `stream_exists` | [`has_stream`] | **No** | Existence check; reads presence only without loading full record. |
//! | `stream_count` | [`stream_count`] | **No** | Instance counter read; instance TTL is extended only on `create_stream` and `topup_stream`. |
//! | `rate_per_second` | [`get_stream`] | **Yes** (if < [`BUMP_THRESHOLD`]) | Nominal vesting rate for one stream. |
//! | `remaining_time` | [`get_stream`] | **Yes** (if < [`BUMP_THRESHOLD`]) | Remaining schedule duration for one stream. |
//! | `withdrawable_many` | [`get_stream_readonly`] | **No** | Batch withdrawable balance projection. |
//! | `create_stream` | [`set_stream`] | **Yes** | Writes the stream and counter, and extends instance TTL. |
//! | `create_stream_with_reference` | [`set_stream`] | **Yes** | Writes the referenced stream and counter, and extends instance TTL. |
//! | `create_streams` | [`set_stream`] | **Yes** | Writes each stream and counter, and extends instance TTL. |
//! | `transfer_recipient` | [`get_stream_readonly`] + [`set_stream`] | **Yes** | Reads readonly, then writes recipient and refreshes stream TTL. |
//! | `withdraw` | [`get_stream`] + [`set_stream`] | **Yes** | Reads and writes withdrawn balance and stream TTL. |
//! | `withdraw_many` | [`get_stream`] + [`set_stream`] | **Yes** | Reads and writes each paid stream and stream TTL. |
//! | `withdraw_amount` | [`get_stream`] + [`set_stream`] | **Yes** | Reads and writes partial withdrawal balance and stream TTL. |
//! | `withdraw_to` | [`get_stream`] + [`set_stream`] | **Yes** | Reads and writes partial withdrawal balance and stream TTL. |
//! | `topup_stream` | [`get_stream`] + [`set_stream`] | **Yes** | Writes updated stream total and instance/stream TTL. |
//! | `cancel` | [`get_stream`] + [`set_stream`] | **Yes** | Writes cancellation/refund settlement state and stream TTL. |
//! | `max_amount` | none | **No** | Returns the compile-time amount ceiling; no storage access. |
//!
//! # Rationale for Read-Only Helpers
//!
//! 1. **Batch Read Gas & Storage Limits ([`get_streams`])**: Batch queries accept up to
//!    20 stream IDs per invocation. If `get_streams` extended TTLs on each stream, a single
//!    batch call could produce up to 20 persistent ledger writes, substantially inflating
//!    the storage write footprint, CPU instruction cost, and transaction fees. Furthermore,
//!    routine dashboard sweeps or indexer backfills over arbitrary or historical stream ranges
//!    would unintentionally refresh dormant or completed streams that should naturally be archived.
//! 2. **Simulation Fidelity ([`cancel_preview`])**: Cancellation previews are designed for
//!    off-chain transaction simulation by user interfaces before asking senders for signatures.
//!    Previews require no authorization and should remain completely side-effect-free, avoiding
//!    storage write charges during pre-flight RPC simulation.
//! 3. **Presence Checks ([`has_stream`])**: `stream_exists` checks whether the storage key
//!    exists in persistent storage without deserializing the struct or paying for a TTL extension.
//!

use soroban_sdk::{contracttype, Env};

use crate::types::Stream;

/// Number of ledgers an entry lives before it must be bumped.
///
/// Derived from a target of thirty days at the nominal five second ledger
/// close time: `30 days * 86_400 s/day / 5 s/ledger = 518_400` ledgers. Close
/// times drift, so the wall-clock lifetime is approximate; slower ledgers
/// stretch it and faster ones shorten it. Thirty days spans a monthly payroll
/// or subscription cycle, but a monthly touch is *not* frequent enough to keep
/// an entry alive: an access only re-extends it when fewer than
/// [`BUMP_THRESHOLD`] ledgers remain, so the stream must be accessed at least
/// that often (see the module-level lifetime notes).
pub(crate) const ENTRY_TTL: u32 = 518_400;
/// When an accessed entry has fewer than this many ledgers left, extend it
/// back up to `ENTRY_TTL`. Above this mark an access is a no-op, so an entry
/// touched often does not pay to be re-extended on every read.
///
/// Set to one fifth of `ENTRY_TTL`, `518_400 / 5 = 103_680` ledgers, or about
/// six days at five seconds per ledger. Because an access is only effective
/// while fewer than this many ledgers remain, a stream survives as long as it
/// is accessed at least once per `BUMP_THRESHOLD` ledgers; accesses made while
/// more than the threshold remains are no-ops that do not postpone expiry.
pub(crate) const BUMP_THRESHOLD: u32 = 103_680;

/// Keys for entries the contract keeps in storage.
#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    /// Monotonic counter holding the id to assign to the next stream.
    ///
    /// Stored in **instance** storage. It is initialised to `0` on the first
    /// `create_stream` call and incremented by one each time a new stream is
    /// opened. Ids are never reused: once a value has been assigned it stays
    /// consumed even if the corresponding stream is cancelled or fully vested.
    ///
    /// Because instance storage is not bumped by read-only calls, this entry
    /// is extended explicitly by [`extend_instance_ttl`] inside `create_stream`
    /// and `topup_stream` to keep it alive for as long as the streams it
    /// numbers.
    StreamCount,
    /// A single stream record, keyed by its numeric id.
    ///
    /// Stored in **persistent** storage. Each entry holds the full [`Stream`]
    /// struct — participants, token, schedule, withdrawn amount, and cancelled
    /// flag — for one stream. A read or write re-extends the entry to
    /// [`ENTRY_TTL`] ledgers only while fewer than [`BUMP_THRESHOLD`] ledgers
    /// remain; an access above the threshold is a no-op, so the countdown is
    /// reset by a touch inside the entry's final window rather than by every
    /// call. The entry therefore stays alive only while it is accessed at least
    /// once per [`BUMP_THRESHOLD`] ledgers. A stream that is never touched for
    /// longer than [`ENTRY_TTL`] ledgers will be archived by the network and
    /// must be restored off-contract before it can be used again.
    Stream(u64),
}

/// Read the next stream id, defaulting to zero on a fresh contract.
pub fn stream_count(env: &Env) -> u64 {
    env.storage()
        .instance()
        .get(&DataKey::StreamCount)
        .unwrap_or(0)
}

/// Persist the next stream id.
pub fn set_stream_count(env: &Env, count: u64) {
    env.storage().instance().set(&DataKey::StreamCount, &count);
}

/// Refresh the contract instance's time to live.
///
/// The instance holds [`DataKey::StreamCount`], the source of every stream id.
/// Unlike a stream entry, nothing bumps it as a side effect of being read, so
/// a contract left untouched past its lifetime would be archived and take the
/// id sequence with it. Extending on the same schedule as stream entries keeps
/// the counter alive for as long as the streams it numbers.
pub fn extend_instance_ttl(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(BUMP_THRESHOLD, ENTRY_TTL);
}

/// Look up a stream by id, if one exists.
pub fn get_stream(env: &Env, id: u64) -> Option<Stream> {
    let key = DataKey::Stream(id);
    let stream = env.storage().persistent().get(&key);
    if stream.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, BUMP_THRESHOLD, ENTRY_TTL);
    }
    stream
}

/// Read a stream without extending its persistent-storage TTL.
pub fn get_stream_readonly(env: &Env, id: u64) -> Option<Stream> {
    env.storage().persistent().get(&DataKey::Stream(id))
}

/// Check whether a stream entry exists without modifying storage or its TTL.
pub fn has_stream(env: &Env, id: u64) -> bool {
    env.storage().persistent().has(&DataKey::Stream(id))
}

/// Write a stream and refresh its time to live.
pub fn set_stream(env: &Env, id: u64, stream: &Stream) {
    let key = DataKey::Stream(id);
    env.storage().persistent().set(&key, stream);
    env.storage()
        .persistent()
        .extend_ttl(&key, BUMP_THRESHOLD, ENTRY_TTL);
}
