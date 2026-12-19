#!/usr/bin/env python3
"""Tests for scripts/check-audit-scope.py."""
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
CHECK_SCRIPT = SCRIPTS_DIR / "check-audit-scope.py"

CONTRACT = """pub struct StreamContract;

impl StreamContract {
    pub fn create_stream() {}
    pub fn withdraw() {}
}
"""

HEADER = "| Entry point | Test module |\n| :--- | :--- |\n"


def audit(rows: str, heading: str = "## Contract scope") -> str:
    return f"# Audit readiness\n\n{heading}\n\n{HEADER}{rows}\n## Next section\n"


GOOD_ROWS = "| `create_stream` | `tests/creation.rs` |\n| `withdraw` | `tests/withdrawal.rs` |\n"


class TestCheckAuditScope(unittest.TestCase):
    def setUp(self):
        self.tmpdir = tempfile.TemporaryDirectory()
        self.root = Path(self.tmpdir.name)
        scripts = self.root / "scripts"
        scripts.mkdir()
        shutil.copy(CHECK_SCRIPT, scripts / "check-audit-scope.py")
        src = self.root / "contracts/stream/src"
        (src / "tests").mkdir(parents=True)
        (src / "contract.rs").write_text(CONTRACT, encoding="utf-8")
        for module in ("creation.rs", "withdrawal.rs"):
            (src / "tests" / module).write_text("", encoding="utf-8")
        (self.root / "docs").mkdir()

    def tearDown(self):
        self.tmpdir.cleanup()

    def write_audit(self, text: str):
        (self.root / "docs/AUDIT_READINESS.md").write_text(text, encoding="utf-8")

    def run_check(self):
        return subprocess.run(
            [sys.executable, "scripts/check-audit-scope.py"],
            cwd=str(self.root),
            capture_output=True,
            text=True,
        )

    def test_matching_scope_passes(self):
        self.write_audit(audit(GOOD_ROWS))
        result = self.run_check()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Audit scope lists all 2 public entry points", result.stdout)

    def test_missing_entry_point_fails(self):
        self.write_audit(audit("| `create_stream` | `tests/creation.rs` |\n"))
        result = self.run_check()
        self.assertEqual(result.returncode, 1)
        self.assertIn("missing public entry points: withdraw", result.stderr)

    def test_unknown_entry_point_fails(self):
        self.write_audit(audit(GOOD_ROWS + "| `bogus` | `tests/creation.rs` |\n"))
        result = self.run_check()
        self.assertEqual(result.returncode, 1)
        self.assertIn("lists unknown entry points: bogus", result.stderr)

    def test_duplicate_entry_point_fails(self):
        self.write_audit(audit(GOOD_ROWS + "| `withdraw` | `tests/withdrawal.rs` |\n"))
        result = self.run_check()
        self.assertEqual(result.returncode, 1)
        self.assertIn("duplicate contract scope entries: withdraw", result.stderr)

    def test_missing_test_module_fails(self):
        (self.root / "contracts/stream/src/tests/withdrawal.rs").unlink()
        self.write_audit(audit(GOOD_ROWS))
        result = self.run_check()
        self.assertEqual(result.returncode, 1)
        self.assertIn("withdraw maps to missing test module tests/withdrawal.rs", result.stderr)

    def test_malformed_row_fails(self):
        self.write_audit(
            audit("| `create_stream` `withdraw` | `tests/creation.rs` |\n")
        )
        result = self.run_check()
        self.assertEqual(result.returncode, 1)
        self.assertIn(
            "must contain one backticked entry point and one backticked test module",
            result.stderr,
        )

    def test_missing_scope_section_fails(self):
        self.write_audit(audit(GOOD_ROWS, heading="## Something else"))
        result = self.run_check()
        self.assertEqual(result.returncode, 1)
        self.assertIn("missing the '## Contract scope' section", result.stderr)

    def test_missing_audit_file_fails(self):
        result = self.run_check()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("AUDIT_READINESS.md", result.stderr)

    def test_missing_contract_file_fails(self):
        self.write_audit(audit(GOOD_ROWS))
        (self.root / "contracts/stream/src/contract.rs").unlink()
        result = self.run_check()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("contract.rs", result.stderr)


if __name__ == "__main__":
    unittest.main()
