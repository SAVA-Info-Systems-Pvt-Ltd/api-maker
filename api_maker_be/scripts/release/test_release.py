"""Tests of release.sh : what a release builds, what it keeps when it stops, what the next one takes from it.
python3 -m unittest scripts/release/test_release.py (from the root of the repository).

Nothing is compiled : the builds of the platforms, the packing of the clients and the Docker image (build.sh,
build_macos.sh, clients.sh, docker/image.sh) are stand-ins which write down how they were called, and Docker, Xcode and Rust
are asked nothing of."""

from __future__ import annotations

import json
import os
import shutil
import signal
import stat
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
PACKAGE = "sava-info-systems-api-maker"

BUILD_START = """#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
source "$root/scripts/release/cache.sh"
version="$(release_number)"
arch="" windows=""
for argument in "$@"; do
    case "$argument" in
        --arch=*) arch="${argument#*=}" ;;
        --windows=*) windows="${argument#*=}" ;;
        --out=*) out="${argument#*=}" ;;
        --panel=*) panel="${argument#*=}" ;;
        --profile=*) profile="${argument#*=}" ;;
    esac
done
# built <platform> <file…> : what a build leaves : its package, its other files, <platform>.done last.
built() {
    local platform=$1 file
    shift
    until [ -f "$panel/index.html" ]; do [ ! -e "$panel.failed" ] || exit 1; sleep 0.1; done
    sleep "${AM_TEST_BUILD_TAKES:-0}"
    [ ! -e "$AM_TEST_SEEN/fail-$platform" ] || { echo "$platform does not compile"; exit 1; }
    mkdir -p "$out/npm"
    echo "$platform $version of $(cat "$root/crates/one/src/lib.rs"), panel $(cat "$panel/index.html")" \\
        >"$out/npm/{PACKAGE}-$platform-$version.tgz"
    for file in "$@"; do echo "$platform" >"$out/$file"; echo sum >"$out/$file.sha256"; done
    touch "$out/$platform.done"
    echo "$platform $version $profile ${AM_RELEASE_JOBS:-}/${AM_RELEASE_MAC_JOBS:-}" >>"$AM_TEST_SEEN/built"
}
""".replace("{PACKAGE}", PACKAGE)
BUILD = BUILD_START + """
for one in ${arch//,/ }; do built "linux-$one" "api-maker-$version-linux-$one.tar.gz"; done
for one in ${windows//,/ }; do built "win32-$one" "api-maker-$version-win32-$one.zip"; done
"""
BUILD_MACOS = BUILD_START + """
for one in ${arch//,/ }; do built "darwin-$one"; done
"""
CLIENTS = """#!/usr/bin/env bash
for argument in "$@"; do case "$argument" in --out=*) out="${argument#*=}" ;; esac; done
[ ! -e "$AM_TEST_SEEN/fail-clients" ] || { echo "no Gradle"; exit 1; }
mkdir -p "$out/clients"
echo packed >"$out/clients/README.md"
echo '#!/bin/sh' >"$out/publish-clients.sh"
"""
IMAGE = """#!/usr/bin/env bash
for argument in "$@"; do case "$argument" in --out=*) out="${argument#*=}" ;; esac; done
mkdir -p "$out/docker"
echo FROM >"$out/docker/Dockerfile"
echo '#!/bin/sh' >"$out/publish-to-docker.sh"
{ (cd "$out" && ls tar); cat "$out/manifest.json" "$AM_TEST_SEEN/built"; } >"$AM_TEST_SEEN/image"
[ ! -e "$AM_TEST_SEEN/fail-image" ] || { echo "no emulation of amd64"; exit 1; }
echo '{}' >"$out/docker/image.json"
"""
DOCKER = """#!/bin/sh
case "$*" in
    *NCPU*) echo "10 21474836480" ;;
    version*) echo 29.0 ;;
esac
"""

FILES = {
    "Cargo.toml": '[workspace]\nmembers = ["crates/*"]\n\n[workspace.package]\nversion = "4.7.0"\n',
    "Cargo.lock": 'version = 4\n\n[[package]]\nname = "one"\nversion = "4.7.0"\n',
    "rust-toolchain.toml": '[toolchain]\nchannel = "nightly"\n',
    "README.md": "# The engine\n",
    ".gitignore": "/target/\n",
    "crates/one/Cargo.toml": '[package]\nname = "one"\nversion.workspace = true\n',
    "crates/one/src/lib.rs": "one\n",
    "crates/am-build/src/lib.rs": "name\n",
}


def executable(path: Path, text: str) -> None:
    path.write_text(text)
    path.chmod(path.stat().st_mode | stat.S_IEXEC)


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name).resolve()
        self.tree = root / "engine"
        for name, text in FILES.items():
            (self.tree / name).parent.mkdir(parents=True, exist_ok=True)
            (self.tree / name).write_text(text)
        scripts = self.tree / "scripts" / "release"
        shutil.copytree(HERE, scripts, ignore=shutil.ignore_patterns("__pycache__", "test_*"))
        executable(scripts / "build.sh", BUILD)
        executable(scripts / "build_macos.sh", BUILD_MACOS)
        executable(scripts / "clients.sh", CLIENTS)
        executable(scripts / "docker" / "image.sh", IMAGE)
        subprocess.run(["git", "init", "-q", str(self.tree)], check=True)
        self.panel = root / "panel"
        self.panel.mkdir()
        (self.panel / "index.html").write_text("one\n")
        self.docker = False
        self.cache, self.out, self.seen, self.bin = (root / name for name in ("cache", "out", "seen", "bin"))
        self.seen.mkdir()
        self.bin.mkdir()
        executable(self.bin / "docker", DOCKER)
        for name in ("xcrun", "rustup"):
            executable(self.bin / name, "#!/bin/sh\n")
        executable(self.bin / "uname", "#!/bin/sh\necho Darwin\n")

    def tearDown(self):
        self.tmp.cleanup()

    def command(self, *arguments: str) -> list[str]:
        return ["bash", str(self.tree / "scripts" / "release" / "release.sh"), "--no-git",
                *([] if self.docker else ["--no-docker"]), f"--panel={self.panel}", f"--out={self.out}", *arguments]

    def environment(self, **more: str) -> dict[str, str]:
        # Python writes what it compiled of the scripts next to them, as on any terminal (PYTHONDONTWRITEBYTECODE).
        kept = {name: value for name, value in os.environ.items() if not name.startswith(("AM_", "PYTHON"))}
        return {**kept, "PATH": f"{self.bin}:{os.environ['PATH']}", "AM_TEST_SEEN": str(self.seen),
                "AM_RELEASE_CACHE": str(self.cache), "AM_RELEASE_BOARD": "off", **more}

    def release(self, *arguments: str, ends: int = 0, **environment: str) -> str:
        """A release with these options : what it said. What the stand-ins built is in self.built, one line a platform."""
        built = self.seen / "built"
        built.unlink(missing_ok=True)
        done = subprocess.run(self.command(*arguments), capture_output=True, text=True, stdin=subprocess.DEVNULL,
                              env=self.environment(**environment))
        said = done.stdout + done.stderr
        self.assertEqual(done.returncode, ends, said)
        self.built = sorted(built.read_text().splitlines()) if built.exists() else []
        return said

    def platforms(self) -> list[str]:
        return [line.split()[0] for line in self.built]

    def package(self, platform: str) -> str:
        return (self.out / "npm" / f"{PACKAGE}-{platform}-4.7.0.tgz").read_text()

    def test_sources_the_comparison_with_supabase_did_not_pass_for_are_not_released(self):
        # (Its projects say yes to the number ; nothing after the question is reached.)
        projects = 'import os, sys\nopen(os.environ["AM_TEST_SEEN"] + "/projects", "a").write(" ".join(sys.argv[1:]) + "\\n")\nsys.exit(sys.argv[1] != "check")\n'
        (self.tree / "scripts" / "release" / "projects.py").write_text(projects)
        (self.tree / "scripts" / "test-all").mkdir(parents=True)
        executable(self.tree / "scripts" / "test-all" / "supabase-passed.sh", '#!/bin/sh\necho "$1" >> "$AM_TEST_SEEN/compared"\nexit 1\n')
        command = [argument for argument in self.command("--version=4.9.0") if argument != "--no-git"]
        release = lambda *more: subprocess.run([*command, *more], capture_output=True, text=True, stdin=subprocess.DEVNULL,
                                               env=self.environment())
        done = release()
        self.assertEqual(done.returncode, 1)
        self.assertIn("run the comparison with Supabase above", done.stderr)
        self.assertEqual((self.seen / "projects").read_text(), "check 4.9.0\n", "nothing bumped or committed")
        (self.seen / "compared").unlink()
        done = release("--no-supabase-check")
        self.assertIn("the release number is not written into every file", done.stderr)
        self.assertFalse((self.seen / "compared").exists())

    ALL = ["darwin-arm64", "linux-arm64", "linux-x64", "win32-x64"]

    def test_a_release_is_in_its_publish_folder_and_leaves_nothing_to_resume(self):
        said = self.release("--no-pgo")
        self.assertEqual(self.platforms(), self.ALL)
        names = {str(path.relative_to(self.out)) for path in self.out.rglob("*") if path.is_file()}
        for name in (f"npm/{PACKAGE}-4.7.0.tgz", *(f"npm/{PACKAGE}-{platform}-4.7.0.tgz" for platform in self.ALL),
                     "tar/api-maker-4.7.0-linux-x64.tar.gz", "tar/api-maker-4.7.0-linux-arm64.tar.gz.sha256",
                     "zip/api-maker-4.7.0-win32-x64.zip", "clients/README.md", "publish-clients.sh", "publish-to-npm.sh",
                     "README.md", "PUBLISH.md", "SHA256SUMS", "manifest.json"):
            self.assertIn(name, names, said)
        self.assertEqual(json.loads((self.out / "manifest.json").read_text())["version"], "4.7.0")
        work = self.cache / "work"
        self.assertFalse((work / "state").exists())
        self.assertEqual(list(work.glob("run.*/built")), [])
        # The copy of the sources stays : the next release compiles what is not the same.
        self.assertTrue((work / "src" / "engine" / "crates" / "one" / "src" / "lib.rs").exists()
                        or any((work / "src").glob("*/crates/one/src/lib.rs")))

    def test_the_profile_is_quick_without_the_profiles_of_the_runs(self):
        self.release("--no-pgo", "--platforms=linux-x64")
        self.assertEqual(self.built[0].split()[2], "quick")
        self.release("--no-pgo", "--profile=dist", "--platforms=linux-x64")
        self.assertEqual(self.built[0].split()[2], "dist")
        self.release("--platforms=linux-x64")
        self.assertEqual(self.built[0].split()[2], "dist")

    def test_a_release_which_stopped_is_resumed_with_what_it_built(self):
        (self.seen / "fail-darwin-arm64").touch()
        # (the others are given the time to end : one which fails stops them)
        said = self.release("--no-pgo", "--sequential", ends=1)
        self.assertEqual(self.platforms(), ["linux-arm64", "linux-x64"])
        self.assertIn("built : linux-x64, linux-arm64 ; left : darwin-arm64, win32-x64", said)
        (self.seen / "fail-darwin-arm64").unlink()
        said = self.release("--no-pgo", "--resume")
        self.assertEqual(self.platforms(), ["darwin-arm64", "win32-x64"], said)
        for platform in self.ALL:
            self.assertIn(platform, self.package(platform))

    def test_every_release_has_a_folder_of_a_name_of_its_own(self):
        # A container can not make a file whose name the Mac removed a moment before.
        runs = lambda: {path.name for path in (self.cache / "work").glob("run.*")}
        self.release("--no-pgo", "--platforms=linux-x64")
        first = runs()
        self.assertEqual(len(first), 1)
        (self.seen / "fail-linux-x64").touch()
        self.release("--no-pgo", "--platforms=linux-x64", ends=1)
        second = runs()
        self.assertEqual((len(second), second & first), (1, set()), "the one of the release before is gone")
        self.assertEqual((self.cache / "work" / "logs").resolve(), (self.cache / "work" / min(second) / "logs").resolve())
        (self.seen / "fail-linux-x64").unlink()
        self.release("--no-pgo", "--resume")
        self.assertEqual(runs(), second, "a resumed release goes on in the folder of the one which stopped")
        self.assertIn("linux.log", {path.name for path in (self.cache / "work" / "logs").iterdir()})

    def test_a_changed_source_starts_a_new_release(self):
        for what, path in (("a source", self.tree / "crates/one/src/lib.rs"), ("the panel", self.panel / "index.html")):
            with self.subTest(what):
                (self.seen / "fail-win32-x64").touch()
                self.release("--no-pgo", "--sequential", ends=1)
                (self.seen / "fail-win32-x64").unlink()
                path.write_text(f"{what} changed\n")
                said = self.release("--no-pgo", "--resume")
                self.assertIn("the working tree changed since", said)
                self.assertEqual(self.platforms(), self.ALL)
                self.assertIn(f"{what} changed", self.package("linux-x64"))

    def test_with_the_profile_dist_what_was_built_is_worth_more_than_the_change(self):
        (self.seen / "fail-win32-x64").touch()
        self.release("--sequential", ends=1)
        (self.seen / "fail-win32-x64").unlink()
        (self.tree / "crates/one/src/lib.rs").write_text("two\n")
        self.release("--resume")
        self.assertEqual(self.platforms(), ["win32-x64"])
        self.assertIn("of one", self.package("win32-x64"), "the sources the release started with")

    def test_resume_with_nothing_to_resume_is_a_release(self):
        said = self.release("--no-pgo", "--resume", "--platforms=linux-x64")
        self.assertIn("No release to resume : a new release starts", said)
        self.assertEqual(self.platforms(), ["linux-x64"])

    def test_the_clients_which_could_not_be_packed_do_not_stop_the_release(self):
        (self.seen / "fail-clients").touch()
        said = self.release("--no-pgo", "--platforms=linux-x64")
        self.assertIn("Not every client is packed", said)
        self.assertTrue((self.out / "npm" / f"{PACKAGE}-linux-x64-4.7.0.tgz").exists())
        self.assertFalse((self.out / "clients").exists())

    def test_the_docker_image_is_made_while_windows_still_builds(self):
        self.docker = True
        said = self.release("--no-pgo", AM_TEST_BUILD_TAKES="1")
        self.assertIn("Publish to Docker Hub", said)
        seen = (self.seen / "image").read_text()
        for arch in ("x64", "arm64"):
            self.assertIn(f"api-maker-4.7.0-linux-{arch}.tar.gz\n", seen)
        self.assertNotIn("win32-x64 4.7.0", seen, "it does not wait for Windows")
        manifest = json.loads((self.out / "manifest.json").read_text())
        self.assertIn(json.dumps({"version": "4.7.0", "built": manifest["built"]})[1:-1], seen)
        self.assertTrue((self.out / "docker" / "image.json").exists())
        self.assertTrue((self.out / "publish-to-docker.sh").exists())
        self.assertIn("docker-image.log", {path.name for path in (self.out / "logs").iterdir()})
        self.assertEqual(list((self.cache / "work").glob("run.*/docker-image")), [])

    def test_a_docker_image_which_failed_does_not_stop_the_release(self):
        self.docker = True
        (self.seen / "fail-image").touch()
        said = self.release("--no-pgo")
        self.assertIn("no emulation of amd64", said)
        self.assertIn("The Docker image did not build", said)
        self.assertEqual(self.platforms(), self.ALL)
        self.assertTrue((self.out / "npm" / f"{PACKAGE}-win32-x64-4.7.0.tgz").exists())
        self.assertFalse((self.out / "docker" / "image.json").exists())

    def test_a_resumed_release_makes_the_docker_image_of_what_was_built_before(self):
        self.docker = True
        for how in ("--sequential", "--balanced"):
            with self.subTest(how):
                (self.seen / "image").unlink(missing_ok=True)
                (self.seen / "fail-win32-x64").touch()
                self.release("--no-pgo", "--sequential", ends=1)
                self.assertFalse((self.seen / "image").exists())
                (self.seen / "fail-win32-x64").unlink()
                self.release("--no-pgo", "--resume", how)
                self.assertEqual(self.platforms(), ["win32-x64"])
                self.assertIn("api-maker-4.7.0-linux-arm64.tar.gz\n", (self.seen / "image").read_text())
                self.assertTrue((self.out / "docker" / "image.json").exists())

    def test_balanced_gives_each_platform_a_lane_and_the_builds_a_share_of_the_processors(self):
        said = self.release("--no-pgo", "--balanced=80")
        self.assertRegex(said, r"balanced  : 80 % of \d+ processors : Docker \d+ compilations, cargo builds at once : 4, \d+g ; "
                               r"Mac \d+ compilations, cargo builds at once : 2")
        self.assertEqual(self.platforms(), self.ALL)

    def test_a_release_stopped_by_its_user_is_resumed(self):
        # As on a terminal : what a shell starts in the background ignores Ctrl-C, these tests and their release too.
        release = subprocess.Popen(self.command("--no-pgo", "--sequential"), text=True, stdin=subprocess.DEVNULL,
                                   stdout=subprocess.PIPE, stderr=subprocess.STDOUT, start_new_session=True,
                                   preexec_fn=lambda: signal.signal(signal.SIGINT, signal.SIG_DFL),
                                   env=self.environment(AM_TEST_BUILD_TAKES="2"))
        for _ in range(600):
            if any((self.cache / "work").glob("run.*/built/linux-x64.done")):
                break
            time.sleep(0.1)
        os.killpg(release.pid, signal.SIGINT)
        said, _ = release.communicate(timeout=60)
        self.assertNotEqual(release.returncode, 0)
        self.assertIn("is kept (built : linux-x64 ; left : linux-arm64, darwin-arm64, win32-x64)", said)
        self.release("--no-pgo", "--resume")
        self.assertEqual(self.platforms(), ["darwin-arm64", "linux-arm64", "win32-x64"])


if __name__ == "__main__":
    unittest.main()
