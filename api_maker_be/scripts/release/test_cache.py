#!/usr/bin/env python3
"""Tests of what the releases keep and send (cache.sh) : the builder of the releases (builder_image), with a stand-in for
Docker, and the sources the container which compiles gets (sources_for_docker).

  python3 scripts/release/test_cache.py
"""

import io
import os
import shutil
import stat
import subprocess
import tarfile
import tempfile
import time
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent


class TheSourcesOfTheContainer(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp()).resolve()
        self.addCleanup(shutil.rmtree, self.root)
        self.top = self.root / "engine"
        for name, text in {
            "Cargo.toml": "[workspace]\n", "Cargo.lock": "# lock\n", ".cargo/config.toml": "[build]\n",
            "crates/one/src/lib.rs": "// one\n", "vendor/two/src/lib.rs": "// two\n", "scripts/release/jobs.sh": "# jobs\n",
            "scripts/release/__pycache__/board.pyc": "compiled\n", ".env": "SECRET=1\n", "target/large": "compiled\n",
        }.items():
            (self.top / name).parent.mkdir(parents=True, exist_ok=True)
            (self.top / name).write_text(text)

    def sent(self):
        """What the container gets : name, then the entry and its bytes."""
        done = self.run_bash(f'sources_for_docker "{self.top}"')
        self.assertEqual((done.returncode, done.stderr), (0, b""))
        with tarfile.open(fileobj=io.BytesIO(done.stdout)) as archive:
            return {entry.name: (entry, archive.extractfile(entry).read() if entry.isfile() else None) for entry in archive}

    def run_bash(self, command):
        environment = {**os.environ, "AM_RELEASE_CACHE": str(self.root / "cache")}
        return subprocess.run(["bash", "-c", f'set -euo pipefail; root=/nowhere; source "{HERE}/cache.sh"; {command}'],
                              capture_output=True, env=environment)

    def test_what_cargo_and_the_scripts_read_is_sent_and_nothing_else(self):
        files = {name for name, (entry, _) in self.sent().items() if entry.isfile()}
        self.assertEqual(files, {"Cargo.toml", "Cargo.lock", ".cargo/config.toml", "crates/one/src/lib.rs",
                                 "vendor/two/src/lib.rs", "scripts/release/jobs.sh"})

    def test_a_file_keeps_its_time_and_its_mode_and_loses_its_owner(self):
        # cargo compiles what is newer than what it made of it.
        os.utime(self.top / "crates/one/src/lib.rs", ns=(1_700_000_000_123_456_700, 1_700_000_000_123_456_700))
        (self.top / "scripts/release/jobs.sh").chmod(0o755)
        sent = self.sent()
        entry, text = sent["crates/one/src/lib.rs"]
        self.assertAlmostEqual(entry.mtime, 1_700_000_000.1234567, places=5)
        self.assertEqual((text, entry.uid, entry.gid, entry.uname), (b"// one\n", 0, 0, ""))
        self.assertEqual(sent["scripts/release/jobs.sh"][0].mode & 0o777, 0o755)

    def test_a_container_which_ended_early_is_no_second_error(self):
        # Larger than a pipe holds : the writer meets the closed end.
        (self.top / "crates/one/src/large.rs").write_bytes(b"/" * 5_000_000)
        done = self.run_bash(f'sources_for_docker "{self.top}" | head -c 100 >/dev/null || true')
        self.assertEqual((done.returncode, done.stderr), (0, b""))


# A Docker which has the images named in the file `images`, one a line, and writes down what it is asked for.
DOCKER = """#!/bin/bash
echo "$*" >>"$STAND_IN/asked"
case "$1 $2" in
"image inspect") grep -qxF "$3" "$STAND_IN/images" ;;
"images am-release-builder") grep '^am-release-builder:' "$STAND_IN/images" ;;
"build -t") echo "$3" >>"$STAND_IN/images" ;;
"load -i") cat "$3" >>"$STAND_IN/images" ;;
"save -o") echo "$4" >"$3" ;;
"rmi "*) grep -vxF "$2" "$STAND_IN/images" >"$STAND_IN/left" ; mv "$STAND_IN/left" "$STAND_IN/images" ;;
*) exit 9 ;;
esac
"""


class TheBuilderOfTheReleases(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp()).resolve()
        self.addCleanup(shutil.rmtree, self.root)
        docker = self.root / "bin/docker"
        docker.parent.mkdir()
        docker.write_text(DOCKER)
        docker.chmod(docker.stat().st_mode | stat.S_IXUSR)
        self.docker_has()

    def docker_has(self, *images):
        (self.root / "images").write_text("".join(f"{image}\n" for image in images))
        (self.root / "asked").write_text("")

    def release(self, cache="cache", images=None):
        """What a release does about its builder ; what it said, and the name of the builder."""
        environment = {**os.environ, "STAND_IN": str(self.root), "PATH": f"{self.root / 'bin'}:{os.environ['PATH']}",
                       "AM_RELEASE_CACHE": str(self.root / cache)}
        environment.pop("AM_RELEASE_IMAGES", None)
        if images:
            environment["AM_RELEASE_IMAGES"] = str(self.root / images)
        done = subprocess.run(["bash", "-c", f'set -euo pipefail; root="{HERE.parents[1]}"; source "{HERE}/cache.sh"; '
                               f'image=$(builder_name "{HERE}"); builder_image "$image" "{HERE}" >&2; echo "$image"'],
                              capture_output=True, text=True, env=environment)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stderr, done.stdout.strip()

    def files(self, folder):
        return sorted(file.name for file in (self.root / folder).glob("*"))

    def asked(self):
        return [line.split()[0] for line in (self.root / "asked").read_text().splitlines()]

    def test_it_is_made_once_and_loaded_from_its_file_when_docker_lost_it(self):
        said, image = self.release()
        self.assertRegex(image, r"^api-maker-release-builder:rust-[0-9.]+-[0-9a-f]{12}$")
        self.assertIn(f"making the builder {image}", said)
        self.assertEqual(self.files("cache/images"), [image.replace(":", "_") + ".tar"])
        self.docker_has(image)
        self.assertEqual(self.release(), ("", image))
        self.assertEqual(self.asked(), ["image", "images"])
        self.docker_has()
        said, _ = self.release()
        self.assertIn("loaded from", said)
        self.assertNotIn("build", self.asked())

    def test_two_repositories_with_one_folder_of_images_have_one_builder(self):
        _, image = self.release()
        self.assertEqual(self.release("other", "cache/images"), ("", image))
        self.assertEqual(self.files("other"), [])

    def test_the_builders_under_the_old_name_go_wherever_they_were_kept(self):
        for name in ("cache/images/am-release-builder_1.tar", "other/images/am-release-builder_2.tar", "other/images/mine.tar"):
            (self.root / name).parent.mkdir(parents=True, exist_ok=True)
            (self.root / name).write_text("am-release-builder:1\n")
        self.docker_has("am-release-builder:1", "am-release-builder:2", "mongo:8.0")
        _, image = self.release("other", "cache/images")
        self.assertEqual(self.files("cache/images"), [image.replace(":", "_") + ".tar"])
        self.assertEqual(self.files("other/images"), ["mine.tar"])
        self.assertEqual((self.root / "images").read_text().split(), ["mongo:8.0", image])

    def test_a_builder_no_release_used_for_30_days_goes(self):
        for name, days in (("rust-1.0-aaaaaaaaaaaa", 40), ("rust-1.1-bbbbbbbbbbbb", 20)):
            file = self.root / f"cache/images/api-maker-release-builder_{name}.tar"
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text("")
            os.utime(file, (time.time() - days * 86400,) * 2)
        self.docker_has("api-maker-release-builder:rust-1.0-aaaaaaaaaaaa", "api-maker-release-builder:rust-1.1-bbbbbbbbbbbb")
        said, image = self.release()
        self.assertIn("removing the builder api-maker-release-builder:rust-1.0-aaaaaaaaaaaa", said)
        self.assertEqual((self.root / "images").read_text().split(), ["api-maker-release-builder:rust-1.1-bbbbbbbbbbbb", image])
        self.assertEqual(self.files("cache/images"),
                         sorted(["api-maker-release-builder_rust-1.1-bbbbbbbbbbbb.tar", image.replace(":", "_") + ".tar"]))


if __name__ == "__main__":
    unittest.main()
