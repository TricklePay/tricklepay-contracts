# Contributing to TricklePay Contracts

Thank you for your interest in improving the TricklePay contracts. This short
guide covers the local setup, the checks that must pass, and how to open a pull
request for this repository.

TricklePay's broader contribution conventions — coding standards, the commit and
review process, governance, and where each piece of the project lives — are in the
[shared contribution guide](https://github.com/TricklePay/docs/blob/main/CONTRIBUTING.md).
Please read it before you start. This file only adds what is specific to this
repository and should be kept short rather than duplicating the shared guide.

> **Security**: this repository holds fund-moving code. Do **not** open a public
> issue for a security vulnerability — follow the responsible disclosure process in
> [SECURITY.md](SECURITY.md) instead.

For documentation problems, use the
[documentation issue template](.github/ISSUE_TEMPLATE/documentation.md) and
include the affected file, the claim in question, and supporting evidence.

## Setup

Prerequisites:

- **Rust stable** with the `wasm32v1-none` target. `rust-toolchain.toml`
  selects the moving `stable` channel, not an exact compiler version; install
  the toolchain and target with [rustup](https://rustup.rs). The reproducible
  WASM build instructions were verified with Rust 1.96.0, so record and use the
  same compiler version when reproducing a deployment build.
- **The [Stellar CLI](https://developers.stellar.org/docs/tools/cli)** (`stellar-cli`), pinned to version `25.2.0` to match Soroban SDK `25.3.2` compatibility. Install the pinned version with:
  ```bash
  cargo install --locked stellar-cli --version 25.2.0
  ```
  Only needed if you plan to deploy to a network, run `make snapshot`, or run `make verify-deployment`. Using an unpinned or mismatched CLI version can cause CLI flag drift or XDR decoding errors.

Clone and build:

```bash
git clone https://github.com/TricklePay/tricklepay-contracts.git
cd tricklepay-contracts
cargo test
```

## Required checks

All of the following must pass before opening a pull request:

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo audit --deny warnings
bash ./scripts/check-release-overflow.sh
./scripts/diff-interface.sh
```

> **Tip:** You can use the project's cargo aliases (defined in `.cargo/config.toml`) for shorter commands: `cargo fmt-check`, `cargo lint`, and `cargo test`. These run the exact same checks as the `Makefile` targets.

### Optional pre-commit hook

An opt-in Git `pre-commit` hook is available in `scripts/hooks/pre-commit` (installed via `scripts/install-hooks.sh`). It is never installed automatically. When staged Rust changes (`.rs`, `Cargo.toml`, or `Cargo.lock`) are present, it runs `cargo fmt --check` and `cargo clippy --locked --all-targets -- -D warnings`.

Install it with:

```bash
make install-hooks
```

Skip it for a single commit with `SKIP_PRE_COMMIT_HOOKS=1`:

```bash
SKIP_PRE_COMMIT_HOOKS=1 git commit -m "..."
```

Remove it with:

```bash
git config --unset core.hooksPath
```

## Makefile Targets

The repository includes a `Makefile` that automates local development, linting, testing, and deployment checks. Run `make` or `make help` to display a summary of available targets.

The table below lists every target defined in the `Makefile`, along with its purpose and when to run it:

| Target | Description / Purpose | When to run |
| :--- | :--- | :--- |
| `help` | Displays available targets and their inline documentation. | Run to discover available targets or verify target syntax. |
| `all`, `check` | Runs the full verification pipeline: manifest check, formatting check, clippy lint, tests, security audit, and interface diff check. | Run locally before opening a pull request. |
| `check-manifest` | Verifies that Cargo manifests parse correctly without resolving remote dependencies (`cargo metadata --no-deps --locked`). | Run when updating `Cargo.toml` or before submitting a PR. |
| `fmt` | Automatically formats all Rust source files in place (`cargo fmt`). | Run during development to enforce consistent code styling. |
| `fmt-check` | Checks that all Rust code conforms to formatting standards without modifying files (`cargo fmt --check`). | Run in CI and before opening a pull request. |
| `lint` | Runs Clippy across all targets and denies all warnings (`cargo clippy --all-targets -- -D warnings`). | Run before submitting code changes to catch lint issues. |
| `install-hooks` | Installs the opt-in Git `pre-commit` hook from `scripts/hooks/`. | Run once if you want `fmt` and `clippy` checked automatically on staged Rust changes. |
| `lint-scripts` | Validates shell syntax with `bash -n` and lints all scripts in `scripts/` using ShellCheck. | Run whenever modifying or creating scripts in `scripts/`. |
| `test` | Executes the complete test suite including unit tests and proptest invariant suites (`cargo test`). | Run during development and before submitting any pull request. |
| `coverage` | Generate test coverage reports using `cargo-llvm-cov`. | Run to inspect test coverage across contract modules. |
| `coverage-html` | Generate HTML test coverage report and open in browser. | Run for detailed line-by-line visual coverage inspection. |
| `mutants` | Run mutation testing on pure modules (`vesting.rs` and `status.rs`). | Run to verify test suite thoroughness on pure arithmetic and state logic. |
| `audit` | Audit dependencies for known vulnerabilities. | Run when updating dependencies or before releasing. |
| `deny` | Check licenses, bans, and sources with `cargo-deny`. | Run when dependencies or `deny.toml` change. |
| `machete` | Reports dependencies that no source file uses (`cargo machete`, also run in CI). | Run when adding or removing a dependency. |
| `typos` | Checks spelling in code, comments and Markdown using `_typos.toml` (`typos`, also run in CI). | Run when editing documentation or doc comments. |
| `check-markdown-links` | Scans relative Markdown links and heading anchors across documentation files for broken references. | Run when writing or editing documentation files. |
| `test-markdown-links` | Runs unit tests for `scripts/check-markdown-links.py` (`python3 scripts/test_check_markdown_links.py`). | Run when modifying the Markdown link checker script. |
| `docs` | Builds Rust documentation for crate packages, treating any rustdoc warnings as errors (`RUSTDOCFLAGS="-D warnings" cargo doc --no-deps`). | Run when updating doc comments on contract items, types, or errors. |
| `build` | Compiles a native debug build (`cargo build`). | Run for fast local compilation and syntax verification. |
| `wasm` | Produces an optimized release WebAssembly binary (`cargo build --locked --release --target wasm32v1-none`). | Run before deployment or when updating the contract interface snapshot. |
| `wasm-hash` | Builds the locked release WASM and outputs its canonical SHA-256 hash. | Run when generating deployment records or verifying build reproducibility. |
| `size` | Reports the compiled release WASM file size in bytes and human-readable format. | Run after changing contract code to monitor binary size and deployment costs. |
| `snapshot` | Compiles the release WASM and inspects its interface to update `docs/interface.txt`. | Run whenever contract entry points, types, or error codes are intentionally modified. |
| `clean` | Deletes build artifacts in the `target/` directory (`cargo clean`). | Run when troubleshooting compiler state or freeing up disk space. |
| `deploy` | Builds and deploys the contract to testnet (`./scripts/deploy.sh $(IDENTITY)`). | Run when deploying a tested build to the Stellar testnet. |
| `verify-deployment` | Compares a deployed on-chain contract's WASM hash against the local build (`./scripts/verify-deployment.sh $(CONTRACT_ID) $(NETWORK)`). | Run to verify deployment integrity on a network. |

For resource-budget changes, read
[docs/RESOURCE_BUDGETS.md](docs/RESOURCE_BUDGETS.md). Run
`./scripts/resource-budget-report.sh` to print the measured values used when
reviewing a ceiling raise.

### Optional tooling targets

The targets below call tools that are not installed by the default Rust toolchain. Their descriptions match the target descriptions printed by `make help`. Install the listed tool before running the target locally.

| Target | Install requirement | Run by CI? |
| :--- | :--- | :--- |
| `coverage` | `cargo-llvm-cov` and the LLVM tools component (`cargo install cargo-llvm-cov --locked` and `rustup component add llvm-tools-preview`). | Yes. The `coverage` job in `.github/workflows/ci.yml` runs `cargo llvm-cov` on pull requests, pushes to `main`, and the weekly schedule, then uploads the LCOV and HTML reports. |
| `coverage-html` | The same tools as `coverage`, plus a local desktop browser for `--open`. | Not as a Make target. The `coverage` job in `.github/workflows/ci.yml` already generates `target/llvm-cov/html` and uploads it. |
| `mutants` | `cargo-mutants` (`cargo install cargo-mutants --locked`). | Scheduled and manual only. `.github/workflows/mutants.yml` runs it weekly and through `workflow_dispatch`, not on pull requests, and uploads `mutants.out/`. |
| `deny` | `cargo-deny` (`cargo install cargo-deny --locked`). | Yes. The `deny` job in `.github/workflows/ci.yml` runs `cargo deny check` on pull requests, pushes to `main`, and the weekly schedule. |
| `audit` | `cargo-audit` (`cargo install cargo-audit --locked`). | No. `.github/workflows/ci.yml` installs `cargo-audit` in the `clippy` job but does not run `cargo audit`; run `make audit` locally (it is also part of `make check`). |

CI runs formatting, clippy, tests, `cargo deny`, `cargo machete`, `typos`, rustdoc, coverage, shell linting, the Markdown link checker and its unit tests, the interface snapshot check, and the WASM size check on pull requests, pushes to `main`, and the weekly schedule. Mutation testing runs in its scheduled workflow, and `cargo audit` is not currently executed by CI. The audit command uses the allowlist in `.cargo/audit.toml`.

The Markdown link checker can also be run locally with:

```bash
python3 scripts/check-markdown-links.py
python3 scripts/test_check_markdown_links.py
```

The workflow declares `permissions: contents: read`. New jobs must add only the
permissions they actually need rather than relying on the repository default.

### Linting GitHub Actions workflows

When editing files under `.github/workflows/`, run [`actionlint`](https://github.com/rhysd/actionlint)
locally (with `shellcheck` installed so inline `run:` blocks are checked too) to
catch syntax, expression, and shell errors before pushing:

```bash
# Install actionlint (for example via Homebrew, Go, or a prebuilt release tarball):
#   brew install actionlint
#   go install github.com/rhysd/actionlint/cmd/actionlint@v1.7.12
actionlint .github/workflows/*.yml
```

The vesting and status property tests use Proptest's default 256 cases per
property. To run more cases before a release or after changing property-tested
logic, set `PROPTEST_CASES` for the test command:

```bash
PROPTEST_CASES=10000 cargo test
```

In PowerShell, use:

```powershell
$env:PROPTEST_CASES = "10000"; cargo test
```

When Proptest finds a failure, it saves the seed under the relevant source
directory's `proptest-regressions/` folder (for example,
`contracts/stream/src/proptest-regressions/` for the vesting and status
properties). Proptest replays saved failures automatically when that property
runs again. To rerun just one property, pass its test name to Cargo, for
example `cargo test vested_between_zero_and_total`.

## Fuzz testing

The repository includes a fuzz target under `fuzz/` for the vesting arithmetic calculations (`vested_amount`, `withdrawable_amount`, and `settlement`) using [`cargo-fuzz`](https://github.com/rust-fuzz/cargo-fuzz). Inputs are restricted to values that `create_stream` accepts (`total_amount > 0 && total_amount <= MAX_AMOUNT`, `start_time < end_time`, `cliff_time >= start_time && cliff_time <= end_time`).

Install `cargo-fuzz` (requires a Rust nightly toolchain):

```bash
cargo install cargo-fuzz
```

Run the vesting arithmetic fuzz target:

```bash
cargo +nightly fuzz run vesting
```

To limit execution time (for example, 60 seconds):

```bash
cargo +nightly fuzz run vesting -- -max_total_time=60
```

A second target, `topup_withdraw`, replays a random sequence of top-ups and withdrawals on a model stream and checks after every step that vested never exceeds the total and withdrawn never exceeds vested:

```bash
cargo +nightly fuzz run topup_withdraw -- -max_total_time=60
```


If you intentionally changed the contract interface, update the snapshot before opening your PR:
```bash
make wasm
stellar contract info interface --wasm target/wasm32v1-none/release/tricklepay_stream.wasm --output rust > docs/interface.txt
```
The equivalent target is `make snapshot`. Run `make check-markdown-links` when
changing documentation, and use `./scripts/verify-deployment.sh CONTRACT_ID=C... NETWORK=testnet`
to compare a deployment with the local build.

## Contract documentation in the deployed spec

Rustdoc comments on `#[contractimpl]` items, `#[contracttype]` types, and
`#[contracterror]` errors are included in the deployed WASM spec. They increase
the binary size and deployment fee, so keep them concise. Use `make size` to
check the binary size, `make size-budget` to check it against
[`wasm-size-budget.txt`](wasm-size-budget.txt), and `make snapshot` to inspect
and update the interface snapshot.

## Testing

**Tests must control the ledger clock explicitly.** A test may never depend on
wall-clock time: do not read the current time, do not sleep to let time pass,
and do not assert against a duration measured in real seconds.

`Env::default()` starts the test ledger at a fixed timestamp, and the suite only
moves time forward by assigning it. Time in a test is therefore a value you
choose, not a value that drifts.

The contracts have two clocks, and `StreamTest` in
[`contracts/stream/src/tests/helpers.rs`](contracts/stream/src/tests/helpers.rs) exposes a helper
for each:

| Helper | Underlying call | Use it for |
| ------ | --------------- | ---------- |
| `set_time(ts)` | `env.ledger().set_timestamp(ts)` | the stream schedule: start, cliff, withdrawal eligibility |
| `set_sequence(seq)` | `env.ledger().set_sequence_number(seq)` | entry lifetimes, which are counted in ledgers rather than seconds |

`withdraw_releases_vested_in_steps` is the reference example. It creates a
stream, then steps the clock to the midpoint, the three-quarter point, and the
end, asserting the exact amount released at each step:

```rust
let t = StreamTest::setup(1_000);
t.set_time(100);
let id = t.contract.create_stream(
    &t.sender,
    &t.recipient,
    &t.token_address,
    &1_000,
    &100,
    &1_100,
    &100,
);

// Midpoint: half has vested.
t.set_time(600);
assert_eq!(t.contract.withdraw(&id), 500);
assert_eq!(t.token.balance(&t.recipient), 500);
```

When you need the raw API, `env.ledger().set_timestamp(...)` is equivalent; a
few tests in the same file call it directly.

### Why time-dependent tests are rejected

A test that reads the host clock has no stable answer, so the suite stops being
a signal:

- **The result depends on when it runs.** The same code passes and fails
  depending on machine speed, load, and clock resolution. A boundary case such
  as "is the current time still before the cliff?" then resolves differently on
  a busy CI runner, and the failure surfaces far from its cause.
- **The interesting cases are unreachable.** Stream behaviour is defined across
  a timeline: before the start, at a cliff, mid-stream, exactly at the end, and
  after it. You cannot wait for those moments, and pinning a stream to the host
  clock only ever exercises whichever one the test happens to run at. Assigning
  the timestamp makes each case a single line.
- **The suite gets slower.** A test that sleeps pays that sleep on every run,
  locally and in CI, to reach a timestamp you could have assigned outright.

This also keeps the tests honest about the contracts. Contract code reads the
current time from the ledger (`env.ledger().timestamp()`, for example in
`create_stream` and `withdraw`) and never from the host. A test that injects a
host timestamp would break the assumption the rest of the suite relies on, and
could let a regression that reintroduced wall-clock time into the contract pass
unnoticed.

### Writing a test for a new behaviour

All tests live in [`contracts/stream/src/tests/`](contracts/stream/src/tests/)
 — the suite is split into one module per area (see `tests/mod.rs`), so the fastest way to learn its conventions is to read
the tests around the behaviour you are touching. `StreamTest::setup` builds the
whole environment for you: a registered stream contract, a Stellar asset
token, a sender funded with the balance you pass, and `mock_all_auths()` so
calls do not need signatures.

A new test is usually four steps:

1. **Build the fixture.** `StreamTest::setup(sender_balance)` returns `t`, a
   struct with the contract client (`t.contract`), the token client (`t.token`),
   the participant addresses (`t.sender`, `t.recipient`), and the clock helpers.
2. **Pin the clock, then create the stream.** Call `t.set_time(...)` before
   `create_stream`: the contract rejects a window whose end is already in the
   past, so the schedule only exists once the clock is where you want it. Most
   tests use the window `start = 100`, `end = 1_100` with `cliff = 100`, which
   is the no-cliff case (`cliff_time == start_time`). Pass explicit timestamps
   as plain numbers rather than computing them from the current time.
3. **Act and assert on the schedule.** Advance the clock with `t.set_time(...)`
   to each point of interest — before the start, at a cliff, the midpoint, the
   exact end, past the end — and assert the exact amount at each step with
   `assert_eq!`. Put a comment above each step naming the moment, as
   `withdraw_releases_vested_in_steps` (the reference example above) does.
4. **Assert rejections change nothing.** For a call that must fail, use the
   generated `try_` client method and expect the typed error, then assert the
   balances and stored state are untouched:

   ```rust
   let balance_before = t.token.balance(&t.recipient);
   assert_eq!(
       t.contract.try_withdraw_amount(&id, &400),
       Err(Ok(StreamError::InsufficientBalance))
   );
   assert_eq!(t.token.balance(&t.recipient), balance_before);
   ```

   The double `Err(Ok(...))` shape is how the SDK client reports a contract
   error from a `try_` call: outer layer for the invocation, inner for the
   decoded `StreamError`. Never assert on panics for errors the contract
   returns as values.

Putting it together — a test that the cliff withholds everything until
`cliff_time` and then releases the accrued amount at once:

```rust
/// Withholding before the cliff, then the one-step release at the cliff.
#[test]
fn nothing_is_withdrawable_before_the_cliff() {
    // A fresh contract, token, and funded sender; auth is mocked.
    let t = StreamTest::setup(1_000);

    // Pin the clock before creating the stream: the schedule's end must
    // be in the future at creation.
    t.set_time(100);

    // The standard window [100, 1100] with the cliff at 600. Cliff equal
    // to start (100) would be the no-cliff case.
    let id = t.contract.create_stream(
        &t.sender,
        &t.recipient,
        &t.token_address,
        &1_000,
        &100,
        &1_100,
        &600,
    );

    // Past the start, before the cliff: the gate withholds everything.
    t.set_time(300);
    assert_eq!(t.contract.withdrawable(&id), 0);

    // At the cliff the accrued amount unlocks at once and vesting
    // continues linearly from there.
    t.set_time(600);
    assert_eq!(t.contract.withdrawable(&id), 500);
    assert_eq!(t.contract.withdraw(&id), 500);
    assert_eq!(t.token.balance(&t.recipient), 500);
}
```

Conventions the suite expects:

- **Name the behaviour, not the entry point.** `withdraw_at_exact_end`, not
  `test_withdraw_2`. A reader should know what passing means from the name.
- **Give every test a doc comment** stating the property it pins, like the
  tests around the storage TTL do.
- **Timestamps are values you choose.** Write `100` and `1_100` directly;
  never derive a timestamp from another reading of the clock.
- **Assert on state, not just return values.** Pair an amount with the token
  balances (`t.token.balance(&t.recipient)`, `t.token.balance(&t.contract.address)`)
  so a transfer bug cannot hide behind a correct number.
- **Prefer a fixture helper before reaching for the raw ledger API.**
  `StreamTest` also exposes `set_sequence` for ledger lifetimes, and storage
  introspection such as `stream_ttl`, `persistent_has`, and `set_stream_count`
  for boundary cases no entry point can reach; read the fixture in
  `tests/helpers.rs` before duplicating one of them.

When a property test finds a failing input, force-add its generated file from
`proptest-regressions/` together with the fix for that failure, using
`git add -f <path-to-regression-file>`. These files are ignored by default, so
force-adding is required to share the regression seed with every contributor.

For events, use the fixture helpers instead of decoding XDR by hand:
`event_publishers()` returns who published the latest invocation's events in
order (the token contract's transfer, then the stream contract's own event),
and `assert_latest_stream_event_topics` compares the latest event's topics and
data against an expected `ContractEvent`.

When you are done, run the required checks above — `cargo fmt --check`,
`cargo clippy --locked --all-targets -- -D warnings`, and `cargo test --locked`, or
`make check` (which runs manifest verification, code formatting, clippy linting,
unit tests, dependency audit, markdown link checks, script linting, and interface
diff verification) — before opening the pull request.

## Commit messages

Start every commit subject with a type prefix, a colon, and a short summary in
the imperative mood, lowercase, with no trailing period:

```text
<type>: <summary>
```

| Type       | Use for                                                        |
| ---------- | -------------------------------------------------------------- |
| `feat`     | a new contract behaviour or entry point                        |
| `fix`      | a bug fix in contract code                                     |
| `test`     | adding or changing tests only                                  |
| `docs`     | README, guides, and doc comments                               |
| `refactor` | a code change that does not alter behaviour                    |
| `style`    | formatting only (`cargo fmt`)                                  |
| `build`    | toolchain, `Cargo.toml`, `Makefile`, or build scripts          |
| `ci`       | CI workflow configuration                                      |
| `chore`    | maintenance that fits none of the above                        |

For example:

```text
fix: reject cancel on a completed stream
test: add withdraw_amount boundary tests
docs: document the storage lifetime constants
```

Issues often suggest a commit message. Use it as written when it fits the
change. Reference the issue in the commit body or the pull request description
(`Closes #123`), not in the subject.

An optional scope in parentheses is allowed, for example `test(stream): ...`.
The allowed types and scopes are listed in
[`.github/commit-types.json`](.github/commit-types.json); add a scope there in
the same pull request that first needs it.

Pull request titles become merge commit subjects, so the **PR title** workflow
checks every title against this format when a pull request is opened or
edited. The **Linked issue** workflow requires the description to close an open
issue in this repository with a closing keyword (`Closes #123`, `Fixes #123`
or `Resolves #123`).

## Spelling and unused dependencies

CI runs [`typos`](https://github.com/crate-ci/typos) over code, comments and
Markdown, and [`cargo machete`](https://github.com/bnjbvr/cargo-machete) to
report dependencies no source file uses. Run them locally with `make typos` and
`make machete`.

- If `typos` flags a correct project term, add it to `[default.extend-words]`
  in [`_typos.toml`](_typos.toml) with a comment saying what it means.
- If `cargo machete` flags a dependency that is used in a way it cannot see
  (for example only inside a macro), ignore it in that crate's `Cargo.toml`
  with the reason next to it:

  ```toml
  [package.metadata.cargo-machete]
  # <crate> is only referenced from generated code.
  ignored = ["<crate>"]
  ```

## How to open a pull request

1. Create a branch from `main`, named after the issue you are working on
   (for example `chore/issue-165`).
2. Make a focused change and run the checks above.
3. If your change modifies contract ABI, user-facing behavior, or fixes a bug, update `CHANGELOG.md` per the guidelines below.
4. Push the branch to your fork and open a pull request against `main`.
5. Describe the change, the motivation, and how you verified it, and link the
   issue you are addressing (for example `Closes #123`). If your pull request modifies contract logic, ensure it meets the [Contract change checklist](#contract-change-checklist).
6. Be responsive to review feedback; follow-up commits during review are fine.

## Contract change checklist

When your pull request changes contract logic or interface, please verify:

- [ ] **Tests:** New or changed behavior is covered by tests that control the ledger clock explicitly.
- [ ] **Changelog:** The change is documented in `CHANGELOG.md` following the guidelines below.
- [ ] **Interface:** If the contract interface changed, the snapshot in `docs/interface.txt` has been updated and `make check` passes.

## Updating the changelog

Contributions must update [`CHANGELOG.md`](CHANGELOG.md) under the `## [Unreleased]` section whenever a pull request introduces:

- **Public ABI Changes**: New or modified contract entry points, changes to `StreamError` codes or variants, or additions/modifications to event payloads (prefix entry with `**ABI:**`).
- **User-facing Behavior Changes**: Modifications to validation rules, timing or schedule semantics, refund behaviors, or contract parameter caps.
- **Bug Fixes or Breaking Changes**: Fixes to contract logic or state handling, or removal/retirement of existing behaviors or error codes.

### Changelog Entry Format

Entries in [`CHANGELOG.md`](CHANGELOG.md) must follow [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) standards under `## [Unreleased]` using one of the existing subheadings (`### Added`, `### Changed`, `### Deprecated`, `### Removed`, `### Fixed (non-ABI)`).

Format ABI entries with the bold `**ABI:**` tag, function or error signature, description, and date:

```markdown
- **ABI:** `create_stream(sender, recipient, token, total_amount, start_time, end_time, cliff_time) → u64` — description of function. Added YYYY-MM-DD.
- **ABI:** `StreamError::InvalidParticipant`, error code `13`. Description of validation error. Added YYYY-MM-DD.
```

Format non-ABI behavior changes or bug fixes concisely:

```markdown
- Clarified README around cliff/no-cliff semantics so stream boundaries are easier to reason about.
- `create_stream` now validates that `total_amount` does not exceed `i64::MAX`. Fixed YYYY-MM-DD.
```

## Release process

Releases are cut by the maintainers (`@TricklePay/maintainers`, see
[CODEOWNERS](.github/CODEOWNERS)), not by the author of an individual pull
request. A release happens when the maintainers decide the accumulated
`## [Unreleased]` changes in `CHANGELOG.md` are ready to ship — there is no
fixed schedule.

### Cutting and tagging a release

1. Confirm `main` is green by running the release checks: `make release-check` (manifest, locked build, WASM hash verification, and changelog entry check). This ensures the committed `docs/interface.txt` matches a fresh `make wasm` build.
2. Pick the version number under
   [Semantic Versioning](https://semver.org/spec/v2.0.0.html): a breaking
   interface change (see
   [docs/INTEGRATOR_OPERATIONS.md § Interface Stability Policy](docs/INTEGRATOR_OPERATIONS.md#interface-stability-policy))
   is a major bump once the project is at `1.0.0` or later; before `1.0.0`,
   follow the usual pre-1.0 convention of treating a breaking change as a
   minor bump and everything else as a patch.
3. In a release commit on `main`:
   - Rename `## [Unreleased]` in `CHANGELOG.md` to `## [X.Y.Z] - YYYY-MM-DD`,
     and open a new, empty `## [Unreleased]` section above it for whatever
     comes next.
   - Bump `version` in the workspace `Cargo.toml` to match.
4. Use `./scripts/release-tag.sh` to verify the release, compute the WASM hash,
   and draft the release notes with the hash and commit reference. The script
   refuses to run on a dirty working tree, runs the release checks, and asks for
   confirmation before creating the annotated tag. The tag includes the full
   changelog section and WASM hash in its annotation so a tag alone names a
   reproducible, verifiable build.

### How a tag relates to a deployed contract

A tag names a point in source history, **not** a deployed contract address —
the two are linked only through the reproducible build:

- The tagged commit, built with the same exact compiler version and target
  (`wasm32v1-none`) used for deployment, produces the corresponding WASM binary
  and SHA-256 hash. The build instructions in this repository were verified
  with Rust 1.96.0; `rust-toolchain.toml` selects the moving `stable` channel,
  so check the compiler version used for the deployment rather than assuming
  the current stable compiler will match (see
  [Verifying a deployment](README.md#verifying-a-deployment)).
- Deploying that WASM (`make deploy IDENTITY=...` / `scripts/deploy.sh`)
  creates a contract at a new address — the `C...` address the deploy script
  prints. Because the contract has no upgrade path (see
  [docs/INTEGRATOR_OPERATIONS.md § Redeployment Without Upgradeability](docs/INTEGRATOR_OPERATIONS.md#redeployment-without-upgradeability)),
  that address and the tag it was built from stay fixed to each other for
  the life of that deployment.
- The same tag can be deployed more than once — once per network (testnet,
  mainnet, a future chain), or again on the same network if a redeployment
  is needed — and each deployment gets its own address. There is
  deliberately no registry inside the contract mapping tags to addresses;
  record which tag, network, and address go together wherever deployments
  are announced, following the migration flow in
  [docs/INTEGRATOR_OPERATIONS.md § Redeployment Without Upgradeability](docs/INTEGRATOR_OPERATIONS.md#redeployment-without-upgradeability).
- To check whether a live contract matches a given tag: fetch its bytecode
  (`stellar contract fetch`), hash it, check out the tag, rebuild, and
  compare hashes — the same procedure as
  [Verifying a deployment](README.md#verifying-a-deployment), just starting
  from a tag instead of a working-tree checkout.

### Who performs a release

Only the maintainers cut and push a release tag. This is explicitly outside
the standard contributor pull-request flow in
["How to open a pull request"](#how-to-open-a-pull-request) above, which ends
at merging to `main`. A contributor's responsibility stops at an accurate
`## [Unreleased]` entry in `CHANGELOG.md`; deciding when those changes ship,
tagging them, and deploying from that tag is a maintainer action.

## Code of conduct

Be respectful and constructive in all project spaces. See the
[shared contribution guide](https://github.com/TricklePay/docs/blob/main/CONTRIBUTING.md)
for the full expectations.
