"""`g` on a real engine : the engine of a project folder (AM_TEST_G_PROJECT, an api_maker folder), inside this process
as an app runs it (AM_ENGINE_LIBRARY the library of the engine). A table of its own is made and dropped :
public.am_g_live_python.

    AM_TEST_G_PROJECT=/path/to/api_maker AM_ENGINE_LIBRARY=/path/to/libam_engine.so python -m unittest tests.test_g_live
"""

from __future__ import annotations

import asyncio
import dataclasses
import datetime
import os
import unittest

from api_maker_client import am
from api_maker_client.g import Errors, acreate_g, create_g

PROJECT = os.environ.get("AM_TEST_G_PROJECT")
TABLE = "public.am_g_live_python"


@dataclasses.dataclass
class Item:
    id: int
    name: str
    qty: int


@unittest.skipUnless(PROJECT, "AM_TEST_G_PROJECT names no api_maker folder")
class Live(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.g = create_g(project=os.path.abspath(PROJECT), engine="local")
        cls.sql("drop table if exists public.am_g_live_python")
        cls.sql(
            "create table public.am_g_live_python (id bigint generated always as identity primary key, name text not null,"
            " qty integer not null default 0, data jsonb, made_at timestamptz not null default now())"
        )

    @classmethod
    def tearDownClass(cls):
        cls.sql("drop table if exists public.am_g_live_python")
        cls.g.close()

    @classmethod
    def sql(cls, text, values=()):
        return cls.g.sys.system.execute_query("supabase", {"text": text, "values": list(values)}, database="postgres")

    def test_1_rows_are_written_read_changed_and_removed(self):
        db = self.g.sys.db.gen
        # The rows of one save have the same columns : the generated API of PostgreSQL writes them in one statement.
        saved = db.save_single_or_multiple_gen("supabase", "postgres", TABLE, [{"name": "pen", "qty": 2, "data": {"at": "desk"}}, {"name": "ink", "qty": 5, "data": None}])
        self.assertEqual([row.name for row in saved.rows], ["pen", "ink"])
        pen = saved.row
        self.assertRegex(pen.made_at, r"^\d{4}-\d\d-\d\dT", "a date is its text in plain JSON")
        rows = db.get_all_gen("supabase", "postgres", TABLE, find={"qty": {"$gte": 2}}, sort="name", select="id,name,qty")
        self.assertEqual(am.to(Item, rows), [Item(rows[0].id, "ink", 5), Item(pen.id, "pen", 2)])
        found = db.get_by_id_gen("supabase", "postgres", TABLE, pen.id, primary_key="id")
        self.assertEqual(found.data, {"at": "desk"})
        db.update_by_id_gen("supabase", "postgres", TABLE, pen.id, update_data={"qty": 3}, primary_key="id")
        self.assertEqual(db.get_by_id_gen("supabase", "postgres", TABLE, pen.id, primary_key="id").qty, 3)
        self.assertEqual(db.count_gen("supabase", "postgres", TABLE, find={"qty": {"$lt": 5}}), 1)
        whole = db.full.get_all_gen("supabase", "postgres", TABLE, limit=1)
        self.assertTrue(whole.success)
        db.remove_by_id_gen("supabase", "postgres", TABLE, pen.id, primary_key="id")
        self.assertEqual([row.name for row in db.get_all_gen("supabase", "postgres", TABLE)], ["ink"])

    def test_2_errors_are_raised(self):
        with self.assertRaises(Errors) as raised:
            self.g.sys.db.get_all("supabase", "postgres", TABLE)
        self.assertEqual(raised.exception.code, 400)
        self.assertIn("Schema is not defined", raised.exception.message)
        with self.assertRaises(Errors) as raised:
            self.g.sys.db.gen.get_all_gen("supabase", "postgres", "public.am_g_nothing")
        self.assertIn("does not exist", raised.exception.message)

    def test_3_thousands_of_rows_stream_in_a_function_and_in_a_coroutine(self):
        self.sql("truncate public.am_g_live_python")
        self.sql("insert into public.am_g_live_python (name, qty) select 'row ' || n, n from generate_series(1, 2500) n")
        seen = []
        self.g.sys.db.gen.query_by_stream_gen({"instance": "supabase", "database": "postgres", "collection": TABLE, "sort": "qty"}, lambda row: seen.append(row.qty))
        self.assertEqual(seen, list(range(1, 2501)))

        async def run():
            async with await acreate_g(project=os.path.abspath(PROJECT), engine="local") as g:
                count = 0

                async def each(row):
                    nonlocal count
                    count += 1

                await g.sys.db.gen.get_all_by_stream_gen({"instance": "supabase", "database": "postgres", "collection": TABLE}, each)
                counts = await asyncio.gather(*(g.sys.db.gen.count_gen("supabase", "postgres", TABLE) for _ in range(10)))
                return count, counts

        count, counts = asyncio.run(run())
        self.assertEqual(count, 2500)
        self.assertEqual(set(counts), {2500})

    def test_4_system_calls_and_the_cache(self):
        rows = self.sql("select $1::int + 1 as n", [41])
        self.assertEqual(rows[0].n, 42)
        sealed = self.g.sys.system.encrypt({"secret": "pen", "when": datetime.datetime(1970, 1, 1, tzinfo=datetime.timezone.utc)})
        self.assertEqual(self.g.sys.system.decrypt(sealed), {"secret": "pen", "when": "1970-01-01T00:00:00.000Z"})
        lock = self.g.sys.system.get_lock("am-g-live-python", ttl_seconds=30)
        self.assertTrue(lock.token)
        self.assertTrue(self.g.sys.system.release_lock(lock))
        self.g.sys.cache.set_key("am-g-live-python", "kept", 60)
        self.assertEqual(self.g.sys.cache.get_key("am-g-live-python"), "kept")
        self.assertTrue(self.g.sys.cache.remove_key("am-g-live-python"))
        self.assertIsNone(self.g.sys.cache.get_key("am-g-live-python"))
        self.assertEqual(self.g.engine()["attached"], True)


if __name__ == "__main__":
    unittest.main()
