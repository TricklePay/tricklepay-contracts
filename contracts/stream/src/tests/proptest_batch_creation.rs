#![cfg(test)]

use proptest::prelude::*;
use soroban_sdk::{testutils::Address as _, Address, Bytes, Vec};

use crate::{StreamError, StreamInput};

use super::helpers::StreamTest;

/// (amount, start offset, duration, cliff offset) of one generated entry.
type Spec = (i128, u64, u64, u64);

fn inputs(t: &StreamTest, specs: &[Spec]) -> std::vec::Vec<StreamInput> {
    specs
        .iter()
        .map(|&(amount, start_offset, duration, cliff_offset)| {
            let start = 100 + start_offset;
            StreamInput {
                recipient: Address::generate(&t.env),
                total_amount: amount,
                start_time: start,
                end_time: start + duration,
                cliff_time: start + cliff_offset.min(duration),
                reference: Bytes::new(&t.env),
            }
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// `create_streams` stores the same streams, moves the same tokens and
    /// assigns the same ids as the same inputs passed one by one to
    /// `create_stream`; when an entry is invalid both paths fail with the same
    /// error, and the batch leaves nothing behind.
    #[test]
    fn batch_creation_equals_sequential_creation(
        specs in prop::collection::vec(
            (0i128..=50_000, 0u64..=200, 1u64..=5_000, 0u64..=5_000),
            1..=20,
        ),
    ) {
        let batch = StreamTest::setup(10_000_000);
        let sequential = StreamTest::setup(10_000_000);
        batch.set_time(100);
        sequential.set_time(100);
        let batch_inputs = inputs(&batch, &specs);
        let sequential_inputs = inputs(&sequential, &specs);

        // One by one, stopping at the first rejected entry.
        let mut sequential_ids = std::vec::Vec::new();
        let mut first_error: Option<StreamError> = None;
        for entry in &sequential_inputs {
            match sequential.contract.try_create_stream(
                &sequential.sender,
                &entry.recipient,
                &sequential.token_address,
                &entry.total_amount,
                &entry.start_time,
                &entry.end_time,
                &entry.cliff_time,
            ) {
                Ok(Ok(id)) => sequential_ids.push(id),
                Err(Ok(error)) => {
                    first_error = Some(error);
                    break;
                }
                other => panic!("unexpected result: {other:?}"),
            }
        }

        let mut entries = Vec::new(&batch.env);
        for entry in &batch_inputs {
            entries.push_back(entry.clone());
        }
        let result = batch
            .contract
            .try_create_streams(&batch.sender, &batch.token_address, &entries);

        match first_error {
            Some(error) => {
                // Same error, and the batch is all-or-nothing.
                prop_assert_eq!(result, Err(Ok(error)));
                prop_assert_eq!(batch.contract.stream_count(), 0);
                prop_assert_eq!(batch.token.balance(&batch.sender), 10_000_000);
            }
            None => {
                let ids = result.unwrap().unwrap();
                prop_assert_eq!(ids.len() as usize, sequential_ids.len());
                for (offset, id) in sequential_ids.iter().enumerate() {
                    prop_assert_eq!(ids.get(offset as u32).unwrap(), *id);
                    let a = batch.contract.get_stream(id);
                    let b = sequential.contract.get_stream(id);
                    prop_assert_eq!(a.total_amount, b.total_amount);
                    prop_assert_eq!(a.withdrawn, b.withdrawn);
                    prop_assert_eq!(a.start_time, b.start_time);
                    prop_assert_eq!(a.end_time, b.end_time);
                    prop_assert_eq!(a.cliff_time, b.cliff_time);
                    prop_assert_eq!(a.created_at, b.created_at);
                    prop_assert_eq!(a.cancelled, b.cancelled);
                    prop_assert_eq!(a.reference, b.reference);
                }
                prop_assert_eq!(
                    batch.contract.stream_count(),
                    sequential.contract.stream_count()
                );
                prop_assert_eq!(
                    batch.token.balance(&batch.sender),
                    sequential.token.balance(&sequential.sender)
                );
                prop_assert_eq!(
                    batch.token.balance(&batch.contract.address),
                    sequential.token.balance(&sequential.contract.address)
                );
            }
        }
    }
}
