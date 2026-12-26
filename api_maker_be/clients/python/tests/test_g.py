"""`g` : what a call sends and gives (plain JSON, rows read by their keys, `Errors`), streams in a function and in a
coroutine, the connection kept, how the engine is found, and that `api_maker_client.am` is the runner's library. A fake
engine answers here ; tests/test_g_live.py runs the same calls on a real one.

    python -m unittest tests.test_g
"""

from __future__ import annotations

import asyncio
import dataclasses
import datetime
import decimal
import json
import os
import shutil
import socket
import stat
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from api_maker_client import am
from api_maker_client.g import AsyncG, Errors, G, acreate_g, create_g

CLIENTS = Path(__file__).resolve().parents[2]
ROOT = CLIENTS.parent
NONE = {"SUPABASE_URL": None, "SUPABASE_SECRET_KEY": None, "SUPABASE_SERVICE_ROLE_KEY": None, "API_MAKER": None}


class Fake:
    """A fake engine : `answer(call, args)` gives a dict (sent as JSON), a list of texts (the lines of a stream) or a
    `(status, text)` pair."""

    def __init__(self, answer, drop=False):
        self.asked = []
        self.peers = []
        fake = self

        class Handler(BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, *args):
                pass

            def do_POST(self):
                length = int(self.headers.get("content-length") or 0)
                body = self.rfile.read(length) if length else b""
                call = self.path.replace("/am/v1/sys/", "")
                args = json.loads(body) if body else []
                fake.asked.append({"call": call, "args": args, "headers": dict(self.headers), "path": self.path})
                fake.peers.append(self.client_address)
                said = answer(call, args)
                if isinstance(said, list):
                    self.send_response(200)
                    self.send_header("content-type", "application/x-ndjson; charset=utf-8")
                    self.send_header("transfer-encoding", "chunked")
                    self.end_headers()
                    try:
                        for line in said:
                            data = (line + "\n").encode()
                            self.wfile.write(f"{len(data):x}\r\n".encode() + data + b"\r\n")
                            self.wfile.flush()
                            time.sleep(0.002)
                        self.wfile.write(b"0\r\n\r\n")
                    except (BrokenPipeError, ConnectionResetError):
                        self.close_connection = True
                    return
                if isinstance(said, tuple):
                    status, text = said
                    data = text.encode()
                    self.send_response(status)
                    self.send_header("content-type", "text/html")
                else:
                    data = json.dumps(said).encode()
                    status = 200 if said.get("ok") else (said.get("errors") or [{}])[0].get("code", 500)
                    self.send_response(status)
                    self.send_header("content-type", "application/json")
                self.send_header("content-length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)
                # An engine which lets kept connections go without saying so.
                if drop:
                    self.close_connection = True

        held = self.held = []

        class Server(ThreadingHTTPServer):
            daemon_threads = True

            def get_request(self):
                request = super().get_request()
                held.append(request[0])
                return request

        self.server = Server(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.server.server_address[1]}"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def stop(self):
        """Stops, as an engine which stops : the connections it holds go too."""
        self.server.shutdown()
        self.server.server_close()
        for connection in self.held:
            try:
                connection.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            connection.close()


def remote(fake, **more):
    return create_g(fake.url, "sb_secret_test", env=NONE, **more)


@dataclasses.dataclass
class Product:
    name: str
    price: float = 0


class Calls(unittest.TestCase):
    def setUp(self):
        self.fakes = []

    def tearDown(self):
        for fake in self.fakes:
            fake.stop()

    def fake(self, answer):
        made = Fake(answer)
        self.fakes.append(made)
        return made

    def test_nothing_is_reached_before_the_first_call_which_posts_its_arguments(self):
        fake = self.fake(lambda call, args: {"ok": True, "value": [{"id": 1, "name": "pen", "price": 2}]})
        g = remote(fake)
        self.assertIsInstance(g, G)
        self.assertEqual(fake.asked, [])
        rows = g.sys.db.gen.get_all_gen("supabase", "postgres", "public.products", limit=2, sort="-id")
        self.assertEqual(rows[0].name, "pen", "a row is read by its keys")
        self.assertEqual(rows[0]["price"], 2)
        asked = fake.asked[0]
        self.assertEqual(asked["path"], "/am/v1/sys/db.gen.getAllGen")
        self.assertEqual(asked["args"], [{"instance": "supabase", "database": "postgres", "collection": "public.products", "queryParams": {"limit": 2, "sort": "-id"}}])
        self.assertEqual(asked["headers"]["apikey"], "sb_secret_test")
        self.assertNotIn("x-am-values", asked["headers"], "plain JSON, the values of Python")
        self.assertNotIn("authorization", asked["headers"])
        self.assertEqual(am.to(Product, rows), [Product("pen", 2)])
        self.assertEqual(g.engine(), {"api": fake.url, "attached": False, "in_process": False})

    def test_values_go_as_the_runner_of_python_writes_them(self):
        fake = self.fake(lambda call, args: {"ok": True, "value": args})
        g = remote(fake)
        sent = {
            "at": datetime.datetime(2026, 12, 17, 10, 30, tzinfo=datetime.timezone.utc),
            "naive": datetime.datetime(2026, 1, 2, 3, 4, 5),
            "day": datetime.date(2026, 12, 17),
            "bytes": b"hi",
            "price": decimal.Decimal("2.50"),
            "product": Product("ink", 5),
            "nan": float("nan"),
            "items": (1, 2),
        }
        echoed = g.sys.call("system.hash", sent)
        self.assertEqual(
            echoed[0],
            {
                "at": "2026-12-17T10:30:00.000Z",
                "naive": "2026-01-02T03:04:05.000Z",
                "day": "2026-12-17",
                "bytes": "aGk=",
                "price": 2.5,
                "product": {"name": "ink", "price": 5},
                "nan": None,
                "items": [1, 2],
            },
        )
        # A whole answer is asked for by a last argument of its own, as the runners of every typed language ask.
        g.sys.db.gen.full.count_gen("supabase", "postgres", "public.products")
        self.assertEqual(fake.asked[-1]["args"][-1], {"$full": True})

    def test_the_answers_have_the_types_of_the_calls(self):
        answers = {
            "db.gen.countGen": 7,
            "db.gen.saveSingleOrMultipleGen": [{"id": 1}, {"id": 2}],
            "cache.getKey": None,
            "system.getLock": {"token": "t-1", "name": "orders"},
        }
        fake = self.fake(lambda call, args: {"ok": True, "value": answers[call]})
        g = remote(fake)
        self.assertEqual(g.sys.db.gen.count_gen("supabase", "postgres", "public.products"), 7)
        saved = g.sys.db.gen.save_single_or_multiple_gen("supabase", "postgres", "public.products", [{"name": "a"}, {"name": "b"}])
        self.assertEqual([row.id for row in saved.rows], [1, 2])
        self.assertIsNone(g.sys.cache.get_key("nothing"))
        lock = g.sys.system.get_lock("orders")
        self.assertEqual(lock.token, "t-1")

    def test_a_call_which_fails_raises_its_errors(self):
        def answer(call, args):
            if call == "db.getAll":
                return {"ok": False, "errors": [{"code": 400, "message": "Schema is not defined for this collection 'x'."}]}
            return (404, "<html>Not Found</html>")

        g = remote(self.fake(answer))
        with self.assertRaises(Errors) as raised:
            g.sys.db.get_all("supabase", "postgres", "x")
        self.assertEqual(raised.exception.code, 400)
        self.assertIn("Schema is not defined", raised.exception.errors[0].message)
        with self.assertRaises(Errors) as raised:
            g.sys.cache.get_key("k")
        self.assertEqual(raised.exception.code, 404)
        self.assertIn("it needs API Maker 4.7 or newer", raised.exception.message)

    def test_an_engine_which_does_not_answer_is_an_error(self):
        fake = self.fake(lambda call, args: {"ok": True})
        fake.stop()
        self.fakes.remove(fake)
        with self.assertRaises(Errors) as raised:
            remote(fake).sys.cache.get_key("k")
        self.assertEqual(raised.exception.code, 503)
        self.assertIn("did not answer", raised.exception.message)

    def test_the_connection_is_kept_and_opened_again_when_the_engine_closed_it(self):
        fake = self.fake(lambda call, args: {"ok": True, "value": 1})
        g = remote(fake)
        for _ in range(5):
            g.sys.cache.get_key("k")
        self.assertEqual(len(set(fake.peers)), 1, "one connection for the calls of a thread")
        dropping = Fake(lambda call, args: {"ok": True, "value": "v"}, drop=True)
        self.fakes.append(dropping)
        g = remote(dropping)
        for _ in range(4):
            self.assertEqual(g.sys.cache.get_key("k"), "v")
        self.assertEqual(len(set(dropping.peers)), 4, "each call on a connection opened again")


class Streams(unittest.TestCase):
    """The answer of a stream is chosen by the `case` of its query."""

    CASES = {
        "rows": [json.dumps({"rows": [{"id": 1}, {"id": 2}]}), json.dumps({"to": 3, "rows": [{"id": 3}]}), json.dumps({"done": {"ok": True, "value": None}})],
        "refused": {"ok": False, "errors": [{"code": 404, "message": "No table"}]},
        "broke": [json.dumps({"rows": [{"id": 1}]}), json.dumps({"done": {"ok": False, "errors": [{"code": 500, "message": "The connection broke"}]}})],
        "many": [json.dumps({"rows": [{"id": index}]}) for index in range(100)] + [json.dumps({"done": {"ok": True}})],
        "cut": [json.dumps({"rows": [{"id": 1}]})],
    }

    def setUp(self):
        self.fake = Fake(lambda call, args: self.CASES[args[0]["case"]])
        self.g = create_g(self.fake.url, "k", env=NONE)

    def tearDown(self):
        self.fake.stop()

    def test_the_rows_reach_the_function_one_by_one(self):
        seen = []
        self.g.sys.db.gen.query_by_stream_gen({"case": "rows", "find": {"id": {"$gt": 0}}}, lambda row: seen.append(row.id))
        self.assertEqual(seen, [1, 2, 3])
        self.assertEqual(self.fake.asked[0]["path"], "/am/v1/sys/db.gen.queryByStreamGen")
        self.assertEqual(self.fake.asked[0]["args"], [{"case": "rows", "find": {"id": {"$gt": 0}}}], "the function stays here")

    def test_a_stream_which_fails_raises_its_errors(self):
        with self.assertRaises(Errors) as raised:
            self.g.sys.db.get_all_by_stream({"case": "refused"}, lambda row: None)
        self.assertEqual(raised.exception.message, "No table")
        seen = []
        with self.assertRaises(Errors) as raised:
            self.g.sys.db.query_by_stream({"case": "broke"}, lambda row: seen.append(row.id))
        self.assertEqual(raised.exception.message, "The connection broke")
        self.assertEqual(seen, [1])
        with self.assertRaises(Errors) as raised:
            self.g.sys.db.get_all_by_stream({"case": "cut"}, lambda row: None)
        self.assertIn("stopped before the end of the rows", raised.exception.message)
        with self.assertRaises(Errors) as raised:
            self.g.sys.db.get_all_by_stream({"case": "rows"}, None)
        self.assertIn("takes a query and a function", raised.exception.message)

    def test_what_the_function_raises_ends_the_call_and_the_next_call_works(self):
        taken = []

        def each(row):
            taken.append(row.id)
            if row.id == 2:
                raise ValueError("enough")

        with self.assertRaises(ValueError):
            self.g.sys.db.gen.get_all_by_stream_gen({"case": "many"}, each)
        self.assertEqual(taken, [0, 1, 2])
        seen = []
        self.g.sys.db.gen.query_by_stream_gen({"case": "rows"}, lambda row: seen.append(row.id))
        self.assertEqual(seen, [1, 2, 3])

    def test_a_coroutine_takes_the_rows_and_awaits_its_calls(self):
        async def run():
            g = await acreate_g(self.fake.url, "k", env=NONE)
            self.assertIsInstance(g, AsyncG)
            seen = []

            async def each(row):
                await asyncio.sleep(0.001)
                seen.append(row.id)

            await g.sys.db.gen.query_by_stream_gen({"case": "rows"}, each)
            plain = []
            await g.sys.db.gen.query_by_stream_gen({"case": "rows"}, lambda row: plain.append(row.id))
            with self.assertRaises(Errors):
                await g.sys.db.query_by_stream({"case": "broke"}, lambda row: None)
            return seen, plain, await g.engine()

        seen, plain, engine = asyncio.run(run())
        self.assertEqual(seen, [1, 2, 3])
        self.assertEqual(plain, [1, 2, 3])
        self.assertEqual(engine, {"api": self.fake.url, "attached": False, "in_process": False})

    def test_a_function_of_create_g_may_not_be_a_coroutine(self):
        async def each(row):
            pass

        with self.assertRaises(TypeError):
            self.g.sys.db.gen.query_by_stream_gen({"case": "rows"}, each)


class Engine(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix="am-g-python-"))
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.fakes = []

    def tearDown(self):
        for fake in self.fakes:
            fake.stop()

    def fake(self, value):
        made = Fake(lambda call, args: {"ok": True, "value": value})
        self.fakes.append(made)
        return made

    def app(self):
        """An app with an api_maker folder."""
        folder = self.root / "app"
        (folder / "api_maker").mkdir(parents=True, exist_ok=True)
        (folder / "api_maker" / "config.toml").write_text('[project]\nname = "demo"\n')
        return folder

    def test_the_engine_of_the_folder_runs_in_this_process_without_its_library_the_call_says_where_it_looks(self):
        folder = self.app()
        nowhere = str(self.root / "nowhere" / "libam_engine.so")
        g = create_g(cwd=str(folder), env={**NONE, "AM_ENGINE_LIBRARY": nowhere})
        with self.assertRaises(Errors) as raised:
            g.sys.cache.get_key("k")
        self.assertEqual(raised.exception.errors[0]["code"], 503)
        self.assertIn("nowhere", raised.exception.message)
        local = create_g(cwd=str(folder), env={**NONE, "AM_ENGINE_LIBRARY": nowhere, "SUPABASE_URL": "http://localhost:54321", "SUPABASE_SECRET_KEY": "k"})
        with self.assertRaises(Errors) as raised:
            local.sys.cache.get_key("k")
        self.assertIn("AM_ENGINE_LIBRARY", raised.exception.message, "a local URL is the folder's too")

    def test_a_url_of_another_machine_and_remote_mode_go_over_http_with_the_secret_key(self):
        fake = self.fake("2")
        folder = self.app()
        nowhere = str(self.root / "nowhere" / "libam_engine.so")
        env = {**NONE, "AM_ENGINE_LIBRARY": nowhere, "SUPABASE_URL": "http://localhost:54321", "SUPABASE_SECRET_KEY": "sb_secret_env"}
        remote = create_g(fake.url, cwd=str(folder), env=env, engine="remote")
        self.assertEqual(remote.sys.cache.get_key("k"), "2")
        self.assertEqual(fake.asked[-1]["headers"]["apikey"], "sb_secret_env")
        self.assertEqual(remote.engine(), {"api": fake.url, "attached": False, "in_process": False})
        create_g(cwd=str(self.root), env={**NONE, "SUPABASE_URL": fake.url, "SUPABASE_SERVICE_ROLE_KEY": "eyJ.role"}).sys.cache.get_key("k")
        self.assertEqual(fake.asked[-1]["headers"]["apikey"], "eyJ.role", "no folder : the URL, with the legacy key")

    def test_no_engine_no_key_or_api_maker_off_say_what_to_do(self):
        empty = str(self.root)
        cases = [
            (create_g(cwd=empty, env=NONE), "No engine for g"),
            (create_g(cwd=empty, env=NONE, engine="local"), "No api_maker folder"),
            (create_g("https://api.example.com", env=NONE), "No secret key"),
            (create_g("http://127.0.0.1:9", "k", env={**NONE, "API_MAKER": "off"}), "API_MAKER=off"),
        ]
        for g, said in cases:
            with self.assertRaises(Errors) as raised:
                g.sys.cache.get_key("k")
            self.assertIn(said, raised.exception.message)
        with self.assertRaises(ValueError):
            create_g(engine="cloud")


class Library(unittest.TestCase):
    def test_the_library_of_g_makes_the_calls_of_the_runner_and_is_in_step(self):
        done = subprocess.run([sys.executable, str(CLIENTS / "g_library.py"), "check"], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        for name in ["__init__.py", "base.py", "typed.py", "sync.py", "sync.pyi"]:
            self.assertTrue((Path(am.__file__).parent / name).is_file(), name)

    def test_g_has_the_parts_and_calls_of_the_code_of_api_maker(self):
        g = create_g("http://127.0.0.1:9", "k", env=NONE)
        self.assertIsInstance(g.sys, am.Sys)
        for part, call in [("db", "get_all"), ("db", "master_save"), ("system", "execute_query"), ("system", "emit_event_ws"), ("cache", "set_key")]:
            self.assertTrue(callable(getattr(getattr(g.sys, part), call)), f"{part}.{call}")
        self.assertTrue(callable(g.sys.db.gen.get_all_gen))
        self.assertTrue(callable(g.sys.db.full.get_all))
        with self.assertRaises(AttributeError) as raised:
            g.sys.db.get_everything
        self.assertIn("Its methods are", str(raised.exception))


if __name__ == "__main__":
    unittest.main()
