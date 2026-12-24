#![no_main]

use libfuzzer_sys::fuzz_target;
use tricklepay_stream::vesting::{settlement, vested_amount};

const MAX_AMOUNT: i128 = i64::MAX as i128;

// Same input layout as `topup_withdraw`, so both targets share one seed corpus.
// Header: total_amount (16 bytes), start_time (8), duration (8), cliff offset (8).
const HEADER: usize = 40;
// Each step: kind (1), time advance (8), amount (16).
const STEP: usize = 25;

/// The stored fields that `cancel_preview` reads and `cancel` rewrites.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Model {
    total: i128,
    start: u64,
    end: u64,
    cliff: u64,
    withdrawn: i128,
    cancelled: bool,
}

/// Mirrors `cancel_preview`: reads the model and never writes it.
fn preview(m: &Model, at: u64) -> Option<(i128, i128)> {
    if m.cancelled || at >= m.end {
        return None;
    }
    let vested = vested_amount(m.total, m.start, m.end, m.cliff, at);
    let s = settlement(m.total, vested, m.withdrawn);
    Some((s.refund, s.recipient_remaining))
}

/// Mirrors `cancel`: settles at `now`, then freezes the stream.
fn cancel(m: &mut Model, now: u64) -> Option<(i128, i128)> {
    if m.cancelled || now >= m.end {
        return None;
    }
    let vested = vested_amount(m.total, m.start, m.end, m.cliff, now);
    let s = settlement(m.total, vested, m.withdrawn);
    m.total = vested;
    m.start = m.start.min(now);
    m.cliff = m.cliff.min(now);
    m.end = now;
    m.cancelled = true;
    Some((s.refund, s.recipient_remaining))
}

fuzz_target!(|data: &[u8]| {
    if data.len() < HEADER {
        return;
    }

    let raw_total = i128::from_le_bytes(data[0..16].try_into().unwrap());
    let raw_start = u64::from_le_bytes(data[16..24].try_into().unwrap());
    let raw_duration = u64::from_le_bytes(data[24..32].try_into().unwrap());
    let raw_cliff = u64::from_le_bytes(data[32..40].try_into().unwrap());

    let total = (raw_total.unsigned_abs() % MAX_AMOUNT as u128) as i128 + 1;
    let start = raw_start % (1 << 40);
    let duration = raw_duration % (1 << 40) + 1;
    let end = start + duration;
    let cliff = start + raw_cliff % (duration + 1);

    let mut m = Model {
        total,
        start,
        end,
        cliff,
        withdrawn: 0,
        cancelled: false,
    };
    let mut now = start;

    for step in data[HEADER..].chunks_exact(STEP) {
        now =
            now.saturating_add(u64::from_le_bytes(step[1..9].try_into().unwrap()) % (duration + 1));
        let raw_amount = i128::from_le_bytes(step[9..25].try_into().unwrap());

        if step[0] % 2 == 0 {
            let added = (raw_amount.unsigned_abs() % MAX_AMOUNT as u128) as i128 + 1;
            if now < m.end && m.total + added <= MAX_AMOUNT {
                m.total += added;
            }
        } else {
            let vested = vested_amount(m.total, m.start, m.end, m.cliff, now);
            let available = vested - m.withdrawn;
            if available > 0 {
                m.withdrawn += (raw_amount.unsigned_abs() % available as u128) as i128 + 1;
            }
        }
    }

    // The preview must write nothing.
    let before = m.clone();
    let previewed = preview(&m, now);
    assert_eq!(m, before, "cancel_preview changed the stored stream");

    // The preview and the real cancel must agree at the same timestamp.
    let original_total = m.total;
    let withdrawn = m.withdrawn;
    let cancelled = cancel(&mut m, now);
    assert_eq!(previewed, cancelled, "preview and cancel disagree");

    if let Some((refund, remaining)) = cancelled {
        assert!(refund >= 0 && remaining >= 0);
        assert_eq!(refund + remaining + withdrawn, original_total);
    }
});
