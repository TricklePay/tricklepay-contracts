#![cfg(test)]

use proptest::prelude::*;

use super::helpers::StreamTest;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// After `cancel` the withdrawn amount, the recipient's remaining share and
    /// the sender's refund add up to exactly what was deposited, whatever the
    /// schedule, cliff and timing.
    #[test]
    fn cancel_splits_the_escrow_exactly(
        amount in 1i128..=1_000_000,
        duration in 1u64..=10_000,
        cliff_offset in 0u64..=10_000,
        withdraw_at in 0u64..=10_000,
        cancel_at in 0u64..=10_000,
    ) {
        let cliff_offset = cliff_offset.min(duration);
        let withdraw_at = withdraw_at.min(cancel_at);
        prop_assume!(cancel_at < duration);

        let t = StreamTest::setup(amount);
        t.set_time(100);
        let id = t.contract.create_stream(
            &t.sender,
            &t.recipient,
            &t.token_address,
            &amount,
            &100,
            &(100 + duration),
            &(100 + cliff_offset),
        );

        // A partial payout before the cancellation; it may legitimately fail
        // when nothing has vested yet.
        t.set_time(100 + withdraw_at);
        let _ = t.contract.try_withdraw(&id);

        t.set_time(100 + cancel_at);
        let refund = t.contract.cancel(&id);
        let stream = t.contract.get_stream(&id);

        // The refund is never negative.
        prop_assert!(refund >= 0);
        // Refund plus everything the recipient was ever entitled to is the deposit.
        prop_assert_eq!(stream.total_amount + refund, amount);
        prop_assert!(stream.withdrawn <= stream.total_amount);
        // The contract holds exactly what the recipient can still withdraw.
        let remaining = stream.total_amount - stream.withdrawn;
        prop_assert_eq!(t.token.balance(&t.contract.address), remaining);
        prop_assert_eq!(t.contract.withdrawable(&id), remaining);
        prop_assert_eq!(t.token.balance(&t.sender), refund);
    }
}
