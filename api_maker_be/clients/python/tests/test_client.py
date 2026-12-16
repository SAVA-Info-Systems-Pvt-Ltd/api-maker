"""The client : supabase-py's, the engine attached for a local URL through the program AM_ENGINE_PATH names,
API_MAKER=off and remote mode start nothing.

    python -m unittest discover -s tests
"""

import os
import stat
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import supabase

import api_maker_client
from api_maker_client.engine import attach, engine_command, project_folder

KEY = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJpc3MiOiJzdXBhYmFzZS1kZW1vIiwicm9sZSI6ImFub24iLCJleHAiOjE5ODM4MTI5OTZ9.CRXP1A7WOeoJeXxjNni43kdQwgnWNReilDMblYTn_I0"


class Client(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix="am-python-"))
        (self.root / "api_maker").mkdir()
        (self.root / "api_maker" / "config.toml").write_text('[project]\nname = "demo"\n')
        self.program = self.root / "api_maker_be"
        self.program.write_text(
            "#!/bin/sh\n"
            f'echo "$*" > "{self.root}/called"\n'
            "echo 'Starting…'\n"
            'echo \'{"pid": 7, "api": "http://127.0.0.1:54999", "panel": "http://127.0.0.1:54998", "keys": {}}\'\n'
        )
        self.program.chmod(self.program.stat().st_mode | stat.S_IEXEC)
        self.cwd = os.getcwd()
        os.chdir(self.root)

    def tearDown(self):
        os.chdir(self.cwd)

    def called(self):
        return (self.root / "called").read_text().strip()

    def test_the_client_is_supabase_py(self):
        for name in ("Client", "AsyncClient", "ClientOptions"):
            self.assertIs(getattr(api_maker_client, name), getattr(supabase, name))

    def test_a_local_url_attaches_the_engine_of_the_folder(self):
        with mock.patch.dict(os.environ, {"AM_ENGINE_PATH": str(self.program)}):
            client = api_maker_client.create_client("http://127.0.0.1:54321", KEY)
            self.assertEqual(str(client.supabase_url).rstrip("/"), "http://127.0.0.1:54999")
            self.assertEqual(self.called(), f"project attach --json --dir={self.root.resolve() / 'api_maker'}")
            self.assertEqual(attach(self.root / "api_maker")["pid"], 7)

    def test_off_and_remote_start_nothing(self):
        with mock.patch.dict(os.environ, {"AM_ENGINE_PATH": str(self.program), "API_MAKER": "off"}):
            client = api_maker_client.create_client("http://127.0.0.1:54321", KEY)
            self.assertEqual(str(client.supabase_url).rstrip("/"), "http://127.0.0.1:54321")
        with mock.patch.dict(os.environ, {"AM_ENGINE_PATH": str(self.program)}):
            remote = api_maker_client.create_client("https://api.example.com", KEY, api_maker={"engine": "remote"})
            self.assertEqual(str(remote.supabase_url).rstrip("/"), "https://api.example.com")
            elsewhere = api_maker_client.create_client("https://api.example.com", KEY)
            self.assertEqual(str(elsewhere.supabase_url).rstrip("/"), "https://api.example.com")
        self.assertFalse((self.root / "called").exists())

    def test_the_folder_and_the_program_are_found(self):
        self.assertEqual(project_folder(), (self.root / "api_maker").resolve())
        self.assertIsNone(project_folder("missing"))
        self.assertEqual(engine_command({"AM_ENGINE_PATH": "/x/api_maker_be"}), ["/x/api_maker_be", "project"])

    def test_no_engine_says_how_to_add_one(self):
        # No AM_ENGINE_PATH, nothing on the PATH : the person is told the engine package of names.json to install.
        from api_maker_client._names import ENGINE_PACKAGE

        empty = self.root / "empty"
        empty.mkdir()
        with mock.patch.dict(os.environ, {"PATH": str(empty)}):
            with self.assertRaises(RuntimeError) as said:
                engine_command({})
        self.assertIn("AM_ENGINE_PATH", str(said.exception))
        self.assertIn(f"npm install {ENGINE_PACKAGE}", str(said.exception))

    def test_an_engine_which_fails_says_why(self):
        self.program.write_text("#!/bin/sh\necho 'no database' >&2\nexit 2\n")
        with mock.patch.dict(os.environ, {"AM_ENGINE_PATH": str(self.program)}):
            with self.assertRaisesRegex(RuntimeError, "no database"):
                api_maker_client.create_client("http://127.0.0.1:54321", KEY)


if __name__ == "__main__":
    unittest.main()
