"""The engine of the app's project folder inside the process (`api_maker_client.library`) : what crosses to the library,
where the library is found, and, on a real project, supabase-py (its requests and Realtime), and g through it, with no
socket opened at all.

    python -m unittest tests.test_library
    AM_TEST_LIBRARY_PROJECT=/path/to/api_maker AM_ENGINE_LIBRARY=/path/to/libam_engine.so python -m unittest tests.test_library

The live tests need a project whose migrations made public.notes (id, text, created_at ; readable by anyone ; in the
publication of Realtime), as crates/am-library/tests/live.rs says, and supabase-py for its part.
"""

from __future__ import annotations

import asyncio
import os
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import textwrap
import time
import unittest
from pathlib import Path
from unittest import mock

from api_maker_client import library
from api_maker_client.library import LIBRARY_FILE, library_path, read_answer, write_head

PROJECT = os.environ.get("AM_TEST_LIBRARY_PROJECT")
LIVE = bool(PROJECT and os.environ.get("AM_ENGINE_LIBRARY"))

try:
    import supabase  # noqa: F401
    import supabase.lib.client_options  # noqa: F401 : the real supabase-py, not a stand-in

    SUPABASE_PY = True
except ImportError:
    SUPABASE_PY = False


class Wire(unittest.TestCase):
    def test_the_head_of_a_request_is_written_as_the_library_reads_it(self):
        head = write_head("POST", "/rest/v1/notes?select=*", [("apikey", "k"), ("content-type", "application/json")])
        self.assertEqual(struct.unpack_from("<I", head, 0), (4,))
        self.assertEqual(head[4:8], b"POST")
        self.assertEqual(struct.unpack_from("<I", head, 8), (23,))
        self.assertEqual(head[12:35], b"/rest/v1/notes?select=*")
        self.assertEqual(struct.unpack_from("<I", head, 35), (2,))
        self.assertEqual(len(head), 39 + 4 + 6 + 4 + 1 + 4 + 12 + 4 + 16)
        self.assertEqual(struct.unpack_from("<I", write_head("GET", "/x?é", []), 7), (5,), "lengths are of the bytes of UTF-8")

    def test_an_answer_is_read_as_the_library_writes_it(self):
        name, value = b"content-type", b"application/json"
        whole = struct.pack("<HHI", 201, 0, 1) + struct.pack("<I", len(name)) + name + struct.pack("<I", len(value)) + value + b"[1]"
        answer = read_answer(whole)
        self.assertEqual((answer.status, answer.stream, answer.body), (201, None, b"[1]"))
        self.assertEqual(answer.header("Content-Type"), "application/json")
        self.assertEqual(answer.json(), [1])
        streamed = read_answer(struct.pack("<HHIQ", 200, library.STREAMED, 0, 42))
        self.assertEqual((streamed.status, streamed.stream, streamed.body), (200, 42, b""))


class Found(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix="am-library-")).resolve()
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)

    def test_the_library_is_the_one_named_else_next_to_the_program_else_in_the_engine_package(self):
        (self.root / "bin").mkdir()
        (self.root / "bin" / LIBRARY_FILE).write_bytes(b"")
        self.assertEqual(library_path({"AM_ENGINE_LIBRARY": str(self.root / "bin" / LIBRARY_FILE)}), self.root / "bin" / LIBRARY_FILE)
        self.assertEqual(library_path({"AM_ENGINE_PATH": str(self.root / "bin" / "api_maker_be"), "PATH": ""}, str(self.root)), self.root / "bin" / LIBRARY_FILE)
        package = self.root / "app" / "node_modules" / Path(*f"{library.ENGINE_PACKAGE}-{library._platform_key()}".split("/"))
        package.mkdir(parents=True)
        (package / LIBRARY_FILE).write_bytes(b"")
        (self.root / "app" / "src").mkdir()
        self.assertEqual(library_path({"PATH": ""}, str(self.root / "app" / "src")), package / LIBRARY_FILE, "looked for from the folder up")

    def test_a_library_which_is_not_there_says_what_to_install(self):
        with self.assertRaisesRegex(RuntimeError, "is not there"):
            library_path({"AM_ENGINE_LIBRARY": str(self.root / "none")})
        with self.assertRaises(RuntimeError) as said:
            library_path({"PATH": ""}, str(self.root))
        self.assertIn(f"npm install {library.ENGINE_PACKAGE}", str(said.exception))
        self.assertIn("AM_ENGINE_LIBRARY", str(said.exception))


class Connections:
    """Counts the sockets the process connects while it is open : the engine of the folder takes none."""

    def __enter__(self) -> list:
        self.opened: list = []
        opened = self.opened
        self._connect = socket.socket.connect
        self._connect_ex = socket.socket.connect_ex
        connect, connect_ex = self._connect, self._connect_ex

        def counted(self, address):
            opened.append(address)
            return connect(self, address)

        def counted_ex(self, address):
            opened.append(address)
            return connect_ex(self, address)

        socket.socket.connect = counted
        socket.socket.connect_ex = counted_ex
        self._create_connection = asyncio.BaseEventLoop.create_connection

        async def create_connection(loop, *args, **kwargs):
            opened.append(("asyncio", args, kwargs))
            return await self._create_connection(loop, *args, **kwargs)

        asyncio.BaseEventLoop.create_connection = create_connection
        return opened

    def __exit__(self, *_):
        socket.socket.connect = self._connect
        socket.socket.connect_ex = self._connect_ex
        asyncio.BaseEventLoop.create_connection = self._create_connection


@unittest.skipUnless(LIVE, "AM_TEST_LIBRARY_PROJECT and AM_ENGINE_LIBRARY name no project and library")
class Live(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.folder = Path(PROJECT).resolve()
        cls.engine = library.engine_of(cls.folder)
        cls.assertTrue(cls, cls.engine.wait())
        cls.keys = cls.engine.describe()["keys"]

    def test_one_engine_for_a_folder_opened_the_same_way(self):
        self.assertIs(library.engine_of(self.folder), self.engine)
        with self.assertRaisesRegex(RuntimeError, "the same way"):
            library.engine_of(self.folder, listen=True)

    def test_requests_and_calls_reach_the_engine_and_no_socket_is_opened(self):
        from api_maker_client.g import Errors, create_g

        with Connections() as opened:
            answer = self.engine.fetch("GET", "/rest/v1/notes?select=id&limit=1", [("apikey", self.keys["service_role"])])
            self.assertEqual(answer.status, 200)
            self.assertIsInstance(answer.json(), list)
            # Without a key a local project answers as anybody (anon), as a local Supabase does ; a wrong key is refused.
            self.assertEqual(self.engine.fetch("GET", "/rest/v1/notes?select=id&limit=1").status, 200)
            self.assertEqual(self.engine.fetch("GET", "/rest/v1/notes", [("apikey", "not-a-key")]).status, 401)
            g = create_g(project=str(self.folder), engine="local")
            notes = {"instance": "supabase", "database": "postgres", "collection": "public.notes"}
            rows = g.sys.db.gen.get_all_gen(notes)
            self.assertTrue(rows and hasattr(rows[0], "text"))
            seen: list = []
            g.sys.db.gen.get_all_by_stream_gen(notes, seen.append)
            self.assertEqual(len(seen), len(rows))
            with self.assertRaises(Errors):
                g.sys.db.gen.get_all_gen({**notes, "collection": "public.no_such_table"})
            self.assertEqual(g.engine(), {"api": None, "attached": True, "in_process": True})
        self.assertEqual(opened, [], "no socket was opened : nothing went over the network")

    def test_coroutines_get_their_answers_through_the_event_loop(self):
        from api_maker_client.g import acreate_g

        async def run():
            g = await acreate_g(project=str(self.folder), engine="local")
            notes = {"instance": "supabase", "database": "postgres", "collection": "public.notes"}
            counts = await asyncio.gather(*(g.sys.db.gen.count_gen(notes) for _ in range(50)))
            self.assertEqual(len(set(counts)), 1)
            seen: list = []

            async def each(row):
                seen.append(row)

            await g.sys.db.gen.get_all_by_stream_gen(notes, each)
            self.assertEqual(len(seen), counts[0])
            answer = await self.engine.afetch("GET", "/rest/v1/notes?select=id&limit=1", [("apikey", self.keys["anon"])])
            self.assertEqual(answer.status, 200)

        with Connections() as opened:
            asyncio.run(run())
        self.assertEqual(opened, [], "no socket was opened")

    @unittest.skipUnless(SUPABASE_PY, "supabase-py is not installed")
    def test_supabase_py_reaches_the_engine_of_the_folder_in_this_process(self):
        from api_maker_client import create_client

        with Connections() as opened:
            client = create_client("http://127.0.0.1:54321", self.keys["service_role"], api_maker={"project": str(self.folder)})
            text = f"from the test {os.getpid()} {time.time()}"
            inserted = client.table("notes").insert({"text": text}).execute()
            self.assertEqual(inserted.data[0]["text"], text)
            row = inserted.data[0]["id"]
            counted = client.table("notes").select("id", count="exact").limit(1).execute()
            self.assertGreaterEqual(counted.count, 1)
            changed = client.table("notes").update({"text": f"{text} (changed)"}).eq("id", row).execute()
            self.assertEqual(changed.data[0]["text"], f"{text} (changed)")
            email = f"py-library-{os.getpid()}-{int(time.time())}@example.com"
            user = client.auth.admin.create_user({"email": email, "password": "a strong password 1", "email_confirm": True})
            self.assertEqual(user.user.email, email)
            client.auth.admin.delete_user(user.user.id)
            bucket = f"py-library-{os.getpid()}"
            client.storage.create_bucket(bucket)
            client.storage.from_(bucket).upload("a.txt", b"hello, engine", {"content-type": "text/plain"})
            self.assertEqual(client.storage.from_(bucket).download("a.txt"), b"hello, engine")
            client.storage.from_(bucket).remove(["a.txt"])
            client.storage.delete_bucket(bucket)
            client.table("notes").delete().eq("id", row).execute()
        self.assertEqual(opened, [], "no socket was opened : nothing went over the network")

    @unittest.skipUnless(SUPABASE_PY, "supabase-py is not installed")
    def test_realtime_of_supabase_py_hears_a_change_through_the_socket_of_the_engine(self):
        from api_maker_client import acreate_client

        async def run():
            client = await acreate_client("http://127.0.0.1:54321", self.keys["service_role"], api_maker={"project": str(self.folder)})
            loop = asyncio.get_running_loop()
            heard = loop.create_future()
            channel = client.channel(f"notes-{os.getpid()}")
            channel.on_postgres_changes("INSERT", schema="public", table="notes", callback=lambda payload: heard.done() or heard.set_result(payload))
            subscribed = loop.create_future()

            def told(status, error=None):
                if getattr(status, "value", str(status)) == "SUBSCRIBED" and not subscribed.done():
                    subscribed.set_result(True)

            await channel.subscribe(told)
            await asyncio.wait_for(subscribed, 30)
            payload = None
            for tries in range(40):
                await client.table("notes").insert({"text": f"py realtime {tries}"}).execute()
                try:
                    payload = await asyncio.wait_for(asyncio.shield(heard), 0.5)
                    break
                except asyncio.TimeoutError:
                    pass
            self.assertIsNotNone(payload, "the change reached the channel")
            self.assertTrue(payload["data"]["record"]["text"].startswith("py realtime "))
            await client.remove_all_channels()

        with Connections() as opened:
            asyncio.run(run())
        self.assertEqual(opened, [], "no socket was opened : Realtime's socket is the engine's")

    def test_an_app_whose_work_is_done_ends_its_engine_with_it(self):
        script = textwrap.dedent(
            f"""
            from api_maker_client.library import engine_of
            engine = engine_of({str(self.folder)!r})
            key = engine.describe()["keys"]["service_role"]
            print("answered", engine.fetch("GET", "/rest/v1/notes?select=id&limit=1", [("apikey", key)]).status)
            """
        )
        began = time.time()
        done = subprocess.run([sys.executable, "-c", script], capture_output=True, text=True, timeout=120, env=os.environ)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("answered 200", done.stdout)
        self.assertLess(time.time() - began, 60, "it ended by itself")

    @unittest.skipIf(sys.platform == "win32", "SIGTERM ends a process of Windows at once")
    def test_an_app_ended_by_sigterm_it_does_not_handle_closes_its_engine_first(self):
        import signal as signals

        script = textwrap.dedent(
            f"""
            import time
            from api_maker_client.library import engine_of
            engine = engine_of({str(self.folder)!r}, log="stderr")
            engine.wait()
            print("ready", flush=True)
            while True:
                time.sleep(1)
            """
        )
        child = subprocess.Popen([sys.executable, "-c", script], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=os.environ)
        try:
            self.assertEqual(child.stdout.readline().strip(), "ready")
            child.send_signal(signals.SIGTERM)
            _, said = child.communicate(timeout=60)
        finally:
            if child.poll() is None:
                child.kill()
        self.assertEqual(child.returncode, -signals.SIGTERM, "the signal does what it does")
        self.assertIn("Server stopped", said, "the engine stopped before the process ended")


if __name__ == "__main__":
    unittest.main()
