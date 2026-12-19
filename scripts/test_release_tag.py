#!/usr/bin/env python3
"""Tests for scripts/release-tag.sh, run in a temporary git repository."""
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
RELEASE_SCRIPT = SCRIPTS_DIR / "release-tag.sh"

CHANGELOG = "# Changelog\n\n## [{version}] - 2026-01-01\n\n- A change.\n"


class TestReleaseTag(unittest.TestCase):
    def setUp(self):
        self.tmpdir = tempfile.TemporaryDirectory()
        base = Path(self.tmpdir.name)
        self.root = base / "repo"
        (self.root / "scripts").mkdir(parents=True)
        shutil.copy(RELEASE_SCRIPT, self.root / "scripts/release-tag.sh")

        # Stubs so the script never runs a real make or cargo build.
        self.bin = base / "bin"
        self.bin.mkdir()
        for tool in ("make", "cargo"):
            stub = self.bin / tool
            stub.write_text("#!/usr/bin/env bash\nexit 0\n", encoding="utf-8")
            stub.chmod(0o755)

        wasm = self.root / "target/wasm32v1-none/release/tricklepay_stream.wasm"
        wasm.parent.mkdir(parents=True)
        wasm.write_bytes(b"\0asm")

    def tearDown(self):
        self.tmpdir.cleanup()

    def git(self, *args):
        return subprocess.run(
            ["git", *args], cwd=str(self.root), capture_output=True, text=True
        )

    def init_repo(self, version: str = "1.2.3"):
        (self.root / "CHANGELOG.md").write_text(
            CHANGELOG.format(version=version), encoding="utf-8"
        )
        self.git("init")
        self.git("config", "user.email", "release@example.com")
        self.git("config", "user.name", "Release Test")
        self.git("add", "-A")
        self.git("commit", "-m", "initial")

    def run_script(self, *args, answer="n\n"):
        env = dict(os.environ)
        env["PATH"] = f"{self.bin}{os.pathsep}{env['PATH']}"
        return subprocess.run(
            ["bash", "scripts/release-tag.sh", *args],
            cwd=str(self.root),
            input=answer,
            capture_output=True,
            text=True,
            env=env,
        )

    def tags(self):
        return self.git("tag").stdout.split()

    def test_dirty_working_tree_is_rejected(self):
        self.init_repo()
        (self.root / "stray.txt").write_text("x", encoding="utf-8")
        result = self.run_script()
        self.assertEqual(result.returncode, 1)
        self.assertIn("working tree is dirty", result.stderr)
        self.assertEqual(self.tags(), [])

    def test_unreleased_heading_is_rejected_as_a_version(self):
        self.init_repo(version="Unreleased")
        result = self.run_script(answer="y\n")
        self.assertEqual(result.returncode, 1)
        self.assertIn("invalid version 'Unreleased'", result.stderr)
        self.assertEqual(self.tags(), [])

    def test_incomplete_version_is_rejected(self):
        self.init_repo(version="1.2")
        result = self.run_script(answer="y\n")
        self.assertEqual(result.returncode, 1)
        self.assertIn("invalid version '1.2'", result.stderr)
        self.assertEqual(self.tags(), [])

    def test_dry_run_creates_no_tag(self):
        self.init_repo()
        result = self.run_script("--dry-run", answer="y\n")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Release version: 1.2.3", result.stdout)
        self.assertIn("Dry run: tag v1.2.3 not created.", result.stdout)
        self.assertEqual(self.tags(), [])

    def test_declining_the_prompt_creates_no_tag(self):
        self.init_repo()
        result = self.run_script(answer="n\n")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Aborted.", result.stdout)
        self.assertEqual(self.tags(), [])

    def test_confirming_the_prompt_creates_the_tag(self):
        self.init_repo()
        result = self.run_script(answer="y\n")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.tags(), ["v1.2.3"])


if __name__ == "__main__":
    unittest.main()
