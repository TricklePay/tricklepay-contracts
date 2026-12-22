#!/usr/bin/env python3
"""Tests for scripts/check-wasm-size.sh."""
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
SIZE_SCRIPT = SCRIPTS_DIR / "check-wasm-size.sh"


class TestCheckWasmSize(unittest.TestCase):
    def setUp(self):
        self.tmpdir = tempfile.TemporaryDirectory()
        self.root = Path(self.tmpdir.name)
        scripts = self.root / "scripts"
        scripts.mkdir()
        shutil.copy(SIZE_SCRIPT, scripts / "check-wasm-size.sh")
        subprocess.run(["git", "init"], cwd=str(self.root), capture_output=True)
        self.wasm = self.root / "target/wasm32v1-none/release/tricklepay_stream.wasm"
        self.wasm.parent.mkdir(parents=True)
        self.budget = self.root / "wasm-size-budget.txt"

    def tearDown(self):
        self.tmpdir.cleanup()

    def run_check(self, extra_env=None):
        env = dict(os.environ)
        env.pop("WASM_SIZE_BUDGET_FILE", None)
        env.update(extra_env or {})
        return subprocess.run(
            ["bash", "scripts/check-wasm-size.sh"],
            cwd=str(self.root),
            capture_output=True,
            text=True,
            env=env,
        )

    def write_wasm(self, size: int):
        self.wasm.write_bytes(b"\0" * size)

    def test_below_budget_passes(self):
        self.budget.write_text("# comment\n100\n", encoding="utf-8")
        self.write_wasm(60)
        result = self.run_check()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(
            "WASM size: 60 bytes (budget: 100 bytes, 40 bytes headroom)", result.stdout
        )

    def test_exactly_at_budget_passes(self):
        self.budget.write_text("100\n", encoding="utf-8")
        self.write_wasm(100)
        result = self.run_check()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("0 bytes headroom", result.stdout)

    def test_over_budget_fails(self):
        self.budget.write_text("100\n", encoding="utf-8")
        self.write_wasm(101)
        result = self.run_check()
        self.assertEqual(result.returncode, 1)
        self.assertIn("release WASM exceeds the size budget", result.stderr)
        self.assertIn("budget: 100 bytes", result.stderr)
        self.assertIn("actual: 101 bytes", result.stderr)
        self.assertIn("over:   1 bytes", result.stderr)

    def test_missing_budget_file_fails(self):
        self.write_wasm(10)
        result = self.run_check()
        self.assertEqual(result.returncode, 1)
        self.assertIn("missing size budget file", result.stderr)

    def test_missing_wasm_fails(self):
        self.budget.write_text("100\n", encoding="utf-8")
        result = self.run_check()
        self.assertEqual(result.returncode, 1)
        self.assertIn("missing Wasm artifact", result.stderr)

    def test_non_numeric_budget_fails(self):
        self.budget.write_text("lots\n", encoding="utf-8")
        self.write_wasm(10)
        result = self.run_check()
        self.assertEqual(result.returncode, 1)
        self.assertIn("must contain a size in bytes", result.stderr)

    def test_budget_file_can_be_overridden(self):
        other = self.root / "other-budget.txt"
        other.write_text("5\n", encoding="utf-8")
        self.budget.write_text("100\n", encoding="utf-8")
        self.write_wasm(10)
        result = self.run_check({"WASM_SIZE_BUDGET_FILE": "other-budget.txt"})
        self.assertEqual(result.returncode, 1)
        self.assertIn("budget: 5 bytes", result.stderr)


if __name__ == "__main__":
    unittest.main()
