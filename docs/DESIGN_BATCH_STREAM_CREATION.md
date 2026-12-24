# Design: batch stream creation

**Status:** Accepted — implemented in [`create_streams` in `contract.rs`](../contracts/stream/src/contract.rs) with tests in [`batch_creation.rs`](../contracts/stream/src/tests/batch_creation.rs)  
**Related Issues:** #551  
**Author:** Design Team  
**Date:** 2026-10-25 (Accepted 2026-12-17)

This document defines `create_streams` for payroll and grant disbursements.
It is implemented in the contract, while `create_stream` keeps its existing
call shape and single-stream behavior.

## Signature

Use one shared sender and token, with each entry carrying its own recipient,
amount, schedule, and optional opaque reference:

```rust
#[contracttype]
pub struct StreamInput {
    pub recipient: Address,
    pub total_amount: i128,
    pub start_time: u64,
    pub end_time: u64,
    pub cliff_time: u64,
    pub reference: Bytes,
}

pub fn create_streams(
    env: Env,
    sender: Address,
    token: Address,
    entries: Vec<StreamInput>,
) -> Result<Vec<u64>, StreamError>
```

The returned ids correspond to entries in input order. The batch is limited
to **20 entries**; this bounds validation work, storage writes, event
publication, and transaction resource use. An empty batch returns `EmptyBatch`
(code 15); an oversized batch returns `BatchTooLarge` (code 14).

## Validation and effects

Perform checks in this order, before any token transfer or storage write:

1. Require authorization from `sender`.
2. Reject an empty batch with `EmptyBatch`, or a batch larger than 20 with
   `BatchTooLarge`.
3. Validate shared participants: `sender` and `token` must not be this
   contract's address.
4. In input order, validate each entry's recipient (it must not be this
   contract's address), reference length (`MAX_REFERENCE_LENGTH`), positive
   amount and `MAX_AMOUNT` ceiling, then time range, cliff range, and future
   end time, using the same rules as `create_stream`. Self-streams
   (`recipient == sender`) and token contracts acting as participants are
   allowed, matching `create_stream` and the Self-Streams Are Allowed ADR. An
   entry whose reference is too long rejects the whole batch with
   `ReferenceTooLong`.
5. Only after every entry passes, sum amounts with checked arithmetic. Reject
   overflow or a combined amount above `MAX_AMOUNT`, which also keeps the
   single token transfer within the supported amount ceiling.
6. Check that the stream id counter can allocate all entries without
   overflowing `u64`.

The first failing check determines the returned error. Entry validation runs
before the combined amount is checked, so an invalid entry reports its entry
error even when the batch total would also exceed `MAX_AMOUNT`. **Any invalid
entry rejects the entire batch**: no ids are consumed, no streams are written,
no token transfer occurs, and no stream events are emitted. A token-transfer
failure likewise fails the transaction before stream writes; Soroban
transaction atomicity rolls back any effects if a later operation fails.

After validation, transfer the combined amount from `sender` to the contract
once. Then, in input order, store each stream and publish its `Created` event,
advance the id counter by the number of entries, and extend the contract's
instance TTL. There is no separate batch event.

## Implementation notes

The shipped behavior matches the validation order, all-or-nothing semantics,
returned id ordering, event ordering, and resource bounds described above.
The implementation adds these details that were not part of the original
proposal:

- A successful batch extends the contract instance TTL, matching
  `create_stream`'s storage lifetime behavior.
- `Stream` and `Created` now include `created_at` and `reference`.
  Batch-created streams use the current ledger timestamp for `created_at` and
  an empty `reference`, because `create_streams` does not accept per-entry
  references.
- Each `Created` event is published immediately after its stream is stored,
  and the stream counter is updated after the loop. This produces the same
  final storage state and event order described above.

## Decisions

- **No batch summary event.** `create_streams` keeps one `Created` event per
  entry and adds no batch event. All streams from one call share a transaction
  hash, which is enough for an indexer to group a payroll run without another
  event payload or ABI surface. The existing `create_streams` budget test
  measures the full batch cost with no extra event.
- **Entry errors take precedence.** Every entry is validated in input order
  before the combined amount is summed, so an invalid entry wins even when the
  total would also exceed `MAX_AMOUNT`. This keeps the error order
  deterministic and specific; no behavior change is made to the current order.

## Fees and resource use

Compared with **N separate `create_stream` calls**, a single batch requires
one contract invocation and one sender authorization rather than N, and makes
one token transfer invocation rather than N. These reduce repeated invocation,
authorization, and transfer overhead, so a batch should generally cost less
than N separate calls for the same streams.

The savings are not N-fold: the batch still validates and stores N streams,
consumes N ids, and emits N `Created` events. Those per-stream storage and
event costs remain O(N), and the single transaction must fit the resources for
the whole batch. The 20-entry limit bounds that cost; actual fee savings depend
on the token implementation and ledger resource pricing.
