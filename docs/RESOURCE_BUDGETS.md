# Resource budget ceilings

The contract's resource budgets are enforced by
`contracts/stream/src/tests/budget.rs`. A limit exists only for an entry point
whose cost is dominated by deterministic contract work and for which the
repository has a reproducible measurement.

## Measuring

Run:

```bash
./scripts/resource-budget-report.sh
```

The command runs the `create_stream_resource_budget_stays_within_ceiling`
test and prints the measured CPU instructions, memory bytes, read entries,
and write entries when it completes.

Other budget tests print failure diagnostics and assert their own ceilings.
The test suite is the source of truth for all entry-point ceilings.

## Headroom and raises

Ceilings include deliberate headroom over the measured baseline. Raising a
ceiling requires evidence: rerun the measurement, identify the code or SDK
change that raised the cost, compare the new value to the old baseline, and
document the approval in the pull request. Small toolchain-only drift should
not be used to silently expand every ceiling.

Who approves:

- The maintainer responsible for the contract runtime and CI.
- For a change with intentional entry-point work, at least one reviewer who
  has examined the corresponding implementation diff and the budget test.

If a ceiling is exceeded by legitimate work, update the budget test and
documented measurements in the same pull request. Do not raise ceilings
independently of the implementation and its evidence.
