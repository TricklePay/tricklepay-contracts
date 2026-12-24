//! Resource budget regression tests.
//!
//! Integrators pay Soroban resource fees based on instructions, memory, and
//! ledger entries touched. These tests record the measured resource costs in the
//! test environment for each primary entry point (`create_stream`, `withdraw`,
//! `cancel`, and `get_streams` at 1 and 20 ids) and assert documented ceilings.
//!
//! If an assertion fails, the error message reports the measured value and ceiling
//! so that any resource growth can be analyzed and the ceiling raised deliberately.

#![cfg(test)]

extern crate std;
use std::eprintln;

use soroban_sdk::{testutils::Address as _, vec, Address, Bytes, Vec};

use super::helpers::{StreamTest, END, START};

use crate::StreamInput;

/// Ceiling limits for `create_stream`:
/// Measured: ~329,231 CPU instructions, ~128,436 memory bytes, 9 read entries, 5 write entries.
const CREATE_STREAM_CPU_CEILING: u64 = 400_000;
const CREATE_STREAM_MEM_CEILING: u64 = 160_000;
const CREATE_STREAM_READ_ENTRIES_CEILING: u32 = 12;
const CREATE_STREAM_WRITE_ENTRIES_CEILING: u32 = 7;

/// Ceiling limits for `create_stream_with_reference` with a 64-byte reference.
const CREATE_STREAM_WITH_REFERENCE_CPU_CEILING: u64 = 450_000;
const CREATE_STREAM_WITH_REFERENCE_MEM_CEILING: u64 = 180_000;
const CREATE_STREAM_WITH_REFERENCE_READ_ENTRIES_CEILING: u32 = 12;
const CREATE_STREAM_WITH_REFERENCE_WRITE_ENTRIES_CEILING: u32 = 7;

/// Ceiling limits for `withdraw`:
/// Measured: ~327,290 CPU instructions, ~125,723 memory bytes, 8 read entries, 4 write entries.
const WITHDRAW_CPU_CEILING: u64 = 400_000;
const WITHDRAW_MEM_CEILING: u64 = 160_000;
const WITHDRAW_READ_ENTRIES_CEILING: u32 = 10;
const WITHDRAW_WRITE_ENTRIES_CEILING: u32 = 6;

/// Ceiling limits and relative margin for `withdraw_to` compared to `withdraw_amount`:
const WITHDRAW_TO_CPU_CEILING: u64 = 400_000;
const WITHDRAW_TO_MEM_CEILING: u64 = 160_000;
const WITHDRAW_TO_READ_ENTRIES_CEILING: u32 = 10;
const WITHDRAW_TO_WRITE_ENTRIES_CEILING: u32 = 6;
const WITHDRAW_TO_CPU_MARGIN: u64 = 30_000;
const WITHDRAW_TO_MEM_MARGIN: u64 = 15_000;

/// Ceiling limits for `cancel`:
/// Measured: ~325,373 CPU instructions, ~119,236 memory bytes, 7 read entries, 4 write entries.
const CANCEL_CPU_CEILING: u64 = 400_000;
const CANCEL_MEM_CEILING: u64 = 150_000;
const CANCEL_READ_ENTRIES_CEILING: u32 = 10;
const CANCEL_WRITE_ENTRIES_CEILING: u32 = 6;

/// Ceiling limits for `topup_stream`:
/// Expected baseline (~330,000 CPU instructions, ~126,000 memory bytes, ~8 read entries, ~4 write entries),
/// leaving ~22-27% headroom consistent with `create_stream`, `withdraw`, and `cancel`.
const TOPUP_STREAM_CPU_CEILING: u64 = 420_000;
const TOPUP_STREAM_MEM_CEILING: u64 = 160_000;
const TOPUP_STREAM_READ_ENTRIES_CEILING: u32 = 10;
const TOPUP_STREAM_WRITE_ENTRIES_CEILING: u32 = 6;

/// Ceiling limits for `transfer_recipient`.
const TRANSFER_RECIPIENT_CPU_CEILING: u64 = 250_000;
const TRANSFER_RECIPIENT_MEM_CEILING: u64 = 100_000;
const TRANSFER_RECIPIENT_READ_ENTRIES_CEILING: u32 = 6;
const TRANSFER_RECIPIENT_WRITE_ENTRIES_CEILING: u32 = 6;

/// Ceiling limits for `get_streams` at 1 id:
/// Measured: ~65,457 CPU instructions, ~35,165 memory bytes, 2 read entries, 0 write entries.
const GET_STREAMS_1_CPU_CEILING: u64 = 85_000;
const GET_STREAMS_1_MEM_CEILING: u64 = 45_000;
const GET_STREAMS_1_READ_ENTRIES_CEILING: u32 = 3;

/// Ceiling limits for `get_streams` at 20 ids:
/// Measured: ~976,203 CPU instructions, ~529,963 memory bytes, 21 read entries, 0 write entries.
const GET_STREAMS_20_CPU_CEILING: u64 = 1_200_000;
const GET_STREAMS_20_MEM_CEILING: u64 = 650_000;
const GET_STREAMS_20_READ_ENTRIES_CEILING: u32 = 25;

/// Individual projection views should remain close to a single-stream read.
const SINGLE_VIEW_CPU_CEILING: u64 = 100_000;
const SINGLE_VIEW_MEM_CEILING: u64 = 60_000;
const SINGLE_VIEW_READ_ENTRIES_CEILING: u32 = 3;

/// `withdraw_many` at the maximum batch size, with one token transfer per stream.
/// Measured: ~5,672,659 CPU instructions, ~1,347,808 memory bytes, 27 reads, 23 writes.
const WITHDRAW_MANY_20_CPU_CEILING: u64 = 12_000_000;
const WITHDRAW_MANY_20_MEM_CEILING: u64 = 4_500_000;
const WITHDRAW_MANY_20_READ_ENTRIES_CEILING: u32 = 60;
const WITHDRAW_MANY_20_WRITE_ENTRIES_CEILING: u32 = 50;

/// `cancel_many` at the maximum batch size, with one refund transfer per stream.
/// Expected to track `withdraw_many` closely, with slightly lower memory use.
const CANCEL_MANY_20_CPU_CEILING: u64 = 12_000_000;
const CANCEL_MANY_20_MEM_CEILING: u64 = 4_500_000;
const CANCEL_MANY_20_READ_ENTRIES_CEILING: u32 = 60;
const CANCEL_MANY_20_WRITE_ENTRIES_CEILING: u32 = 50;

/// Ceiling limits for `create_streams` at the maximum batch size (20 entries).
/// Measured: ~1,696,805 CPU instructions, ~754,188 memory bytes, 28 read entries, 24 write entries.
const CREATE_STREAMS_20_CPU_CEILING: u64 = 2_200_000;
const CREATE_STREAMS_20_MEM_CEILING: u64 = 1_000_000;
const CREATE_STREAMS_20_READ_ENTRIES_CEILING: u32 = 35;
const CREATE_STREAMS_20_WRITE_ENTRIES_CEILING: u32 = 30;

#[test]
fn create_streams_batch_20_resource_budget_stays_within_ceiling() {
    let t = StreamTest::setup(20_000);
    t.set_time(START);

    let mut entries = Vec::new(&t.env);
    for _ in 0..20 {
        entries.push_back(StreamInput {
            recipient: Address::generate(&t.env),
            total_amount: 1_000,
            start_time: START,
            end_time: END,
            cliff_time: START,
            reference: Bytes::new(&t.env),
        });
    }

    t.env.cost_estimate().budget().reset_unlimited();

    let ids = t
        .contract
        .create_streams(&t.sender, &t.token_address, &entries);
    assert_eq!(ids.len(), 20);

    let res = t.env.cost_estimate().resources();
    let cpu = t.env.cost_estimate().budget().cpu_instruction_cost();
    let mem = t.env.cost_estimate().budget().memory_bytes_cost();
    let total_reads = res.disk_read_entries + res.memory_read_entries;
    eprintln!(
        "create_stream measured: cpu={cpu}, memory={mem}, read_entries={total_reads}, write_entries={}",
        res.write_entries
    );

    assert!(
        cpu <= CREATE_STREAMS_20_CPU_CEILING,
        "create_streams(20) CPU budget exceeded ceiling: measured {}, ceiling {}",
        cpu,
        CREATE_STREAMS_20_CPU_CEILING
    );
    assert!(
        mem <= CREATE_STREAMS_20_MEM_CEILING,
        "create_streams(20) memory budget exceeded ceiling: measured {}, ceiling {}",
        mem,
        CREATE_STREAMS_20_MEM_CEILING
    );
    assert!(
        total_reads <= CREATE_STREAMS_20_READ_ENTRIES_CEILING,
        "create_streams(20) read entries exceeded ceiling: measured {}, ceiling {}",
        total_reads,
        CREATE_STREAMS_20_READ_ENTRIES_CEILING
    );
    assert!(
        res.write_entries <= CREATE_STREAMS_20_WRITE_ENTRIES_CEILING,
        "create_streams(20) write entries exceeded ceiling: measured {}, ceiling {}",
        res.write_entries,
        CREATE_STREAMS_20_WRITE_ENTRIES_CEILING
    );
}
/// Ceiling limits for `cancel_preview`:
/// Expected baseline (~66,000 CPU instructions, ~35,500 memory bytes, 2 read entries, 0 write entries),
/// leaving headroom consistent with `get_streams` (1 id).
const CANCEL_PREVIEW_CPU_CEILING: u64 = 90_000;
const CANCEL_PREVIEW_MEM_CEILING: u64 = 50_000;
const CANCEL_PREVIEW_READ_ENTRIES_CEILING: u32 = 3;

/// Ceiling limits for `withdrawable_many` at 20 ids:
/// Expected baseline (~1,050,000 CPU instructions, ~530,000 memory bytes, 21 read entries, 0 write entries),
/// leaving headroom consistent with `get_streams` (20 ids).
const WITHDRAWABLE_MANY_20_CPU_CEILING: u64 = 1_350_000;
const WITHDRAWABLE_MANY_20_MEM_CEILING: u64 = 650_000;
const WITHDRAWABLE_MANY_20_READ_ENTRIES_CEILING: u32 = 25;

#[test]
fn create_stream_resource_budget_stays_within_ceiling() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    t.env.cost_estimate().budget().reset_unlimited();

    let _id = t.contract.create_stream(
        &t.sender,
        &t.recipient,
        &t.token_address,
        &1_000,
        &100,
        &1_100,
        &100,
    );

    let res = t.env.cost_estimate().resources();
    let cpu = t.env.cost_estimate().budget().cpu_instruction_cost();
    let mem = t.env.cost_estimate().budget().memory_bytes_cost();
    let total_reads = res.disk_read_entries + res.memory_read_entries;
    eprintln!(
        "create_stream measured: cpu={cpu}, memory={mem}, read_entries={total_reads}, write_entries={}",
        res.write_entries
    );

    assert!(
        cpu <= CREATE_STREAM_CPU_CEILING,
        "create_stream CPU budget exceeded ceiling: measured {}, ceiling {}",
        cpu,
        CREATE_STREAM_CPU_CEILING
    );
    assert!(
        mem <= CREATE_STREAM_MEM_CEILING,
        "create_stream memory budget exceeded ceiling: measured {}, ceiling {}",
        mem,
        CREATE_STREAM_MEM_CEILING
    );
    assert!(
        total_reads <= CREATE_STREAM_READ_ENTRIES_CEILING,
        "create_stream read entries exceeded ceiling: measured {}, ceiling {}",
        total_reads,
        CREATE_STREAM_READ_ENTRIES_CEILING
    );
    assert!(
        res.write_entries <= CREATE_STREAM_WRITE_ENTRIES_CEILING,
        "create_stream write entries exceeded ceiling: measured {}, ceiling {}",
        res.write_entries,
        CREATE_STREAM_WRITE_ENTRIES_CEILING
    );
}

#[test]
fn vested_at_resource_budget_stays_within_ceiling() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);
    t.env.cost_estimate().budget().reset_unlimited();

    assert_eq!(t.contract.vested_at(&id, &600), 500);
    let res = t.env.cost_estimate().resources();
    assert!(t.env.cost_estimate().budget().cpu_instruction_cost() <= SINGLE_VIEW_CPU_CEILING);
    assert!(t.env.cost_estimate().budget().memory_bytes_cost() <= SINGLE_VIEW_MEM_CEILING);
    assert!(res.disk_read_entries + res.memory_read_entries <= SINGLE_VIEW_READ_ENTRIES_CEILING);
}

#[test]
fn rate_per_second_resource_budget_stays_within_ceiling() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);
    t.env.cost_estimate().budget().reset_unlimited();

    assert_eq!(t.contract.rate_per_second(&id), 1);
    let res = t.env.cost_estimate().resources();
    assert!(t.env.cost_estimate().budget().cpu_instruction_cost() <= SINGLE_VIEW_CPU_CEILING);
    assert!(t.env.cost_estimate().budget().memory_bytes_cost() <= SINGLE_VIEW_MEM_CEILING);
    assert!(res.disk_read_entries + res.memory_read_entries <= SINGLE_VIEW_READ_ENTRIES_CEILING);
}

#[test]
fn remaining_time_resource_budget_stays_within_ceiling() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);
    t.env.cost_estimate().budget().reset_unlimited();

    assert_eq!(t.contract.remaining_time(&id), 1_000);
    let res = t.env.cost_estimate().resources();
    assert!(t.env.cost_estimate().budget().cpu_instruction_cost() <= SINGLE_VIEW_CPU_CEILING);
    assert!(t.env.cost_estimate().budget().memory_bytes_cost() <= SINGLE_VIEW_MEM_CEILING);
    assert!(res.disk_read_entries + res.memory_read_entries <= SINGLE_VIEW_READ_ENTRIES_CEILING);
}

#[test]
fn create_stream_with_reference_resource_budget_stays_within_ceiling() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let reference = Bytes::from_slice(&t.env, &[65u8; 64]);
    t.env.cost_estimate().budget().reset_unlimited();

    let _id = t.contract.create_stream_with_reference(
        &t.sender,
        &t.recipient,
        &t.token_address,
        &1_000,
        &100,
        &1_100,
        &100,
        &reference,
    );

    let res = t.env.cost_estimate().resources();
    let cpu = t.env.cost_estimate().budget().cpu_instruction_cost();
    let mem = t.env.cost_estimate().budget().memory_bytes_cost();
    let total_reads = res.disk_read_entries + res.memory_read_entries;

    assert!(
        cpu <= CREATE_STREAM_WITH_REFERENCE_CPU_CEILING,
        "create_stream_with_reference CPU budget exceeded ceiling: measured {}, ceiling {}",
        cpu,
        CREATE_STREAM_WITH_REFERENCE_CPU_CEILING
    );
    assert!(
        mem <= CREATE_STREAM_WITH_REFERENCE_MEM_CEILING,
        "create_stream_with_reference memory budget exceeded ceiling: measured {}, ceiling {}",
        mem,
        CREATE_STREAM_WITH_REFERENCE_MEM_CEILING
    );
    assert!(
        total_reads <= CREATE_STREAM_WITH_REFERENCE_READ_ENTRIES_CEILING,
        "create_stream_with_reference read entries exceeded ceiling: measured {}, ceiling {}",
        total_reads,
        CREATE_STREAM_WITH_REFERENCE_READ_ENTRIES_CEILING
    );
    assert!(
        res.write_entries <= CREATE_STREAM_WITH_REFERENCE_WRITE_ENTRIES_CEILING,
        "create_stream_with_reference write entries exceeded ceiling: measured {}, ceiling {}",
        res.write_entries,
        CREATE_STREAM_WITH_REFERENCE_WRITE_ENTRIES_CEILING
    );
}

#[test]
fn withdraw_resource_budget_stays_within_ceiling() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);

    t.set_time(600);
    t.env.cost_estimate().budget().reset_unlimited();

    let withdrawn = t.contract.withdraw(&id);
    assert_eq!(withdrawn, 500);

    let res = t.env.cost_estimate().resources();
    let cpu = t.env.cost_estimate().budget().cpu_instruction_cost();
    let mem = t.env.cost_estimate().budget().memory_bytes_cost();
    let total_reads = res.disk_read_entries + res.memory_read_entries;

    assert!(
        cpu <= WITHDRAW_CPU_CEILING,
        "withdraw CPU budget exceeded ceiling: measured {}, ceiling {}",
        cpu,
        WITHDRAW_CPU_CEILING
    );
    assert!(
        mem <= WITHDRAW_MEM_CEILING,
        "withdraw memory budget exceeded ceiling: measured {}, ceiling {}",
        mem,
        WITHDRAW_MEM_CEILING
    );
    assert!(
        total_reads <= WITHDRAW_READ_ENTRIES_CEILING,
        "withdraw read entries exceeded ceiling: measured {}, ceiling {}",
        total_reads,
        WITHDRAW_READ_ENTRIES_CEILING
    );
    assert!(
        res.write_entries <= WITHDRAW_WRITE_ENTRIES_CEILING,
        "withdraw write entries exceeded ceiling: measured {}, ceiling {}",
        res.write_entries,
        WITHDRAW_WRITE_ENTRIES_CEILING
    );
}

#[test]
fn withdraw_to_resource_budget_stays_within_ceiling() {
    let t_amount = StreamTest::setup(1_000);
    t_amount.set_time(100);
    let id_amount = t_amount.open_default_stream(1_000);
    t_amount.set_time(600);
    t_amount.env.cost_estimate().budget().reset_unlimited();

    let withdrawn_amount = t_amount.contract.withdraw_amount(&id_amount, &500);
    assert_eq!(withdrawn_amount, 500);

    let wa_res = t_amount.env.cost_estimate().resources();
    let wa_cpu = t_amount.env.cost_estimate().budget().cpu_instruction_cost();
    let wa_mem = t_amount.env.cost_estimate().budget().memory_bytes_cost();
    let wa_reads = wa_res.disk_read_entries + wa_res.memory_read_entries;

    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);
    let destination = Address::generate(&t.env);
    t.set_time(600);
    t.env.cost_estimate().budget().reset_unlimited();

    let withdrawn = t.contract.withdraw_to(&id, &destination, &500);
    assert_eq!(withdrawn, 500);

    let res = t.env.cost_estimate().resources();
    let cpu = t.env.cost_estimate().budget().cpu_instruction_cost();
    let mem = t.env.cost_estimate().budget().memory_bytes_cost();
    let total_reads = res.disk_read_entries + res.memory_read_entries;

    assert!(
        cpu <= WITHDRAW_TO_CPU_CEILING,
        "withdraw_to CPU budget exceeded ceiling: measured {}, ceiling {}",
        cpu,
        WITHDRAW_TO_CPU_CEILING
    );
    assert!(
        mem <= WITHDRAW_TO_MEM_CEILING,
        "withdraw_to memory budget exceeded ceiling: measured {}, ceiling {}",
        mem,
        WITHDRAW_TO_MEM_CEILING
    );
    assert!(
        total_reads <= WITHDRAW_TO_READ_ENTRIES_CEILING,
        "withdraw_to read entries exceeded ceiling: measured {}, ceiling {}",
        total_reads,
        WITHDRAW_TO_READ_ENTRIES_CEILING
    );
    assert!(
        res.write_entries <= WITHDRAW_TO_WRITE_ENTRIES_CEILING,
        "withdraw_to write entries exceeded ceiling: measured {}, ceiling {}",
        res.write_entries,
        WITHDRAW_TO_WRITE_ENTRIES_CEILING
    );

    assert!(
        cpu <= wa_cpu + WITHDRAW_TO_CPU_MARGIN,
        "withdraw_to CPU budget ({}) exceeded withdraw_amount ({}) + margin ({})",
        cpu,
        wa_cpu,
        WITHDRAW_TO_CPU_MARGIN
    );
    assert!(
        mem <= wa_mem + WITHDRAW_TO_MEM_MARGIN,
        "withdraw_to memory budget ({}) exceeded withdraw_amount ({}) + margin ({})",
        mem,
        wa_mem,
        WITHDRAW_TO_MEM_MARGIN
    );
    assert!(
        total_reads <= wa_reads,
        "withdraw_to read entries ({}) exceeded withdraw_amount ({})",
        total_reads,
        wa_reads
    );
    assert!(
        res.write_entries <= wa_res.write_entries,
        "withdraw_to write entries ({}) exceeded withdraw_amount ({})",
        res.write_entries,
        wa_res.write_entries
    );
}

#[test]
fn cancel_resource_budget_stays_within_ceiling() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);

    t.set_time(600);
    t.env.cost_estimate().budget().reset_unlimited();

    let refund = t.contract.cancel(&id);
    assert_eq!(refund, 500);

    let res = t.env.cost_estimate().resources();
    let cpu = t.env.cost_estimate().budget().cpu_instruction_cost();
    let mem = t.env.cost_estimate().budget().memory_bytes_cost();
    let total_reads = res.disk_read_entries + res.memory_read_entries;

    assert!(
        cpu <= CANCEL_CPU_CEILING,
        "cancel CPU budget exceeded ceiling: measured {}, ceiling {}",
        cpu,
        CANCEL_CPU_CEILING
    );
    assert!(
        mem <= CANCEL_MEM_CEILING,
        "cancel memory budget exceeded ceiling: measured {}, ceiling {}",
        mem,
        CANCEL_MEM_CEILING
    );
    assert!(
        total_reads <= CANCEL_READ_ENTRIES_CEILING,
        "cancel read entries exceeded ceiling: measured {}, ceiling {}",
        total_reads,
        CANCEL_READ_ENTRIES_CEILING
    );
    assert!(
        res.write_entries <= CANCEL_WRITE_ENTRIES_CEILING,
        "cancel write entries exceeded ceiling: measured {}, ceiling {}",
        res.write_entries,
        CANCEL_WRITE_ENTRIES_CEILING
    );
}

#[test]
fn topup_stream_resource_budget_stays_within_ceiling() {
    let t = StreamTest::setup(2_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);

    t.set_time(600);
    t.env.cost_estimate().budget().reset_unlimited();

    t.contract.topup_stream(&id, &500);

    let res = t.env.cost_estimate().resources();
    let cpu = t.env.cost_estimate().budget().cpu_instruction_cost();
    let mem = t.env.cost_estimate().budget().memory_bytes_cost();
    let total_reads = res.disk_read_entries + res.memory_read_entries;

    assert!(
        cpu <= TOPUP_STREAM_CPU_CEILING,
        "topup_stream CPU budget exceeded ceiling: measured {}, ceiling {}",
        cpu,
        TOPUP_STREAM_CPU_CEILING
    );
    assert!(
        mem <= TOPUP_STREAM_MEM_CEILING,
        "topup_stream memory budget exceeded ceiling: measured {}, ceiling {}",
        mem,
        TOPUP_STREAM_MEM_CEILING
    );
    assert!(
        total_reads <= TOPUP_STREAM_READ_ENTRIES_CEILING,
        "topup_stream read entries exceeded ceiling: measured {}, ceiling {}",
        total_reads,
        TOPUP_STREAM_READ_ENTRIES_CEILING
    );
    assert!(
        res.write_entries <= TOPUP_STREAM_WRITE_ENTRIES_CEILING,
        "topup_stream write entries exceeded ceiling: measured {}, ceiling {}",
        res.write_entries,
        TOPUP_STREAM_WRITE_ENTRIES_CEILING
    );
}

#[test]
fn transfer_recipient_resource_budget_stays_within_ceiling() {
    let t = StreamTest::setup(1_000);
    t.set_time(START);
    let id = t.open_default_stream(1_000);
    let new_recipient = Address::generate(&t.env);
    t.env.cost_estimate().budget().reset_unlimited();

    t.contract.transfer_recipient(&id, &new_recipient);

    let res = t.env.cost_estimate().resources();
    let total_reads = res.disk_read_entries + res.memory_read_entries;
    assert!(
        t.env.cost_estimate().budget().cpu_instruction_cost() <= TRANSFER_RECIPIENT_CPU_CEILING
    );
    assert!(t.env.cost_estimate().budget().memory_bytes_cost() <= TRANSFER_RECIPIENT_MEM_CEILING);
    assert!(total_reads <= TRANSFER_RECIPIENT_READ_ENTRIES_CEILING);
    assert!(res.write_entries <= TRANSFER_RECIPIENT_WRITE_ENTRIES_CEILING);
}

#[test]
fn get_streams_single_id_resource_budget_stays_within_ceiling() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);

    t.env.cost_estimate().budget().reset_unlimited();

    let streams = t.contract.get_streams(&vec![&t.env, id]);
    assert_eq!(streams.len(), 1);

    let res = t.env.cost_estimate().resources();
    let cpu = t.env.cost_estimate().budget().cpu_instruction_cost();
    let mem = t.env.cost_estimate().budget().memory_bytes_cost();
    let total_reads = res.disk_read_entries + res.memory_read_entries;

    assert!(
        cpu <= GET_STREAMS_1_CPU_CEILING,
        "get_streams(1) CPU budget exceeded ceiling: measured {}, ceiling {}",
        cpu,
        GET_STREAMS_1_CPU_CEILING
    );
    assert!(
        mem <= GET_STREAMS_1_MEM_CEILING,
        "get_streams(1) memory budget exceeded ceiling: measured {}, ceiling {}",
        mem,
        GET_STREAMS_1_MEM_CEILING
    );
    assert!(
        total_reads <= GET_STREAMS_1_READ_ENTRIES_CEILING,
        "get_streams(1) read entries exceeded ceiling: measured {}, ceiling {}",
        total_reads,
        GET_STREAMS_1_READ_ENTRIES_CEILING
    );
    assert_eq!(
        res.write_entries, 0,
        "get_streams is read-only and must never write ledger entries"
    );
}

#[test]
fn get_streams_batch_20_ids_resource_budget_stays_within_ceiling() {
    let t = StreamTest::setup(25_000);
    t.set_time(100);

    let mut ids = Vec::new(&t.env);
    for _ in 0..20 {
        ids.push_back(t.open_default_stream(1_000));
    }

    t.env.cost_estimate().budget().reset_unlimited();

    let streams = t.contract.get_streams(&ids);
    assert_eq!(streams.len(), 20);

    let res = t.env.cost_estimate().resources();
    let cpu = t.env.cost_estimate().budget().cpu_instruction_cost();
    let mem = t.env.cost_estimate().budget().memory_bytes_cost();
    let total_reads = res.disk_read_entries + res.memory_read_entries;

    assert!(
        cpu <= GET_STREAMS_20_CPU_CEILING,
        "get_streams(20) CPU budget exceeded ceiling: measured {}, ceiling {}",
        cpu,
        GET_STREAMS_20_CPU_CEILING
    );
    assert!(
        mem <= GET_STREAMS_20_MEM_CEILING,
        "get_streams(20) memory budget exceeded ceiling: measured {}, ceiling {}",
        mem,
        GET_STREAMS_20_MEM_CEILING
    );
    assert!(
        total_reads <= GET_STREAMS_20_READ_ENTRIES_CEILING,
        "get_streams(20) read entries exceeded ceiling: measured {}, ceiling {}",
        total_reads,
        GET_STREAMS_20_READ_ENTRIES_CEILING
    );
    assert_eq!(
        res.write_entries, 0,
        "get_streams is read-only and must never write ledger entries"
    );
}

#[test]
fn withdraw_many_batch_20_resource_budget_stays_within_ceiling() {
    let t = StreamTest::setup(25_000);
    t.set_time(100);

    let mut ids = Vec::new(&t.env);
    for _ in 0..20 {
        ids.push_back(t.open_default_stream(1_000));
    }

    t.set_time(600);
    t.env.cost_estimate().budget().reset_unlimited();

    let amounts = t.contract.withdraw_many(&ids);
    assert_eq!(amounts.len(), 20);
    assert_eq!(amounts.get(0), Some(500));

    let res = t.env.cost_estimate().resources();
    let cpu = t.env.cost_estimate().budget().cpu_instruction_cost();
    let mem = t.env.cost_estimate().budget().memory_bytes_cost();
    let total_reads = res.disk_read_entries + res.memory_read_entries;
    assert!(
        cpu <= WITHDRAW_MANY_20_CPU_CEILING,
        "withdraw_many(20) CPU budget exceeded ceiling: measured {}, ceiling {}",
        cpu,
        WITHDRAW_MANY_20_CPU_CEILING
    );
    assert!(
        mem <= WITHDRAW_MANY_20_MEM_CEILING,
        "withdraw_many(20) memory budget exceeded ceiling: measured {}, ceiling {}",
        mem,
        WITHDRAW_MANY_20_MEM_CEILING
    );
    assert!(
        total_reads <= WITHDRAW_MANY_20_READ_ENTRIES_CEILING,
        "withdraw_many(20) read entries exceeded ceiling: measured {}, ceiling {}",
        total_reads,
        WITHDRAW_MANY_20_READ_ENTRIES_CEILING
    );
    assert!(
        res.write_entries <= WITHDRAW_MANY_20_WRITE_ENTRIES_CEILING,
        "withdraw_many(20) write entries exceeded ceiling: measured {}, ceiling {}",
        res.write_entries,
        WITHDRAW_MANY_20_WRITE_ENTRIES_CEILING
    );
}

#[test]
fn cancel_many_batch_20_resource_budget_stays_within_ceiling() {
    let t = StreamTest::setup(20_000);
    t.set_time(100);

    let mut ids = Vec::new(&t.env);
    for _ in 0..20 {
        ids.push_back(t.open_default_stream(1_000));
    }

    t.set_time(600);
    t.env.cost_estimate().budget().reset_unlimited();

    let refunds = t.contract.cancel_many(&ids);
    assert_eq!(refunds.len(), 20);
    assert_eq!(refunds.get(0), Some(500));
    assert_eq!(refunds.get(19), Some(500));

    let res = t.env.cost_estimate().resources();
    let cpu = t.env.cost_estimate().budget().cpu_instruction_cost();
    let mem = t.env.cost_estimate().budget().memory_bytes_cost();
    let total_reads = res.disk_read_entries + res.memory_read_entries;
    assert!(
        cpu <= CANCEL_MANY_20_CPU_CEILING,
        "cancel_many(20) CPU budget exceeded ceiling: measured {}, ceiling {}",
        cpu,
        CANCEL_MANY_20_CPU_CEILING
    );
    assert!(
        mem <= CANCEL_MANY_20_MEM_CEILING,
        "cancel_many(20) memory budget exceeded ceiling: measured {}, ceiling {}",
        mem,
        CANCEL_MANY_20_MEM_CEILING
    );
    assert!(
        total_reads <= CANCEL_MANY_20_READ_ENTRIES_CEILING,
        "cancel_many(20) read entries exceeded ceiling: measured {}, ceiling {}",
        total_reads,
        CANCEL_MANY_20_READ_ENTRIES_CEILING
    );
    assert!(
        res.write_entries <= CANCEL_MANY_20_WRITE_ENTRIES_CEILING,
        "cancel_many(20) write entries exceeded ceiling: measured {}, ceiling {}",
        res.write_entries,
        CANCEL_MANY_20_WRITE_ENTRIES_CEILING
    );
}

#[test]
fn cancel_preview_resource_budget_stays_within_ceiling() {
    let t = StreamTest::setup(1_000);
    t.set_time(100);
    let id = t.open_default_stream(1_000);

    t.set_time(600);
    t.env.cost_estimate().budget().reset_unlimited();

    let settlement = t.contract.cancel_preview(&id, &600);
    assert_eq!(settlement.recipient_remaining, 500);
    assert_eq!(settlement.refund, 500);

    let res = t.env.cost_estimate().resources();
    let cpu = t.env.cost_estimate().budget().cpu_instruction_cost();
    let mem = t.env.cost_estimate().budget().memory_bytes_cost();
    let total_reads = res.disk_read_entries + res.memory_read_entries;

    assert!(
        cpu <= CANCEL_PREVIEW_CPU_CEILING,
        "cancel_preview CPU budget exceeded ceiling: measured {}, ceiling {}",
        cpu,
        CANCEL_PREVIEW_CPU_CEILING
    );
    assert!(
        mem <= CANCEL_PREVIEW_MEM_CEILING,
        "cancel_preview memory budget exceeded ceiling: measured {}, ceiling {}",
        mem,
        CANCEL_PREVIEW_MEM_CEILING
    );
    assert!(
        total_reads <= CANCEL_PREVIEW_READ_ENTRIES_CEILING,
        "cancel_preview read entries exceeded ceiling: measured {}, ceiling {}",
        total_reads,
        CANCEL_PREVIEW_READ_ENTRIES_CEILING
    );
    assert_eq!(
        res.write_entries, 0,
        "cancel_preview is read-only and must never write ledger entries"
    );
}

#[test]
fn withdrawable_many_batch_20_resource_budget_stays_within_ceiling() {
    let t = StreamTest::setup(25_000);
    t.set_time(100);

    let mut ids = Vec::new(&t.env);
    for _ in 0..20 {
        ids.push_back(t.open_default_stream(1_000));
    }

    t.set_time(600);
    t.env.cost_estimate().budget().reset_unlimited();

    let amounts = t.contract.withdrawable_many(&ids);
    assert_eq!(amounts.len(), 20);
    assert_eq!(amounts.get(0), Some(500));

    let res = t.env.cost_estimate().resources();
    let cpu = t.env.cost_estimate().budget().cpu_instruction_cost();
    let mem = t.env.cost_estimate().budget().memory_bytes_cost();
    let total_reads = res.disk_read_entries + res.memory_read_entries;

    assert!(
        cpu <= WITHDRAWABLE_MANY_20_CPU_CEILING,
        "withdrawable_many(20) CPU budget exceeded ceiling: measured {}, ceiling {}",
        cpu,
        WITHDRAWABLE_MANY_20_CPU_CEILING
    );
    assert!(
        mem <= WITHDRAWABLE_MANY_20_MEM_CEILING,
        "withdrawable_many(20) memory budget exceeded ceiling: measured {}, ceiling {}",
        mem,
        WITHDRAWABLE_MANY_20_MEM_CEILING
    );
    assert!(
        total_reads <= WITHDRAWABLE_MANY_20_READ_ENTRIES_CEILING,
        "withdrawable_many(20) read entries exceeded ceiling: measured {}, ceiling {}",
        total_reads,
        WITHDRAWABLE_MANY_20_READ_ENTRIES_CEILING
    );
    assert_eq!(
        res.write_entries, 0,
        "withdrawable_many is read-only and must never write ledger entries"
    );
}

const README: &str = include_str!("../../../../README.md");

/// The README resource table against the ceilings in this module.
///
/// Rows marked `≤` state the ceiling itself and must equal it. Rows marked `~`
/// state a measured figure and must stay within the ceiling.
#[test]
fn readme_resource_table_matches_the_budget_ceilings() {
    // (README entry point, CPU, memory, read entries, write entries)
    let ceilings: &[(&str, u64, u64, u32, Option<u32>)] = &[
        (
            "create_stream",
            CREATE_STREAM_CPU_CEILING,
            CREATE_STREAM_MEM_CEILING,
            CREATE_STREAM_READ_ENTRIES_CEILING,
            Some(CREATE_STREAM_WRITE_ENTRIES_CEILING),
        ),
        (
            "create_streams (20 entries)",
            CREATE_STREAMS_20_CPU_CEILING,
            CREATE_STREAMS_20_MEM_CEILING,
            CREATE_STREAMS_20_READ_ENTRIES_CEILING,
            Some(CREATE_STREAMS_20_WRITE_ENTRIES_CEILING),
        ),
        (
            "withdraw",
            WITHDRAW_CPU_CEILING,
            WITHDRAW_MEM_CEILING,
            WITHDRAW_READ_ENTRIES_CEILING,
            Some(WITHDRAW_WRITE_ENTRIES_CEILING),
        ),
        (
            "withdraw_many (20 ids)",
            WITHDRAW_MANY_20_CPU_CEILING,
            WITHDRAW_MANY_20_MEM_CEILING,
            WITHDRAW_MANY_20_READ_ENTRIES_CEILING,
            Some(WITHDRAW_MANY_20_WRITE_ENTRIES_CEILING),
        ),
        (
            "cancel",
            CANCEL_CPU_CEILING,
            CANCEL_MEM_CEILING,
            CANCEL_READ_ENTRIES_CEILING,
            Some(CANCEL_WRITE_ENTRIES_CEILING),
        ),
        (
            "topup_stream",
            TOPUP_STREAM_CPU_CEILING,
            TOPUP_STREAM_MEM_CEILING,
            TOPUP_STREAM_READ_ENTRIES_CEILING,
            Some(TOPUP_STREAM_WRITE_ENTRIES_CEILING),
        ),
        (
            "transfer_recipient",
            TRANSFER_RECIPIENT_CPU_CEILING,
            TRANSFER_RECIPIENT_MEM_CEILING,
            TRANSFER_RECIPIENT_READ_ENTRIES_CEILING,
            Some(TRANSFER_RECIPIENT_WRITE_ENTRIES_CEILING),
        ),
        (
            "get_streams (1 id)",
            GET_STREAMS_1_CPU_CEILING,
            GET_STREAMS_1_MEM_CEILING,
            GET_STREAMS_1_READ_ENTRIES_CEILING,
            None,
        ),
        (
            "get_streams (20 ids)",
            GET_STREAMS_20_CPU_CEILING,
            GET_STREAMS_20_MEM_CEILING,
            GET_STREAMS_20_READ_ENTRIES_CEILING,
            None,
        ),
        (
            "cancel_preview",
            CANCEL_PREVIEW_CPU_CEILING,
            CANCEL_PREVIEW_MEM_CEILING,
            CANCEL_PREVIEW_READ_ENTRIES_CEILING,
            None,
        ),
        (
            "withdrawable_many (20 ids)",
            WITHDRAWABLE_MANY_20_CPU_CEILING,
            WITHDRAWABLE_MANY_20_MEM_CEILING,
            WITHDRAWABLE_MANY_20_READ_ENTRIES_CEILING,
            None,
        ),
        (
            "withdraw_to",
            WITHDRAW_TO_CPU_CEILING,
            WITHDRAW_TO_MEM_CEILING,
            WITHDRAW_TO_READ_ENTRIES_CEILING,
            Some(WITHDRAW_TO_WRITE_ENTRIES_CEILING),
        ),
        (
            "vested_at (single)",
            SINGLE_VIEW_CPU_CEILING,
            SINGLE_VIEW_MEM_CEILING,
            SINGLE_VIEW_READ_ENTRIES_CEILING,
            None,
        ),
        (
            "rate_per_second (single)",
            SINGLE_VIEW_CPU_CEILING,
            SINGLE_VIEW_MEM_CEILING,
            SINGLE_VIEW_READ_ENTRIES_CEILING,
            None,
        ),
        (
            "remaining_time (single)",
            SINGLE_VIEW_CPU_CEILING,
            SINGLE_VIEW_MEM_CEILING,
            SINGLE_VIEW_READ_ENTRIES_CEILING,
            None,
        ),
    ];

    // Parse a cell such as `~329,231`, `≤250,000` or `0*` into (is ceiling, value).
    fn figure(cell: &str) -> (bool, u64) {
        let is_ceiling = cell.starts_with('≤');
        let digits: std::string::String = cell.chars().filter(char::is_ascii_digit).collect();
        (
            is_ceiling,
            digits.parse().expect("README figure must be a number"),
        )
    }

    let heading = README
        .lines()
        .position(|line| line == "### Measured resource usage")
        .expect("README must contain '### Measured resource usage'");
    let rows: std::vec::Vec<std::vec::Vec<&str>> = README
        .lines()
        .skip(heading)
        .skip_while(|line| !line.starts_with("| Entry point"))
        .skip(2)
        .take_while(|line| line.starts_with('|'))
        .map(|line| line.split('|').map(str::trim).collect())
        .collect();

    for &(name, cpu, mem, reads, writes) in ceilings {
        let row = rows
            .iter()
            .find(|cells| cells[1].replace('`', "") == name)
            .unwrap_or_else(|| panic!("README resource table has no row for `{name}`"));

        let checks: [(&str, &str, u64); 3] = [
            ("CPU instructions", row[2], cpu),
            ("memory", row[3], mem),
            ("read entries", row[4], u64::from(reads)),
        ];
        for (label, cell, ceiling) in checks {
            let (is_ceiling, value) = figure(cell);
            if is_ceiling {
                assert_eq!(
                    value, ceiling,
                    "README {label} ceiling for `{name}` drifted from budget.rs"
                );
            } else {
                assert!(
                    value <= ceiling,
                    "README {label} for `{name}` ({value}) exceeds the budget.rs ceiling {ceiling}"
                );
            }
        }
        if let Some(ceiling) = writes {
            let (is_ceiling, value) = figure(row[5]);
            let ceiling = u64::from(ceiling);
            if is_ceiling {
                assert_eq!(
                    value, ceiling,
                    "README write-entry ceiling for `{name}` drifted from budget.rs"
                );
            } else {
                assert!(value <= ceiling, "README write entries for `{name}` ({value}) exceed the budget.rs ceiling {ceiling}");
            }
        }
    }
}
