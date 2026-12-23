use soroban_sdk::{contracttype, Address, Bytes};

/// A token stream with a linear schedule and optional cliff.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Stream {
    /// Account that funded the stream and may cancel it.
    pub sender: Address,
    /// Account that accrues and withdraws the streamed tokens.
    pub recipient: Address,
    /// Address of the SEP-41 token contract whose balance is being streamed.
    pub token: Address,
    /// Amount available for vesting in the token's smallest unit.
    pub total_amount: i128,
    /// Cumulative amount already withdrawn by the recipient.
    pub withdrawn: i128,
    /// Unix timestamp in seconds at which vesting begins.
    pub start_time: u64,
    /// Unix timestamp in seconds at which the stream is fully vested.
    pub end_time: u64,
    /// Unix timestamp in seconds before which withdrawals are unavailable.
    pub cliff_time: u64,
    /// Whether the sender has cancelled the stream.
    pub cancelled: bool,
    /// Unix timestamp in seconds at which the stream was created.
    ///
    /// Taken from the ledger clock when the creation transaction ran, so the
    /// record is self-describing and streams that share a `start_time` can be
    /// ordered by creation.
    pub created_at: u64,
    /// Optional opaque matching reference, empty when not provided.
    ///
    /// The contract stores at most 64 bytes and does not interpret the bytes.
    pub reference: Bytes,
}

/// One entry in a [`StreamContract::create_streams`](crate::StreamContract::create_streams)
/// batch.
///
/// A batch shares a single `sender` and `token`; each entry supplies its own
/// recipient, amount, schedule, and optional reference.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StreamInput {
    /// Account that accrues and withdraws this stream's tokens.
    pub recipient: Address,
    /// Amount available for vesting in the token's smallest unit.
    pub total_amount: i128,
    /// Unix timestamp in seconds at which vesting begins.
    pub start_time: u64,
    /// Unix timestamp in seconds at which the stream is fully vested.
    pub end_time: u64,
    /// Unix timestamp in seconds before which withdrawals are unavailable.
    pub cliff_time: u64,
    /// Optional opaque matching reference, empty when not provided.
    ///
    /// The contract stores at most [`crate::MAX_REFERENCE_LENGTH`] bytes and
    /// does not interpret the bytes.
    pub reference: Bytes,
}

/// Result of previewing a top-up that preserves the stream's original rate by
/// extending its end time.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TopupPreview {
    pub new_total_amount: i128,
    pub new_end_time: u64,
    pub rate_numerator: i128,
    pub rate_denominator: u64,
    pub vested_amount: i128,
}

impl Stream {
    /// Construct a newly created stream with no withdrawals and not cancelled.
    ///
    /// Creation entry points pass already validated fields; `withdrawn` starts
    /// at zero and `cancelled` starts as `false`.
    // Every argument maps directly to a validated stream field, matching the
    // on-chain record; bundling them would only add a second shape to maintain.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        sender: Address,
        recipient: Address,
        token: Address,
        total_amount: i128,
        start_time: u64,
        end_time: u64,
        cliff_time: u64,
        created_at: u64,
        reference: Bytes,
    ) -> Self {
        Self {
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
        }
    }

    /// Returns the amount vested at `now`.
    pub fn vested_amount(&self, now: u64) -> i128 {
        crate::vesting::vested_amount(
            self.total_amount,
            self.start_time,
            self.end_time,
            self.cliff_time,
            now,
        )
    }
}

/// Lifecycle state derived from a stream and the current ledger time.
#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StreamStatus {
    /// The current ledger time is before `start_time`.
    Pending,
    /// The current ledger time is at or after `start_time` and before `end_time`.
    Streaming,
    /// The current ledger time is at or after `end_time`.
    Completed,
    /// The sender cancelled the stream.
    Cancelled,
}

#[cfg(test)]
mod tests {
    use super::*;
    use soroban_sdk::{testutils::Address as _, Env};

    #[test]
    fn new_sets_creation_defaults() {
        let env = Env::default();
        let sender = Address::generate(&env);
        let recipient = Address::generate(&env);
        let token = Address::generate(&env);
        let reference = Bytes::from_slice(&env, b"INV-2026-0042");

        let stream = Stream::new(
            sender.clone(),
            recipient.clone(),
            token.clone(),
            1_000,
            100,
            1_100,
            600,
            95,
            reference.clone(),
        );

        assert_eq!(stream.sender, sender);
        assert_eq!(stream.recipient, recipient);
        assert_eq!(stream.token, token);
        assert_eq!(stream.total_amount, 1_000);
        assert_eq!(stream.start_time, 100);
        assert_eq!(stream.end_time, 1_100);
        assert_eq!(stream.cliff_time, 600);
        assert_eq!(stream.created_at, 95);
        assert_eq!(stream.reference, reference);
        assert_eq!(stream.withdrawn, 0);
        assert!(!stream.cancelled);
    }
}
