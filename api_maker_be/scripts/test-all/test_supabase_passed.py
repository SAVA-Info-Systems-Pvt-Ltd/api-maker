"""Tests of supabase-passed.sh : what release.sh is told of the comparison with Supabase.
python3 -m unittest scripts/test-all/test_supabase_passed.py (from the root of the repository)."""

from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent


class SupabasePassed(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.tree = Path(self.tmp.name) / "engine"
        for name in ("crates/one/src/lib.rs", "tools/supabase_compat/side.mjs", "Cargo.lock", "README.md"):
            (self.tree / name).parent.mkdir(parents=True, exist_ok=True)
            (self.tree / name).write_text(name)
        (self.tree / "scripts" / "test-all").mkdir(parents=True)
        shutil.copy2(HERE / "supabase-passed.sh", self.tree / "scripts" / "test-all")
        subprocess.run(["git", "init", "-q"], cwd=self.tree, check=True)

    def ask(self, *arguments):
        env = {**os.environ, "AM_TEST_ALL_FOLDER": str(Path(self.tmp.name) / "run")}
        return subprocess.run(["bash", str(self.tree / "scripts/test-all/supabase-passed.sh"), *arguments], env=env,
                              capture_output=True, text=True, check=False)

    def sources(self):
        done = self.ask("sources")
        self.assertRegex(done.stdout, r"^[0-9a-f]{64}\n$")
        return done.stdout.strip()

    def test_a_comparison_which_passed_counts_for_its_sources_alone(self):
        never = self.ask("check")
        self.assertEqual(never.returncode, 1)
        self.assertIn("never passed", never.stdout)
        self.assertEqual(self.ask("note", self.sources()).returncode, 0)
        self.assertEqual(self.ask("check").returncode, 0)
        # What decides no answer may change.
        (self.tree / "README.md").write_text("another one")
        self.assertEqual(self.ask("check").returncode, 0)
        for changed in ("crates/one/src/lib.rs", "tools/supabase_compat/side.mjs", "Cargo.lock"):
            with self.subTest(changed):
                kept = (self.tree / changed).read_text()
                (self.tree / changed).write_text("changed")
                since = self.ask("check")
                self.assertEqual(since.returncode, 1)
                self.assertIn("changed since", since.stdout)
                (self.tree / changed).write_text(kept)
                self.assertEqual(self.ask("check").returncode, 0)
        # A file nobody committed counts too.
        (self.tree / "crates/one/src/new.rs").write_text("new")
        self.assertEqual(self.ask("check").returncode, 1)

    def test_sources_which_change_while_they_are_compared_are_not_noted(self):
        at_the_start = self.sources()
        (self.tree / "crates/one/src/lib.rs").write_text("changed meanwhile")
        noted = self.ask("note", at_the_start)
        self.assertEqual(noted.returncode, 1)
        self.assertIn("changed while they were compared", noted.stderr)
        self.assertEqual(self.ask("check").returncode, 1)
        self.assertEqual(self.ask("note").returncode, 1, "a note says which sources")


if __name__ == "__main__":
    unittest.main()
