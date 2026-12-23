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
import zipfile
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
        shutil.copy2(HERE / "build_assets.sh", self.repository / "scripts" / "release" / "build_assets.sh")
        # The build assets of the tests : never the ones of this machine.
        self.assets = root / "assets"
        shutil.copytree(REPOSITORY / "clients", self.repository / "clients",
                        ignore=lambda folder, names: [name for name in names if name in SKIPPED and not
                                                      (name == "bin" and folder.endswith("js"))])
        if license_text is not None:
            (self.repository / "LICENSE").write_text(license_text)
        self.stubs = {name: executable(self.tools / name, text) for name, text in STUBS.items()}

    def pack(self, *arguments: str, **environment: str | None) -> subprocess.CompletedProcess:
        """clients.sh with the stand-ins of the tools ; a variable given None is left out (the tool of the build
        assets is used then)."""
        env = {
            **os.environ,
            "AM_TEST_SEEN": str(self.seen),
            "AM_BUILD_ASSETS": str(self.assets),
            "AM_CLIENTS_NPM": str(self.stubs["npm"]),
            "AM_CLIENTS_PYTHON": str(self.stubs["python"]),
            "AM_CLIENTS_CARGO": str(self.stubs["cargo"]),
            "AM_CLIENTS_DOTNET": str(self.stubs["dotnet"]),
            "AM_CLIENTS_GRADLE": str(self.stubs["gradle"]),
        }
        for key, value in environment.items():
            if value is None:
                env.pop(key, None)
            else:
                env[key] = value
        return subprocess.run(["bash", str(self.repository / "scripts" / "release" / "clients.sh"),
                               f"--out={self.out}", *arguments], capture_output=True, text=True, env=env)

    def assets_said(self, *variables: str) -> list[str]:
        """What build_assets.sh says of the build assets of the tests (where each tool is, its versions)."""
        script = self.repository / "scripts" / "release" / "build_assets.sh"
        lines = "".join(f'printf "%s\\n" "${{{variable}}}"\n' for variable in variables)
        done = subprocess.run(["bash", "-c", f'root="$1"\nsource "$2"\n{lines}', "-", str(self.repository), str(script)],
                              capture_output=True, text=True, env={**os.environ, "AM_BUILD_ASSETS": str(self.assets)},
                              check=True)
        return done.stdout.splitlines()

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
        self.assertIn("is published already : nothing to send", done.stdout)
        self.assertIn("── php : would push", done.stdout)
        self.assertNotIn("clone", (self.release.seen / "git-calls").read_text())

    def test_a_signed_bundle_is_seen_as_signed(self):
        done = self.release.pack("--version=9.1.0", "--languages=kotlin", AM_TEST_SIGNED="1")
        self.assertEqual(done.returncode, 0, done.stderr)
        # A signature first, then a list too long for a pipe : the check must not stop reading at its first match.
        bundle = next((self.release.out / "clients" / "maven").glob("*-bundle.zip"))
        with zipfile.ZipFile(bundle, "w") as zipped:
            zipped.writestr("a.jar.asc", "")
            for number in range(5000):
                zipped.writestr(f"filler/{number:05}.txt", "")
        done = self.publish("--dry-run", "--only=maven")
        self.assertNotIn("not signed", done.stderr)
        self.assertEqual(done.returncode, 0, done.stderr)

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


# The tools of the build assets, as build_assets.sh leaves them once downloaded : each records what it was run with.
ASSET_STUBS = {
    "python": r"""#!/bin/sh
echo "$*" >> "$AM_TEST_SEEN/python-arguments"
[ "$1" = "-c" ] && exit 0
[ "$2" = "pip" ] && exit 0
version=$(sed -n 's/^version = "\(.*\)"/\1/p' pyproject.toml | head -1)
mkdir -p "$6" && touch "$6/client-$version.tar.gz" "$6/client-$version-py3-none-any.whl"
""",
    "dotnet": "#!/bin/sh\necho \"$DOTNET_ROOT\" > \"$AM_TEST_SEEN/dotnet-root\"\n" + STUBS["dotnet"].split("\n", 1)[1],
    "gradle": "#!/bin/sh\necho \"$JAVA_HOME\" > \"$AM_TEST_SEEN/java-home\"\n" + STUBS["gradle"].split("\n", 1)[1],
    "java": "#!/bin/sh\nexit 0\n",
}
WITHOUT_STUBS = {"AM_CLIENTS_PYTHON": None, "AM_CLIENTS_DOTNET": None, "AM_CLIENTS_GRADLE": None}


class BuildAssetsTests(unittest.TestCase):
    """The tools of the build assets (build_assets.sh) : used when no other is named, downloaded when missing."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.release = Release(Path(self.tmp.name))
        # curl fails : nothing is downloaded by these tests.
        self.path = Path(self.tmp.name) / "path"
        self.path.mkdir()
        executable(self.path / "curl", '#!/bin/sh\necho "curl $*" >> "$AM_TEST_SEEN/curl-calls"\nexit 7\n')
        (self.python, self.python_folder, self.packages, self.java_home, self.jdk_folder, self.gradle,
         self.gradle_folder, self.dotnet, self.dotnet_folder) = self.release.assets_said(
            "assets_python_command", "assets_python_folder", "assets_python_packages", "assets_java_home",
            "assets_jdk_folder", "assets_gradle_command", "assets_gradle_folder", "assets_dotnet_command",
            "assets_dotnet_folder")

    def tearDown(self):
        self.tmp.cleanup()

    def downloaded(self):
        """The tools as build_assets.sh leaves them : in their folders, each with its .ready."""
        for path, text in ((self.python, ASSET_STUBS["python"]), (self.dotnet, ASSET_STUBS["dotnet"]),
                           (self.gradle, ASSET_STUBS["gradle"]), (f"{self.java_home}/bin/java", ASSET_STUBS["java"])):
            Path(path).parent.mkdir(parents=True, exist_ok=True)
            executable(Path(path), text)
        Path(self.python_folder, ".ready").write_text(self.packages)
        for folder in (self.jdk_folder, self.gradle_folder, self.dotnet_folder):
            Path(folder, ".ready").touch()

    def pack(self, *arguments: str, **environment: str) -> subprocess.CompletedProcess:
        return self.release.pack(*arguments, PATH=f"{self.path}:{os.environ['PATH']}", **WITHOUT_STUBS, **environment)

    def test_the_assets_live_where_release_sh_says_one_folder_a_tool(self):
        self.assertTrue(self.python.startswith(f"{self.release.assets}/"), self.python)
        self.assertRegex(self.python, r"/(darwin|linux)-(arm64|x64)/python-[0-9.]+/python/bin/python3$")
        self.assertRegex(self.dotnet, r"/(darwin|linux)-(arm64|x64)/dotnet-[0-9.]+/dotnet$")
        # Gradle is the version of the wrapper of the client of Kotlin.
        wrapper = (self.release.repository / "clients" / "kotlin" / "gradle" / "wrapper" / "gradle-wrapper.properties").read_text()
        version = re.search(r"gradle-([0-9.]+)-bin\.zip", wrapper).group(1)
        self.assertEqual(self.gradle, f"{self.release.assets}/gradle-{version}/bin/gradle")
        self.assertIn("setuptools==", self.packages)
        self.assertIn("twine==", self.packages)

    def test_the_tools_of_the_build_assets_pack_the_clients_when_none_is_named(self):
        self.downloaded()
        done = self.pack("--version=9.1.0", "--languages=python,csharp,kotlin", AM_TEST_SIGNED="1")
        self.assertEqual(done.returncode, 0, done.stderr + done.stdout)
        clients = self.release.out / "clients"
        self.assertTrue((clients / "pypi" / "client-9.1.0.tar.gz").is_file())
        self.assertTrue(list((clients / "nuget").glob("*.9.1.0.nupkg")))
        self.assertTrue(list((clients / "maven").glob("*-9.1.0-bundle.zip")))
        # Python : the backend of the assets, no environment downloaded.
        self.assertIn("-m build --sdist --wheel --outdir", (self.release.seen / "python-arguments").read_text())
        self.assertIn("--no-isolation", (self.release.seen / "python-arguments").read_text())
        # Gradle runs on the JDK of the assets, dotnet is the SDK of the assets alone.
        self.assertEqual((self.release.seen / "java-home").read_text().strip(), self.java_home)
        self.assertEqual((self.release.seen / "dotnet-root").read_text().strip(), self.dotnet_folder)
        self.assertFalse((self.release.seen / "curl-calls").exists(), "nothing downloaded : the tools are there")
        # publish-clients.sh runs twine and dotnet of the assets.
        self.assertEqual(said(self.release.out / "publish-clients.sh", "python_command"), self.python)
        self.assertEqual(said(self.release.out / "publish-clients.sh", "dotnet_command"), self.dotnet)

    def test_a_tool_the_build_assets_can_not_download_is_said_and_the_others_are_packed(self):
        done = self.pack("--version=9.1.0", "--languages=javascript,python,csharp,kotlin,go")
        self.assertEqual(done.returncode, 1)
        said_now = done.stdout + done.stderr
        for tool, language in (("python", "python"), ("dotnet", "csharp"), ("jdk", "kotlin")):
            self.assertIn(f"✖ {language} : the build assets have no {tool}", said_now)
        self.assertIn("could not be downloaded", said_now)
        self.assertIn("✔ javascript", said_now)
        self.assertIn("✔ go", said_now)
        self.assertIn("github.com/astral-sh/python-build-standalone", (self.release.seen / "curl-calls").read_text())
        # Nothing half made is left in the assets.
        self.assertFalse(Path(self.python_folder).exists())
        self.assertEqual(said(self.release.out / "publish-clients.sh", "python_command"), "python3")

    def test_a_python_of_the_assets_gets_its_packages_again_when_their_versions_changed(self):
        self.downloaded()
        Path(self.python_folder, ".ready").write_text("build==0.1")
        done = self.pack("--version=9.1.0", "--languages=python")
        self.assertEqual(done.returncode, 0, done.stderr + done.stdout)
        arguments = (self.release.seen / "python-arguments").read_text()
        self.assertIn(f"-m pip install --quiet --disable-pip-version-check --no-warn-script-location --no-cache-dir {self.packages}", arguments)
        self.assertEqual(Path(self.python_folder, ".ready").read_text(), self.packages)


class DownloadTests(unittest.TestCase):
    """assets_download and assets_unpack of build_assets.sh, with files of this machine (curl reads file://)."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.assets = self.root / "assets"
        self.archive = self.root / "tool-1.0.tar.gz"
        source = self.root / "source" / "tool-1.0"
        (source / "bin").mkdir(parents=True)
        executable(source / "bin" / "tool", "#!/bin/sh\necho tool\n")
        subprocess.run(["tar", "-czf", str(self.archive), "-C", str(source.parent), "tool-1.0"], check=True)
        self.sum = subprocess.run(["shasum", "-a", "256", str(self.archive)], capture_output=True, text=True,
                                  check=True).stdout.split()[0]

    def tearDown(self):
        self.tmp.cleanup()

    def run_assets(self, line: str) -> subprocess.CompletedProcess:
        script = HERE / "build_assets.sh"
        return subprocess.run(["bash", "-c", f'root="$1"\nsource "$2"\n{line}', "-", str(REPOSITORY), str(script)],
                              capture_output=True, text=True, env={**os.environ, "AM_BUILD_ASSETS": str(self.assets)})

    def test_an_archive_whose_checksum_matches_is_downloaded_and_unpacked_without_its_top_folder(self):
        done = self.run_assets(f'file="$(assets_download "file://{self.archive}" 256 {self.sum})" && '
                               f'assets_unpack "{self.assets}/tool" "$file" 1 && ls "{self.assets}/downloads"')
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertTrue(os.access(self.assets / "tool" / "bin" / "tool", os.X_OK))
        self.assertEqual(done.stdout.strip(), "", "the archive goes once unpacked")
        self.assertFalse(list(self.assets.glob("tool.unpacking.*")))

    def test_an_archive_whose_checksum_does_not_match_is_removed(self):
        done = self.run_assets(f'assets_download "file://{self.archive}" 256 {"0" * 64}')
        self.assertEqual(done.returncode, 1)
        self.assertIn("is not the one expected", done.stderr)
        self.assertEqual(list((self.assets / "downloads").iterdir()), [])

    def test_a_folder_left_half_unpacked_is_replaced(self):
        (self.assets / "tool").mkdir(parents=True)
        (self.assets / "tool" / "left").write_text("from a stopped unpacking")
        done = self.run_assets(f'file="$(assets_download "file://{self.archive}" 256 {self.sum})" && '
                               f'assets_unpack "{self.assets}/tool" "$file" 1')
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertFalse((self.assets / "tool" / "left").exists())
        self.assertTrue((self.assets / "tool" / "bin" / "tool").is_file())


if __name__ == "__main__":
    unittest.main()
