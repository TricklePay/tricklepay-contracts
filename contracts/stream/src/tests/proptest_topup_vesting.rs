#![cfg(test)]

use proptest::prelude::*;

use super::helpers::StreamTest;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// A top-up raises `total_amount`, so for any fixed time `vested_at` never
    /// goes down; a rejected top-up leaves every value unchanged.
    #[test]
    fn topup_never_lowers_the_vested_amount(
        amount in 1i128..=100_000,
        duration in 1u64..=5_000,
        cliff_offset in 0u64..=5_000,
        with_cliff in any::<bool>(),
        topup_at in 0u64..=6_000,
        added in -10i128..=100_000,
        probes in prop::collection::vec(0u64..=7_000, 1..=8),
    ) {
        let cliff_offset = if with_cliff { cliff_offset.min(duration) } else { 0 };
        let t = StreamTest::setup(amount + 100_000);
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

        t.set_time(100 + topup_at);
        let before: std::vec::Vec<i128> = probes
            .iter()
            .map(|&probe| t.contract.vested_at(&id, &(100 + probe)))
            .collect();

        let accepted = matches!(t.contract.try_topup_stream(&id, &added), Ok(Ok(())));

        let after: std::vec::Vec<i128> = probes
            .iter()
            .map(|&probe| t.contract.vested_at(&id, &(100 + probe)))
            .collect();

        for (old, new) in before.iter().zip(after.iter()) {
            prop_assert!(new >= old, "vested amount fell from {} to {}", old, new);
            if !accepted {
                prop_assert_eq!(new, old);
            }
        }
    }
}
