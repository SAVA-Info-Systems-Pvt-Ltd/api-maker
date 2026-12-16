"""Tests of names.py : python3 -m unittest clients/test_names.py (from the root of the repository)."""

from __future__ import annotations

import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import names  # noqa: E402

CONFIG = {
    "name": "acme-client",
    "engine": "@acme/engine",
    "npmScope": "@acme",
    "goModule": "github.com/acme",
    "mavenGroup": "com.acme",
    "composerVendor": "acme",
    "phpRepository": "https://git.example.com/acme/{name}-php.git",
    "packages": {},
}


def run(folder: Path, *args: str) -> subprocess.CompletedProcess:
    return subprocess.run([sys.executable, str(folder / "names.py"), *args], capture_output=True, text=True, cwd=folder)


class Copy:
    """A copy of the files of the clients which say a name, and names.py, in a folder of its own."""

    def __init__(self, root: Path):
        self.root = root
        self.clients = root / "clients"
        for path in ["names.py", "names.json", *(target.path for target in names.TARGETS)]:
            source = HERE / path
            if source.exists():
                (self.clients / path).parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(source, self.clients / path)

    def names(self, **changed) -> None:
        config = {**CONFIG, **changed}
        (self.clients / "names.json").write_text(json.dumps(config, indent=4))

    def read(self, path: str) -> str:
        return (self.clients / path).read_text()


class NamesTests(unittest.TestCase):
    def test_each_language_takes_the_name_where_its_registry_wants_it(self):
        got = names.Names(CONFIG)
        self.assertEqual(got.packages, {
            "javascript": "@acme/acme-client",
            "python": "acme-client",
            "go": "github.com/acme/acme-client",
            "rust": "acme-client",
            "csharp": "acme-client",
            "kotlin": "com.acme:acme-client",
            "php": "acme/acme-client",
        })
        self.assertEqual((got.maven_group, got.maven_artifact), ("com.acme", "acme-client"))
        self.assertEqual(got.php_repository, "https://git.example.com/acme/acme-client-php.git")
        self.assertEqual(got.go_repository, "https://github.com/acme/acme-client.git")
        self.assertEqual(got.install("python", "1.2.3"), "pip install acme-client")
        self.assertEqual(got.install("kotlin", "1.2.3"), 'implementation("com.acme:acme-client:1.2.3")')
        self.assertEqual(got.install("csharp", "1.2.3"), "dotnet add package acme-client")

    def test_a_go_module_of_a_major_version_from_2_on_ends_with_it(self):
        self.assertEqual(names.Names(CONFIG, "4.9.0")["go"], "github.com/acme/acme-client/v4")
        self.assertEqual(names.Names(CONFIG, "12.0.0-beta.1")["go"], "github.com/acme/acme-client/v12")
        self.assertEqual(names.Names(CONFIG, "1.2.3")["go"], "github.com/acme/acme-client")
        self.assertEqual(names.Names(CONFIG, "0.9.0")["go"], "github.com/acme/acme-client")
        # The repository is the path without the major version ; a name given whole keeps its own.
        self.assertEqual(names.Names(CONFIG, "4.9.0").go_repository, "https://github.com/acme/acme-client.git")
        given = names.Names({**CONFIG, "packages": {"go": "gitlab.com/acme/sdk/v9"}}, "4.9.0")
        self.assertEqual((given["go"], given.go_repository), ("gitlab.com/acme/sdk/v9", "https://gitlab.com/acme/sdk.git"))
        # Only the Go module : the other registries take the name as it is.
        self.assertEqual(names.Names(CONFIG, "4.9.0")["rust"], "acme-client")

    def test_a_language_may_have_another_name(self):
        got = names.Names({**CONFIG, "packages": {"csharp": "Acme.Client", "kotlin": "com.acme.sdk:client"}})
        self.assertEqual(got["csharp"], "Acme.Client")
        self.assertEqual((got.maven_group, got.maven_artifact), ("com.acme.sdk", "client"))
        self.assertEqual(got["python"], "acme-client")

    def test_a_name_no_registry_takes_is_refused(self):
        for bad in (
            {"name": "acme client"},
            {"npmScope": "@Acme"},
            {"engine": "Acme Engine"},
            {"packages": {"cobol": "x"}},
            {"packages": {"php": "no-vendor"}},
            {"packages": {"kotlin": "com.acme"}},
        ):
            with self.subTest(bad=bad), self.assertRaises(names.NamesError):
                names.Names({**CONFIG, **bad})
        partial = dict(CONFIG)
        del partial["engine"]
        with self.assertRaisesRegex(names.NamesError, "engine"):
            names.Names(partial)

    def test_the_clients_of_this_repository_say_the_names_of_names_json(self):
        done = run(HERE, "check")
        self.assertEqual(done.returncode, 0, done.stderr)


class WriteTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.copy = Copy(Path(self.tmp.name))
        self.before = names.Names.read(HERE / "names.json")

    def tearDown(self):
        self.tmp.cleanup()

    def test_a_new_name_reaches_every_file_of_every_client(self):
        self.copy.names()
        done = run(self.copy.clients)
        self.assertEqual(done.returncode, 0, done.stderr)
        c = self.copy
        package = json.loads(c.read("js/package.json"))
        self.assertEqual(package["name"], "@acme/acme-client")
        self.assertEqual(list(package["optionalDependencies"]), ["@acme/engine"])
        lock = json.loads(c.read("js/package-lock.json"))
        self.assertEqual((lock["name"], lock["packages"][""]["name"]), ("@acme/acme-client", "@acme/acme-client"))
        self.assertEqual(list(lock["packages"][""]["optionalDependencies"]), ["@acme/engine"])
        self.assertIn("ENGINE_PACKAGE = '@acme/engine'", c.read("js/src/names.js"))
        self.assertIn('name = "acme-client"', c.read("python/pyproject.toml"))
        self.assertIn('ENGINE_PACKAGE = "@acme/engine"', c.read("python/src/api_maker_client/_names.py"))
        major = names.client_version().split(".")[0]
        self.assertTrue(c.read("go/go.mod").startswith(f"module github.com/acme/acme-client/v{major}\n"))
        self.assertIn('const enginePackage = "@acme/engine"', c.read("go/names.go"))
        self.assertIn('name = "acme-client"', c.read("rust/Cargo.toml"))
        self.assertIn('name = "api_maker_client"', c.read("rust/Cargo.toml"), "the crate an app uses keeps its name")
        self.assertIn('name = "acme-client"', c.read("rust/Cargo.lock"))
        self.assertIn('ENGINE_PACKAGE: &str = "@acme/engine"', c.read("rust/src/names.rs"))
        self.assertIn("<PackageId>acme-client</PackageId>", c.read("csharp/ApiMaker/ApiMaker.csproj"))
        self.assertIn("<AssemblyName>ApiMaker</AssemblyName>", c.read("csharp/ApiMaker/ApiMaker.csproj"))
        self.assertIn('EnginePackage = "@acme/engine"', c.read("csharp/ApiMaker/Names.cs"))
        self.assertIn('group = "com.acme"', c.read("kotlin/build.gradle.kts"))
        self.assertIn('rootProject.name = "acme-client"', c.read("kotlin/settings.gradle.kts"))
        self.assertIn('ENGINE_PACKAGE = "@acme/engine"', c.read("kotlin/src/main/kotlin/dev/apimaker/Names.kt"))
        self.assertIn('"name": "acme/acme-client"', c.read("php/composer.json"))
        self.assertIn("ENGINE_PACKAGE = '@acme/engine'", c.read("php/src/Names.php"))
        self.assertIn("# @acme/acme-client : JavaScript and TypeScript", c.read("js/README.md"))
        self.assertIn("import { createClient } from '@acme/acme-client'", c.read("js/README.md"))
        self.assertIn("pip install acme-client", c.read("python/README.md"))
        self.assertIn(f'apimaker "github.com/acme/acme-client/v{major}"', c.read("go/README.md"))
        self.assertIn(f'ModulePath = "github.com/acme/acme-client/v{major}"', c.read("go/names.go"))
        self.assertIn('implementation("com.acme:acme-client:', c.read("kotlin/README.md"))
        self.assertIn("| `acme/acme-client` |", c.read("README.md"))
        # No old name is left in what names.py writes, and the check agrees.
        for target in names.TARGETS:
            text = c.read(target.path)
            for old in (self.before["javascript"], self.before["go"], self.before["php"], self.before.engine):
                self.assertNotIn(old, text, f"{target.path} still says {old}")
        self.assertEqual(run(c.clients, "check").returncode, 0)

    def test_a_new_engine_takes_the_place_of_the_old_one_in_the_lock(self):
        self.copy.names()
        done = run(self.copy.clients)
        lock = json.loads(self.copy.read("js/package-lock.json"))
        # The entries of the old engine and of its platform packages go : npm locks the new one.
        self.assertFalse([key for key in lock["packages"] if key.startswith(f"node_modules/{self.before.engine}")])
        self.assertIn("@supabase/supabase-js", lock["packages"][""]["dependencies"])
        self.assertIn("does not lock @acme/engine : run `npm install`", done.stdout)

    def test_writing_again_changes_nothing(self):
        self.copy.names()
        run(self.copy.clients)
        files = {target.path: self.copy.read(target.path) for target in names.TARGETS}
        again = run(self.copy.clients)
        self.assertIn("already says the names", again.stdout)
        self.assertEqual(files, {target.path: self.copy.read(target.path) for target in names.TARGETS})

    def test_check_names_each_file_which_is_not_in_step_and_writes_nothing(self):
        self.copy.names()
        done = run(self.copy.clients, "check")
        self.assertEqual(done.returncode, 1)
        self.assertIn("clients/js/package.json : not in step", done.stderr)
        self.assertIn("clients/rust/src/names.rs : not in step", done.stderr)
        self.assertIn(f'"name": "{self.before["javascript"]}"', self.copy.read("js/package.json"))

    def test_a_readme_without_its_marks_is_refused(self):
        readme = self.copy.clients / "php" / "README.md"
        readme.write_text(readme.read_text().replace("<!-- /names:install -->", ""))
        self.copy.names()
        done = run(self.copy.clients)
        self.assertEqual(done.returncode, 2)
        self.assertIn("php/README.md : one `<!-- names:install -->`", done.stderr)

    def test_a_manifest_whose_name_is_not_found_is_refused(self):
        mod = self.copy.clients / "go" / "go.mod"
        mod.write_text("go 1.22\n")
        self.copy.names()
        done = run(self.copy.clients)
        self.assertEqual(done.returncode, 2)
        self.assertIn("go/go.mod : the line of the name is not as names.py knows it", done.stderr)

    def test_get_gives_one_name_to_a_script(self):
        self.copy.names()
        self.assertEqual(run(self.copy.clients, "get", "javascript").stdout, "@acme/acme-client\n")
        self.assertEqual(run(self.copy.clients, "get", "mavenArtifact").stdout, "acme-client\n")
        self.assertEqual(run(self.copy.clients, "get", "phpRepository").stdout, "https://git.example.com/acme/acme-client-php.git\n")
        version = run(self.copy.clients, "get", "version").stdout.strip()
        self.assertRegex(version, r"^\d+\.\d+\.\d+")
        self.assertEqual(run(self.copy.clients, "get", "nothing").returncode, 2)

    def test_a_release_puts_every_client_at_its_number(self):
        done = run(self.copy.clients, "version", "4.9.0-beta.2")
        self.assertEqual(done.returncode, 0, done.stderr)
        c = self.copy
        package = json.loads(c.read("js/package.json"))
        self.assertEqual(package["version"], "4.9.0-beta.2")
        self.assertEqual(list(package["optionalDependencies"].values()), ["^4.9.0-beta.2"], "the engine of its own release")
        lock = json.loads(c.read("js/package-lock.json"))
        self.assertEqual((lock["version"], lock["packages"][""]["version"]), ("4.9.0-beta.2", "4.9.0-beta.2"))
        self.assertEqual(list(lock["packages"][""]["optionalDependencies"].values()), ["^4.9.0-beta.2"])
        self.assertIn('\nversion = "4.9.0-beta.2"\n', c.read("python/pyproject.toml"))
        self.assertIn('\nversion = "4.9.0-beta.2"\n', c.read("rust/Cargo.toml"))
        own = [entry for entry in c.read("rust/Cargo.lock").split("[[package]]") if "source = " not in entry and "name = " in entry]
        self.assertEqual(len(own), 1)
        self.assertIn('version = "4.9.0-beta.2"', own[0])
        self.assertIn('version = "1', c.read("rust/Cargo.lock"), "the versions of the dependencies stay theirs")
        self.assertIn("<Version>4.9.0-beta.2</Version>", c.read("csharp/ApiMaker/ApiMaker.csproj"))
        self.assertIn('version = "4.9.0-beta.2"', c.read("kotlin/build.gradle.kts"))
        self.assertIn('"version": "4.9.0-beta.2"', c.read("php/composer.json"))
        # The READMEs say the version Maven Central has.
        self.assertIn(f':{self.before.maven_artifact}:4.9.0-beta.2")', c.read("kotlin/README.md"))
        self.assertIn(':4.9.0-beta.2")`', c.read("README.md"))
        self.assertIn("/v4\n", c.read("go/go.mod"), "the Go module of the release's major version")
        self.assertEqual(run(c.clients, "check").returncode, 0)
        again = run(c.clients, "version", "4.9.0-beta.2")
        self.assertNotIn("wrote", again.stdout)

    def test_a_client_left_at_another_version_is_reported(self):
        composer = self.copy.clients / "php" / "composer.json"
        text = composer.read_text()
        composer.write_text(text.replace(f'"version": "{json.loads(text)["version"]}"', '"version": "9.9.9"'))
        done = run(self.copy.clients, "check")
        self.assertEqual(done.returncode, 1)
        self.assertIn("not at one version", done.stderr)
        self.assertIn("clients/php/composer.json 9.9.9", done.stderr)

    def test_a_number_which_is_no_version_is_refused(self):
        for bad in ("4.9", "v4.9.0", "4.9.0.1", "latest"):
            with self.subTest(bad=bad):
                done = run(self.copy.clients, "version", bad)
                self.assertEqual(done.returncode, 2)
                self.assertIn("is no version", done.stderr)

    def test_the_files_out_of_clients_which_say_an_old_name_are_listed(self):
        root = self.copy.root
        subprocess.run(["git", "init", "-q", str(root)], check=True)
        (root / "docs").mkdir()
        (root / "docs" / "install.md").write_text(f"npm install {self.before['javascript']}\n")
        (root / "docs" / "other.md").write_text("nothing to see\n")
        self.copy.names()
        done = run(self.copy.clients)
        self.assertIn("still say an old name", done.stdout)
        self.assertIn("docs/install.md", done.stdout)
        self.assertNotIn("docs/other.md", done.stdout)


if __name__ == "__main__":
    unittest.main()
