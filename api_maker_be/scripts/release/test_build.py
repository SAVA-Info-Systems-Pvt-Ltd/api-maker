"""Tests of build.sh : what it sends to the container which compiles Linux and Windows, and the packages it makes of
what comes back. python3 -m unittest scripts/release/test_build.py (from the root of the repository).

Nothing is compiled : docker is a stand-in, which unpacks the sources it is sent as the container does and leaves the
files compile_linux.sh leaves."""

from __future__ import annotations

import hashlib
import json
import os
import shutil
import stat
import subprocess
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
NAME = "@sava-info-systems/api-maker"
VERSION = "4.7.0"

DOCKER = r'''#!/usr/bin/env python3
import json
import os
import re
import sys
import tarfile

seen, said = os.environ["AM_TEST_SEEN"], sys.argv[1:]
if said[0] == "save":
    open(said[said.index("-o") + 1], "w").close()
if said[0] != "run":
    sys.exit(0)
variables = dict(said[at + 1].split("=", 1) for at, word in enumerate(said) if word == "-e")
mounts = dict(said[at + 1].rsplit(":", 1)[::-1] for at, word in enumerate(said) if word == "-v")
with open(os.path.join(seen, "run.json"), "w") as run:
    json.dump({"variables": variables, "mounts": mounts, "command": said[-1]}, run)
with tarfile.open(fileobj=sys.stdin.buffer, mode="r|") as sources:
    for entry in sources:
        sources.extract(entry, os.path.join(seen, "src"))
if os.path.exists(os.path.join(seen, "does-not-compile")):
    print("error: could not compile `one`")
    sys.exit(101)
# The files of a platform, as the compile_linux.sh it was sent names them.
script = open(os.path.join(seen, "src", "scripts", "release", "compile_linux.sh")).read()
lists = dict(re.findall(r'^(\w+)="([^"]*)"$', script, re.M))
linux = "api_maker_be am_tools am_agent " + lists["cores"] + " " + lists["engine_files"]
windows = "api_maker_be.exe am_tools.exe " + lists["windows_cores"] + " " + lists["windows_engine_files"]
platforms = [("linux-" + one, linux) for one in variables["AM_ARCHES"].split(",") if one]
platforms += [("win32-" + one, windows) for one in variables["AM_WINDOWS_ARCHES"].split(",") if one]
with open(os.path.join(seen, "left.json"), "w") as left:
    json.dump({platform: files.split() for platform, files in platforms}, left)
for platform, files in platforms:
    stage = os.path.join(mounts["/out"], "api-maker-" + variables["AM_VERSION"] + "-" + platform)
    os.makedirs(stage)
    for name in files.split():
        with open(os.path.join(stage, name), "w") as file:
            file.write(name + " of " + platform)
    open(stage + ".staged." + variables["AM_RELEASE_RUN"], "w").close()
'''

FILES = {
    "Cargo.toml": f'[workspace]\nmembers = ["crates/*"]\n\n[workspace.package]\nversion = "{VERSION}"\n',
    "Cargo.lock": "version = 4\n",
    ".cargo/config.toml": "[build]\n",
    "README.md": "# The engine\n",
    "crates/one/src/lib.rs": "one\n",
    "vendor/two/src/lib.rs": "two\n",
    "target/three": "nothing a container needs\n",
}


class BuildTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name).resolve()
        self.tree, self.cache, self.out, self.seen = (root / name for name in ("engine", "cache", "out", "seen"))
        for name, text in FILES.items():
            (self.tree / name).parent.mkdir(parents=True, exist_ok=True)
            (self.tree / name).write_text(text)
        os.utime(self.tree / "crates/one/src/lib.rs", (1_700_000_000, 1_700_000_000))
        shutil.copytree(HERE, self.tree / "scripts" / "release", ignore=shutil.ignore_patterns("__pycache__", "test_*"))
        self.panel = root / "panel"
        self.panel.mkdir()
        (self.panel / "index.html").write_text("<html></html>\n")
        (self.panel / "main-1.js").write_text("____BE_HOST_PORT____\n")
        self.seen.mkdir()
        docker = root / "bin" / "docker"
        docker.parent.mkdir()
        docker.write_text(DOCKER)
        docker.chmod(docker.stat().st_mode | stat.S_IEXEC)
        kept = {name: value for name, value in os.environ.items() if not name.startswith("AM_")}
        self.environment = {**kept, "PATH": f"{docker.parent}:{os.environ['PATH']}", "AM_TEST_SEEN": str(self.seen),
                            "AM_RELEASE_CACHE": str(self.cache)}

    def tearDown(self):
        self.tmp.cleanup()

    def build(self, *arguments: str, ends: int = 0) -> str:
        done = subprocess.run(
            ["bash", str(self.tree / "scripts" / "release" / "build.sh"), f"--panel={self.panel}", f"--out={self.out}",
             "--profile=quick", *arguments],
            env=self.environment, capture_output=True, text=True, timeout=120)
        self.assertEqual(done.returncode, ends, done.stdout + done.stderr)
        return done.stdout + done.stderr

    def in_archive(self, platform: str) -> dict[str, str]:
        """The files of the archive of a platform, below the folder at its top, with their texts."""
        top = f"api-maker-{VERSION}-{platform}/"
        if platform.startswith("win32"):
            with zipfile.ZipFile(self.out / f"api-maker-{VERSION}-{platform}.zip") as archive:
                files = {name: archive.read(name).decode() for name in archive.namelist() if not name.endswith("/")}
        else:
            with tarfile.open(self.out / f"api-maker-{VERSION}-{platform}.tar.gz") as archive:
                files = {one.name: archive.extractfile(one).read().decode() for one in archive if one.isfile()}
        self.assertTrue(all(name.startswith(top) for name in files), files)
        return {name[len(top):]: text for name, text in files.items()}

    def in_npm(self, platform: str) -> dict[str, str]:
        """The files of the npm package of a platform, with their texts."""
        with tarfile.open(self.out / "npm" / f"{NAME[1:].replace('/', '-')}-{platform}-{VERSION}.tgz") as package:
            files = {one.name: package.extractfile(one).read().decode() for one in package if one.isfile()}
        return {name.removeprefix("package/"): text for name, text in files.items()}

    def test_each_platform_is_packed_from_what_the_container_leaves(self):
        self.build("--arch=x64,arm64", "--windows=x64", "--sandboxes=x64,arm64")
        left = json.loads((self.seen / "left.json").read_text())
        for platform in ("linux-x64", "linux-arm64", "win32-x64"):
            self.assertTrue((self.out / f"{platform}.done").exists(), platform)
            archive, package = self.in_archive(platform), self.in_npm(platform)
            described = json.loads(package.pop("package.json"))
            self.assertEqual((described["name"], described["version"]), (f"{NAME}-{platform}", VERSION))
            self.assertEqual(archive, package, f"{platform} : the archive and the npm package hold the same files")
            self.assertEqual(archive["VERSION"], VERSION + "\n")
            self.assertEqual(archive["admin-panel/index.html"], "<html></html>\n")
            programs = {name for name in archive if "/" not in name} - {"VERSION", "README.md"}
            self.assertEqual(programs, set(left[platform]), "every file the container left, and no other")
            self.assertEqual({archive[name] for name in programs}, {f"{name} of {platform}" for name in programs})
            self.assertEqual(set(described["files"]), programs | {"admin-panel", "VERSION", "README.md"})
            file = next(self.out.glob(f"api-maker-{VERSION}-{platform}.*[pz]"))
            said = (self.out / (file.name + ".sha256")).read_text().split()
            self.assertEqual(said, [hashlib.sha256(file.read_bytes()).hexdigest(), file.name])
        for arch in ("x64", "arm64"):
            sandbox = self.in_npm(f"sandbox-linux-{arch}")
            self.assertEqual(json.loads(sandbox.pop("package.json"))["os"], ["darwin", "win32"])
            linux = self.in_archive(f"linux-{arch}")
            self.assertEqual(sandbox, {name: linux[name] for name in sandbox})
            self.assertIn("am_agent", sandbox)
            self.assertNotIn("api_maker_be", sandbox)
        self.assertEqual(list(self.out.glob("*.staged.*")), [])

    def test_the_container_is_sent_the_sources_and_writes_into_the_release_cache(self):
        self.build("--arch=arm64", "--windows=x64")
        run = json.loads((self.seen / "run.json").read_text())
        sent = self.seen / "src"
        self.assertEqual((sent / "crates/one/src/lib.rs").read_text(), "one\n")
        self.assertEqual((sent / "crates/one/src/lib.rs").stat().st_mtime, 1_700_000_000, "cargo knows it by its time")
        for name in ("Cargo.toml", "Cargo.lock", ".cargo/config.toml", "vendor/two/src/lib.rs",
                     "scripts/release/compile_linux.sh"):
            self.assertTrue((sent / name).exists(), name)
        self.assertFalse((sent / "target").exists())
        self.assertNotIn("/src", run["mounts"], "sent, not mounted")
        self.assertTrue(run["command"].endswith("compile_linux.sh"), run["command"])
        self.assertEqual(run["mounts"]["/target/arm64"], str(self.cache / "linux-arm64"))
        self.assertEqual(run["mounts"]["/target/win32-x64"], str(self.cache / "win32-x64"))
        self.assertEqual(run["mounts"]["/usr/local/cargo/registry"], str(self.cache / "cargo-registry"))
        self.assertEqual((run["variables"]["AM_PROFILE"], run["variables"]["AM_RELEASE_PGO"]), ("quick", "0"))

    def test_a_build_which_fails_packs_nothing(self):
        (self.seen / "does-not-compile").touch()
        said = self.build("--arch=x64", "--windows=x64", ends=1)
        self.assertIn("could not compile `one`", said)
        self.assertEqual(list(self.out.glob("*.done")) + list(self.out.glob("npm/*")), [])


if __name__ == "__main__":
    unittest.main()
