"""Tests of the archives of a release : python3 -m unittest scripts/release/test_archives.py. What archives.py compresses with
several threads is read by the tools of everybody, and its npm package is the one `npm pack` makes."""

import concurrent.futures
import hashlib
import json
import os
import random
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest
import zipfile
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import archives  # noqa: E402


def members(path):
    with tarfile.open(path) as archive:
        return {
            entry.name: (
                entry.type, entry.mode, entry.size, entry.uid, entry.gid, entry.uname, entry.gname,
                hashlib.sha256(archive.extractfile(entry).read()).hexdigest() if entry.isfile() else "",
            )
            for entry in archive
        }


class DeflateTests(unittest.TestCase):
    def test_every_size_comes_back_as_it_was(self):
        chance = random.Random(4)
        words = [bytes(chance.randrange(256) for _ in range(9)) for _ in range(300)]
        with concurrent.futures.ThreadPoolExecutor(archives.THREADS) as pool:
            for size in (0, 1, 40_000, archives.PIECE - 1, archives.PIECE, archives.PIECE + 1, 40 * archives.PIECE + 5):
                data = b"".join(chance.choice(words) for _ in range(size // 9 + 1))[:size]
                made = archives.Deflate(pool, 6)
                step = chance.choice((8192, 70_000, 3 * archives.PIECE))
                packed = b"".join(made.compress(data[at:at + step]) for at in range(0, size, step)) + made.flush()
                back = zlib.decompressobj(-zlib.MAX_WBITS)
                self.assertEqual(back.decompress(packed), data, size)
                self.assertTrue(back.eof, "the stream has its end")
                self.assertEqual(back.unused_data, b"")
                alone = zlib.compressobj(6, zlib.DEFLATED, -zlib.MAX_WBITS)
                self.assertLess(len(packed), len(alone.compress(data) + alone.flush()) * 1.01 + 64)


class ArchivesTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.top = Path(self.tmp.name)
        self.stage = self.top / "api-maker-1.2.3-linux-arm64"
        panel = self.stage / "admin-panel" / "assets"
        panel.mkdir(parents=True)
        (self.stage / "api_maker_be").write_bytes(os.urandom(700_000) + b"program " * 300_000)
        (self.stage / "api_maker_be").chmod(0o775)
        (self.stage / "VERSION").write_text("1.2.3\n")
        (self.stage / "README.md").write_text("# API Maker\n")
        (self.stage / "not-named.txt").write_text("package.json does not name it\n")
        (self.stage / "admin-panel" / "index.html").write_text("<html></html>")
        (self.stage / "admin-panel" / ".DS_Store").write_text("of macOS")
        (panel / ("a-long-name-" * 9 + ".js")).write_text("let a = 1;")
        (panel / "empty.css").write_text("")
        self.package = {
            "name": "@sava-info-systems/api-maker-test-linux-arm64", "version": "1.2.3", "private": True,
            "files": ["api_maker_be", "admin-panel", "VERSION"],
        }
        (self.stage / "package.json").write_text(json.dumps(self.package))

    def tearDown(self):
        self.tmp.cleanup()

    def make(self, *arguments):
        return subprocess.run([sys.executable, "-B", str(HERE / "archives.py"), *map(str, arguments)],
                              capture_output=True, text=True)

    def files(self):
        """The files the archives of a platform hold : not package.json, nothing of macOS."""
        return sorted(
            str(path.relative_to(self.top)) for path in self.stage.rglob("*")
            if path.is_file() and path.name not in ("package.json", ".DS_Store")
        )

    def test_the_archive_of_linux(self):
        path = self.top / "one.tar.gz"
        done = self.make("tar", self.stage, path)
        self.assertEqual((done.returncode, done.stderr), (0, ""))
        held = members(path)
        self.assertEqual(sorted(name for name, entry in held.items() if entry[0] == tarfile.REGTYPE), self.files())
        self.assertIn(self.stage.name, held, "the folder itself")
        self.assertEqual({entry[3:7] for entry in held.values()}, {(0, 0, "", "")})
        self.assertEqual(held[f"{self.stage.name}/api_maker_be"][1], 0o775)
        self.assertEqual(subprocess.run(["gzip", "-t", str(path)]).returncode, 0)
        (self.top / "unpacked").mkdir()
        self.assertEqual(subprocess.run(["tar", "-xzf", str(path), "-C", str(self.top / "unpacked")]).returncode, 0)
        self.assertEqual((self.top / "unpacked" / self.stage.name / "api_maker_be").read_bytes(),
                         (self.stage / "api_maker_be").read_bytes())

    def test_the_archive_of_windows(self):
        path = self.top / "one.zip"
        done = self.make("zip", self.stage, path)
        self.assertEqual((done.returncode, done.stderr), (0, ""))
        with zipfile.ZipFile(path) as archive:
            self.assertIsNone(archive.testzip())
            self.assertEqual(sorted(archive.namelist()), self.files())
            self.assertEqual(archive.read(f"{self.stage.name}/api_maker_be"), (self.stage / "api_maker_be").read_bytes())
            self.assertEqual(archive.getinfo(f"{self.stage.name}/api_maker_be").external_attr >> 16 & 0o777, 0o775)
        if shutil.which("unzip"):
            self.assertEqual(subprocess.run(["unzip", "-tqq", str(path)]).returncode, 0)

    def test_the_threads_of_the_zip_are_used(self):
        self.assertTrue(hasattr(zipfile, "_get_compressor"),
                        "this Python compresses a zip on one thread : archives.py asks it another way now")

    @unittest.skipUnless(shutil.which("npm"), "npm is not here")
    def test_the_npm_package_is_the_one_of_npm(self):
        ours, theirs = self.top / "ours", self.top / "theirs"
        ours.mkdir()
        theirs.mkdir()
        done = self.make("npm", self.stage, ours)
        self.assertEqual((done.returncode, done.stderr), (0, ""))
        packed = subprocess.run(["npm", "pack", str(self.stage), "--pack-destination", str(theirs)],
                                capture_output=True, text=True, cwd=self.top)
        self.assertEqual(packed.returncode, 0, packed.stderr)
        self.assertEqual(os.listdir(ours), os.listdir(theirs), "the same name")
        name = os.listdir(ours)[0]
        self.assertEqual(done.stdout.strip(), str(ours / name))
        self.assertEqual(members(ours / name), members(theirs / name))
        self.assertNotIn("package/not-named.txt", members(ours / name))

    def test_a_file_package_json_names_which_is_not_there_is_refused(self):
        (self.stage / "VERSION").unlink()
        done = self.make("npm", self.stage, self.top)
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("VERSION is not there", done.stderr)


if __name__ == "__main__":
    unittest.main()
