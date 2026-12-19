#![cfg(test)]

use proptest::prelude::*;

use super::helpers::StreamTest;

/// (amount, start offset, duration, cliff offset, cancel before paying).
type Spec = (i128, u64, u64, u64, bool);

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// `withdraw_many` leaves balances and stream records exactly as calling
    /// `withdraw` on each id one by one does, for pending, streaming, completed
    /// and cancelled streams alike.
    #[test]
    fn withdraw_many_equals_repeated_withdraw(
        specs in prop::collection::vec(
            (1i128..=50_000, 0u64..=300, 1u64..=3_000, 0u64..=3_000, any::<bool>()),
            1..=6,
        ),
        first_step in 0u64..=3_000,
        second_step in 0u64..=6_000,
    ) {
        let batch = StreamTest::setup(10_000_000);
        let single = StreamTest::setup(10_000_000);
        let specs: std::vec::Vec<Spec> = specs;

        let mut ids = std::vec::Vec::new();
        for env in [&batch, &single] {
            env.set_time(100);
            ids.clear();
            for &(amount, start_offset, duration, cliff_offset, _) in &specs {
                let start = 100 + start_offset;
                ids.push(env.contract.create_stream(
                    &env.sender,
                    &env.recipient,
                    &env.token_address,
                    &amount,
                    &start,
                    &(start + duration),
                    &(start + cliff_offset.min(duration)),
                ));
            }

            // Cancel some streams part-way, where the contract allows it.
            env.set_time(100 + first_step);
            for (id, spec) in ids.iter().zip(specs.iter()) {
                if spec.4 {
                    let _ = env.contract.try_cancel(id);
                }
            }
            env.set_time(100 + first_step + second_step);
        }

        let mut batch_ids = soroban_sdk::Vec::new(&batch.env);
        for id in &ids {
            batch_ids.push_back(*id);
        }
        let _ = batch.contract.try_withdraw_many(&batch_ids);
        for id in &ids {
            let _ = single.contract.try_withdraw(id);
        }

        for id in &ids {
            let a = batch.contract.get_stream(id);
            let b = single.contract.get_stream(id);
            prop_assert_eq!(a.withdrawn, b.withdrawn);
            prop_assert_eq!(a.total_amount, b.total_amount);
            prop_assert_eq!(a.cancelled, b.cancelled);
            prop_assert_eq!(a.end_time, b.end_time);
        }
        prop_assert_eq!(
            batch.token.balance(&batch.recipient),
            single.token.balance(&single.recipient)
        );
        prop_assert_eq!(
            batch.token.balance(&batch.contract.address),
            single.token.balance(&single.contract.address)
        );
    }
}
