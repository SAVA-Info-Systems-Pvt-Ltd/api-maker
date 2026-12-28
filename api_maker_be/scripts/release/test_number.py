"""Tests of number.pl : the number of a release, written into the programs which were compiled with a placeholder for it.
python3 -m unittest scripts/release/test_number.py (from the root of the repository)."""

from __future__ import annotations

import re
import subprocess
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
MARK = b"AM-VERSION-NUMBER:"


def place(number: str) -> bytes:
    """The place of a number, as crate am-version makes it."""
    return MARK + number.encode().ljust(64, b"\0")


class NumberTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)

    def program(self, name: str, *parts: bytes) -> Path:
        path = self.folder / name
        path.write_bytes(b"\x7fELF" + b"\0code\xff".join(parts) + b"the end")
        path.chmod(0o755)
        return path

    def write(self, number: str, *programs: Path, ends: int = 0) -> str:
        done = subprocess.run(["perl", str(HERE / "number.pl"), number, *map(str, programs)], capture_output=True, text=True)
        self.assertEqual(done.returncode == 0, ends == 0, done.stderr)
        return done.stderr

    def test_each_place_of_each_program_gets_the_number_and_nothing_else_changes(self):
        one = self.program("server", b"a", place("0.0.0-release"), b"b")
        two = self.program("a library", place("0.0.0-release"), b"between", place("4.8.10-beta.11"))
        before = {path: path.read_bytes() for path in (one, two)}
        self.write("4.9.0-rc.1", one, two)
        for path, bytes_before in before.items():
            wanted = re.sub(re.escape(MARK) + rb"[^\0]+\0+?(?=code|\0code|the end)", lambda _: place("4.9.0-rc.1"), bytes_before)
            self.assertEqual(path.read_bytes(), wanted)
            self.assertEqual(len(wanted), len(bytes_before))
            self.assertEqual(path.stat().st_mode & 0o777, 0o755)
        # A shorter one after it leaves nothing of the longer one.
        self.write("4.9.0", one)
        self.assertEqual(one.read_bytes(), before[one].replace(place("0.0.0-release"), place("4.9.0")))

    def test_a_program_without_a_place_stops_it_before_anything_is_written(self):
        good = self.program("server", place("0.0.0-release"))
        # The mark alone is no place : a text which names it, one cut short.
        for name, bytes_of in (("none", b"nothing"), ("text", MARK + b" is what number.pl looks for" + b"\0" * 64), ("short", MARK + b"4.9.0\0\0")):
            with self.subTest(name):
                before = good.read_bytes()
                said = self.write("4.9.0", good, self.program(name, bytes_of), ends=1)
                self.assertIn(f"/{name} ", said)
                self.assertNotIn("server", said)
                self.assertEqual(good.read_bytes(), before)

    def test_a_program_which_says_the_placeholder_elsewhere_stops_it(self):
        # A crate which reads CARGO_PKG_VERSION itself : the program would say 0.0.0-release there.
        said = self.write("4.9.0", self.program("server", place("0.0.0-release"), b"server 0.0.0-release"), ends=1)
        self.assertIn("am_version::version()", said)

    def test_only_a_number_of_a_release_is_written(self):
        program = self.program("server", place("0.0.0-release"))
        for number in ("", "4.9", "v4.9.0", "4.9.0 ", "4.9.0-", "4.9.0-" + "a" * 60):
            with self.subTest(number):
                self.write(number, program, ends=1)
        self.assertIn(place("0.0.0-release"), program.read_bytes())

    def test_the_place_is_the_one_crate_am_version_makes(self):
        # Its mark, its room and the placeholder of the copy of the sources, in the three files which have to agree.
        crate = (HERE.parents[1] / "crates/am-version/src/lib.rs").read_text()
        script = (HERE / "number.pl").read_text()
        self.assertEqual(re.search(r'const MARK: &str = "([^"]+)"', crate)[1], re.search(r"my \$MARK = '([^']+)'", script)[1])
        self.assertEqual(re.search(r"const ROOM: usize = (\d+)", crate)[1], re.search(r"my \$ROOM = (\d+)", script)[1])
        copy = (HERE / "snapshot.py").read_text()
        self.assertEqual(re.search(r'COPY_VERSION = "([^"]+)"', copy)[1], re.search(r"my \$PLACEHOLDER = '([^']+)'", script)[1])


if __name__ == "__main__":
    unittest.main()
