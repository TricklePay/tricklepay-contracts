#![cfg(test)]

//! Golden tests for the stored encoding of `Stream` and `StreamInput`.
//!
//! Entries already written to the ledger by a released contract are decoded
//! with the current type. Adding, removing, renaming or reordering a field
//! changes the encoding and makes those entries unreadable, so the encoding is
//! pinned here byte for byte. The expected bytes are assembled from the XDR
//! layout of `ScVal` (a map with symbol keys in sorted order), independently
//! of the SDK's own encoder.

use soroban_sdk::{
    xdr::{self, ToXdr},
    Address, Bytes, Env, TryFromVal,
};

use crate::{Stream, StreamInput};

const UPDATE_HINT: &str = "The stored encoding of this type changed. Entries already on the \
ledger would no longer decode. If the change is intentional it needs a \
migration for existing entries; only then update the expected bytes in \
tests/golden_encoding.rs.";

fn pad(out: &mut std::vec::Vec<u8>) {
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

fn symbol(out: &mut std::vec::Vec<u8>, name: &str) {
    out.extend_from_slice(&15u32.to_be_bytes());
    out.extend_from_slice(&(name.len() as u32).to_be_bytes());
    out.extend_from_slice(name.as_bytes());
    pad(out);
}

fn boolean(out: &mut std::vec::Vec<u8>, value: bool) {
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&u32::from(value).to_be_bytes());
}

fn uint64(out: &mut std::vec::Vec<u8>, value: u64) {
    out.extend_from_slice(&5u32.to_be_bytes());
    out.extend_from_slice(&value.to_be_bytes());
}

fn int128(out: &mut std::vec::Vec<u8>, value: i128) {
    out.extend_from_slice(&10u32.to_be_bytes());
    out.extend_from_slice(&((value >> 64) as i64).to_be_bytes());
    out.extend_from_slice(&(value as u64).to_be_bytes());
}

fn bytes(out: &mut std::vec::Vec<u8>, value: &[u8]) {
    out.extend_from_slice(&13u32.to_be_bytes());
    out.extend_from_slice(&(value.len() as u32).to_be_bytes());
    out.extend_from_slice(value);
    pad(out);
}

/// A contract address whose 32 hash bytes are all `fill`.
fn contract_address(out: &mut std::vec::Vec<u8>, fill: u8) {
    out.extend_from_slice(&18u32.to_be_bytes());
    out.extend_from_slice(&1u32.to_be_bytes());
    out.extend_from_slice(&[fill; 32]);
}

fn map_header(out: &mut std::vec::Vec<u8>, entries: u32) {
    out.extend_from_slice(&17u32.to_be_bytes());
    out.extend_from_slice(&1u32.to_be_bytes());
    out.extend_from_slice(&entries.to_be_bytes());
}

fn address(env: &Env, fill: u8) -> Address {
    Address::try_from_val(
        env,
        &xdr::ScAddress::Contract(xdr::ContractId(xdr::Hash([fill; 32]))),
    )
    .unwrap()
}

fn encoded<T: soroban_sdk::IntoVal<Env, soroban_sdk::Val>>(
    env: &Env,
    value: T,
) -> std::vec::Vec<u8> {
    value.to_xdr(env).iter().collect()
}

#[test]
fn stream_encoding_matches_the_golden_bytes() {
    let env = Env::default();
    let stream = Stream {
        sender: address(&env, 1),
        recipient: address(&env, 2),
        token: address(&env, 3),
        total_amount: 1_000,
        withdrawn: 250,
        start_time: 100,
        end_time: 1_100,
        cliff_time: 400,
        cancelled: false,
        created_at: 90,
        reference: Bytes::from_slice(&env, b"INV-1"),
    };

    // Map keys in sorted order, as the SDK stores them.
    let mut expected = std::vec::Vec::new();
    map_header(&mut expected, 11);
    symbol(&mut expected, "cancelled");
    boolean(&mut expected, false);
    symbol(&mut expected, "cliff_time");
    uint64(&mut expected, 400);
    symbol(&mut expected, "created_at");
    uint64(&mut expected, 90);
    symbol(&mut expected, "end_time");
    uint64(&mut expected, 1_100);
    symbol(&mut expected, "recipient");
    contract_address(&mut expected, 2);
    symbol(&mut expected, "reference");
    bytes(&mut expected, b"INV-1");
    symbol(&mut expected, "sender");
    contract_address(&mut expected, 1);
    symbol(&mut expected, "start_time");
    uint64(&mut expected, 100);
    symbol(&mut expected, "token");
    contract_address(&mut expected, 3);
    symbol(&mut expected, "total_amount");
    int128(&mut expected, 1_000);
    symbol(&mut expected, "withdrawn");
    int128(&mut expected, 250);

    assert_eq!(encoded(&env, stream.clone()), expected, "{UPDATE_HINT}");
}

#[test]
fn stream_input_encoding_matches_the_golden_bytes() {
    let env = Env::default();
    let input = StreamInput {
        recipient: address(&env, 2),
        total_amount: 1_000,
        start_time: 100,
        end_time: 1_100,
        cliff_time: 400,
        reference: Bytes::from_slice(&env, b"INV-1"),
    };

    let mut expected = std::vec::Vec::new();
    map_header(&mut expected, 6);
    symbol(&mut expected, "cliff_time");
    uint64(&mut expected, 400);
    symbol(&mut expected, "end_time");
    uint64(&mut expected, 1_100);
    symbol(&mut expected, "recipient");
    contract_address(&mut expected, 2);
    symbol(&mut expected, "reference");
    bytes(&mut expected, b"INV-1");
    symbol(&mut expected, "start_time");
    uint64(&mut expected, 100);
    symbol(&mut expected, "total_amount");
    int128(&mut expected, 1_000);

    assert_eq!(encoded(&env, input.clone()), expected, "{UPDATE_HINT}");
}
