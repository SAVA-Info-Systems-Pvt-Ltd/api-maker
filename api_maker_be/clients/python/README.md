<!-- names:title -->
# api-maker-client : Python
<!-- /names:title -->

supabase-py, with API Maker as the engine. `create_client(url, key, options)` takes supabase-py's arguments and gives
supabase-py's client ; for a local URL, the engine of the app's `api_maker/` folder is attached first (started when it
does not run).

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

- `api_maker={"engine": "auto" | "local" | "remote" | "off", "project": "./api_maker"}` : only when the defaults do
  not fit. `acreate_client` is the async client.
- `API_MAKER=off` : plain supabase-py against `SUPABASE_URL`.
- The engine : `AM_ENGINE_PATH` (an `api_maker_be` program), else `api_maker_be` on the PATH, else `npx api-maker`.

Tests : `python -m unittest discover -s tests` ; the smoke test (`tests/test_smoke.py`) runs against a running engine
of the sample project when `API_MAKER_SMOKE_URL`, `API_MAKER_SMOKE_SECRET_KEY` and `API_MAKER_SMOKE_PUBLISHABLE_KEY`
name it.
