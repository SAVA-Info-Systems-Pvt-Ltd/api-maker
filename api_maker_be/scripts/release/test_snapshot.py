"""Tests of snapshot.py : python3 -m unittest scripts/release/test_snapshot.py (from the root of the repository). Cargo
compiles again what got a new time : in the copy a release compiles, only what changed gets one."""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent

FILES = {
    "Cargo.toml": """cargo-features = ["codegen-backend"]

[workspace]
members = ["crates/*"]

[profile.dev]
opt-level = 0
codegen-backend = "cranelift"

[workspace.package]
version = "1.2.3"
edition = "2024"
""",
    "Cargo.lock": """version = 4

[[package]]
name = "am-build"
version = "1.2.3"

[[package]]
name = "libc"
version = "1.2.3"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "says"
version = "1.2.3"
""",
    "rust-toolchain.toml": '[toolchain]\nchannel = "nightly-2026-10-01"\n',
    ".cargo/config.toml": '[build]\nrustflags = ["-Z", "threads=8"]\n',
    ".gitignore": "/target/\n",
    "crates/am-build/Cargo.toml": '[package]\nname = "am-build"\nversion.workspace = true\n',
    "crates/am-build/src/lib.rs": "pub fn name() {}\n",
    "crates/says/Cargo.toml": '[package]\nname = "says"\nversion.workspace = true\n',
    "crates/says/src/lib.rs": 'pub const NUMBER: &str = env!("CARGO_PKG_VERSION");\n',
    "crates/says/src/other.rs": "pub fn other() {}\n",
    "vendor/driver/src/lib.rs": 'pub const OWN: &str = env!("CARGO_PKG_VERSION");\n',
}
# Before any of the copies : a file with another time was written, or touched.
LONG_AGO = 1_000_000_000


class SnapshotTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.tree = Path(self.tmp.name) / "tree"
        self.copy = Path(self.tmp.name) / "copy"
        for name, text in FILES.items():
            (self.tree / name).parent.mkdir(parents=True, exist_ok=True)
            (self.tree / name).write_text(text)
        subprocess.run(["git", "init", "-q", str(self.tree)], check=True)

    def tearDown(self):
        self.tmp.cleanup()

    def snapshot(self, *arguments: str) -> str:
        done = subprocess.run([sys.executable, "-B", str(HERE / "snapshot.py"), *arguments], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout

    def release(self, number: str, *more: str) -> set[str]:
        """The files of the copy which got a new time from the release of this number."""
        for path in self.copy.rglob("*") if self.copy.exists() else ():
            if path.is_file():
                os.utime(path, (LONG_AGO, LONG_AGO))
        self.snapshot(str(self.tree), str(self.copy), f"--release={number}", "--toolchain=stable", *more)
        return {
            str(path.relative_to(self.copy))
            for path in self.copy.rglob("*")
            if path.is_file() and path.stat().st_mtime != LONG_AGO
        }

    def test_the_copy_is_what_stable_rust_compiles_with_a_placeholder_for_the_number(self):
        self.release("4.9.0")
        text = (self.copy / "Cargo.toml").read_text()
        self.assertNotIn("codegen-backend", text)
        self.assertIn("opt-level = 0", text)
        self.assertIn('version = "0.0.0-release"', text)
        self.assertEqual((self.copy / "Cargo.lock").read_text().count('version = "0.0.0-release"'), 2, "libc keeps its own")
        self.assertIn('channel = "stable"', (self.copy / "rust-toolchain.toml").read_text())
        self.assertNotIn("threads", (self.copy / ".cargo/config.toml").read_text())
        self.assertEqual((self.copy / "crates/am-build/src/release-number.txt").read_text(), "4.9.0\n")
        # The working tree is as it was.
        self.assertEqual({name: (self.tree / name).read_text() for name in FILES}, FILES)

    def test_the_same_sources_at_the_same_number_change_nothing(self):
        self.release("4.9.0")
        self.assertEqual(self.release("4.9.0"), set())

    def test_another_number_changes_the_file_which_holds_it_and_no_source(self):
        self.release("4.9.0")
        # Nor what reads the version of its crate : that is a placeholder (number.pl writes the number into the programs).
        self.assertEqual(self.release("4.9.1"), {"crates/am-build/src/release-number.txt"})

    def test_a_file_which_changed_gets_a_new_time_and_one_which_went_leaves(self):
        self.release("4.9.0")
        (self.tree / "crates/says/src/other.rs").write_text("pub fn another() {}\n")
        # Older than the copy : a file of another branch, or of a backup.
        os.utime(self.tree / "crates/says/src/other.rs", (LONG_AGO - 1, LONG_AGO - 1))
        (self.tree / "vendor/driver/src/lib.rs").unlink()
        self.assertEqual(self.release("4.9.0"), {"crates/says/src/other.rs"})
        self.assertFalse((self.copy / "vendor").exists())

    def test_the_lines_of_the_engine_stay_for_a_release_which_compiles_what_changed(self):
        name, other = "crates/am-core/src/lib.rs", "crates/says/src/other.rs"
        short = "fn one() {\n    step();\n}\n\nfn two() {}\n"
        long = short.replace("    step();\n", "    step();\n    step();\n")

        def write(text):
            for path in (name, other):
                (self.tree / path).parent.mkdir(parents=True, exist_ok=True)
                (self.tree / path).write_text(text)

        def line_of_two(path):
            return (self.copy / path).read_text().split("\n").index("fn two() {}") + 1

        write(short)
        self.release("4.9.0", "--lines-stay=1.100.1")
        write(long)
        self.assertEqual(self.release("4.9.1", "--lines-stay=1.100.1") & {name, other}, {name, other})
        self.assertEqual((line_of_two(name), line_of_two(other)), (5, 6))
        self.assertEqual(self.release("4.9.1", "--lines-stay=1.100.1"), set())
        # Another Rust compiles everything again, and a release with the profiles of the runs does : no line stays then.
        self.release("4.9.1", "--lines-stay=1.101.0")
        self.assertEqual(line_of_two(name), 6)
        write(short)
        self.release("4.9.1", "--lines-stay=1.101.0")
        self.assertEqual(line_of_two(name), 5 + 1)
        self.release("4.9.1")
        self.assertEqual((self.copy / name).read_text(), short)
        self.assertFalse((self.copy / ".lines-stay").exists())

    def test_the_print_of_a_tree_is_the_one_of_its_files(self):
        one = self.snapshot("--print", str(self.tree))
        (self.tree / "target").mkdir()
        (self.tree / "target/built").write_text("ignored")
        os.utime(self.tree / "Cargo.toml", (LONG_AGO, LONG_AGO))
        self.assertEqual(self.snapshot("--print", str(self.tree)), one)
        (self.tree / "new.rs").write_text("")
        self.assertNotEqual(self.snapshot("--print", str(self.tree)), one)

    def test_what_python_compiled_of_the_scripts_is_no_source(self):
        # Git may track it, and a script which runs writes it again.
        compiled = self.tree / "scripts/release/__pycache__/board.pyc"
        compiled.parent.mkdir(parents=True)
        compiled.write_text("one")
        subprocess.run(["git", "-C", str(self.tree), "add", "."], check=True)
        one = self.snapshot("--print", str(self.tree))
        compiled.write_text("another")
        self.assertEqual(self.snapshot("--print", str(self.tree)), one)
        self.release("4.9.0")
        self.assertFalse((self.copy / "scripts").exists())


if __name__ == "__main__":
    unittest.main()
