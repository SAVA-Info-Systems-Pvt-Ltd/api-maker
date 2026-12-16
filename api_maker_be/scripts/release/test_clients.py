"""Tests of clients.sh and of the publish-clients.sh it writes : python3 -m unittest scripts/release/test_clients.py
(from the root of the repository). The tools of the registries are stand-ins : nothing is built, nothing is sent."""

from __future__ import annotations

import json
import os
import re
import shutil
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPOSITORY = HERE.parent.parent
SKIPPED = {"node_modules", "vendor", "bin", "obj", "build", ".gradle", ".kotlin", "target", "__pycache__", "TestResults",
           ".phpunit.cache", ".venv"}

# Stand-ins of the tools : each makes what the real one makes, from the manifest of the folder it runs in.
STUBS = {
    "npm": r"""#!/bin/sh
case "$1" in
    pack)
        name=$(node -p 'require("./package.json").name.replace("@", "").replace("/", "-")')
        version=$(node -p 'require("./package.json").version')
        echo "$version" > "$AM_TEST_SEEN/npm-version"
        node -p 'JSON.stringify(require("./package.json").optionalDependencies)' > "$AM_TEST_SEEN/npm-engine"
        [ -f LICENSE ] && touch "$AM_TEST_SEEN/npm-license"
        touch "$3/$name-$version.tgz" ;;
    view) exit 0 ;;
    *) echo "npm $*" >> "$AM_TEST_SEEN/npm-calls" ;;
esac
""",
    "python": r"""#!/bin/sh
[ "$1" = "-c" ] && exit ${AM_TEST_NO_BUILD:-0}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' pyproject.toml | head -1)
mkdir -p "$6" && touch "$6/client-$version.tar.gz" "$6/client-$version-py3-none-any.whl"
""",
    "cargo": r"""#!/bin/sh
name=$(sed -n 's/^name = "\(.*\)"/\1/p' Cargo.toml | head -1)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
grep -q '^license' Cargo.toml || exit 1
mkdir -p "$CARGO_TARGET_DIR/package" && touch "$CARGO_TARGET_DIR/package/$name-$version.crate"
""",
    "dotnet": r"""#!/bin/sh
project="$2"
id=$(sed -n 's/.*<PackageId>\(.*\)<\/PackageId>.*/\1/p' "$project")
version=$(sed -n 's/.*<Version>\(.*\)<\/Version>.*/\1/p' "$project")
mkdir -p "$6" && touch "$6/$id.$version.nupkg"
""",
    "gradle": r"""#!/bin/sh
artifact=$(sed -n 's/^rootProject.name = "\(.*\)"/\1/p' settings.gradle.kts)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' build.gradle.kts)
folder="build/bundle/dev/apimaker/$artifact/$version"
mkdir -p "$folder" && touch "$folder/$artifact-$version.jar" "$folder/$artifact-$version.pom"
[ -z "$AM_TEST_SIGNED" ] || touch "$folder/$artifact-$version.jar.asc"
""",
}


def executable(path: Path, text: str) -> Path:
    path.write_text(text)
    path.chmod(path.stat().st_mode | stat.S_IEXEC)
    return path


class Release:
    """A repository with the clients of this one and clients.sh, the stand-ins of the tools, a publish folder."""

    def __init__(self, root: Path, license_text: str | None = "The license.\n"):
        self.root = root
        self.repository = root / "repository"
        self.out = root / "out"
        self.seen = root / "seen"
        self.tools = root / "tools"
        for folder in (self.seen, self.tools):
            folder.mkdir(parents=True)
        (self.repository / "scripts" / "release").mkdir(parents=True)
        shutil.copy2(HERE / "clients.sh", self.repository / "scripts" / "release" / "clients.sh")
        shutil.copytree(REPOSITORY / "clients", self.repository / "clients",
                        ignore=lambda folder, names: [name for name in names if name in SKIPPED and not
                                                      (name == "bin" and folder.endswith("js"))])
        if license_text is not None:
            (self.repository / "LICENSE").write_text(license_text)
        self.stubs = {name: executable(self.tools / name, text) for name, text in STUBS.items()}

    def pack(self, *arguments: str, **environment: str) -> subprocess.CompletedProcess:
        env = {
            **os.environ,
            "AM_TEST_SEEN": str(self.seen),
            "AM_CLIENTS_NPM": str(self.stubs["npm"]),
            "AM_CLIENTS_PYTHON": str(self.stubs["python"]),
            "AM_CLIENTS_CARGO": str(self.stubs["cargo"]),
            "AM_CLIENTS_DOTNET": str(self.stubs["dotnet"]),
            "AM_CLIENTS_GRADLE": str(self.stubs["gradle"]),
            **environment,
        }
        return subprocess.run(["bash", str(self.repository / "scripts" / "release" / "clients.sh"),
                               f"--out={self.out}", *arguments], capture_output=True, text=True, env=env)

    def names(self, what: str) -> str:
        return subprocess.run(["python3", str(self.repository / "clients" / "names.py"), "get", what],
                              capture_output=True, text=True, check=True).stdout.strip()


def said(script: Path, variable: str) -> str:
    """The value a variable of the head of publish-clients.sh has, as bash reads it."""
    head = "\n".join(line for line in script.read_text().splitlines() if re.match(r"^[a-z_]+=", line))
    return subprocess.run(["bash", "-c", f"{head}\nprintf %s \"${variable}\""], capture_output=True, text=True).stdout


def tree(folder: Path) -> dict[str, str]:
    return {str(path.relative_to(folder)): path.read_text(errors="replace") for path in sorted(folder.rglob("*")) if path.is_file()}


class PackTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.release = Release(Path(self.tmp.name))

    def tearDown(self):
        self.tmp.cleanup()

    def test_every_client_is_packed_at_the_number_of_the_release(self):
        r = self.release
        sources = tree(r.repository / "clients")
        done = r.pack("--version=v9.1.0", AM_TEST_SIGNED="1")
        self.assertEqual(done.returncode, 0, done.stderr + done.stdout)
        clients = r.out / "clients"
        crate, nuget, artifact = r.names("rust"), r.names("csharp"), r.names("mavenArtifact")
        js = r.names("javascript").replace("@", "").replace("/", "-")
        self.assertTrue((clients / "npm" / f"{js}-9.1.0.tgz").is_file())
        self.assertTrue((clients / "pypi" / "client-9.1.0.tar.gz").is_file())
        self.assertTrue((clients / "crates" / f"{crate}-9.1.0.crate").is_file())
        self.assertTrue((clients / "crates" / crate / "Cargo.toml").is_file(), "the folder cargo publishes from")
        self.assertTrue((clients / "nuget" / f"{nuget}.9.1.0.nupkg").is_file())
        self.assertTrue((clients / "maven" / f"{artifact}-9.1.0-bundle.zip").is_file())
        self.assertEqual((r.seen / "npm-version").read_text().strip(), "9.1.0")
        self.assertEqual(list(json.loads((r.seen / "npm-engine").read_text()).values()), ["^9.1.0"])
        # The Go module and the PHP package : the code of the client at the root of their repository, no tests.
        go = sorted(path.name for path in (clients / "go").iterdir())
        self.assertIn("go.mod", go)
        self.assertIn("names.go", go)
        self.assertFalse([name for name in go if name.endswith("_test.go")])
        self.assertIn("/v9\n", (clients / "go" / "go.mod").read_text(), "a Go module of major version 9 ends with /v9")
        self.assertTrue((clients / "php" / "src" / "Names.php").is_file())
        self.assertFalse((clients / "php" / "tests").exists())
        # The license of the repository goes with them.
        self.assertTrue((r.seen / "npm-license").exists())
        self.assertEqual((clients / "go" / "LICENSE").read_text(), "The license.\n")
        # The crate names its license : the file next to it (license-file), or what it is (license).
        cargo = (clients / "crates" / crate / "Cargo.toml").read_text()
        self.assertTrue('license-file = "LICENSE"' in cargo or re.search(r'^license = "', cargo, re.M), cargo)
        self.assertNotIn("../../LICENSE", cargo)
        # What they were packed with, and how they are published.
        self.assertEqual(json.loads((clients / "names.json").read_text())["name"], r.names("name"))
        readme = (clients / "README.md").read_text()
        self.assertIn(f"`{r.names('javascript')}`", readme)
        self.assertIn("Packed : javascript,python,go,rust,csharp,kotlin,php.", readme)
        publish = (r.out / "publish-clients.sh").read_text()
        self.assertTrue(os.access(r.out / "publish-clients.sh", os.X_OK))
        self.assertIn("version=9.1.0", publish)
        self.assertEqual(said(r.out / "publish-clients.sh", "go_repository"), r.names("goRepository"))
        self.assertEqual(said(r.out / "publish-clients.sh", "packed"), "javascript,python,go,rust,csharp,kotlin,php")
        # The sources are never changed.
        self.assertEqual(tree(r.repository / "clients"), sources)

    def test_a_language_which_can_not_be_packed_is_said_and_the_others_are_packed(self):
        r = self.release
        done = r.pack("--version=9.1.0", AM_TEST_NO_BUILD="1")
        self.assertEqual(done.returncode, 1)
        self.assertIn("✖ python : Python's build is missing : python3 -m pip install build", done.stdout + done.stderr)
        self.assertTrue(list((r.out / "clients" / "npm").glob("*.tgz")))
        self.assertIn("Not packed : python", (r.out / "clients" / "README.md").read_text())
        self.assertEqual(said(r.out / "publish-clients.sh", "packed"), "javascript,go,rust,csharp,kotlin,php")

    def test_without_a_license_the_packages_carry_none_and_it_is_said(self):
        shutil.rmtree(self.tmp.name)
        Path(self.tmp.name).mkdir()
        r = Release(Path(self.tmp.name), license_text=None)
        done = r.pack("--version=9.1.0", "--languages=go,php,javascript")
        self.assertIn("no LICENSE at the root", done.stderr)
        self.assertFalse((r.out / "clients" / "go" / "LICENSE").exists())
        self.assertFalse((r.seen / "npm-license").exists())

    def test_clients_out_of_step_with_their_names_are_not_packed(self):
        r = self.release
        package = r.repository / "clients" / "js" / "package.json"
        package.write_text(re.sub(r'"name": "[^"]*"', '"name": "@someone/else"', package.read_text(), count=1))
        done = r.pack("--version=9.1.0")
        self.assertEqual(done.returncode, 1)
        self.assertIn("not in step with clients/names.json : nothing is packed", done.stderr)
        self.assertFalse((r.out / "clients").exists())

    def test_some_languages_only(self):
        r = self.release
        done = r.pack("--version=9.1.0", "--languages=go,cobol")
        self.assertEqual(done.returncode, 1)
        self.assertIn("✔ go", done.stdout)
        self.assertIn("cobol : no client of that language", done.stderr)
        self.assertFalse((r.out / "clients" / "npm").exists())

    def test_the_arguments_are_needed(self):
        for arguments in (["--out=x"], ["--version=9.1.0"], ["--nope"]):
            with self.subTest(arguments=arguments):
                done = subprocess.run(["bash", str(HERE / "clients.sh"), *arguments], capture_output=True, text=True)
                self.assertEqual(done.returncode, 2)


class PublishTests(unittest.TestCase):
    """publish-clients.sh, with stand-ins of npm and git on the PATH."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.release = Release(Path(self.tmp.name))
        done = self.release.pack("--version=9.1.0-beta.2", "--languages=javascript,go,php")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.path = Path(self.tmp.name) / "path"
        self.path.mkdir()
        executable(self.path / "npm", '#!/bin/sh\necho "npm $*" >> "$AM_TEST_SEEN/npm-calls"\n')
        # git : the tag of the release is in the repository of the Go module already, not in the one of PHP.
        executable(self.path / "git", '#!/bin/sh\necho "git $*" >> "$AM_TEST_SEEN/git-calls"\n'
                                      'case "$*" in *ls-remote*) case "$*" in *-php.git*) exit 2 ;; *) exit 0 ;; esac ;; esac\n')

    def tearDown(self):
        self.tmp.cleanup()

    def publish(self, *arguments: str) -> subprocess.CompletedProcess:
        env = {**os.environ, "PATH": f"{self.path}:{os.environ['PATH']}", "AM_TEST_SEEN": str(self.release.seen)}
        return subprocess.run([str(self.release.out / "publish-clients.sh"), *arguments], capture_output=True, text=True, env=env)

    def test_a_dry_run_sends_nothing_and_says_what_it_would(self):
        done = self.publish("--dry-run")
        self.assertEqual(done.returncode, 0, done.stderr + done.stdout)
        calls = (self.release.seen / "npm-calls").read_text()
        # A prerelease goes on the tag of its word, never on latest.
        self.assertIn("--tag beta", calls)
        self.assertIn("--dry-run", calls)
        self.assertIn("✔ go : v9.1.0-beta.2 is in", done.stdout)
        self.assertIn("── php : would push", done.stdout)
        self.assertNotIn("clone", (self.release.seen / "git-calls").read_text())

    def test_only_the_registries_asked_for(self):
        done = self.publish("--dry-run", "--only=go")
        self.assertEqual(done.returncode, 0)
        self.assertFalse((self.release.seen / "npm-calls").exists())
        self.assertNotIn("Packagist", done.stdout)

    def test_a_registry_whose_client_was_not_packed_is_left(self):
        done = self.publish("--dry-run", "--only=pypi,crates,nuget,maven")
        self.assertEqual(done.returncode, 0)
        self.assertNotIn("PyPI", done.stdout)
        self.assertNotIn("crates.io", done.stdout)


if __name__ == "__main__":
    unittest.main()
