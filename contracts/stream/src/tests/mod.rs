//! Integration and unit tests for the stream contract.
//!
//! Each module covers a single functional area so that a failing test
//! immediately signals which part of the contract is broken:
//!
//! | Module            | Covers                                                        |
//! |-------------------|---------------------------------------------------------------|
//! | `helpers`         | `StreamTest` fixture and shared utilities                     |
//! | `budget`          | Resource budget regression tests and entry point ceilings     |
//! | `creation`        | `create_stream`: validation, parameters, participant checks   |
//! | `batch_creation`  | `create_streams`: atomic multi-stream creation and events     |
//! | `withdrawal`      | `withdraw`, `withdraw_amount`: vesting, cliff, partial draws  |
//! | `recipient_transfer` | `transfer_recipient`: authorization, validation, events    |
//! | `cancellation`    | `cancel`: refunds, freezing, cliff scenarios, lifecycle       |
//! | `views`           | Read-only queries: `progress`, `locked`, `status`, etc.       |
//! | `documentation`   | README error-code table and interface snapshot checks         |
//! | `budget`          | Measured resource costs and budget regression ceilings        |
//! | `events`          | Event ordering and topic correctness for every entry point    |
//! | `storage`         | `DataKey` encoding, persistent and instance TTL bumps         |
//! | `auth`            | Authorization requirements for every mutating entry point     |
//! | `proptest_escrow` | Property tests for escrow balance invariant                   |
//! | `reentrancy`      | Token re-entrancy protection tests                            |
//! | `wasm_lifecycle`  | Stream lifecycle tests executed against compiled WASM bytecode |

pub mod helpers;

mod auth;
mod batch_creation;
mod budget;
mod cancellation;
mod creation;
mod documentation;
mod error_reachability;
mod events;
mod golden_encoding;
mod golden_events;
mod interface_types;
mod proptest_batch_creation;
mod proptest_cancel_split;
mod proptest_escrow;
mod proptest_topup_vesting;
mod proptest_withdraw_many;
mod readme_examples;
mod recipient_transfer;
mod reentrancy;
mod storage;
mod topup;
mod views;
mod wasm_lifecycle;
mod withdrawal;
