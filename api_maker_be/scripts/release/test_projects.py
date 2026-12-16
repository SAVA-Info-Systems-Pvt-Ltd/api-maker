"""Tests of what projects.py does for the clients : python3 -m unittest scripts/release/test_projects.py (from the root
of the repository). The release refuses clients out of step with their names, and puts every client at its number."""

from __future__ import annotations

import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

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


if __name__ == "__main__":
    unittest.main()
