# Decision Records

This file records design decisions that were deliberate trade-offs, not
oversights, so a reviewer who notices the gap does not have to re-litigate it
from scratch. Each record is numbered and, once accepted, is not edited in
place — a changed decision gets a new record that supersedes it and says so.

## Index

Add each new ADR to this list with its status and heading link.

| Decision | Status |
| --- | --- |
| [Enumeration is off-chain, not an entry point](#adr-1-enumeration-is-off-chain-not-an-entry-point) | Accepted |
| [Immutable architecture with no admin or initializer](#adr-immutable-architecture-with-no-admin-or-initializer) | Accepted |
| [Linear-only vesting release curve](#adr-linear-only-vesting-release-curve) | Accepted |
| [On-demand derived stream status](#adr-on-demand-derived-stream-status) | Accepted |
| [Ledger timestamp as the canonical clock](#adr-ledger-timestamp-as-the-canonical-clock) | Accepted |
| [`i128` amount type and `i64::MAX` stream amount ceiling](#adr-i128-amount-type-and-i64max-stream-amount-ceiling) | Accepted |
| [No pause, freeze, or emergency-stop mechanism](#adr-no-pause-freeze-or-emergency-stop-mechanism) | Accepted |
| [Full escrow at stream creation](#adr-full-escrow-at-stream-creation) | Accepted |
| [Self-streams are allowed](#adr-self-streams-are-allowed-sender--recipient) | Accepted |
| [Accept any token address without an allowlist](#adr-accept-any-token-address-without-an-allowlist) | Accepted |
| [Only `create_stream` extends the instance TTL](#adr-only-createstream-extends-the-instance-ttl) | Superseded |
| [Third-party withdrawal (`withdraw_to`) without destination consent](#adr-third-party-withdrawal-withdrawto-without-destination-consent) | Accepted |
| [Only `create_stream` and `topup_stream` extend the instance TTL](#adr-only-createstream-and-topupstream-extend-the-instance-ttl) | Accepted |
| [Do not bound timestamp magnitude](./ADR_TIMESTAMP_MAGNITUDE.md#adr-do-not-bound-timestamp-magnitude) | Accepted |
| [Keep the stream id in event data](./ADR_STREAM_ID_EVENT_TOPIC.md#adr-keep-the-stream-id-in-event-data) | Accepted |
| [Withdrawal accounting](./ADR_WITHDRAWAL_ACCOUNTING.md#withdrawal-accounting-decision) | Accepted |
| [Recipient transfer rights](#adr-recipient-transfer-rights) | Accepted |
| [Stream references are opaque bounded bytes](#adr-stream-references-are-opaque-bounded-bytes) | Accepted |
| [Batch creation rejects overlapping participants](#adr-batch-creation-rejects-overlapping-participants) | Accepted |
| [Top-up increases rate and preserves end time](#adr-top-up-increases-rate-and-preserves-end-time) | Accepted |
| [No batch summary event for batch creation](#adr-no-batch-summary-event-for-batch-creation) | Accepted |
| [Batch creation reports entry errors before the combined amount](#adr-batch-creation-reports-entry-errors-before-the-combined-amount) | Accepted |
| [Cancellation rewrites the stored schedule in place](#adr-cancellation-rewrites-the-stored-schedule-in-place) | Accepted |

## New ADR template note

When adding an ADR, include its title and status, then add a row with that
status and a link to its heading in the index above.

## ADR: Recipient Transfer Rights

- **Status**: Accepted
- **Context**: A recipient may need to assign a stream's receiving rights
  because of a sale, payroll reassignment, key migration, or vesting schedule
  transfer. Requiring sender approval would preserve the sender's role but
  prevent unilateral reassignment.
- **Decision**: The current recipient may call `transfer_recipient(id,
  new_recipient)`. The call is immediate and irreversible, changes only
  `recipient`, requires no approval from the sender or new recipient, and
  rejects the contract address and the current recipient as destinations.
  Transferring to the sender is allowed.
- **Consequences**:
  - Withdrawal authorization follows the latest recipient; the old recipient
    loses withdrawal rights.
  - Sender cancellation rights and the refund destination remain unchanged.
  - Vesting, withdrawn accounting, escrow, and cancellation settlement do not
    change as a result of the transfer.
  - Indexers must process `RecipientTransferred` events and update their
    current-recipient mapping by stream id.
- **Event**: `RecipientTransferred` indexes both `old_recipient` and
  `new_recipient` and carries `stream_id` in the data payload.
- **Related References**:
  - See [DESIGN_RECIPIENT_TRANSFER.md](./DESIGN_RECIPIENT_TRANSFER.md).

## ADR: Stream References are Opaque Bounded Bytes

**Status:** Accepted

### Context

Payroll and invoice integrations need to correlate streams with records in an
external system, but reference formats vary by integration. The reference must
also fit in stream storage and in the `Created` event without imposing an
encoding contract on callers.

### Decision

`create_stream_with_reference` accepts a `reference: Bytes` value of at most
`MAX_REFERENCE_LENGTH` (64) bytes. The contract treats the value as opaque: it
does not validate UTF-8, parse a format, or normalize its contents. Empty bytes
mean no reference, and `create_stream` continues to store an empty reference.

The reference is immutable after stream creation. There is no update entry
point, and later lifecycle operations such as top-ups, recipient transfers, and
cancellation preserve the stored value. The same bytes are copied into the
`Stream` record and published in the `Created` event.

References longer than 64 bytes are rejected with
`StreamError::ReferenceTooLong` before any state or token changes.

### Alternatives considered

1. **Store a human-readable `String`.** Rejected: it would force UTF-8
   validation and encoding rules on every integrator, reject binary
   identifiers, and make the bound depend on character encoding rather than a
   fixed byte budget.
2. **Store only a 32-byte hash of the caller's identifier.** Rejected: a hash
   cannot be reversed for display or reconciliation, hides the caller's
   original identifier on-chain, and still requires callers to retain the
   preimage. A fixed bound on the original bytes is simpler and preserves exact
   values.
3. **Omit the field and correlate only off-chain.** Rejected: external records
   would have to be joined using transaction hashes, event ordering, or a
   separate database, and that correlation would be unavailable when reading a
   stream directly from contract storage.
4. **Allow unbounded bytes.** Rejected: unbounded storage and event payloads
   increase ledger resource costs and make batch creation budgets harder to
   bound. The 64-byte cap covers readable invoice and payroll identifiers while
   keeping the footprint predictable.

### Consequences

- Integrators get an exact, stable correlation value in both stream storage and
  the `Created` event, and can choose their own text or binary format within
  64 bytes.
- A reference cannot be corrected after creation; callers that need a new
  value must create a new stream.
- Indexers cannot assume the bytes are UTF-8 and must decode or display them
  according to their own integration rules.

### Related references

- [contracts/stream/src/contract.rs](../contracts/stream/src/contract.rs) —
  `create_stream_with_reference` and `MAX_REFERENCE_LENGTH`.
- [contracts/stream/src/tests/creation.rs](../contracts/stream/src/tests/creation.rs) —
  reference storage, maximum-length and non-UTF-8 round trips, and rejection
  boundaries.
- [contracts/stream/src/tests/events.rs](../contracts/stream/src/tests/events.rs) —
  `Created` event payload includes the reference.

## ADR: Batch Creation Rejects Overlapping Participants

**Status:** Accepted

### Context

`create_stream` rejects only the stream contract's own address in the sender,
recipient, and token roles. It deliberately permits self-streams, a token
contract as a participant, and the token contract as the sender, preserving
single-stream composability.

`create_streams` shares one sender and one token across every entry in an
atomic payroll or grant batch. Reusing `create_stream`'s permissive checks
would also allow overlapping roles in a bulk call: a recipient equal to the
shared sender or token, or a token equal to the shared sender. In a batch those
overlaps are far more likely to be configuration mistakes than intentional
self-streams, and discovering them after creation would leave multiple
unintended streams in place.

### Decision

`create_streams` validates roles more strictly than `create_stream`:

- The shared `sender` and `token` must not be the stream contract itself, and
  `token` must not equal `sender`.
- Every entry's `recipient` must differ from `sender` and must be neither the
  stream contract nor `token`.

All violations return `StreamError::InvalidParticipant` before IDs are
allocated, tokens move, or events are published. `create_stream` keeps its
existing rules so self-streams and token-as-participant integrations continue
to work one stream at a time.

### Alternatives considered

1. **Use the exact `create_stream` rules for `create_streams`.** Rejected:
   overlapping roles in a batch are easy to introduce accidentally and would
   silently create unintended streams, especially because a failed batch is
   otherwise atomic.
2. **Tighten `create_stream` to match `create_streams`.** Rejected: that would
   remove the documented self-stream use case and break composability for
   integrations where a token contract participates as sender or recipient.
3. **Reject only `sender == token` in the shared checks and allow recipients to
   equal the sender or token.** Rejected: it leaves the recipient role
   ambiguous in a batch and lets a per-entry typo create a stream that pays the
   sender or the token contract.
4. **Introduce a dedicated batch-participant error code.** Rejected:
   `InvalidParticipant` already describes the failure, and adding an error
   variant would change the contract ABI for no additional caller benefit.

### Consequences

- Batch callers cannot reuse the sender or token as a recipient. Recipients
  may still repeat across entries, and the contract address remains invalid in
  every role.
- A malformed participant list fails the entire batch before any state change,
  so callers can correct the input and retry without cleanup.
- The difference from `create_stream` is intentional and pinned by tests.

### Related references

- [DESIGN_BATCH_STREAM_CREATION.md](./DESIGN_BATCH_STREAM_CREATION.md) —
  proposed batch API and validation order.
- [contracts/stream/src/contract.rs](../contracts/stream/src/contract.rs) —
  `create_streams` participant validation.
- [contracts/stream/src/tests/batch_creation.rs](../contracts/stream/src/tests/batch_creation.rs) —
  `create_streams_rejects_invalid_entry_participants` and
  `create_streams_rejects_invalid_shared_participants`.

## ADR 1: Enumeration is off-chain, not an entry point

**Status:** Accepted

### Context

There is no entry point that answers "which streams does address X have?".
`get_stream(id)` returns one stream by id; `stream_count()` returns how many
ids exist in total. Nothing returns the set of ids for a given `sender` or
`recipient`. The only on-chain way to find a party's streams today is to call
`get_stream` for every id from `0` to `stream_count() - 1` and filter
client-side, which is O(every stream ever created on the deployment) and gets
slower with every new stream, regardless of how many belong to the party
asking.

This gap is deliberate actually, not an oversight. `Created`, `Withdrawn`, and
`Cancelled` all index `sender` and/or `recipient` as event topics specifically
so an off-chain consumer can answer this query without the contract doing it
(see [README.md § Events](../README.md#events)); the indexer and web client
that consume those events live in separate repositories.

### Decision

Enumeration by party stays off-chain, answered by an indexer that subscribes
to `Created`, `Withdrawn`, and `Cancelled` and reconstructs the
address-to-stream-id mapping from their topics. The contract exposes no
`streams_of(address)` or equivalent entry point, and none is planned.

### Alternatives considered

1. **A reverse index stored on-chain** — e.g. a `Vec<u64>` of stream ids kept
   per address, appended to on every `create_stream`. Rejected: every
   creation would have to read and rewrite a collection that only grows, for
   both `sender` and `recipient`, so the cost of `create_stream` increases
   without bound as a party accumulates streams. This is exactly the
   unbounded-storage-growth cost Soroban's fee model is designed to price
   out, and it would eventually make creating or reading a heavy user's
   streams prohibitively expensive or too large to read back in one call.

2. **A paginated view entry point** — `list_streams(address, offset, limit) ->
   Vec<u64>` — backed by the same kind of on-chain index. Rejected for the
   same reason as (1): pagination only changes how the index is read, not the
   fact that the contract would still have to maintain and mutate a per-address
   list on every `create_stream`, `withdraw`, `withdraw_amount`, and `cancel`.

3. **Brute-force client iteration over `stream_count`.** Already possible
   today with no contract change, but it is O(total streams on the
   deployment) per query, paid in RPC round-trips by whoever is asking. Fine
   for a local script or a contract with a handful of streams; not something
   a production client should do for "show me my streams" at scale.

4. **Off-chain indexer on event topics (chosen).** The topics the contract
   already publishes for other reasons make `sender`/`recipient` natively
   filterable by any indexer, with no additional contract state or logic.
   This is the standard Soroban/Stellar pattern: keep the contract minimal
   and emit enough signal for indexers to reconstruct whatever view is
   needed. It also lets independent indexers build different views — by
   sender, by recipient, by token, by status — from the same event stream
   without the contract committing to any one of them.

### Consequences

- A client cannot derive "my streams" from the contract alone; it needs an
  indexer that has processed the event history (or a query to one). There is
  no on-chain fallback beyond the slow brute-force iteration in alternative 3.
- `create_stream`, `withdraw`, `withdraw_amount`, and `cancel` have storage
  and fee costs that do not grow as a party accumulates streams, because no
  per-address collection is read or mutated by any of them.
- Adding enumeration later, if it ever becomes necessary, is additive — a new
  entry point — rather than a retrofit, since no existing stream record needs
  to change shape to support it.

### What would have to change to revisit this

- A concrete case where off-chain indexing is not viable: for example, a
  deployment that must be fully self-contained with no indexer
  infrastructure, or a client environment that cannot run or trust a
  third-party indexer and must verify "my streams" from the contract alone.
- If that case materializes, the shape most consistent with this contract's
  low-footprint design is the paginated view in alternative 2, not an
  unbounded `Vec`, with the storage-growth cost accepted explicitly as a new,
  deliberate trade-off — and the resulting entry point treated as a new
  public interface surface per
  [docs/INTEGRATOR_OPERATIONS.md § Interface Stability Policy](INTEGRATOR_OPERATIONS.md#interface-stability-policy).
- Until one of those is true, this decision stands: enumeration by party is a
  client/indexer concern, not a contract concern.


## ADR: Immutable Architecture with No Admin or Initializer

- **Status**: Accepted
- **Context**: Smart contract protocols often introduce administrative keys, upgrade proxies, or initialization functions to allow pausing, parameter tuning, or code updates post-deployment. However, administrative privileges introduce critical centralization risks, single points of failure, and high-value target attack surfaces for private key compromise or malicious governance takeovers.
- **Decision**: The TricklePay smart contract architecture is strictly immutable, featuring **no admin role, no owner account, and no `initialize` function**. All contract behavior is fully deterministic and hardcoded upon deployment.
- **Consequences**:
  - **Upgrades**: The deployed contract cannot be upgraded in place. Any logic updates require deploying a brand-new contract instance and handling client-side migration.
  - **Pausing**: There is no emergency pause mechanism. Risk mitigation relies entirely on pre-deployment audit rigor and robust client-side validation.
  - **Recovery**: Administrative fund rescue or asset recovery functions do not exist; misdirected or locked funds cannot be arbitrarily withdrawn by any party.
- **Related References**: 
  - See the [Audit Readiness Threat Model](../docs/AUDIT_READINESS.md#threat-model) for central privilege risk assessments and trust assumption boundaries.

## ADR: Linear-Only Vesting Release Curve

- **Status**: Accepted
- **Context**: Vesting and token streaming protocols require a mathematical formula to calculate unlocked token amounts over time. While complex release curves (such as exponential, logarithmic, or S-curves) are used in some financial contexts, TricklePay's initial design requires a predictable, transparent, and computationally lightweight mechanism.
- **Decision**: Restrict the smart contract vesting logic to strictly **linear release curves** following an optional cliff period.
- **Rationale**:
  - **Simplicity & Predictability**: Linear vesting is easily understood by beneficiaries and integrators without requiring complex mathematical tooling.
  - **Gas & Compute Efficiency**: Linear calculations require minimal arithmetic operations, optimizing Soroban CPU and memory footprint.
  - **Auditability**: Straightforward formulas significantly reduce potential edge cases and rounding bugs during audits.
- **Impact of Introducing Alternative Curves**:
  If future development introduces non-linear curves (a possible future extension, not currently planned in the README), the following changes will be required:
  - **Interface / ABI**: Stream creation functions must be refactored to accept curve type enums and curve-specific parameters/coefficients.
  - **Events**: Stream initialization events must emit curve metadata so off-chain indexers know which mathematical model applies.
  - **View Functions**: Calculations in `vested_amount` and `claimable_amount` will require dynamic branching or modular curve evaluation functions rather than direct linear interpolation.
- **Related References**:
  - See the roadmap item for future vesting curve flexibility.

## ADR: On-Demand Derived Stream Status

- **Status**: Accepted
- **Context**: Streaming and payment contracts track state transitions across a stream's lifecycle (e.g., `Pending`, `Active`, `Completed`, or `Cancelled`). Storing explicit state values on-chain requires state-transition transactions (or cron/keeper bots) to push state changes as time advances past start/end thresholds, introducing unnecessary gas costs and transaction overhead.
- **Decision**: Stream status is **dynamically derived on every call** directly from the current ledger timestamp (`env.ledger().timestamp()`) relative to the stream's `start_time` and `end_time`. Stream status is never stored as persistent state on-chain.
- **Consequences**:
  - **Zero Transaction Overhead**: Streams transition between lifecycle states (e.g., from `Pending` to `Active` to `Completed`) seamlessly without requiring explicit state-transition transactions or maintenance calls.
  - **Storage & Gas Optimization**: Eliminates on-chain storage reads/writes for status updates, reducing overall ledger footprint and transaction gas fees.
  - **Impact on Indexers and Clients**: Off-chain indexers, UI frontends, and client SDKs cannot simply read a static status field from contract storage. Instead, they must mirror the contract's status calculation logic using the stream's temporal parameters and the latest ledger header timestamp.
- **Related References**:
  - See the status calculation logic in the [Status Module](../contracts/stream/src/status.rs).

## ADR: Ledger Timestamp as the Canonical Clock

- **Status**: Accepted
- **Context**: Time-dependent financial vesting and token streaming require a reliable, tamper-proof source of time within the smart contract environment. Smart contract platforms generally offer two primary mechanisms: block/ledger sequence numbers or network ledger timestamps.
- **Decision**: Use `env.ledger().timestamp()` as the canonical source of time for all vesting calculations, stream start/end thresholds, and rate evaluations.
- **Alternative Considered & Rejected**: 
  - *Ledger Sequence Numbers*: Using discrete ledger count increments as a proxy for time passing.
  - *Why it was rejected*: Ledger sequences do not map intuitively to real-world calendar time or human expectations (e.g., scheduling a stream to unlock on a specific date versus calculating exact ledger heights). Furthermore, ledger close times on Stellar are highly stable (~5 seconds per ledger), making wall-clock timestamps superior for predictability. While ledger timestamps are bounded by ledger close resolution rather than continuous sub-second precision, they provide an ideal balance of auditability and real-world utility.
- **Consequences**:
  - **Intuitive Scheduling**: Vesting cliffs and durations align directly with Unix epoch timestamps, making client integration and user comprehension straightforward.
  - **Granularity Limits**: Time calculations are precise to the ledger close interval (~5 seconds) rather than wall-clock milliseconds.
- **Related References**:
  - See the detailed discussion on clock precision and assumptions in the [Ledger time as the source of truth section of the README](../README.md#ledger-time-as-the-source-of-truth).


## ADR: `i128` Amount Type and `i64::MAX` Stream Amount Ceiling

- **Status**: Accepted
- **Context**: Soroban token interfaces utilize `i128` data types for token balances and transfers to support high-precision assets. However, calculating linear vesting streams requires multiplying total amounts by elapsed time and duration intervals, which creates potential integer overflow vectors during arithmetic operations.
- **Decision**: Token amounts are stored and processed as `i128` for complete compatibility with the Stellar / Soroban token standard, but `create_stream` strictly enforces an upper limit capped at `i64::MAX` for individual stream allocations.
- **Consequences**:
  - **Arithmetic Safety**: Capping individual streams at `i64::MAX` guarantees that intermediate multiplication steps during vesting calculations cannot overflow standard integer boundaries.
  - **Largest Streamable Amount**: The maximum amount streamable in a single contract instance is `i64::MAX` (approximately $9.22 \times 10^{18}$ base units).
  - **Exclusions**: Assets with astronomical token supplies or extreme decimal precision exceeding `i64::MAX` cannot be streamed in a single stream instance and must be split across multiple streams if necessary.
- **Related References**:
  - See the detailed discussion in the [Amount Ceiling section of the README](../README.md#amount-ceiling).

## ADR: No Pause, Freeze, or Emergency-Stop Mechanism

**Status:** Accepted

### Context

Smart contracts that hold user funds commonly include a pause or emergency-stop
mechanism: a privileged function that an admin, multisig, or governance process
can invoke to freeze all state-changing operations while a bug is investigated,
an exploit is contained, or a migration is prepared. This is a standard
defensive pattern in DeFi protocols, and its absence here is conspicuous enough
that a reviewer or integrator will notice and ask why.

The question is whether the risk a pause mechanism mitigates — the risk of
uncontrolled damage from a live bug or exploit — outweighs the risk the
mechanism itself introduces: a privileged key or account that becomes a
single point of failure and a high-value attack target.

### Decision

**The contract has no pause, freeze, or emergency-stop function.** There is no
owner, admin, or multisig that can halt `create_stream`, block a recipient's
`withdraw`, prevent a sender's `cancel`, or freeze any other operation. Once a
stream is created, the only parties that can affect it are the original sender
(via `cancel`) and the original recipient (via `withdraw` or `withdraw_amount`).

### Alternatives considered

1. **Admin-controlled pause.** Rejected: this requires a privileged account that
   can freeze the entire contract. That account becomes a single point of
   failure — its compromise would let an attacker halt every stream on the
   deployment, denying both senders and recipients access to funds that are
   otherwise just sitting in contract storage, harmlessly. It also introduces a
   centralization vector: the pause privilege is a form of admin control, and
   its existence contradicts the immutability and no-admin design (see [ADR:
   Immutable Architecture with No Admin or
   Initializer](#adr-immutable-architecture-with-no-admin-or-initializer)).
   Pausing might contain a bug's damage, but it does so by concentrating the
   ability to deny service into a single key or account, which itself becomes
   the new highest-value target.

2. **Time-delayed or governance-gated pause.** Still rejected: a time delay or
   multisig vote reduces the risk of unilateral misuse, but it does not
   eliminate the privileged-key attack surface or the centralization. The pause
   authority still exists, just with a more complex condition guarding it. An
   attacker who compromises the multisig or the governance token distribution
   can still freeze the contract, and the time delay only gives users advance
   warning, not the ability to opt out. Additionally, a governance or multisig
   mechanism is itself new contract surface — more code to audit, more
   potential bugs, and more operational overhead to maintain.

3. **Per-stream pause (sender or recipient can freeze their own stream).**
   Rejected: the sender already has `cancel`, which stops further vesting and
   refunds the unvested portion. A per-stream pause that withholds funds from
   both parties would be strictly worse for both — the sender does not get a
   refund, the recipient cannot withdraw, and the tokens stay locked. There is
   no benefit over `cancel`, and it would introduce a new
   stuck-funds-by-design state.

4. **No pause mechanism (chosen).** The sender's `cancel` function is the only
   unilateral escape hatch: it stops the stream and returns the unvested
   portion, but it does not recover tokens that have already vested. If a bug
   affects the cancel path itself, neither party has further recourse through
   the contract. This is an explicit trade-off: the risk of a live bug or
   exploit that cannot be paused is accepted in exchange for removing the
   privileged-key risk and the centralization that a pause mechanism would
   introduce. The contract's security relies entirely on pre-deployment audit
   rigor and robust client-side validation, not on the ability to intervene
   after the fact.

### Consequences

- **No emergency containment.** If a bug is discovered in the deployed bytecode
  — in the vesting logic, the token-transfer path, or any other part of the
  contract — there is no mechanism to stop new funds from being exposed to it,
  freeze in-flight streams, or prevent the bug from being exploited further.
  The only remediation is to deploy a new contract instance (with a different
  address) and inform users not to create new streams on the old one. Existing
  streams on the vulnerable deployment remain vulnerable for their full
  duration.

- **No privileged-key attack surface.** There is no admin account whose
  compromise would let an attacker freeze every stream, deny service to all
  users, or extract a ransom for unpausing. The contract has no owner, no
  multisig, and no governance token that controls operational powers. The only
  way to affect a stream is to be one of the two parties named on it.

- **Long-duration streams carry full-duration risk.** A stream that runs for a
  year is exposed to any bug in the contract for that entire year, with no
  ability to pause or migrate partway through. Anyone considering a multi-month
  or multi-year stream should treat the contract's audit status and the amount
  they are willing to lock as directly linked. See [THREAT_MODEL.md § No pause
  mechanism](../THREAT_MODEL.md#no-pause-mechanism) for the full discussion of
  what this means for users.

- **The sender's `cancel` is the only escape hatch.** A sender who suspects a
  bug, wants to cut off exposure, or simply changes their mind can cancel the
  stream and recover the unvested portion. This is unilateral and immediate —
  no one can block it — but it does not recover tokens that have already
  vested to the recipient. If a bug affects the `cancel` path itself, neither
  party has further recourse through the contract.

### What would change if this decision were revisited

If a pause mechanism were later deemed necessary — for example, a concrete case
emerges where the privileged-key risk is acceptable because the deployment is
operated by a known, trusted entity, or a governance structure is in place that
makes the pause authority distributed rather than centralized — the change
would be:

- Add a `paused: bool` field to instance storage, initially `false`.
- Add a new entry point, `set_paused(paused: bool)`, guarded by some
  authorization check (an admin address, a multisig, or a governance contract).
- Prefix every state-changing entry point (`create_stream`, `withdraw`,
  `withdraw_amount`, `cancel`) with a check that reads the `paused` flag and
  returns a new error variant (e.g., `ContractPaused`) if it is `true`.
- Update the tests, the threat model, and the integrator guide to document the
  pause authority, who holds it, and what happens when it is exercised.

This would be a **major breaking change** to the contract's trust model. It
would introduce a privileged account where none existed before, which is a
fundamental shift in who can affect a stream and under what conditions.
Existing streams would be subject to the new pause authority retroactively —
they were created under a no-pause contract, but would now be freezable by
whoever holds the pause key. This is exactly the kind of change the immutable,
no-admin design was meant to rule out.

Until a concrete case materializes where that trade-off is justified, this
decision stands: there is no pause mechanism, and the contract's security
relies on getting it right before deployment rather than on the ability to
intervene afterward.

### Related references

- [THREAT_MODEL.md § No pause mechanism](../THREAT_MODEL.md#no-pause-mechanism)
  — full explanation of why no pause exists, the consequences for users, and
  the explicit trade-off between operational flexibility and privileged-key
  risk.
- [ADR: Immutable Architecture with No Admin or
  Initializer](#adr-immutable-architecture-with-no-admin-or-initializer) — the
  broader decision that there is no admin role, which a pause mechanism would
  contradict.

## ADR: Full Escrow at Stream Creation

**Status:** Accepted

### Context

A token stream releases value to a recipient linearly over time. The sender
opens the stream with a `total_amount` and a schedule; the recipient withdraws
whatever has vested at any moment; and the sender can cancel early, reclaiming
only the unvested remainder. This raises a fundamental design question: when
does the full amount move from the sender's control into the stream?

Two common patterns exist:

1. **Pull the full amount at creation** (full escrow). The entire `total_amount`
   is transferred from the sender into the contract before the stream record is
   written, so the tokens are locked and reserved for that stream alone from the
   moment it exists. The recipient is guaranteed the funds will be available for
   the life of the stream, independent of whether the sender later has balance,
   closes their account, or revokes an allowance.

2. **Stream from an allowance** (on-demand pull). The sender grants the contract
   an allowance at creation time, and the contract pulls only what the recipient
   withdraws, as they withdraw it. The bulk of the `total_amount` stays in the
   sender's account until it vests, which preserves the sender's liquidity but
   means the recipient must trust the sender will keep that balance available and
   not revoke the allowance.

This is not a question with a universally correct answer — it is a trade-off
between capital efficiency for the sender and trustlessness for the recipient.

### Decision

The contract pulls the full `total_amount` at creation time. Every token in a
stream's total is transferred from the sender into the contract before the
stream record is written to storage (`contracts/stream/src/contract.rs`,
`create_stream`, the `TokenClient::new(...).transfer(...)` call precedes
`set_stream`). A stream with a `total_amount` of 1 000 000 tokens locks all
1 000 000 in the contract the instant it is created, regardless of the schedule
or how long it takes the recipient to withdraw.

### Alternatives considered

1. **Streaming from an allowance.** Rejected: this shifts execution risk to the
   recipient. A sender who grants a 12-month allowance today might spend those
   tokens elsewhere tomorrow, revoke the allowance, or close their account,
   leaving the stream effectively unfunded even though it looks valid on-chain.
   The recipient has no on-chain guarantee and must either withdraw
   preemptively (forcing early realization and defeating the purpose of a
   gradual schedule) or trust the sender's continued solvency and intent. That
   trust dependency is exactly what a smart contract is meant to eliminate in
   adversarial or uncertain relationships — an employee should not have to
   trust their employer will keep payroll funded, or a grant recipient trust a
   foundation will not reallocate the budget.

2. **Hybrid: escrow a percentage, stream the rest from allowance.** Rejected
   for the same reason as (1), but with a smaller exposure: the recipient still
   has to trust the sender for the un-escrowed portion, and the contract would
   need additional logic to track what is held versus what is owed from
   allowance. The added complexity does not eliminate the trust requirement, it
   only dilutes it.

3. **Full escrow at creation (chosen).** The sender pays the capital cost
   up-front — those tokens are locked in the contract and unavailable for
   anything else for the stream's duration — but the recipient gets an
   irrevocable, on-chain guarantee the funds exist. A cancelled stream refunds
   the unvested portion to the sender, so the lock is not all-or-nothing, but
   the vested share is untouchable by the sender from the moment it vests. This
   is the property that makes a stream trustless: the recipient does not need
   to monitor the sender's balance, does not need to preemptively withdraw to
   avoid being rug-pulled, and can rely on the vesting schedule as a true
   guarantee rather than a promise contingent on the sender's future behavior.

### Consequences

- **Capital cost to the sender.** Opening a 12-month, 1 000 000-token stream
  ties up all 1 000 000 tokens for the full year, even if the recipient
  withdraws incrementally and the sender would otherwise have had access to the
  unvested remainder. This is not just an accounting entry — those tokens
  cannot be used for anything else (staked, lent, spent) until they vest and
  are either withdrawn by the recipient or refunded via `cancel`. A sender who
  cannot afford to lock the full amount should either stream a smaller total,
  split it across multiple shorter streams, or use a direct transfer instead.

- **Trustless for the recipient.** Once a stream is created, the recipient does
  not need to trust the sender will keep funds available, will not revoke
  anything, or will remain solvent. The tokens are already in the contract.
  Short of a bug in the contract itself (see [THREAT_MODEL.md § No pause
  mechanism](../THREAT_MODEL.md#no-pause-mechanism)), the vested amount is
  guaranteed to be withdrawable.

- **Upfront gas cost.** The `create_stream` call includes a token transfer of
  the full `total_amount`, which costs more gas than just writing a schedule
  and an allowance reference. For large amounts or expensive tokens, this can
  be a noticeable transaction fee, paid entirely at creation rather than
  amortized across withdrawals.

- **Cancel returns the unvested portion.** The sender can cancel early and
  recover whatever has not yet vested, so the lock is not permanent or
  all-or-nothing. But once tokens vest, they belong to the recipient and
  cannot be reclaimed by the sender, even via cancellation.

### Related references

- [README.md § How a stream works](../README.md#how-a-stream-works) — the user-facing
  explanation of `create_stream`'s deposit and `cancel`'s refund.
- [THREAT_MODEL.md § Invariants](../THREAT_MODEL.md#invariants) — "A stream's
  escrow never exceeds its `total_amount`", the property that guarantees the
  deposit at creation is sufficient for the stream's entire life.

## ADR: Self-Streams Are Allowed (sender == recipient)

**Status:** Accepted

### Context

`create_stream` accepts a `sender` and a `recipient` address with no
relationship requirements between them. One obvious constraint would be to
reject the case where both addresses are the same — a stream from an address to
itself. At first glance this looks like a mistake: why would someone pay the
gas and contract overhead to lock their own tokens and receive them back over
time when they already control them?

But there are legitimate use cases for self-custody time-locks: personal
savings commitments, vesting one's own tokens to demonstrate alignment in a
project, or algorithmic contracts that need to enforce a delay on their own
funds. Rejecting `sender == recipient` would break all of these without
preventing any actual harm — a self-stream does not create a vulnerability or
an accounting inconsistency, it is just an unusual usage pattern.

This decision was originally documented only in the README's "Deliberately
omitted validations" section, and the codebase later contained a test whose
naming implied self-streams were invalid
(`test_create_stream_rejects_self_as_recipient`, which actually tested the
contract's own address, not `sender == recipient`). This ADR formalizes what
was always intended but never explicitly decided.

### Decision

A stream where `sender == recipient` is **allowed**. The contract performs no
equality check between the two addresses. Such a stream behaves identically to
any other: the full `total_amount` is pulled from the sender (who is also the
recipient) at creation, vesting runs on the same linear schedule, the recipient
(who is also the sender) can withdraw the vested amount, and the sender (who is
also the recipient) can cancel and refund the unvested portion to themselves.

### Alternatives considered

1. **Reject `sender == recipient` with a dedicated error.** Rejected: this
   would break legitimate time-lock and self-custody use cases for no security
   benefit. A self-stream does not expose the contract or other streams to any
   risk — it is just a sender locking their own funds with a vesting schedule.
   The additional validation would add gas cost to every `create_stream` call
   (even those that pass it) and surface area to the entry point's validation
   order, for the sole purpose of forbidding a harmless edge case.

2. **Reject it implicitly by reusing the existing contract-address check.**
   Already rejected in the original implementation: the contract's own address
   is refused as any participant (sender, recipient, or token) because it would
   create unclaimable or self-referential streams, but that check is
   specifically `sender == env.current_contract_address()` and `recipient ==
   env.current_contract_address()`, not `sender == recipient`. A self-stream
   between two user addresses does not trigger it.

3. **Allow `sender == recipient` (chosen).** Zero additional validation, zero
   new error variant, no change to the entry point's signature or behavior. A
   self-stream is treated the same as any other stream and behaves correctly
   under the existing vesting and withdrawal logic. The sender locks their own
   tokens, the recipient (themself) withdraws them as they vest, and the sender
   (also themself) can cancel and refund the unvested portion. The accounting
   is consistent, the authorization checks work (`sender.require_auth()` at
   creation, `recipient.require_auth()` at withdrawal), and the event topics
   index both roles normally even though they happen to be the same address.

### Consequences

- **Self-custody time-locks are possible.** A user who wants to enforce a
  delay on their own funds — for personal savings discipline, to demonstrate
  locked commitment, or to make early withdrawal deliberate and visible via
  on-chain `cancel` events — can create a stream to themselves. The contract
  does not distinguish this from any other sender/recipient pair.

- **No protection against accidental self-streams.** A caller who
  unintentionally passes the same address twice will not receive a helpful
  error. The stream will be created, the full amount locked, and the caller
  will have to `cancel` to retrieve the unvested portion. This is consistent
  with the contract's general design: it does not try to protect callers from
  themselves; it enforces the schedule and accounting, not intent.

- **The authorization and accounting model does not need special cases.** A
  self-stream requires `sender.require_auth()` at creation and
  `recipient.require_auth()` at withdrawal, which are both satisfied by the
  same signature since the addresses are identical. The `withdrawn` and
  `total_amount` tracking work the same way, and `cancel` refunds the sender
  (who is also the recipient) correctly.

### What would change if this decision were revisited

If self-streams were later deemed undesirable, the change would be:

- Add a new `StreamError` variant, e.g. `SelfStreamNotAllowed = 14` (the next
  available code after `InvalidParticipant = 13`).
- Insert a check in `create_stream` after the existing
  `sender == this || recipient == this` test:
  ```rust
  if sender == recipient {
      return Err(StreamError::SelfStreamNotAllowed);
  }
  ```
- Update the validation-order documentation in `create_stream`'s doc comment to
  reflect where this new check falls in the sequence (it would be part of the
  participant validation step, immediately after the contract-address checks).
- Document the breaking change in CHANGELOG.md and note that existing
  self-streams are unaffected (they are already in storage), but new ones
  cannot be created.

This would be a **breaking change** to the contract's public interface (a new
rejection condition) and would require redeployment. Existing self-streams
would continue to function — nothing about their stored data or the
withdrawal/cancel logic would change — but no new self-streams could be opened
on a deployment running the updated contract.

### Related references

- [README.md § Deliberately omitted
  validations](../README.md#deliberately-omitted-validations) — the user-facing
  explanation that sender and recipient being the same is allowed.
- `contracts/stream/src/contract.rs`, `create_stream` — the participant
  validation that checks for the contract's own address but does not check
  `sender == recipient`.

## ADR: Accept Any Token Address Without an Allowlist

**Status:** Accepted

### Context

`create_stream` accepts a caller-supplied `token: Address` with no
restrictions. The contract performs no allowlist check, no registry lookup, and
no verification of the token's implementation beyond confirming that it responds
to a `transfer` call. Every stream stores the token address it was created with
and invokes that same address — with the contract's own authority — for
`withdraw`, `withdraw_amount`, and `cancel` for the entire life of the stream.

This means a sender can open a stream with any Soroban contract address,
including one that does not conform to SEP-41, charges an undisclosed fee,
reenters the stream contract from within a transfer hook, or always fails and
makes the stream permanently illiquid. The [Trust assumptions about the token
contract](../THREAT_MODEL.md#trust-assumptions-about-the-token-contract) section
of the threat model spends a full page documenting what a hostile or defective
token can do: silent short-transfers, reentrancy, permanent locking, and
balance-accounting disagreements. That is a major security consequence, and it
is a deliberate choice.

### Decision

The stream contract accepts any token address and performs no allowlist,
registry, or conformance checks. Token quality is entirely the sender's
responsibility at creation time. The contract offers no protection against a
malicious or broken token, and neither party can change the token on an
existing stream.

### Alternatives considered

1. **A hardcoded allowlist of known-good tokens in the contract.** Rejected:
   requires the contract to know every legitimate token in advance, which
   cannot scale across every asset on Stellar or every custom token a project
   might issue. An allowlist would have to be updated with every new token
   deployment, which conflicts with the immutability design (see [ADR:
   Immutable Architecture with No Admin or
   Initializer](#adr-immutable-architecture-with-no-admin-or-initializer)).
   Updating the allowlist would require redeployment — at which point the old
   contract still exists with the old list, so streams on the old deployment
   cannot benefit from the expanded coverage. A hardcoded list introduces a
   central gatekeeper role this contract was designed not to have.

2. **A registry contract that the stream contract queries.** Rejected for the
   same central-authority reason as (1), but with an additional failure mode:
   if the registry contract itself is upgraded, paused, or compromised, every
   stream contract that depends on it inherits that single point of failure.
   The registry becomes a shared choke point, and its trust assumptions
   propagate to every deployment that calls it. A registry also adds a
   cross-contract call to every `create_stream` invocation, which costs fees
   and latency, and introduces a new class of failure (registry unavailable,
   registry returns stale data) that the sender cannot control.

3. **A token conformance check run at `create_stream` time** — for example,
   attempting a zero-value transfer and verifying the result matches
   expectations. Rejected: a well-behaved zero-value dry run does not prove the
   token will behave correctly under load, with real amounts, or in the future.
   A token that passes a creation-time check can still fail later, charge an
   undisclosed fee, or reenter maliciously during an actual withdrawal. The
   check gives false confidence without eliminating the real risk. Additionally,
   Soroban's environment has no try-catch or safe sub-invocation primitive that
   would let the contract attempt a transfer and recover cleanly from a trap or
   reentrancy, so running a test transfer means accepting whatever side effects
   it triggers — which is itself a security risk if the token being tested is
   hostile.

4. **Accept any token address (chosen).** The sender chooses the token at
   `create_stream` time and is responsible for verifying it beforehand. The
   contract trusts the token's transfer call to do exactly what SEP-41 specifies
   and nothing more. If the token violates that, the stream's behavior is
   undefined and the contract offers no remedy. This is explicit: token quality
   is not the contract's concern, and the threat model documents exactly what
   can go wrong when a sender picks a bad one. The contract stays minimal, has
   no privileged decision-maker, and does not add cross-contract dependencies or
   a false-security check.

### Consequences

- **Sender due diligence is mandatory.** Before creating a stream, a sender
  must verify the token conforms to SEP-41, does not charge a transfer fee,
  does not reenter from transfer hooks, and has no issuer controls (freeze,
  claw back, mint-on-transfer) that could break the stream's accounting. The
  contract does none of this checking and provides no safety net if the sender
  skips it.
- **Token choice is irreversible.** Once a stream is created with a given
  token address, neither party can change it. If the token is later discovered
  to be defective, the only recourse is for the sender to cancel (returning the
  unvested portion) or for the recipient to withdraw whatever has already
  vested, but the stream itself cannot be migrated to a different token
  contract.
- **No central gatekeeper.** The contract never consults an allowlist,
  registry, or admin before accepting a token. Anyone can stream any Soroban
  contract address. This is consistent with the immutability and no-admin
  design (see [ADR: Immutable Architecture with No Admin or
  Initializer](#adr-immutable-architecture-with-no-admin-or-initializer)), but
  it means the contract cannot protect users from their own token choices.
- **The threat model is the sender's responsibility to read.** The [Trust
  assumptions about the token
  contract](../THREAT_MODEL.md#trust-assumptions-about-the-token-contract)
  section lists every failure mode a non-conforming token can cause. A sender
  who does not read it and streams a hostile token has no claim the contract
  failed to warn them.

### Related references

- [THREAT_MODEL.md § Trust assumptions about the token
  contract](../THREAT_MODEL.md#trust-assumptions-about-the-token-contract) —
  full explanation of what a hostile or defective token can do.
- [INTEGRATOR_OPERATIONS.md § Token due diligence
  checklist](#) (to be added) — short list of checks a sender should perform
  before choosing a token.


## ADR: Only `create_stream` Extends the Instance TTL

**Status:** Superseded by [Only `create_stream` and `topup_stream` extend the instance TTL](#adr-only-createstream-and-topupstream-extend-the-instance-ttl)

### Context

Soroban contract storage is split into instance, temporary, and persistent
regions, each with its own time-to-live (TTL) policy. The stream contract's
instance storage holds `StreamCount`, the monotonic counter that assigns every
new stream its unique id. If the instance storage expires and is archived,
that counter becomes unavailable — which means `create_stream` cannot assign
new ids, even if individual stream records (which live in persistent storage)
are still accessible.

The contract could extend the instance TTL on every entry point that touches
storage, or only on specific ones. The current implementation extends it only
in `create_stream` (`contracts/stream/src/storage.rs`,
`extend_instance_ttl`). `withdraw`, `withdraw_amount`, `cancel`, and all
read-only views do not extend it. A test
(`contracts/stream/src/tests/storage.rs`,
`withdraw_and_cancel_do_not_extend_the_instance_ttl`) pins this as intended
behavior rather than an oversight.

### Decision

Only `create_stream` extends the instance TTL. No other entry point — mutating
or read-only — does. A deployment that sees only withdrawals, cancellations,
and view calls for longer than `ENTRY_TTL` (approximately 30 days) will let
its instance storage expire, even if stream records remain live in persistent
storage. Once the instance expires, new streams cannot be created until it is
restored.

### Alternatives considered

1. **Extend on every entry point.** Rejected: every `withdraw`,
   `withdraw_amount`, `cancel`, and view call would pay the fee and latency to
   bump the instance TTL, even though the overwhelming majority of those calls
   do not need `StreamCount` at all — only `create_stream` reads it. Extending
   unconditionally would subsidize the cost of keeping `create_stream`
   available with fees extracted from operations that derive no benefit from
   it. The instance TTL would never expire on an active deployment, but
   "active" would be measured by any call, not by stream-creation activity,
   and users would pay for that insurance whether they need it or not.

2. **Extend on mutating entry points only (`create_stream`, `withdraw`,
   `withdraw_amount`, `cancel`).** Rejected for the same reason as (1), but
   with a smaller fee surface: withdrawals and cancellations are more frequent
   than creations on a mature deployment, so they would still carry most of
   the subsidy cost. The rationale for excluding views — they do not need
   `StreamCount` — applies equally to `withdraw`, `withdraw_amount`, and
   `cancel`.

3. **Extend only in `create_stream` (chosen).** The cost of keeping the
   instance alive is paid only by the operation that actually needs it. A
   deployment that creates streams regularly will keep its instance storage
   live as a side effect of normal usage, with no additional cost. A deployment
   that stops creating streams — because it has finished its use case, or
   because it has been superseded by a newer deployment (see
   [INTEGRATOR_OPERATIONS.md § Redeployment Without
   Upgradeability](INTEGRATOR_OPERATIONS.md#redeployment-without-upgradeability))
   — will let the instance expire naturally, which is correct: if no one is
   creating streams, there is no reason to pay rent on the id counter. Existing
   streams are unaffected, because stream records live in persistent storage
   with their own independent TTL, extended by `get_stream` and `set_stream`
   regardless of the instance's state (`contracts/stream/src/storage.rs`).

### Consequences

- **A quiet contract's instance will expire.** A deployment that sees no
  `create_stream` calls for longer than `ENTRY_TTL` (roughly 30 days) will
  have its instance storage archived. `withdraw`, `withdraw_amount`, `cancel`,
  and all views will continue to work against existing streams — their records
  are in persistent storage and are extended independently — but new streams
  cannot be created until the instance is restored. This is the intended
  behavior: a contract that is no longer creating streams does not need to pay
  rent on the id counter.
- **Restoration is a separate, explicit step.** If the instance expires, the
  next `create_stream` attempt will fail until someone submits a restoration
  transaction for the instance entry. Soroban RPCs and clients handle this
  automatically through simulation and fee estimation, but it is a distinct
  operation with its own fee. A deployment operator planning to create a new
  stream after a long gap should expect this one-time restore cost.
- **Per-operation costs stay minimal.** Withdrawals, cancellations, and views
  do not pay to extend storage they do not need. The instance TTL cost is borne
  only by `create_stream`, which is the entry point that derives value from it.

### Related references

- `contracts/stream/src/storage.rs`, `extend_instance_ttl` — the implementation
  that `create_stream` calls and no other entry point does.
- `contracts/stream/src/tests/storage.rs`,
  `withdraw_and_cancel_do_not_extend_the_instance_ttl` — the test that verifies
  this policy holds.
- [INTEGRATOR_OPERATIONS.md § Maximum Practical Stream
  Duration](INTEGRATOR_OPERATIONS.md#maximum-practical-stream-duration) —
  explains the TTL policy's impact on stream records themselves (which have
  their own, independent TTL in persistent storage).

## ADR: Top-Up Increases Rate and Preserves End Time

**Status:** Accepted

### Context

Senders sometimes need to add funds to an existing stream without breaking
stream identity (`id`), event history, or recipient continuity. Allowing a
sender to deposit additional tokens into a stream (`topup_stream(id,
added_amount)`) requires choosing how the added tokens affect the linear
vesting schedule (`vested = total_amount * elapsed / duration`), and which
stream lifecycle states may be topped up.

Two natural interpretations exist for adding `added_amount` to a stream:
increasing `total_amount` while keeping `end_time` fixed (increasing the
vesting rate), or keeping the vesting rate fixed and extending `end_time`. A
third option is to omit top-ups altogether and require creating a new stream.

### Decision

`topup_stream(id, added_amount)` increases `stream.total_amount` by
`added_amount` while keeping `start_time`, `cliff_time`, and `end_time`
unchanged (increasing the effective vesting rate over the original schedule).

Additionally:
- **Only the stream's `sender`** may top up (`stream.sender.require_auth()`).
- **Pending and active streams** (`!stream.cancelled && now < stream.end_time`)
  may be topped up; `stream.withdrawn` is unchanged, and `ToppedUp` is emitted
  with `(stream_id, added_amount, new_total_amount, end_time)`.
- **Cancelled and completed streams are rejected** with
  `StreamError::AlreadyCancelled` and `StreamError::StreamAlreadyCompleted`
  (`now >= stream.end_time`), respectively.
- **Amount bounds** still apply: `added_amount <= 0` rejects with
  `StreamError::InvalidAmount`, and `total_amount + added_amount > MAX_AMOUNT`
  (or `i128` overflow) rejects with `StreamError::AmountTooLarge`.

### Alternatives considered

1. **Extend the duration (preserve the vesting rate).** Compute
   `end_time' = end_time + added_amount / rate` and keep the original
   tokens-per-second rate constant. Rejected for `topup_stream`: integer division
   introduces rounding/remainder drift when `added_amount` is not a multiple of
   the rate, `cliff_time` interactions become ambiguous mid-stream, and
   extending `end_time` near or past completion complicates lifecycle semantics.
2. **Add a new stream instead of supporting top-ups.** Require the sender to
   cancel or let the existing stream finish and call `create_stream` for the
   additional amount. Rejected: this fragments recipient accounting across
   multiple stream IDs and forces recipients and integrators to track
   replacement streams for what is logically one funding relationship.
3. **Increase the rate and preserve `end_time` (chosen).** Only `total_amount`
   mutates, preserving the single-segment linear vesting formula
   `total_amount * elapsed / duration` with zero timeline distortion and a
   minimal state/storage footprint.

### Consequences

- **Retroactive vested jump:** Because `vested(t)` is computed from the current
  `total_amount` over `[start_time, end_time]`, topping up a stream that is
  already past `start_time` (and past `cliff_time`, if any) immediately
  increases `vested(now)` and `withdrawable(now)` without time advancing. The
  recipient can withdraw the newly vested difference right away.
- **Indexers cannot treat `total_amount` as immutable:** Off-chain indexers
  cannot compute `vested` solely from `Created.total_amount`; they must ingest
  `ToppedUp` events to keep `total_amount` current (see
  [INTEGRATOR_OPERATIONS.md](INTEGRATOR_OPERATIONS.md)).
- **Completed and cancelled streams remain terminal for funding:** Once
  `now >= end_time` or `cancelled == true`, `topup_stream` rejects and the
  sender must call `create_stream` to send additional funds.
- **Escrow invariant preserved:** Every accepted `topup_stream` transfers
  `added_amount` into the contract before updating `total_amount`, keeping
  contract token balance equal to the sum of `(total_amount - withdrawn)`.

### Related references

- [DESIGN_TOPUP.md](DESIGN_TOPUP.md) — full design rationale and edge cases.
- [contracts/stream/src/contract.rs](../contracts/stream/src/contract.rs) —
  `topup_stream` implementation.
- [contracts/stream/src/tests/topup.rs](../contracts/stream/src/tests/topup.rs) —
  unit and integration tests for `topup_stream`.

## ADR: Third-party withdrawal (`withdraw_to`) without destination consent

**Status:** Accepted

### Context

`withdraw` and `withdraw_amount` always transfer vested tokens to the stream's
stored `recipient` address. Recipients who manage streams from a hot wallet but
custody funds in a cold wallet, or who want to route payouts directly to a
vendor, multisig, or smart contract, would otherwise need a two-step workflow
(`withdraw` followed by `token.transfer`), incurring an extra transaction and
temporary custody at the `recipient` address.

`withdraw_to(id, destination, amount)` (evaluated in
[DESIGN_WITHDRAW_TO.md](DESIGN_WITHDRAW_TO.md)) introduces direct third-party
payouts. The key design question is what restrictions apply to `destination` and
whether `destination` must consent to receive the tokens.

### Decision

`withdraw_to(id, destination, amount)` allows the stream's `recipient` to
transfer up to the withdrawable balance to any `destination` address **except
the stream contract's own address** (`env.current_contract_address()`), which
is rejected with `StreamError::InvalidParticipant`. Passing `destination ==
stream.recipient` is permitted and behaves identically to `withdraw_amount`.

**Only the stream's `recipient` authorizes the call**
(`stream.recipient.require_auth()`). The `destination` address is **not**
required to authorize or consent to the transfer; a third party can be paid
without its prior approval, matching standard SEP-41 `token.transfer`
semantics. `stream.withdrawn` is incremented before the token transfer, and the
`Withdrawn` event records both `recipient` and `destination`.

### Alternatives considered

1. **No `withdraw_to` entry point (two-step `withdraw` + `token.transfer`).**
   Rejected: forces two transactions, higher fees, and temporary custody at the
   recipient's address.
2. **Require `destination` to also authorize (`destination.require_auth()`).**
   Rejected: dual authorization breaks the single-transaction UX (e.g., cold
   wallets or external vendors would have to co-sign every withdrawal) and is
   inconsistent with SEP-41 `token.transfer` and `create_stream`, neither of
   which requires recipient consent.
3. **Restrict `destination` further (e.g., reject contract addresses or enforce
   token trustline checks in the stream contract).** Rejected: smart-contract
   wallets and multisigs are legitimate destinations, and token-level
   constraints (such as missing trustlines) are already enforced atomically by
   the token contract's `transfer` call.
4. **Emit a separate `WithdrawnTo` event.** Rejected: splitting withdrawal
   events complicates off-chain indexers compared to including `destination` on
   the existing `Withdrawn` event.

### Consequences

- Recipients can route payouts to cold wallets, vendors, or contracts in one
  transaction without exposing those destinations as stream participants.
- Any non-contract address can receive tokens from a stream without consenting,
  and passing an incorrect or incompatible `destination` is the recipient's
  responsibility (the stream's `withdrawn` counter still increases if the token
  transfer succeeds).
- Sending tokens to the stream contract itself is prevented on-chain with
  `StreamError::InvalidParticipant`, avoiding accounting confusion where
  `withdrawn` increments while tokens remain in contract escrow.

### Related references

- [DESIGN_WITHDRAW_TO.md](DESIGN_WITHDRAW_TO.md) — full design rationale and
  validation ordering.
- `contracts/stream/src/contract.rs` (`withdraw_to`) — implementation.
- `contracts/stream/src/tests/withdrawal.rs` — unit tests covering
  third-party payouts, recipient-only authorization, and `InvalidParticipant` on
  the contract's own address.

## ADR: Only `create_stream` and `topup_stream` extend the instance TTL

**Status:** Accepted

### Context

The earlier ADR, [Only `create_stream` extends the instance
TTL](#adr-only-createstream-extends-the-instance-ttl), recorded that only
`create_stream` called `storage::extend_instance_ttl`. When `topup_stream` was
added as a sender-initiated funding entry point, it also called
`storage::extend_instance_ttl(&env)` (`contracts/stream/src/contract.rs`),
creating a discrepancy between the ADR, `contracts/stream/src/storage.rs` docs,
and the test suite (`contracts/stream/src/tests/storage.rs` only pinned
`withdraw` and `cancel` as non-extending).

### Decision

Only `create_stream` and `topup_stream` extend the instance TTL via
`storage::extend_instance_ttl`. All other mutating entry points (`withdraw`,
`withdraw_amount`, `withdraw_to`, `withdraw_many`, `cancel`) and all read-only
views do **not** extend the instance TTL.

`topup_stream` is a sender-initiated funding operation on an active or pending
stream. Extending the instance TTL on `topup_stream` keeps the contract
instance (and `StreamCount`) alive while senders are actively funding streams,
without imposing instance-bump fees on recipient withdrawals, sender
cancellations, or view calls.

### Alternatives considered

1. **Remove `extend_instance_ttl` from `topup_stream` so only `create_stream`
   extends it.** Rejected: changing deployed behavior would alter the TTL
   guarantees for deployments that top up existing long-running streams
   regularly without creating new ones, and `topup_stream` is already a
   sender-funded capital deposit similar to `create_stream`.
2. **Extend the instance TTL on all mutating entry points.** Rejected for the
   same reason as in the superseded ADR: high-frequency withdrawals and
   cancellations do not read `StreamCount` and should not subsidize instance
   rent.

### Consequences

- Deployments that either create new streams or top up existing streams at least
  once per `BUMP_THRESHOLD` ledgers keep the instance entry alive.
- Deployments that see only withdrawals, cancellations, and view calls for
  longer than `ENTRY_TTL` will still have the instance archived until restored,
  while existing persistent stream entries remain unaffected.

### Related references

- `contracts/stream/src/contract.rs` (`create_stream`, `topup_stream`) — the
  two entry points that call `storage::extend_instance_ttl`.
- `contracts/stream/src/storage.rs` — module-level and `DataKey::StreamCount`
  documentation describing instance TTL extension.
- `contracts/stream/src/tests/storage.rs` (`topup_stream_extends_the_instance_ttl`
  and `withdraw_and_cancel_do_not_extend_the_instance_ttl`) — tests pinning both
  sides of the policy.

## ADR: No batch summary event for batch creation

- **Status**: Accepted
- **Context**: `create_streams` creates several streams and publishes one
  `Created` event per entry. An indexer that wants to present a payroll run as
  one action can infer the group from the transaction hash, but a separate
  batch summary event would make that grouping explicit.
- **Decision**: Keep the existing per-stream `Created` events and do not add a
  batch summary event. Streams created by one `create_streams` call share a
  transaction hash, which is sufficient to group them off-chain. No event shape
  is added and the public event interface is unchanged.
- **Consequences**:
  - A 20-entry batch emits 20 `Created` events and incurs no extra event cost;
    the existing `create_streams` budget test covers the full batch cost.
  - Indexers that need a payroll-run identifier group `Created` events by
    transaction hash or store their own batch metadata.
  - The ADR log, design note, README, and CHANGELOG record the outcome.
- **Related references**:
  - `docs/DESIGN_BATCH_STREAM_CREATION.md`
  - `contracts/stream/src/tests/budget.rs`
  - `contracts/stream/src/tests/batch_creation.rs`

## ADR: Batch creation reports entry errors before the combined amount

- **Status**: Accepted
- **Context**: `create_streams` can fail because an individual entry is
  invalid or because the combined amount exceeds `MAX_AMOUNT`. The order of
  those checks decides which error wins when both apply.
- **Decision**: Validate every entry in input order first, then sum the amounts
  with checked arithmetic and enforce `MAX_AMOUNT`. An entry validation error
  takes precedence over a combined-amount error; `AmountTooLarge` for the
  aggregate is returned only after all entries pass. No behavior change is made
  to the existing order.
- **Consequences**:
  - Callers get the first invalid entry error even when the batch total would
    also exceed `MAX_AMOUNT`.
  - A batch whose entries are all individually valid but whose summed amount
    exceeds `MAX_AMOUNT` fails with `AmountTooLarge`.
  - The order is documented on `create_streams` and in the design note, and is
    pinned by `create_streams_reports_entry_errors_before_combined_amount`.
- **Related references**:
  - `docs/DESIGN_BATCH_STREAM_CREATION.md`
  - `contracts/stream/src/contract.rs` (`create_streams`)
  - `contracts/stream/src/tests/batch_creation.rs`

## ADR: `withdrawable_many` reports unknown ids as `0`

- **Status**: Accepted
- **Context**: `withdrawable(id)` returns `StreamNotFound` for an unknown id,
  `get_streams` returns `None`, and `withdrawable_many` returns `0`. A caller
  cannot tell an unknown stream from a stream with nothing to withdraw by using
  `withdrawable_many` alone.
- **Decision**: Keep `0` for unknown ids in `withdrawable_many`. The batch view
  stays infallible per entry so one stale id does not fail a whole dashboard
  query. Callers that need to distinguish the cases use `get_streams` or
  `stream_exists`. The README and the function docs state this.
- **Consequences**:
  - No behavior or ABI change.
  - The behavior is pinned by
    `withdrawable_many_returns_zero_for_unknown_ids_while_withdrawable_errors`.
- **Related references**:
  - `contracts/stream/src/contract.rs` (`withdrawable_many`)
  - `contracts/stream/src/tests/views.rs`

## ADR: Cancellation Rewrites the Stored Schedule in Place

**Status:** Accepted

### Context

`cancel` stops a stream early and must freeze the remaining balance so no
further tokens vest. The stored `Stream` record has no separate original
schedule fields. The implementation therefore rewrites the existing schedule in
place: it sets `total_amount` to the vested amount, clamps `start_time` and
`cliff_time` to `min(original, now)`, and sets `end_time` to `now`.

After cancellation, `get_stream` no longer returns the schedule that was
originally agreed. Clients that need to display the original start, cliff, or
end time must consult emitted events.

### Decision

Keep the in-place rewrite rather than adding original-schedule fields to
`Stream`. The rewrite avoids a storage and ABI migration and keeps the existing
record layout and lifecycle invariants intact. When `cancel` succeeds at ledger
timestamp `now`:

- `total_amount` becomes the amount vested at `now` (possibly `0` if nothing
  has vested yet).
- `start_time` becomes `min(original_start_time, now)`.
- `cliff_time` becomes `min(original_cliff_time, now)`.
- `end_time` becomes `now`.
- `cancelled` becomes `true`.
- `sender`, `recipient`, `token`, `withdrawn`, `created_at`, and `reference`
  are left unchanged.

The original schedule remains available in the event history:

- `Created` records the initial `total_amount`, `start_time`, `end_time`, and
  `cliff_time` (along with the stream's `created_at` and `reference`).
- Each `ToppedUp` records `added_amount`, `new_total_amount`, and
  `new_end_time`. Under the top-up rate model, `new_end_time` equals the
  original end time, and the latest `new_total_amount` is the total in force
  before cancellation.
- `Cancelled` records the final settlement (`recipient_amount` and
  `sender_refund`) but does not carry the original schedule.

Indexers and clients can reconstruct the original schedule from `Created` and
apply any `ToppedUp` events in ledger order. A topped-up stream cannot recover
its pre-cancellation total from `get_stream` alone, because `total_amount` is
overwritten by the top-up and then rewritten again by cancellation.

### Alternatives considered

1. **Add original-schedule fields to `Stream` and preserve them through
   cancellation.** This would keep everything in `get_stream`, but it changes
   the public `Stream` layout and persistent storage format, requiring a
   migration for existing streams and regenerated clients. Rejected: the
   original values are already in immutable events, and rewriting the current
   schedule keeps the cancellation arithmetic and views simple.
2. **Stop rewriting the schedule and derive cancellation behavior from
   `cancelled` plus a new cancellation timestamp.** This also requires new
   storage and ABI fields and changes how every vesting and progress view treats
   a cancelled stream. Rejected for the same migration and complexity reasons.

### Consequences

- `get_stream` after cancellation reflects the frozen settlement state, not the
  original schedule. Clients showing the agreed schedule must read `Created` and
  `ToppedUp` events.
- The stored schedule remains internally consistent: after cancellation
  `start_time <= end_time` (they are equal when cancellation precedes the
  original start), `cliff_time` stays within `[start_time, end_time]`, and no
  further vesting is possible.
- `total_amount` can be `0` on a cancelled stream when nothing had vested (for
  example before `start_time` or before `cliff_time`); it is never negative and
  never exceeds `MAX_AMOUNT`.

### Related references

- [README.md § Worked example: `cancel`](../README.md#worked-example-cancel) —
  user-facing description of the rewritten fields and event history.
- [README.md § `locked`: a precise figure, not a synonym for "still
  escrowed"](../README.md#locked-a-precise-figure-not-a-synonym-for-still-escrowed) —
  view behavior after cancellation.
- [THREAT_MODEL.md § Invariants](../THREAT_MODEL.md#invariants) — accounting
  and schedule invariants covering the rewritten fields.
- `contracts/stream/src/contract.rs`, `cancel` — in-place rewrite implementation.
- `contracts/stream/src/tests/cancellation.rs` — tests pinning rewritten fields
  and event preservation.
