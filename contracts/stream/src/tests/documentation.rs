#![cfg(test)]

use crate::StreamError;
use std::string::{String, ToString};

const STORAGE_DOC: &str = include_str!("../storage.rs");

#[test]
fn storage_ttl_table_covers_public_contract_entry_points() {
    let documented: std::collections::BTreeSet<String> = STORAGE_DOC
        .lines()
        .filter_map(|line| {
            let table_line = line.trim_start().strip_prefix("//!").unwrap_or(line).trim();
            let mut columns = table_line.split('|').map(str::trim);
            if columns.next() != Some("") {
                return None;
            }
            columns.next().and_then(|function| {
                let function = function.trim_matches('`');
                (!function.is_empty() && function != "Function" && !function.contains("----"))
                    .then(|| function.to_string())
            })
        })
        .collect();

    for line in CONTRACT_SOURCE.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("pub fn ") {
            continue;
        }
        let name = trimmed
            .strip_prefix("pub fn ")
            .and_then(|rest| rest.split('(').next())
            .expect("public contract function must have a name");
        assert!(
            documented.contains(name),
            "storage TTL table is missing public entry point `{name}`"
        );
    }
}

const README: &str = include_str!("../../../../README.md");

#[test]
fn readme_error_table_matches_stream_error_variants_and_codes() {
    let error_heading = README
        .lines()
        .position(|line| line == "## Error code reference")
        .expect("README must contain the Error code reference section");
    let actual: std::vec::Vec<(String, u32)> = README
        .lines()
        .skip(error_heading + 1)
        .skip_while(|line| {
            let mut columns = line.split('|').map(str::trim);
            columns.next() != Some("")
                || columns.next() != Some("Code")
                || columns.next() != Some("Variant")
        })
        .skip(1)
        .take_while(|line| line.trim_start().starts_with('|'))
        .filter(|line| !line.contains("---"))
        .map(|line| {
            let columns: std::vec::Vec<_> = line.split('|').map(str::trim).collect();
            let code = columns[1]
                .parse()
                .expect("README error code must be an integer");
            let variant = columns[2].trim_matches('`').to_string();
            (variant, code)
        })
        .collect();
    let expected: std::vec::Vec<(&'static str, u32)> = StreamError::ALL
        .iter()
        .map(|&err| (err.name(), err as u32))
        .collect();

    for (variant, expected_code) in &expected {
        let Some((_, actual_code)) = actual.iter().find(|(name, _)| name.as_str() == *variant)
        else {
            panic!("README error table is missing StreamError::{variant}");
        };
        assert_eq!(
            *actual_code, *expected_code,
            "README error table has the wrong code for StreamError::{variant}"
        );
    }
    for (variant, _) in &actual {
        assert!(
            expected.iter().any(|(name, _)| *name == variant.as_str()),
            "README error table has an unknown variant: {variant}"
        );
    }
    assert_eq!(
        actual.len(),
        expected.len(),
        "README error table must list every StreamError variant exactly once"
    );
}

#[test]
fn stream_error_all_matches_exhaustive_match() {
    fn check_in_all(err: StreamError) {
        assert!(
            StreamError::ALL.contains(&err),
            "StreamError::ALL is missing variant {:?}",
            err
        );
    }

    let check_exhaustive = |err: StreamError| match err {
        StreamError::StreamNotFound => check_in_all(err),
        StreamError::InvalidTimeRange => check_in_all(err),
        StreamError::InvalidAmount => check_in_all(err),
        StreamError::InvalidCliff => check_in_all(err),
        StreamError::AlreadyCancelled => check_in_all(err),
        StreamError::NothingToWithdraw => check_in_all(err),
        StreamError::InsufficientBalance => check_in_all(err),
        StreamError::StreamAlreadyCompleted => check_in_all(err),
        StreamError::AmountTooLarge => check_in_all(err),
        StreamError::StreamWindowInPast => check_in_all(err),
        StreamError::StreamCountExhausted => check_in_all(err),
        StreamError::InvalidParticipant => check_in_all(err),
        StreamError::BatchTooLarge => check_in_all(err),
        StreamError::EmptyBatch => check_in_all(err),
        StreamError::ReferenceTooLong => check_in_all(err),
        StreamError::TopupAfterCompletion => check_in_all(err),
        StreamError::TokenMismatch => check_in_all(err),
    };

    for &err in StreamError::ALL {
        check_exhaustive(err);
    }
    assert_eq!(
        StreamError::ALL.len(),
        15,
        "StreamError::ALL must have one entry per enum variant"
    );
}

const CHANGELOG: &str = include_str!("../../../../CHANGELOG.md");
const CONTRACT_SOURCE: &str = include_str!("../contract.rs");

fn is_identifier_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

/// Match an entry point name only when it appears as a whole identifier,
/// including when wrapped in backticks such as `` `withdraw` ``.
fn contains_whole_identifier(text: &str, identifier: &str) -> bool {
    if identifier.is_empty() {
        return false;
    }

    text.match_indices(identifier).any(|(start, _)| {
        let before = text[..start].chars().next_back();
        let after = text[start + identifier.len()..].chars().next();
        let whole_word = before.is_none_or(|character| !is_identifier_char(character))
            && after.is_none_or(|character| !is_identifier_char(character));
        let backticked = before == Some('`') && after == Some('`');
        whole_word || backticked
    })
}

#[test]
fn documentation_name_matching_requires_whole_identifiers() {
    assert!(contains_whole_identifier(
        "Call `withdraw` to release vested tokens.",
        "withdraw"
    ));
    assert!(contains_whole_identifier("withdraw(id)", "withdraw"));
    assert!(contains_whole_identifier(
        "Added `create_streams` for payroll batches.",
        "create_streams"
    ));
    assert!(!contains_whole_identifier(
        "withdraw_amount(id, amount)",
        "withdraw"
    ));
    assert!(!contains_whole_identifier("withdrawable(id)", "withdraw"));
    assert!(!contains_whole_identifier(
        "cancel_preview(id, timestamp)",
        "cancel"
    ));
    assert!(!contains_whole_identifier(
        "create_streams",
        "create_stream"
    ));
}

#[test]
fn changelog_covers_every_entry_point() {
    // Extract all public function names from contract.rs
    let entry_points: std::collections::BTreeSet<String> = CONTRACT_SOURCE
        .lines()
        .filter(|line| line.trim().starts_with("pub fn "))
        .filter_map(|line| {
            let after_pub_fn = line.trim().strip_prefix("pub fn ")?;
            let fn_name = after_pub_fn.split('(').next()?.trim();
            Some(fn_name.to_string())
        })
        .collect();

    // Check each entry point is mentioned in the CHANGELOG
    let mut missing = std::vec::Vec::new();
    for fn_name in &entry_points {
        if !contains_whole_identifier(CHANGELOG, fn_name) {
            missing.push(fn_name.clone());
        }
    }

    assert!(
        missing.is_empty(),
        "CHANGELOG.md is missing the following entry points: {}",
        missing.join(", ")
    );
}

const INTERFACE_SNAPSHOT: &str = include_str!("../../../../docs/interface.txt");

#[test]
fn readme_view_table_matches_contract_read_only_functions() {
    let contract_lines: std::vec::Vec<&str> = CONTRACT_SOURCE.lines().collect();

    let views_section_start = contract_lines
        .iter()
        .position(|line| line.contains("// Views"))
        .expect("contract.rs must have a Views section marker");

    let readonly_functions: std::collections::BTreeSet<String> = contract_lines
        .iter()
        .skip(views_section_start)
        .filter(|line| line.trim().starts_with("pub fn "))
        .filter_map(|line| {
            let after_pub_fn = line.trim().strip_prefix("pub fn ")?;
            let fn_name = after_pub_fn.split('(').next()?.trim();
            Some(fn_name.to_string())
        })
        .collect();

    let mutating_functions: std::collections::BTreeSet<&str> = [
        "create_stream",
        "withdraw",
        "withdraw_many",
        "withdraw_amount",
        "withdraw_to",
        "topup_stream",
        "cancel",
    ]
    .iter()
    .copied()
    .collect();

    let view_table_heading = README
        .lines()
        .position(|line| line.trim() == "### Read-only view functions")
        .expect("README must contain '### Read-only view functions' section");

    let readme_view_functions: std::collections::BTreeSet<String> = README
        .lines()
        .skip(view_table_heading)
        .skip_while(|line| !line.starts_with("| View"))
        .skip(2)
        .take_while(|line| line.starts_with('|'))
        .filter_map(|line| {
            let columns: std::vec::Vec<_> = line.split('|').map(str::trim).collect();
            if columns.len() >= 2 {
                let view_cell = columns[1];
                let fn_name = view_cell.trim_matches('`').split('(').next()?.trim();
                if !fn_name.is_empty() {
                    return Some(fn_name.to_string());
                }
            }
            None
        })
        .collect();

    let mut missing_in_readme = std::vec::Vec::new();
    for fn_name in &readonly_functions {
        let in_readme = readme_view_functions
            .iter()
            .any(|view_name| contains_whole_identifier(view_name, fn_name));
        if !mutating_functions.contains(fn_name.as_str()) && !in_readme {
            missing_in_readme.push(fn_name.clone());
        }
    }

    let mut extra_in_readme = std::vec::Vec::new();
    for fn_name in &readme_view_functions {
        let in_contract = readonly_functions
            .iter()
            .any(|contract_name| contains_whole_identifier(contract_name, fn_name));
        if !in_contract {
            extra_in_readme.push(fn_name.clone());
        }
    }

    assert!(
        missing_in_readme.is_empty(),
        "README view table is missing the following read-only functions: {}",
        missing_in_readme.join(", ")
    );

    assert!(
        extra_in_readme.is_empty(),
        "README view table contains functions that don't exist in contract: {}",
        extra_in_readme.join(", ")
    );
}

#[test]
fn interface_snapshot_lists_every_public_entry_point() {
    let mut parsed_functions: std::collections::BTreeMap<String, std::vec::Vec<String>> =
        std::collections::BTreeMap::new();

    let mut cursor = INTERFACE_SNAPSHOT;
    while let Some(fn_idx) = cursor.find("fn ") {
        let after_fn = &cursor[fn_idx + 3..];
        if let Some(open_paren) = after_fn.find('(') {
            let fn_name = after_fn[..open_paren].trim();
            if !fn_name.is_empty() && fn_name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                let after_open = &after_fn[open_paren + 1..];
                if let Some(close_paren) = after_open.find(')') {
                    let params_str = &after_open[..close_paren];
                    let mut params = std::vec::Vec::new();
                    for param in params_str.split(',') {
                        let param = param.trim();
                        if !param.is_empty() {
                            if let Some(colon_idx) = param.find(':') {
                                params.push(param[..colon_idx].trim().to_string());
                            }
                        }
                    }
                    parsed_functions.insert(fn_name.to_string(), params);
                    cursor = &after_open[close_paren + 1..];
                    continue;
                }
            }
        }
        cursor = after_fn;
    }

    let expected_entry_points: &[(&str, &[&str])] = &[
        (
            "create_stream",
            &[
                "env",
                "sender",
                "recipient",
                "token",
                "total_amount",
                "start_time",
                "end_time",
                "cliff_time",
            ],
        ),
        (
            "create_stream_with_reference",
            &[
                "env",
                "sender",
                "recipient",
                "token",
                "total_amount",
                "start_time",
                "end_time",
                "cliff_time",
                "reference",
            ],
        ),
        ("transfer_recipient", &["env", "id", "new_recipient"]),
        ("withdraw", &["env", "id"]),
        ("withdraw_many", &["env", "ids"]),
        ("withdraw_amount", &["env", "id", "amount"]),
        ("cancel", &["env", "id"]),
        ("cancel_many", &["env", "ids"]),
        ("get_stream", &["env", "id"]),
        ("withdrawable", &["env", "id"]),
        ("withdrawable_many", &["env", "ids"]),
        ("rate_per_second", &["env", "id"]),
        ("vested", &["env", "id"]),
        ("locked", &["env", "id"]),
        ("remaining_time", &["env", "id"]),
        ("progress", &["env", "id"]),
        ("status", &["env", "id"]),
        ("stream_count", &["env"]),
    ];

    for (fn_name, expected_params) in expected_entry_points {
        let Some(actual_params) = parsed_functions.get(*fn_name) else {
            panic!(
                "docs/interface.txt is missing public entry point '{}'; run 'make snapshot' to update",
                fn_name
            );
        };
        assert_eq!(
            actual_params.as_slice(),
            *expected_params,
            "docs/interface.txt parameters for '{}' differ; run 'make snapshot' to update",
            fn_name
        );
    }
}

#[test]
fn readme_resource_table_lists_required_entry_points() {
    let resource_heading = README
        .lines()
        .position(|line| line == "## Resource costs")
        .expect("README must contain '## Resource costs' section");

    let readme_section = README
        .lines()
        .skip(resource_heading)
        .collect::<std::vec::Vec<_>>();

    assert!(
        readme_section
            .iter()
            .take(30)
            .any(|line| line.contains("25.3.2")),
        "README resource cost section must document the SDK version (25.3.2)"
    );

    let table_rows: std::vec::Vec<String> = readme_section
        .iter()
        .skip_while(|line| !line.starts_with("| Entry point"))
        .skip(2)
        .take_while(|line| line.starts_with('|'))
        .map(|line| {
            let cols: std::vec::Vec<_> = line.split('|').map(str::trim).collect();
            cols[1].replace('`', "").trim().to_string()
        })
        .collect();

    let expected_points = &[
        "create_stream",
        "withdraw",
        "withdraw_many (20 ids)",
        "cancel",
        "cancel_many (20 ids)",
        "get_streams (1 id)",
        "get_streams (20 ids)",
    ];

    for point in expected_points {
        assert!(
            table_rows.iter().any(|row| row.starts_with(point)),
            "README resource table is missing entry point '{}'",
            point
        );
    }
}

#[test]
fn client_limits_match_the_published_abi() {
    for (name, actual, pinned) in [
        ("MAX_BATCH_SIZE", crate::MAX_BATCH_SIZE, 20),
        ("MAX_REFERENCE_LENGTH", crate::MAX_REFERENCE_LENGTH, 64),
    ] {
        let guidance = "Update the README and CHANGELOG.md for any intentional ABI change";
        assert_eq!(actual, pinned, "{name} changed. {guidance}");
        let label = std::format!("`{name}`");
        let documented = README.lines().find_map(|line| {
            let mut cells = line.split('|').map(str::trim);
            if cells.next() != Some("") || cells.next()? != label {
                return None;
            }
            cells.next()?.parse::<u32>().ok()
        });
        assert_eq!(
            documented,
            Some(actual),
            "README mismatch for {name}. {guidance}"
        );
    }
}
