#![cfg(test)]

//! Golden tests for the encoded topics and data of every event.
//!
//! Indexers decode event data by position and name, so a renamed or reordered
//! field changes what they read even when the values pass through the SDK
//! unchanged. The expected bytes are assembled from the XDR layout of `ScVal`
//! (event data is a map with symbol keys in sorted order) independently of the
//! SDK encoder.

use soroban_sdk::{
    xdr::{self, WriteXdr},
    Address, Bytes, Env, Event, TryFromVal,
};

use crate::events::{Cancelled, Created, RecipientTransferred, ToppedUp, Withdrawn};

type Raw = std::vec::Vec<u8>;

const INDEXER_NOTE: &str = "Indexers decode these events by position and name; see \
docs/INTEGRATOR_OPERATIONS.md (Indexer Consistency Requirements) and \
docs/ADR_STREAM_ID_EVENT_TOPIC.md before changing an event. Update the \
expected bytes in tests/golden_events.rs only together with that change.";

fn pad(out: &mut Raw) {
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

fn symbol(name: &str) -> Raw {
    let mut out = Raw::new();
    out.extend_from_slice(&15u32.to_be_bytes());
    out.extend_from_slice(&(name.len() as u32).to_be_bytes());
    out.extend_from_slice(name.as_bytes());
    pad(&mut out);
    out
}

fn uint64(value: u64) -> Raw {
    let mut out = Raw::new();
    out.extend_from_slice(&5u32.to_be_bytes());
    out.extend_from_slice(&value.to_be_bytes());
    out
}

fn int128(value: i128) -> Raw {
    let mut out = Raw::new();
    out.extend_from_slice(&10u32.to_be_bytes());
    out.extend_from_slice(&((value >> 64) as i64).to_be_bytes());
    out.extend_from_slice(&(value as u64).to_be_bytes());
    out
}

fn bytes(value: &[u8]) -> Raw {
    let mut out = Raw::new();
    out.extend_from_slice(&13u32.to_be_bytes());
    out.extend_from_slice(&(value.len() as u32).to_be_bytes());
    out.extend_from_slice(value);
    pad(&mut out);
    out
}

/// A contract address whose 32 hash bytes are all `fill`.
fn contract(fill: u8) -> Raw {
    let mut out = Raw::new();
    out.extend_from_slice(&18u32.to_be_bytes());
    out.extend_from_slice(&1u32.to_be_bytes());
    out.extend_from_slice(&[fill; 32]);
    out
}

/// A map of `(key, encoded value)` pairs, keys already in sorted order.
fn map(entries: &[(&str, Raw)]) -> Raw {
    let mut out = Raw::new();
    out.extend_from_slice(&17u32.to_be_bytes());
    out.extend_from_slice(&1u32.to_be_bytes());
    out.extend_from_slice(&(entries.len() as u32).to_be_bytes());
    for (key, value) in entries {
        out.extend_from_slice(&symbol(key));
        out.extend_from_slice(value);
    }
    out
}

fn address(env: &Env, fill: u8) -> Address {
    Address::try_from_val(
        env,
        &xdr::ScAddress::Contract(xdr::ContractId(xdr::Hash([fill; 32]))),
    )
    .unwrap()
}

/// The encoded topics and data of a published event.
fn encode(event: &xdr::ContractEvent) -> (std::vec::Vec<Raw>, Raw) {
    let xdr::ContractEventBody::V0(body) = &event.body;
    let topics = body
        .topics
        .iter()
        .map(|topic| topic.to_xdr(xdr::Limits::none()).unwrap())
        .collect();
    (topics, body.data.to_xdr(xdr::Limits::none()).unwrap())
}

fn assert_golden(event: &xdr::ContractEvent, topics: &[Raw], data: Raw) {
    let (actual_topics, actual_data) = encode(event);
    assert_eq!(actual_topics, topics, "topics changed. {INDEXER_NOTE}");
    assert_eq!(actual_data, data, "data changed. {INDEXER_NOTE}");
}

#[test]
fn created_event_matches_the_golden_bytes() {
    let env = Env::default();
    let event = Created {
        sender: address(&env, 1),
        recipient: address(&env, 2),
        id: 0,
        token: address(&env, 3),
        total_amount: 1_000,
        start_time: 100,
        end_time: 1_100,
        cliff_time: 400,
        created_at: 90,
        reference: Bytes::from_slice(&env, b"INV-1"),
    }
    .to_xdr(&env, &address(&env, 9));

    assert_golden(
        &event,
        &[symbol("created"), contract(1), contract(2)],
        map(&[
            ("cliff_time", uint64(400)),
            ("created_at", uint64(90)),
            ("end_time", uint64(1_100)),
            ("id", uint64(0)),
            ("reference", bytes(b"INV-1")),
            ("start_time", uint64(100)),
            ("token", contract(3)),
            ("total_amount", int128(1_000)),
        ]),
    );
}

#[test]
fn recipient_transferred_event_matches_the_golden_bytes() {
    let env = Env::default();
    let event = RecipientTransferred {
        old_recipient: address(&env, 1),
        new_recipient: address(&env, 2),
        stream_id: 7,
    }
    .to_xdr(&env, &address(&env, 9));

    assert_golden(
        &event,
        &[symbol("recipient_transferred"), contract(1), contract(2)],
        map(&[("stream_id", uint64(7))]),
    );
}

#[test]
fn withdrawn_event_matches_the_golden_bytes() {
    let env = Env::default();
    let event = Withdrawn {
        recipient: address(&env, 2),
        id: 0,
        amount: 500,
        destination: address(&env, 4),
    }
    .to_xdr(&env, &address(&env, 9));

    assert_golden(
        &event,
        &[symbol("withdrawn"), contract(2)],
        map(&[
            ("amount", int128(500)),
            ("destination", contract(4)),
            ("id", uint64(0)),
        ]),
    );
}

#[test]
fn cancelled_event_matches_the_golden_bytes() {
    let env = Env::default();
    let event = Cancelled {
        sender: address(&env, 1),
        id: 0,
        recipient_amount: 100,
        sender_refund: 400,
    }
    .to_xdr(&env, &address(&env, 9));

    assert_golden(
        &event,
        &[symbol("cancelled"), contract(1)],
        map(&[
            ("id", uint64(0)),
            ("recipient_amount", int128(100)),
            ("sender_refund", int128(400)),
        ]),
    );
}

#[test]
fn topped_up_event_matches_the_golden_bytes() {
    let env = Env::default();
    let event = ToppedUp {
        sender: address(&env, 1),
        stream_id: 3,
        added_amount: 500,
        new_total_amount: 1_500,
        new_end_time: 1_100,
    }
    .to_xdr(&env, &address(&env, 9));

    assert_golden(
        &event,
        &[symbol("topped_up"), contract(1)],
        map(&[
            ("added_amount", int128(500)),
            ("new_end_time", uint64(1_100)),
            ("new_total_amount", int128(1_500)),
            ("stream_id", uint64(3)),
        ]),
    );
}
