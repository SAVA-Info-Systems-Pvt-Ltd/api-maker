<!-- names:title -->
# api-maker-client : Python
<!-- /names:title -->

supabase-py, with API Maker as the engine. `create_client(url, key, options)` takes supabase-py's arguments and gives
supabase-py's client ; for a local URL, the engine of the app's `api_maker/` folder runs inside the app's process :
supabase-py's requests and its Realtime reach it by calls of the engine's library, never over HTTP.

<!-- names:install -->
From PyPI :

```sh
pip install api-maker-client
```
<!-- /names:install -->

```python
from api_maker_client import create_client

supabase = create_client(os.environ["SUPABASE_URL"], os.environ["SUPABASE_ANON_KEY"])
rows = supabase.table("tasks").select("id, title").eq("status", "todo").execute()
```

- `api_maker={"engine": "auto" | "local" | "remote" | "off", "project": "./api_maker", "listen": False}` : only when
  the defaults do not fit. `listen` opens the ports of the project too (its API, its admin panel) : one process of a
  machine may. `acreate_client` is the async client.
- `API_MAKER=off` : plain supabase-py against `SUPABASE_URL`. A URL of another machine is reached over HTTP.
- The library of the engine : `AM_ENGINE_LIBRARY`, else next to `AM_ENGINE_PATH` or to `api_maker_be` on the PATH, else
  the engine package of the machine in `node_modules`. One engine for a folder in a process ; it stops with the process.

## `g` : the calls of the code of API Maker

`g.sys` of a custom API, in the app : the same calls and answers, each with named arguments of Python
(`api_maker_client.am`, written from `types.ts`).

```python
from api_maker_client.g import create_g

g = create_g()     # the engine of ./api_maker, in this process : nothing is reached before the first call
notes = g.sys.db.gen.get_all_gen("supabase", "postgres", "public.notes", sort="-id", limit=10)
notes[0].text
g.sys.db.gen.query_by_stream_gen({"instance": "supabase", "database": "postgres", "collection": "public.notes"}, lambda row: ...)
g.sys.system.execute_query("supabase", {"text": "select now()"}, database="postgres")
g.sys.cache.set_key("greeting", "hello", 60)
```

- `await acreate_g()` gives the same `g` for coroutines : each call is awaited, and the function of a stream may be one.
- With a local URL or none, the engine of `./api_maker` runs in the process : each call is a call of its library, with
  no key. `create_g(url, key)` (or `SUPABASE_URL` and `SUPABASE_SECRET_KEY`) reaches an engine of another machine over
  HTTP, with the project's secret key. `g` is for a server.
- A call which fails raises `Errors` (`refused.code`, `refused.errors[0].message`), as in a custom API.
- A table made by a migration has no schema of API Maker : its calls are the ones of `g.sys.db.gen`.
- `g.close()` (or `with create_g() as g:`) closes the connections `g` keeps.

Tests : `python -m unittest discover -s tests` (`tests/test_library.py` and `tests/test_g_live.py` run on a real engine
in the process with `AM_TEST_LIBRARY_PROJECT`, `AM_TEST_G_PROJECT` and `AM_ENGINE_LIBRARY`) ; the smoke test
(`tests/test_smoke.py`) runs against a running engine
of the sample project when `API_MAKER_SMOKE_URL`, `API_MAKER_SMOKE_SECRET_KEY` and `API_MAKER_SMOKE_PUBLISHABLE_KEY`
name it.
