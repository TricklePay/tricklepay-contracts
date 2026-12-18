#!/usr/bin/env python3
"""Verify that AUDIT_READINESS.md lists every public contract entry point."""
from collections import Counter
from pathlib import Path
import re
import sys


ROOT = Path(__file__).resolve().parents[1]
CONTRACT = ROOT / "contracts/stream/src/contract.rs"
AUDIT = ROOT / "docs/AUDIT_READINESS.md"
SCOPE_HEADING = "## Contract scope"
ENTRY_POINT = re.compile(r"^\s*pub fn ([a-z_][a-z0-9_]*)\s*\(")
ENTRY_CELL = re.compile(r"`([a-z_][a-z0-9_]*)`")
MODULE_CELL = re.compile(r"`(tests/[a-z_][a-z0-9_]*\.rs)`")


def contract_entry_points() -> list[str]:
    points = []
    for line in CONTRACT.read_text(encoding="utf-8").splitlines():
        match = ENTRY_POINT.match(line)
        if match:
            points.append(match.group(1))
    return points


def audit_scope_rows() -> tuple[list[tuple[str, str]], list[str]]:
    rows = []
    errors = []
    in_scope = False
    found_scope = False

    for line_number, line in enumerate(
        AUDIT.read_text(encoding="utf-8").splitlines(), start=1
    ):
        stripped = line.strip()
        if stripped.startswith("## "):
            if stripped == SCOPE_HEADING:
                in_scope = True
                found_scope = True
                continue
            if in_scope:
                break
        if not in_scope or not stripped.startswith("|"):
            continue

        cells = [cell.strip() for cell in stripped.strip("|").split("|")]
        if len(cells) < 2 or cells[0] == "Entry point" or cells[0].startswith(":"):
            continue

        entries = ENTRY_CELL.findall(cells[0])
        modules = MODULE_CELL.findall(cells[1])
        if len(entries) != 1 or len(modules) != 1:
            errors.append(
                f"docs/AUDIT_READINESS.md:{line_number}: contract scope row must "
                "contain one backticked entry point and one backticked test module"
            )
            continue

        rows.append((entries[0], modules[0]))

    if not found_scope:
        errors.append("docs/AUDIT_READINESS.md is missing the '## Contract scope' section")

    return rows, errors


def main() -> int:
    contract_points = contract_entry_points()
    rows, errors = audit_scope_rows()
    documented_points = [entry for entry, _ in rows]

    duplicates = sorted(
        entry for entry, count in Counter(documented_points).items() if count > 1
    )
    if duplicates:
        errors.append(
            "docs/AUDIT_READINESS.md: duplicate contract scope entries: "
            + ", ".join(duplicates)
        )

    missing = sorted(set(contract_points) - set(documented_points))
    if missing:
        errors.append(
            "docs/AUDIT_READINESS.md: Contract scope is missing public entry points: "
            + ", ".join(missing)
        )

    extra = sorted(set(documented_points) - set(contract_points))
    if extra:
        errors.append(
            "docs/AUDIT_READINESS.md: Contract scope lists unknown entry points: "
            + ", ".join(extra)
        )

    for entry, module in rows:
        module_path = CONTRACT.parent / module
        if not module_path.is_file():
            errors.append(
                f"docs/AUDIT_READINESS.md: {entry} maps to missing test module {module}"
            )

    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1

    print(
        f"Audit scope lists all {len(contract_points)} public entry points "
        "with existing test modules."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
