use soroban_sdk::{contract, contractimpl, token::TokenClient, Address, Bytes, Env, Vec};

pub use crate::constants::{BPS_SCALE, MAX_AMOUNT, MAX_BATCH_SIZE, MAX_REFERENCE_LENGTH};
use crate::error::StreamError;
use crate::events;
use crate::status;
use crate::storage;
use crate::types::{Stream, StreamInput, StreamStatus, TopupPreview};
use crate::vesting;

#[contract]
pub struct StreamContract;

#[contractimpl]
impl StreamContract {
    // =====================================================================
    // Mutating entry points
    //
    // These require authorization, write contract state, and may move tokens.
    // Everything below the views section is read-only and moves nothing.
    // =====================================================================

    /// Open a new stream from `sender` to `recipient`.
    ///
    /// The full `total_amount` is pulled from the sender into the contract at
    /// creation, so the recipient is guaranteed the funds exist for the life
    /// of the stream. Vesting runs linearly from `start_time` to `end_time`;
    /// pass `cliff_time == start_time` for a stream with no cliff.
    ///
    /// Returns the id assigned to the new stream.
    ///
    /// # Validation order
    ///
    /// Arguments are checked in a fixed order, and **all of it happens before
    /// any tokens move or any storage is written**. A call that is rejected
    /// leaves no trace: no transfer, no stream record, no id consumed. When an
    /// argument list violates more than one rule, the first matching rule below
    /// determines the error, so the result is deterministic rather than an
    /// artefact of how the checks happen to be ordered in the body:
    ///
    /// 1. **Authorization** — `sender` must authorize the call.
    /// 2. **Participants** — [`StreamError::InvalidParticipant`] if any of
    ///    `sender`, `recipient`, or `token` is this contract's own address.
    /// 3. **Amount** — [`StreamError::InvalidAmount`] if `total_amount` is not
    ///    positive, then [`StreamError::AmountTooLarge`] if it exceeds
    ///    [`MAX_AMOUNT`].
    /// 4. **Schedule** — [`StreamError::InvalidTimeRange`] if `start_time` is
    ///    not strictly before `end_time`, then [`StreamError::InvalidCliff`]
    ///    if `cliff_time` falls outside `[start_time, end_time]`, then
    ///    [`StreamError::StreamWindowInPast`] if `end_time` is not in the
    ///    future.
    /// 5. **Capacity** — [`StreamError::StreamCountExhausted`] if the id
    ///    counter has reached `u64::MAX`. The operation fails closed without
    ///    wrapping to zero or reusing any previously assigned stream id.
    ///
    /// Only once all five pass are tokens transferred and the stream stored.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use soroban_sdk::testutils::Address as _;
    /// # use soroban_sdk::{Address, Env};
    /// # use soroban_sdk::testutils::Address as _;
    /// # use tricklepay_stream::{StreamContract, StreamContractClient};
    /// # let env = Env::default();
    /// # let contract_id = env.register(StreamContract, ());
    /// # let client = StreamContractClient::new(&env, &contract_id);
    /// # let sender = Address::generate(&env);
    /// # let recipient = Address::generate(&env);
    /// # let token = Address::generate(&env);
    /// let id = client.create_stream(
    ///     &sender,
    ///     &recipient,
    ///     &token,
    ///     &1_000_000_000, // 1000 tokens (7 decimals)
    ///     &1_700_000_000, // start_time (unix timestamp)
    ///     &1_700_086_400, // end_time (start + 1 day)
    ///     &1_700_000_000, // cliff_time (no cliff)
    /// );
    /// ```
    // A contract entry point: every field is part of the public call shape,
    // so bundling them into a struct would only obscure the interface.
    // The too-many-arguments threshold is raised to 8 in clippy.toml to
    // accommodate this function without an inline allow attribute.
    pub fn create_stream(
        env: Env,
        sender: Address,
        recipient: Address,
        token: Address,
        total_amount: i128,
        start_time: u64,
        end_time: u64,
        cliff_time: u64,
    ) -> Result<u64, StreamError> {
        let reference = Bytes::new(&env);
        Self::create_stream_with_reference(
            env,
            sender,
            recipient,
            token,
            total_amount,
            start_time,
            end_time,
            cliff_time,
            reference,
        )
    }

    /// Open a stream with an optional opaque payroll or invoice reference.
    ///
    /// `reference` is bounded to [`MAX_REFERENCE_LENGTH`] bytes. It may contain
    /// any bytes; UTF-8 encoding is recommended for human-readable identifiers
    /// but is not required or enforced. The reference is stored on the stream
    /// and published in the `Created` event. Existing `create_stream` callers
    /// are unchanged and create streams with an empty reference.
    #[allow(clippy::too_many_arguments)]
    pub fn create_stream_with_reference(
        env: Env,
        sender: Address,
        recipient: Address,
        token: Address,
        total_amount: i128,
        start_time: u64,
        end_time: u64,
        cliff_time: u64,
        reference: Bytes,
    ) -> Result<u64, StreamError> {
        sender.require_auth();

        if reference.len() > MAX_REFERENCE_LENGTH {
            return Err(StreamError::ReferenceTooLong);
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
        .validate(&env, created_at, ParticipantRules::SINGLE_STREAM)?;

        let id = storage::stream_count(&env);
        let next_id = id.checked_add(1).ok_or(StreamError::StreamCountExhausted)?;

        TokenClient::new(&env, &token).transfer(
            &sender,
            env.current_contract_address(),
            &total_amount,
        );

        let stream = Stream {
            sender,
            recipient,
            token,
            total_amount,
            withdrawn: 0,
            start_time,
            end_time,
            cliff_time,
            cancelled: false,
            created_at,
            reference,
        };
        storage::set_stream(&env, id, &stream);
        storage::set_stream_count(&env, next_id);
        storage::extend_instance_ttl(&env);

        events::publish_created(&env, id, &stream);

        Ok(id)
    }

    /// Open several streams from one `sender` and `token` in a single call.
    ///
    /// Each [`StreamInput`] entry carries its own recipient, amount, and
    /// schedule; the batch is funded by one token transfer of the summed
    /// amounts. The returned ids correspond to entries in input order.
    ///
    /// # All-or-nothing validation
    ///
    /// The batch is limited to between 1 and [`MAX_BATCH_SIZE`] entries. An
    /// empty batch returns [`StreamError::EmptyBatch`], an oversized one
    /// [`StreamError::BatchTooLarge`]. **Any invalid entry rejects the entire
    /// batch**: no ids are consumed, no streams are written, no token transfer
    /// occurs, and no events are published.
    ///
    /// Checks run in this order, before any token transfer or storage write:
    ///
    /// 1. **Authorization** — `sender` must authorize the call.
    /// 2. **Batch shape** — empty or oversized batches are rejected.
    /// 3. **Shared participants** — [`StreamError::InvalidParticipant`] if
    ///    `sender` or `token` is this contract's own address.
    /// 4. **Entries, in input order** — [`StreamError::InvalidParticipant`] if
    ///    the entry's `recipient` is this contract's own address, then amount,
    ///    schedule, cliff, and future end time, using the same rules as
    ///    [`Self::create_stream`]. Self-streams (`recipient == sender`) and
    ///    token contracts acting as `sender` or `recipient` are allowed, just
    ///    as in `create_stream`. Every entry is checked before the combined
    ///    amount is considered, so an entry error takes precedence when both
    ///    apply.
    /// 5. **Combined amount** — only after every entry is valid,
    ///    [`StreamError::AmountTooLarge`] if summing the entries overflows
    ///    `i128` or exceeds [`MAX_AMOUNT`].
    /// 6. **Capacity** — [`StreamError::StreamCountExhausted`] if the id counter
    ///    cannot allocate every entry without overflowing `u64`.
    ///
    /// After validation the combined amount is transferred once from `sender`
    /// to the contract, then each stream is stored and one existing
    /// [`events::Created`] event is published per stream in input order. There
    /// is no separate batch event.
    pub fn create_streams(
        env: Env,
        sender: Address,
        token: Address,
        entries: Vec<StreamInput>,
    ) -> Result<Vec<u64>, StreamError> {
        sender.require_auth();

        // 1. Batch shape. Both bounds are checked before any per-entry work so
        //    an empty or oversized request costs the caller almost nothing.
        if entries.is_empty() {
            return Err(StreamError::EmptyBatch);
        }
        if entries.len() > MAX_BATCH_SIZE {
            return Err(StreamError::BatchTooLarge);
        }

        // 2. Every entry, in input order. Batch creation applies the same
        //    participant rules as `create_stream`: self-streams and token
        //    contracts as participants are allowed. A batch is accepted only
        //    if all of its entries are valid, so a single failure rejects the
        //    lot.
        let now = env.ledger().timestamp();
        for entry in entries.iter() {
            CreationFields {
                sender: &sender,
                recipient: &entry.recipient,
                token: &token,
                total_amount: entry.total_amount,
                start_time: entry.start_time,
                end_time: entry.end_time,
                cliff_time: entry.cliff_time,
            }
            .validate(&env, now, ParticipantRules::BATCH_STREAM)?;
        }

        // 3. Combined amount. This runs only after every entry is valid, so an
        //    entry error wins when both an invalid entry and an oversized total
        //    apply. The checked sum keeps the single transfer inside the
        //    supported amount ceiling.
        let mut total: i128 = 0;
        for entry in entries.iter() {
            total = total
                .checked_add(entry.total_amount)
                .ok_or(StreamError::AmountTooLarge)?;
            if total > MAX_AMOUNT {
                return Err(StreamError::AmountTooLarge);
            }
        }

        // 4. Capacity. Reserve every id before any tokens move.
        let start_id = storage::stream_count(&env);
        let next_id = start_id
            .checked_add(u64::from(entries.len()))
            .ok_or(StreamError::StreamCountExhausted)?;

        // Effects. Every rejection above returns before this point, so a failed
        // batch never moves tokens or touches storage.
        TokenClient::new(&env, &token).transfer(&sender, env.current_contract_address(), &total);

        let mut ids = Vec::new(&env);
        for (offset, entry) in entries.iter().enumerate() {
            let id = start_id + offset as u64;
            let stream = Stream {
                sender: sender.clone(),
                recipient: entry.recipient,
                token: token.clone(),
                total_amount: entry.total_amount,
                withdrawn: 0,
                start_time: entry.start_time,
                end_time: entry.end_time,
                cliff_time: entry.cliff_time,
                cancelled: false,
                created_at: now,
                reference: Bytes::new(&env),
            };
            storage::set_stream(&env, id, &stream);
            events::publish_created(&env, id, &stream);
            ids.push_back(id);
        }
        storage::set_stream_count(&env, next_id);
        storage::extend_instance_ttl(&env);

        Ok(ids)
    }

    /// Transfer the right to receive this stream to `new_recipient`.
    ///
    /// Only the current recipient may call this. The new recipient gains all
    /// rights to withdraw vested amounts; the old recipient loses them
    /// immediately. The vesting schedule, `total_amount`, and `withdrawn`
    /// balance are unchanged, and no tokens move. The sender's cancellation
    /// rights and refund destination are unaffected.
    ///
    /// Returns `Ok(())` on success.
    ///
    /// # Validation order
    ///
    /// The stream is loaded from storage first. If `id` does not exist, this
    /// returns [`StreamError::StreamNotFound`] before any authorization check,
    /// so an unknown id can be distinguished without recipient authorization.
    /// For an existing stream the checks then run in this order:
    ///
    /// 1. The stream's current `recipient` must authorize the call.
    /// 2. [`StreamError::InvalidParticipant`] if `new_recipient` is this
    ///    contract's own address.
    /// 3. [`StreamError::InvalidParticipant`] if `new_recipient` equals the
    ///    current recipient — a no-op transfer is rejected rather than
    ///    silently succeeding.
    ///
    /// Transferring the stream to the sender is allowed.
    pub fn transfer_recipient(
        env: Env,
        id: u64,
        new_recipient: Address,
    ) -> Result<(), StreamError> {
        let mut stream =
            storage::get_stream_readonly(&env, id).ok_or(StreamError::StreamNotFound)?;
        stream.recipient.require_auth();

        reject_contract_address(&env, &[&new_recipient])?;
        if new_recipient == stream.recipient {
            return Err(StreamError::InvalidParticipant);
        }

        let old_recipient = stream.recipient.clone();
        stream.recipient = new_recipient.clone();
        storage::set_stream(&env, id, &stream);

        events::publish_recipient_transferred(&env, &old_recipient, &new_recipient, id);

        Ok(())
    }

    /// Transfers the recipient's full withdrawable balance and returns the amount.
    pub fn withdraw(env: Env, id: u64) -> Result<i128, StreamError> {
        withdraw_with(&env, id, None, |available| {
            if available <= 0 {
                return Err(StreamError::NothingToWithdraw);
            }
            Ok(available)
        })
    }

    /// Withdraws each stream's available balance in request order.
    ///
    /// Mixed recipients are allowed; each distinct recipient must authorize
    /// the call once. Unknown ids fail the whole invocation. Streams with no
    /// withdrawable balance contribute `0` to the returned amounts, and the
    /// call returns [`StreamError::EmptyBatch`] for an empty id list and
    /// [`StreamError::NothingToWithdraw`] if no tokens can be
    /// paid. Duplicate ids are processed in order, so only the first entry
    /// pays a given stream.
    ///
    /// Each positive payout makes one token transfer and emits one
    /// `Withdrawn` event. The batch accepts at most
    /// [`MAX_BATCH_SIZE`] ids.
    pub fn withdraw_many(env: Env, ids: Vec<u64>) -> Result<Vec<i128>, StreamError> {
        if ids.is_empty() {
            return Err(StreamError::EmptyBatch);
        }
        check_batch_size(&ids)?;

        let now = env.ledger().timestamp();
        let mut authorized_recipients = Vec::new(&env);
        let mut amounts = Vec::new(&env);
        let mut paid_any = false;

        for id in ids {
            let mut stream = storage::get_stream(&env, id).ok_or(StreamError::StreamNotFound)?;

            authorize_recipient_once(&mut authorized_recipients, &stream.recipient);

            let vested = stream.vested_amount(now);
            let amount = vesting::withdrawable_amount(vested, stream.withdrawn);
            amounts.push_back(amount);

            if amount > 0 {
                stream.withdrawn += amount;
                storage::set_stream(&env, id, &stream);
                transfer(
                    &env,
                    &stream.token,
                    &env.current_contract_address(),
                    &stream.recipient,
                    amount,
                );
                events::publish_withdrawn(&env, &stream.recipient, id, amount, &stream.recipient);
                paid_any = true;
            }
        }

        if !paid_any {
            return Err(StreamError::NothingToWithdraw);
        }
        Ok(amounts)
    }

    /// Withdraw all available balances from `ids` to one destination.
    /// Every distinct stream recipient authorizes once; all streams must use
    /// the same token so the batch has one unambiguous settlement asset.
    pub fn withdraw_many_to(
        env: Env,
        ids: Vec<u64>,
        destination: Address,
    ) -> Result<i128, StreamError> {
        check_batch_size(&ids)?;
        reject_contract_address(&env, &[&destination])?;
        let now = env.ledger().timestamp();
        let mut token: Option<Address> = None;
        let mut authorized = Vec::new(&env);
        let mut total = 0i128;
        let mut payouts = Vec::new(&env);
        for id in ids.iter() {
            let stream = storage::get_stream(&env, id).ok_or(StreamError::StreamNotFound)?;
            if let Some(expected) = token.as_ref() {
                if expected != &stream.token {
                    return Err(StreamError::TokenMismatch);
                }
            } else {
                token = Some(stream.token.clone());
            }
            authorize_recipient_once(&mut authorized, &stream.recipient);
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
            let mut stream = storage::get_stream(&env, id).ok_or(StreamError::StreamNotFound)?;
            stream.withdrawn += amount;
            storage::set_stream(&env, id, &stream);
            transfer(
                &env,
                &token,
                &env.current_contract_address(),
                &destination,
                amount,
            );
            events::publish_withdrawn(&env, &stream.recipient, id, amount, &destination);
        }
        Ok(total)
    }

    /// Transfers a requested amount up to the recipient's withdrawable balance.
    pub fn withdraw_amount(env: Env, id: u64, amount: i128) -> Result<i128, StreamError> {
        withdraw_with(&env, id, None, |available| {
            if amount <= 0 {
                return Err(StreamError::InvalidAmount);
            }
            if amount > available {
                return Err(StreamError::InsufficientBalance);
            }
            Ok(amount)
        })
    }

    /// Withdraw vested tokens to a specified destination address.
    ///
    /// Only the recipient may call this. Behaves like `withdraw_amount` but sends
    /// the tokens to `destination` instead of the stream's stored `recipient`. The
    /// stream's `withdrawn` counter is incremented by the amount transferred.
    ///
    /// Returns the amount transferred.
    ///
    /// # Authorization
    ///
    /// - Requires authorization from the stream's `recipient` (not from `destination`).
    ///
    /// # Validation
    ///
    /// - `destination` cannot be the stream contract's own address.
    /// - `destination` can be the same as `stream.recipient`.
    ///
    /// # Errors
    ///
    /// - [`StreamError::StreamNotFound`] if `id` does not exist in storage.
    /// - [`StreamError::InvalidAmount`] if `amount <= 0`.
    /// - [`StreamError::InvalidParticipant`] if `destination` is the stream contract's own address.
    /// - [`StreamError::InsufficientBalance`] if `amount` exceeds the withdrawable balance.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use soroban_sdk::testutils::Address as _;
    /// # use soroban_sdk::{Address, Env};
    /// # use tricklepay_stream::{StreamContract, StreamContractClient};
    /// # let env = Env::default();
    /// # let contract_id = env.register(StreamContract, ());
    /// # let client = StreamContractClient::new(&env, &contract_id);
    /// # let destination = Address::generate(&env);
    /// # let stream_id = 0u64;
    /// let amount = client.withdraw_to(&stream_id, &destination, &500);
    /// ```
    pub fn withdraw_to(
        env: Env,
        id: u64,
        destination: Address,
        amount: i128,
    ) -> Result<i128, StreamError> {
        withdraw_with(&env, id, Some(&destination), |available| {
            if amount <= 0 {
                return Err(StreamError::InvalidAmount);
            }
            reject_contract_address(&env, &[&destination])?;
            if amount > available {
                return Err(StreamError::InsufficientBalance);
            }
            Ok(amount)
        })
    }

    /// Top up an existing stream by adding tokens.
    ///
    /// Only the sender may call this. The added amount is transferred from the
    /// sender into the contract, increasing the stream's total while keeping
    /// the end time and duration unchanged (Option B: increase rate).
    ///
    /// # Authorization
    ///
    /// - Requires authorization from the stream's `sender`.
    ///
    /// # Errors
    ///
    /// - [`StreamError::InvalidAmount`] if `added_amount <= 0`.
    /// - [`StreamError::StreamNotFound`] if `id` does not match an existing stream.
    /// - [`StreamError::AlreadyCancelled`] if the stream has already been cancelled.
    /// - [`StreamError::StreamAlreadyCompleted`] if the stream is already complete (`now >= end_time`).
    /// - [`StreamError::AmountTooLarge`] if `stream.total_amount + added_amount > MAX_AMOUNT`.
    pub fn topup_stream(env: Env, id: u64, added_amount: i128) -> Result<(), StreamError> {
        if added_amount <= 0 {
            return Err(StreamError::InvalidAmount);
        }

        let mut stream = storage::get_stream(&env, id).ok_or(StreamError::StreamNotFound)?;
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

        TokenClient::new(&env, &stream.token).transfer(
            &stream.sender,
            env.current_contract_address(),
            &added_amount,
        );

        stream.total_amount = new_total;
        storage::set_stream(&env, id, &stream);
        storage::extend_instance_ttl(&env);

        events::publish_topped_up(
            &env,
            &stream.sender,
            id,
            added_amount,
            new_total,
            stream.end_time,
        );

        Ok(())
    }

    /// Add funds while preserving the existing rate by extending `end_time`.
    pub fn topup_stream_extend(env: Env, id: u64, added_amount: i128) -> Result<u64, StreamError> {
        let mut stream = storage::get_stream(&env, id).ok_or(StreamError::StreamNotFound)?;
        stream.sender.require_auth();
        let now = env.ledger().timestamp();
        if stream.cancelled || now >= stream.end_time {
            return Err(StreamError::TopupAfterCompletion);
        }
        let preview = topup_extension_preview(&stream, added_amount, now)?;
        TokenClient::new(&env, &stream.token).transfer(
            &stream.sender,
            env.current_contract_address(),
            &added_amount,
        );
        stream.total_amount = preview.new_total_amount;
        stream.end_time = preview.new_end_time;
        storage::set_stream(&env, id, &stream);
        storage::extend_instance_ttl(&env);
        events::publish_topped_up(
            &env,
            &stream.sender,
            id,
            added_amount,
            preview.new_total_amount,
            preview.new_end_time,
        );
        Ok(preview.new_end_time)
    }

    /// Preview an extending top-up without modifying storage or balances.
    pub fn topup_preview(
        env: Env,
        id: u64,
        added_amount: i128,
    ) -> Result<TopupPreview, StreamError> {
        let stream = storage::get_stream(&env, id).ok_or(StreamError::StreamNotFound)?;
        let now = env.ledger().timestamp();
        if stream.cancelled || now >= stream.end_time {
            return Err(StreamError::TopupAfterCompletion);
        }
        topup_extension_preview(&stream, added_amount, now)
    }

    /// Cancel a stream and refund the unvested remainder to the sender.
    ///
    /// Only the sender may call this. Whatever has vested up to the current
    /// ledger time stays claimable by the recipient through [`Self::withdraw`];
    /// the rest is returned to the sender. Once cancelled, no further tokens
    /// vest. Returns the amount refunded to the sender.
    ///
    /// # Validation order
    ///
    /// The stream is loaded from storage first. If `id` does not exist, this
    /// returns [`StreamError::StreamNotFound`] before any authorization check,
    /// so an unknown id can be distinguished without sender authorization.
    /// For an existing stream, the checks then run in this order:
    ///
    /// 1. The stream's `sender` must authorize the call.
    /// 2. Returns [`StreamError::AlreadyCancelled`] if the stream has already
    ///    been cancelled.
    /// 3. Returns [`StreamError::StreamAlreadyCompleted`] if the current ledger
    ///    time is at or past `end_time` — a fully vested stream has nothing
    ///    unvested to refund.
    ///
    /// If a stream is both cancelled and past its end time,
    /// [`StreamError::AlreadyCancelled`] is returned because the cancellation
    /// check precedes the completion check. If all checks pass, the stream is
    /// frozen at the vested amount and the unvested remainder is refunded to
    /// the sender.
    ///
    /// Cancellation rewrites the stored record in place: `total_amount` becomes
    /// the vested amount at `now`, `start_time` and `cliff_time` are clamped to
    /// `min(original, now)`, `end_time` becomes `now`, and `cancelled` becomes
    /// `true`. The original schedule remains in the `Created` and `ToppedUp`
    /// events.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use soroban_sdk::Env;
    /// # use tricklepay_stream::{StreamContract, StreamContractClient};
    /// # let env = Env::default();
    /// # let contract_id = env.register(StreamContract, ());
    /// # let client = StreamContractClient::new(&env, &contract_id);
    /// # let stream_id = 0u64;
    /// let refund_amount = client.cancel(&stream_id);
    /// ```
    pub fn cancel(env: Env, id: u64) -> Result<i128, StreamError> {
        let mut stream = storage::get_stream(&env, id).ok_or(StreamError::StreamNotFound)?;
        stream.sender.require_auth();

        if stream.cancelled {
            return Err(StreamError::AlreadyCancelled);
        }

        let now = env.ledger().timestamp();

        if now >= stream.end_time {
            return Err(StreamError::StreamAlreadyCompleted);
        }
        let vested = stream.vested_amount(now);
        let settlement = vesting::settlement(stream.total_amount, vested, stream.withdrawn);

        // Freeze the stream at the vested amount. With the total reduced to
        // what has vested and the window closed at `now`, no further tokens
        // vest, but the recipient can still withdraw their accrued share.
        stream.total_amount = vested;
        stream.start_time = stream.start_time.min(now);
        stream.cliff_time = stream.cliff_time.min(now);
        stream.end_time = now;
        stream.cancelled = true;
        storage::set_stream(&env, id, &stream);

        if settlement.refund > 0 {
            transfer(
                &env,
                &stream.token,
                &env.current_contract_address(),
                &stream.sender,
                settlement.refund,
            );
        }

        events::publish_cancelled(
            &env,
            &stream.sender,
            id,
            settlement.recipient_remaining,
            settlement.refund,
        );

        Ok(settlement.refund)
    }

    // =====================================================================
    // Views
    //
    // Read-only. None of these authorize, write storage, or move tokens, so
    // they are safe to call from anywhere and return the same value for the
    // same ledger state.
    // =====================================================================

    /// Returns the stream with the given id, or `StreamNotFound`.
    pub fn get_stream(env: Env, id: u64) -> Result<Stream, StreamError> {
        storage::get_stream(&env, id).ok_or(StreamError::StreamNotFound)
    }

    /// Preview the settlement for cancelling a stream at a chosen timestamp.
    ///
    /// Returns the [`vesting::Settlement`] that [`Self::cancel`] would produce
    /// at the specified `timestamp`, without requiring authorization, changing
    /// storage, or publishing events. This allows senders to explore
    /// cancellation outcomes across the stream's active window before committing
    /// to a cancellation transaction.
    ///
    /// Returns [`StreamError::StreamNotFound`] for an unknown id,
    /// [`StreamError::AlreadyCancelled`] for a cancelled stream, and
    /// [`StreamError::StreamAlreadyCompleted`] when the timestamp is at or
    /// after the stream's end time.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use soroban_sdk::Env;
    /// # use tricklepay_stream::{StreamContract, StreamContractClient};
    /// # let env = Env::default();
    /// # let contract_id = env.register(StreamContract, ());
    /// # let client = StreamContractClient::new(&env, &contract_id);
    /// # let stream_id = 0u64;
    /// # let timestamp = 1_000_000u64;
    /// let settlement = client.cancel_preview(&stream_id, &timestamp);
    /// ```
    pub fn cancel_preview(
        env: Env,
        id: u64,
        timestamp: u64,
    ) -> Result<vesting::Settlement, StreamError> {
        let stream = storage::get_stream_readonly(&env, id).ok_or(StreamError::StreamNotFound)?;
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

    /// Fetch several streams in request order, returning `None` for unknown ids.
    ///
    /// This view accepts at most [`MAX_BATCH_SIZE`] ids and returns
    /// [`StreamError::BatchTooLarge`] when the limit is exceeded. It does not
    /// change storage or publish events.
    pub fn get_streams(env: Env, ids: Vec<u64>) -> Result<Vec<Option<Stream>>, StreamError> {
        check_batch_size(&ids)?;

        let mut streams = Vec::new(&env);
        for id in ids {
            streams.push_back(storage::get_stream_readonly(&env, id));
        }
        Ok(streams)
    }

    /// Whether a stream record exists, including cancelled or completed streams.
    ///
    /// This check does not modify storage or publish events.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use soroban_sdk::Env;
    /// # use tricklepay_stream::{StreamContract, StreamContractClient};
    /// # let env = Env::default();
    /// # let contract_id = env.register(StreamContract, ());
    /// # let client = StreamContractClient::new(&env, &contract_id);
    /// # let stream_id = 0u64;
    /// let exists = client.stream_exists(&stream_id);
    /// ```
    pub fn stream_exists(env: Env, id: u64) -> bool {
        storage::has_stream(&env, id)
    }

    /// Returns the vested balance not yet withdrawn, or `StreamNotFound`.
    pub fn withdrawable(env: Env, id: u64) -> Result<i128, StreamError> {
        let stream = storage::get_stream(&env, id).ok_or(StreamError::StreamNotFound)?;
        let vested = stream.vested_amount(env.ledger().timestamp());
        Ok(vesting::withdrawable_amount(vested, stream.withdrawn))
    }

    /// Returns withdrawable balances in request order, or `0` for unknown ids.
    ///
    /// Unlike [`Self::withdrawable`], an unknown id is not an error; use
    /// `get_streams` or `stream_exists` to tell it from a stream with nothing
    /// to withdraw.
    ///
    /// This read-only view accepts at most [`MAX_BATCH_SIZE`] ids and returns
    /// [`StreamError::BatchTooLarge`] when the limit is exceeded. It does not
    /// change storage or publish events.
    pub fn withdrawable_many(env: Env, ids: Vec<u64>) -> Result<Vec<i128>, StreamError> {
        check_batch_size(&ids)?;

        let now = env.ledger().timestamp();
        let mut amounts = Vec::new(&env);
        for id in ids {
            let amount = match storage::get_stream_readonly(&env, id) {
                Some(stream) => {
                    let vested = stream.vested_amount(now);
                    vesting::withdrawable_amount(vested, stream.withdrawn)
                }
                None => 0,
            };
            amounts.push_back(amount);
        }
        Ok(amounts)
    }

    /// Returns the integer number of token base units vested per second.
    ///
    /// The rate is rounded down as `total_amount / (end_time - start_time)`.
    /// The division remainder (`total_amount % duration`) is not included in
    /// this nominal rate; the vesting schedule still releases the full total
    /// by `end_time`. Cancelled streams return `0`.
    pub fn rate_per_second(env: Env, id: u64) -> Result<i128, StreamError> {
        let stream = storage::get_stream(&env, id).ok_or(StreamError::StreamNotFound)?;
        if stream.cancelled {
            return Ok(0);
        }
        let duration = i128::from(stream.end_time - stream.start_time);
        Ok(stream.total_amount / duration)
    }

    /// Returns the total amount vested at the current ledger time, including withdrawals.
    pub fn vested(env: Env, id: u64) -> Result<i128, StreamError> {
        let stream = storage::get_stream(&env, id).ok_or(StreamError::StreamNotFound)?;
        Ok(stream.vested_amount(env.ledger().timestamp()))
    }

    /// Returns the total amount vested at `timestamp`, including withdrawals.
    pub fn vested_at(env: Env, id: u64, timestamp: u64) -> Result<i128, StreamError> {
        let stream = storage::get_stream(&env, id).ok_or(StreamError::StreamNotFound)?;
        Ok(stream.vested_amount(timestamp))
    }

    /// Returns the amount not yet vested, or `StreamNotFound`.
    pub fn locked(env: Env, id: u64) -> Result<i128, StreamError> {
        let stream = storage::get_stream(&env, id).ok_or(StreamError::StreamNotFound)?;
        let vested = stream.vested_amount(env.ledger().timestamp());
        Ok((stream.total_amount - vested).max(0))
    }

    /// Returns seconds until the stream ends, or `StreamNotFound`.
    ///
    /// The current time is read from the ledger. Completed and cancelled
    /// streams return `0`.
    pub fn remaining_time(env: Env, id: u64) -> Result<u64, StreamError> {
        let stream = storage::get_stream(&env, id).ok_or(StreamError::StreamNotFound)?;
        if stream.cancelled {
            return Ok(0);
        }
        Ok(stream.end_time.saturating_sub(env.ledger().timestamp()))
    }

    /// Vesting progress in basis points, from 0 (nothing vested) to
    /// [`crate::BPS_SCALE`] (100% vested). Useful for rendering a progress indicator without
    /// (100% vested). Useful for rendering a progress indicator without
    /// fetching the full stream.
    ///
    /// Progress calculations:
    /// - Returns `0` before `start_time` or `cliff_time`.
    /// - Scales linearly between `0` and `10000` from `start_time` to `end_time`.
    /// - Returns `10000` at or after `end_time`, or if `total_amount == 0`.
    /// - A stream with nothing left to vest, including a cancelled one, reports `10000`.
    ///
    /// Rejections and Error Behavior:
    /// - Returns [`StreamError::StreamNotFound`] if `id` does not exist in storage
    ///   (e.g. an unknown id or an id from a creation call rejected due to invalid participants).
    /// - `progress` is a read-only view function: it does not alter state or move tokens.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use soroban_sdk::Env;
    /// # use tricklepay_stream::{StreamContract, StreamContractClient};
    /// # let env = Env::default();
    /// # let contract_id = env.register(StreamContract, ());
    /// # let client = StreamContractClient::new(&env, &contract_id);
    /// # let stream_id = 0u64;
    /// let bps = client.progress(&stream_id); // e.g. 5000 for 50%
    /// ```
    pub fn progress(env: Env, id: u64) -> Result<u32, StreamError> {
        let stream = storage::get_stream(&env, id).ok_or(StreamError::StreamNotFound)?;
        if stream.total_amount == 0 {
            return Ok(BPS_SCALE);
        }
        let vested = stream.vested_amount(env.ledger().timestamp());
        let scale = i128::from(BPS_SCALE);
        let progress = vested * scale / stream.total_amount;
        // The clamp keeps the value in 0..=BPS_SCALE, which always fits in u32.
        Ok(u32::try_from(progress.clamp(0, scale)).expect("clamped progress fits in u32"))
    }

    /// Returns the lifecycle status derived from the stream and current ledger time.
    pub fn status(env: Env, id: u64) -> Result<StreamStatus, StreamError> {
        let stream = storage::get_stream(&env, id).ok_or(StreamError::StreamNotFound)?;
        Ok(status::stream_status(&stream, env.ledger().timestamp()))
    }

    /// Returns the number of streams created so far.
    pub fn stream_count(env: Env) -> u64 {
        storage::stream_count(&env)
    }

    /// Returns the maximum amount accepted by `create_stream`.
    pub fn max_amount(_env: Env) -> i128 {
        MAX_AMOUNT
    }
}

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

fn reject_contract_address(env: &Env, participants: &[&Address]) -> Result<(), StreamError> {
    let contract_address = env.current_contract_address();
    if participants
        .iter()
        .any(|participant| **participant == contract_address)
    {
        return Err(StreamError::InvalidParticipant);
    }
    Ok(())
}

/// Shared body of [`StreamContract::withdraw`],
/// [`StreamContract::withdraw_amount`] and [`StreamContract::withdraw_to`].
/// `select` receives the withdrawable balance and returns the amount to send,
/// or the error to reject with. The payout goes to `destination`, or to the
/// stream's recipient when it is `None`.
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

fn withdraw_with(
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

/// Reject a batch of stream ids larger than [`MAX_BATCH_SIZE`].
fn check_batch_size(ids: &Vec<u64>) -> Result<(), StreamError> {
    if ids.len() > MAX_BATCH_SIZE {
        return Err(StreamError::BatchTooLarge);
    }
    Ok(())
}

/// Require authorization from `recipient` if not yet present in
/// `authorized_recipients`, recording it so repeated occurrences in the same
/// batch authorize only once.
pub(crate) fn authorize_recipient_once(
    authorized_recipients: &mut Vec<Address>,
    recipient: &Address,
) {
    for seen in authorized_recipients.iter() {
        if seen == *recipient {
            return;
        }
    }
    recipient.require_auth();
    authorized_recipients.push_back(recipient.clone());
}

/// Move `amount` of `token` from `from` to `to`.
fn transfer(env: &Env, token: &Address, from: &Address, to: &Address, amount: i128) {
    TokenClient::new(env, token).transfer(from, to, &amount);
}
