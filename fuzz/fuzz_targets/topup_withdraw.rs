#![no_main]

use libfuzzer_sys::fuzz_target;
use tricklepay_stream::vesting::{vested_amount, withdrawable_amount};

const MAX_AMOUNT: i128 = i64::MAX as i128;

// Header: total_amount (16 bytes), start_time (8), duration (8), cliff offset (8).
const HEADER: usize = 40;
// Each step: kind (1), time advance (8), amount (16).
const STEP: usize = 25;

fuzz_target!(|data: &[u8]| {
    if data.len() < HEADER {
        return;
    }

    let raw_total = i128::from_le_bytes(data[0..16].try_into().unwrap());
    let raw_start = u64::from_le_bytes(data[16..24].try_into().unwrap());
    let raw_duration = u64::from_le_bytes(data[24..32].try_into().unwrap());
    let raw_cliff = u64::from_le_bytes(data[32..40].try_into().unwrap());

    // Same restrictions as create_stream: 0 < total <= MAX_AMOUNT,
    // start < end, start <= cliff <= end. Times stay small enough that the
    // clock can keep advancing without overflow.
    let mut total = (raw_total.unsigned_abs() % MAX_AMOUNT as u128) as i128 + 1;
    let start = raw_start % (1 << 40);
    let duration = raw_duration % (1 << 40) + 1;
    let end = start + duration;
    let cliff = start + raw_cliff % (duration + 1);

    let mut now = start;
    let mut withdrawn: i128 = 0;
    let mut last_vested: i128 = 0;

    for step in data[HEADER..].chunks_exact(STEP) {
        now =
            now.saturating_add(u64::from_le_bytes(step[1..9].try_into().unwrap()) % (duration + 1));
        let raw_amount = i128::from_le_bytes(step[9..25].try_into().unwrap());

        if step[0] % 2 == 0 {
            // Top-up: rejected by the contract at or after end_time and above
            // MAX_AMOUNT, so the model skips those.
            let added = (raw_amount.unsigned_abs() % MAX_AMOUNT as u128) as i128 + 1;
            if now < end && total + added <= MAX_AMOUNT {
                total += added;
            }
        } else {
            // Withdrawal of any amount up to the withdrawable balance.
            let vested = vested_amount(total, start, end, cliff, now);
            let available = withdrawable_amount(vested, withdrawn);
            if available > 0 {
                withdrawn += (raw_amount.unsigned_abs() % available as u128) as i128 + 1;
            }
        }

        let vested = vested_amount(total, start, end, cliff, now);
        assert!(vested >= 0, "vested went negative: {vested}");
        assert!(vested <= total, "vested {vested} exceeds total {total}");
        assert!(
            withdrawn <= vested,
            "withdrawn {withdrawn} exceeds vested {vested}"
        );
        assert!(
            vested >= last_vested,
            "vested went backwards: {last_vested} -> {vested}"
        );
        assert!(withdrawable_amount(vested, withdrawn) >= 0);
        last_vested = vested;
    }
});
