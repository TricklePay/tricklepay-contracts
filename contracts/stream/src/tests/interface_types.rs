#![cfg(test)]

//! The signatures in `docs/interface.txt` against the spec the contract
//! macros generate, including argument names and every type.

use std::collections::BTreeMap;
use std::string::{String, ToString};
use std::vec::Vec;

use soroban_sdk::xdr::{Limits, ReadXdr, ScSpecEntry, ScSpecTypeDef};

use crate::contract::StreamContract;

const INTERFACE_SNAPSHOT: &str = include_str!("../../../../docs/interface.txt");

fn render(ty: &ScSpecTypeDef) -> String {
    match ty {
        ScSpecTypeDef::Bool => "bool".to_string(),
        ScSpecTypeDef::Void => "()".to_string(),
        ScSpecTypeDef::U32 => "u32".to_string(),
        ScSpecTypeDef::I32 => "i32".to_string(),
        ScSpecTypeDef::U64 => "u64".to_string(),
        ScSpecTypeDef::I64 => "i64".to_string(),
        ScSpecTypeDef::I128 => "i128".to_string(),
        ScSpecTypeDef::Address => "soroban_sdk::Address".to_string(),
        ScSpecTypeDef::Bytes => "soroban_sdk::Bytes".to_string(),
        ScSpecTypeDef::Vec(inner) => {
            std::format!("soroban_sdk::Vec<{}>", render(&inner.element_type))
        }
        ScSpecTypeDef::Option(inner) => std::format!("Option<{}>", render(&inner.value_type)),
        ScSpecTypeDef::Result(inner) => std::format!(
            "Result<{},{}>",
            render(&inner.ok_type),
            render(&inner.error_type)
        ),
        ScSpecTypeDef::Udt(udt) => udt.name.to_utf8_string_lossy(),
        other => panic!("interface test cannot render spec type {other:?}"),
    }
}

/// Signatures from the generated spec: `name(arg:type,...)->ret`, `env` omitted.
fn spec_signature(xdr_bytes: &[u8]) -> (String, String) {
    let entry = ScSpecEntry::from_xdr(xdr_bytes, Limits::none()).unwrap();
    let ScSpecEntry::FunctionV0(function) = entry else {
        panic!("spec entry is not a function");
    };
    let name = function.name.0.to_utf8_string_lossy();
    let args: Vec<String> = function
        .inputs
        .iter()
        .map(|input| {
            std::format!(
                "{}:{}",
                input.name.to_utf8_string_lossy(),
                render(&input.type_)
            )
        })
        .collect();
    let ret = function
        .outputs
        .iter()
        .next()
        .map(render)
        .unwrap_or_else(|| "()".to_string());
    (
        name.clone(),
        std::format!("{name}({})->{ret}", args.join(",")),
    )
}

fn without_spaces(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Signatures from `docs/interface.txt`: `name(arg:type,...)->ret`, `env` omitted.
fn snapshot_signatures() -> BTreeMap<String, String> {
    let start = INTERFACE_SNAPSHOT
        .find("pub trait Contract {")
        .expect("docs/interface.txt must contain the Contract trait");
    let body = &INTERFACE_SNAPSHOT[start..];
    let body = &body[..body.find("\n}").expect("the Contract trait must end")];

    let mut signatures = BTreeMap::new();
    for statement in body.split(';') {
        let Some(at) = statement.find("fn ") else {
            continue;
        };
        let declaration = &statement[at + 3..];
        let open = declaration.find('(').unwrap();
        let name = declaration[..open].trim().to_string();

        let mut depth = 0;
        let mut close = open;
        for (offset, c) in declaration[open..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        close = open + offset;
                        break;
                    }
                }
                _ => {}
            }
        }

        let mut args: Vec<String> = Vec::new();
        let mut current = String::new();
        let mut angle = 0;
        for c in declaration[open + 1..close].chars() {
            match c {
                '<' => angle += 1,
                '>' => angle -= 1,
                _ => {}
            }
            if c == ',' && angle == 0 {
                args.push(core::mem::take(&mut current));
            } else {
                current.push(c);
            }
        }
        args.push(current);
        let args: Vec<String> = args
            .iter()
            .map(|arg| without_spaces(arg))
            .filter(|arg| !arg.is_empty() && !arg.starts_with("env:"))
            .collect();

        let ret = declaration[close + 1..].trim();
        let ret = match ret.strip_prefix("->") {
            Some(ty) => without_spaces(ty),
            None => "()".to_string(),
        };
        signatures.insert(
            name.clone(),
            std::format!("{name}({})->{ret}", args.join(",")),
        );
    }
    signatures
}

#[test]
fn interface_snapshot_signatures_match_the_generated_spec() {
    let specs: [Vec<u8>; 26] = [
        StreamContract::spec_xdr_cancel().to_vec(),
        StreamContract::spec_xdr_cancel_preview().to_vec(),
        StreamContract::spec_xdr_create_stream().to_vec(),
        StreamContract::spec_xdr_create_stream_with_reference().to_vec(),
        StreamContract::spec_xdr_cancel_many().to_vec(),
        StreamContract::spec_xdr_create_streams().to_vec(),
        StreamContract::spec_xdr_get_stream().to_vec(),
        StreamContract::spec_xdr_get_streams().to_vec(),
        StreamContract::spec_xdr_locked().to_vec(),
        StreamContract::spec_xdr_max_amount().to_vec(),
        StreamContract::spec_xdr_progress().to_vec(),
        StreamContract::spec_xdr_rate_per_second().to_vec(),
        StreamContract::spec_xdr_remaining_time().to_vec(),
        StreamContract::spec_xdr_status().to_vec(),
        StreamContract::spec_xdr_stream_count().to_vec(),
        StreamContract::spec_xdr_stream_exists().to_vec(),
        StreamContract::spec_xdr_topup_stream().to_vec(),
        StreamContract::spec_xdr_transfer_recipient().to_vec(),
        StreamContract::spec_xdr_vested().to_vec(),
        StreamContract::spec_xdr_vested_at().to_vec(),
        StreamContract::spec_xdr_withdraw().to_vec(),
        StreamContract::spec_xdr_withdraw_amount().to_vec(),
        StreamContract::spec_xdr_withdraw_many().to_vec(),
        StreamContract::spec_xdr_withdraw_to().to_vec(),
        StreamContract::spec_xdr_withdrawable().to_vec(),
        StreamContract::spec_xdr_withdrawable_many().to_vec(),
    ];
    let generated: BTreeMap<String, String> =
        specs.iter().map(|bytes| spec_signature(bytes)).collect();
    let snapshot = snapshot_signatures();

    for (name, expected) in &generated {
        let Some(actual) = snapshot.get(name) else {
            panic!("docs/interface.txt is missing `{name}`; run 'make snapshot' to update");
        };
        assert_eq!(
            actual, expected,
            "docs/interface.txt differs from the generated spec for `{name}`:\n  snapshot: {actual}\n  spec:     {expected}\nrun 'make snapshot' to update"
        );
    }
    for name in snapshot.keys() {
        assert!(
            generated.contains_key(name),
            "docs/interface.txt lists `{name}`, which the contract does not export"
        );
    }
}
