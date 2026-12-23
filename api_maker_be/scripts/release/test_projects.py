"""Tests of what projects.py does for the clients : python3 -m unittest scripts/release/test_projects.py (from the root
of the repository). The release refuses clients out of step with their names, and puts every client at its number."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
REPOSITORY = HERE.parent.parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(REPOSITORY / "clients"))

import names  # noqa: E402 : clients/names.py
import projects  # noqa: E402


class ClientsTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name) / "repository"
        clients = self.root / "clients"
        for path in ["names.py", "names.json", *(target.path for target in names.TARGETS)]:
            source = REPOSITORY / "clients" / path
            if source.exists():
                (clients / path).parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(source, clients / path)

    def tearDown(self):
        self.tmp.cleanup()

    def test_clients_in_step_with_their_names_can_take_the_release(self):
        self.assertEqual(projects.check_clients(str(self.root)), [])

    def test_clients_out_of_step_are_a_problem_of_the_release(self):
        package = self.root / "clients" / "js" / "package.json"
        package.write_text(package.read_text().replace('"version": "', '"version": "0', 1))
        problems = projects.check_clients(str(self.root))
        self.assertEqual(len(problems), 1)
        self.assertIn("not at one version", problems[0])

    def test_a_repository_without_clients_has_none_to_check(self):
        empty = Path(self.tmp.name) / "empty"
        empty.mkdir()
        self.assertEqual(projects.check_clients(str(empty)), [])
        self.assertEqual(projects.clients_at(str(empty), "9.0.0"), [])

    def test_the_release_puts_every_client_at_its_number(self):
        written = projects.clients_at(str(self.root), "9.2.0")
        self.assertIn("clients/js/package.json", written)
        self.assertIn("clients/php/composer.json", written)
        self.assertIn("clients/go/go.mod", written, "a new major version : the Go module ends with /v9")
        package = json.loads((self.root / "clients" / "js" / "package.json").read_text())
        self.assertEqual(package["version"], "9.2.0")
        self.assertEqual(projects.check_clients(str(self.root)), [])
        self.assertEqual(projects.clients_at(str(self.root), "9.2.0"), [], "nothing is written twice")

    def test_a_number_the_clients_refuse_stops_the_release(self):
        with self.assertRaises(projects.Refused):
            projects.clients_at(str(self.root), "9.2")


def run_git(folder: Path, *arguments: str) -> str:
    return subprocess.run(["git", "-C", str(folder), *arguments], capture_output=True, text=True, check=True).stdout.strip()


class RepositoryTests(unittest.TestCase):
    """The engine in a folder of a larger repository (the engine and its admin panel in one repository), with an
    origin of its own : the release checks, commits and branches that whole repository."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        top = Path(self.tmp.name)
        self.origin = top / "origin.git"
        subprocess.run(["git", "init", "-q", "--bare", "-b", "master", str(self.origin)], check=True)
        self.repository = top / "repository"
        self.engine = self.repository / "engine"
        self.panel = self.repository / "panel"
        for folder in (self.engine, self.panel):
            folder.mkdir(parents=True)
        (self.engine / "Cargo.toml").write_text('[workspace]\nmembers = []\n\n[workspace.package]\nversion = "8.0.0"\n')
        (self.panel / "package.json").write_text('{"version": "8.0.0"}\n')
        hooks = top / "hooks"
        hooks.mkdir()
        run_git(top, "init", "-q", "-b", "master", str(self.repository))
        for key, value in (("user.name", "Release Test"), ("user.email", "release@example.com"),
                           ("commit.gpgsign", "false"), ("tag.gpgsign", "false"), ("core.hooksPath", str(hooks))):
            run_git(self.repository, "config", key, value)
        run_git(self.repository, "remote", "add", "origin", str(self.origin))
        run_git(self.repository, "add", "-A")
        run_git(self.repository, "commit", "-q", "-m", "first")
        run_git(self.repository, "push", "-q", "origin", "master")
        self.saved = projects.ROOT, projects.COMMITS
        projects.ROOT = str(self.engine)
        projects.COMMITS = str(top / "release-commits.json")

    def tearDown(self):
        projects.ROOT, projects.COMMITS = self.saved
        self.tmp.cleanup()

    def test_an_engine_in_a_folder_of_its_repository_can_take_the_release(self):
        self.assertEqual(projects.check_project(str(self.engine), "9.0.0"), [])
        self.assertEqual(projects.engine_repository(), ("repository", os.path.realpath(self.repository)))

    def test_an_engine_no_repository_tracks_is_refused(self):
        alone = Path(self.tmp.name) / "alone"
        alone.mkdir()
        (alone / "Cargo.toml").write_text("")
        problems = projects.check_project(str(alone), "9.0.0")
        self.assertEqual(len(problems), 1)
        self.assertIn("is in no git repository which tracks it", problems[0])
        # A repository far above the engine, which does not track it, is never the one the release commits.
        untracked = self.repository / "elsewhere"
        untracked.mkdir()
        (untracked / "Cargo.toml").write_text("")
        self.assertIn("is in no git repository which tracks it", projects.check_project(str(untracked), "9.0.0")[0])

    def test_the_release_commits_and_branches_the_whole_repository(self):
        (self.engine / "Cargo.toml").write_text('[workspace]\nmembers = []\n\n[workspace.package]\nversion = "9.0.0"\n')
        (self.panel / "package.json").write_text('{"version": "9.0.0"}\n')
        projects.commit("9.0.0")
        committed = run_git(self.repository, "show", "--name-only", "--format=%s", "HEAD").splitlines()
        self.assertEqual(committed[0], "Release 9.0.0")
        self.assertIn("engine/Cargo.toml", committed)
        self.assertIn("panel/package.json", committed, "the admin panel of the repository is committed with the engine")
        head = run_git(self.repository, "rev-parse", "HEAD")
        self.assertEqual(run_git(self.origin, "rev-parse", "master"), head, "master pushed to origin")
        self.assertEqual(json.loads(Path(projects.COMMITS).read_text())["commits"], {"repository": head})
        projects.branch("9.0.0")
        self.assertEqual(run_git(self.origin, "rev-parse", "refs/heads/9.0.0"), head)
        self.assertEqual(run_git(self.repository, "rev-parse", "--abbrev-ref", "HEAD"), "master")

    def test_a_commit_kept_under_the_name_of_the_engine_is_branched(self):
        head = run_git(self.repository, "rev-parse", "HEAD")
        Path(projects.COMMITS).write_text(json.dumps({"version": "9.0.0", "commits": {"engine": head}}))
        projects.branch("9.0.0")
        self.assertEqual(run_git(self.origin, "rev-parse", "refs/heads/9.0.0"), head)


class PublishedTests(unittest.TestCase):
    """Whether npm has a number : every package is asked at once, and one npm which does not answer refuses it."""

    def setUp(self):
        patched = mock.patch.object(projects, "_PUBLISHED", {})
        patched.start()
        self.addCleanup(patched.stop)
        self.asked = []

    def answer(self, answers):
        def run(command, **_):
            package = command[2]
            self.asked.append(package)
            code, out, err = answers.get(package, (1, "", "npm error code E404"))
            return subprocess.CompletedProcess(command, code, out, err)

        return mock.patch.object(projects.subprocess, "run", run)

    def test_the_packages_which_have_the_number_in_their_order(self):
        first, last = projects.NPM_PACKAGES[0], projects.NPM_PACKAGES[-1]
        has = (0, json.dumps({"created": "2026", "9.1.0": "2026"}), "")
        with self.answer({last: has, first: has, projects.NPM_PACKAGES[1]: (0, "{}", "")}):
            self.assertEqual(projects.published("9.1.0"), [first, last])
            self.assertEqual(projects.published("9.1.0"), [first, last])
        self.assertEqual(sorted(self.asked), sorted(projects.NPM_PACKAGES), "each is asked once")

    def test_npm_which_does_not_answer_refuses_the_release(self):
        with self.answer({projects.NPM_PACKAGES[2]: (1, "", "npm error network timeout")}):
            with self.assertRaisesRegex(projects.Refused, "network timeout"):
                projects.published("9.1.0")


if __name__ == "__main__":
    unittest.main()
