"""supabase-py, with API Maker as the engine.

    from api_maker_client import create_client
    supabase = create_client(os.environ["SUPABASE_URL"], os.environ["SUPABASE_ANON_KEY"])

`create_client` takes supabase-py's arguments and gives its client. For a local URL the engine of ./api_maker runs
inside this process (`api_maker_client.library`) : supabase-py's requests and Realtime's socket reach it through the
library of the engine, never over HTTP. Only a URL of another machine is HTTP. `api_maker={"engine": "auto" | "local" |
"remote" | "off", "project": "./api_maker", "listen": False}` only when the defaults do not fit ; API_MAKER=off makes it
plain supabase-py. `listen` opens the ports of the project too (its APIs for browsers, the admin panel) : one process of
a machine may.
"""

from __future__ import annotations

import dataclasses
import os
from typing import Any, Optional
from urllib.parse import urlparse

from supabase import *  # noqa: F401,F403 : the client is supabase-py's
from supabase import create_client as _create_client

from .engine import attach, engine_command, project_folder

try:
    from supabase import acreate_client as _acreate_client
except ImportError:  # an older supabase-py
    _acreate_client = None

__all__ = ["create_client", "acreate_client", "attach", "engine_command", "project_folder", "local_engine"]


def _is_local(url: str) -> bool:
    try:
        host = urlparse(url).hostname or ""
    except ValueError:
        return False
    return host in ("127.0.0.1", "localhost", "::1")


def local_engine(url: str, api_maker: Optional[dict] = None):
    """The engine of the folder in this process, when the mode and the URL say the client is its (a local URL, or
    "local") : `None` for a URL of another machine, "remote", "off", and when there is no api_maker folder."""
    options = api_maker or {}
    mode = "off" if os.environ.get("API_MAKER") == "off" else options.get("engine", "auto")
    if mode in ("off", "remote"):
        return None
    folder = project_folder(options.get("project"))
    if folder is None or (mode == "auto" and not _is_local(url)):
        return None
    from .library import engine_of

    return engine_of(folder, listen=bool(options.get("listen", False)))


def _with_http(options: Any, http: Any, kind: str) -> Any:
    """supabase-py's options with its httpx client : the options given, else new ones."""
    if options is None:
        import supabase.lib.client_options as client_options

        return getattr(client_options, kind)(httpx_client=http)
    if dataclasses.is_dataclass(options):
        return dataclasses.replace(options, httpx_client=http)
    options.httpx_client = http
    return options


def create_client(supabase_url: str, supabase_key: str, options: Any = None, *, api_maker: Optional[dict] = None):
    """supabase-py's create_client : for a local URL its requests go to the engine of the folder in this process. The
    keys stay the caller's : the engine of the project takes the same ones."""
    engine = local_engine(supabase_url, api_maker)
    if engine is None:
        return _create_client(supabase_url, supabase_key, options) if options is not None else _create_client(supabase_url, supabase_key)
    import httpx

    from .transport import EngineTransport, route_realtime

    http = httpx.Client(transport=EngineTransport(engine), timeout=None)
    route_realtime(engine, supabase_url)
    return _create_client(supabase_url, supabase_key, _with_http(options, http, "SyncClientOptions"))


async def acreate_client(supabase_url: str, supabase_key: str, options: Any = None, *, api_maker: Optional[dict] = None):
    """supabase-py's acreate_client (async) : for a local URL its requests and Realtime's socket go to the engine of
    the folder in this process."""
    if _acreate_client is None:
        raise RuntimeError("This supabase-py has no acreate_client")
    engine = local_engine(supabase_url, api_maker)
    if engine is None:
        return await (_acreate_client(supabase_url, supabase_key, options) if options is not None else _acreate_client(supabase_url, supabase_key))
    import httpx

    from .transport import AsyncEngineTransport, route_realtime

    http = httpx.AsyncClient(transport=AsyncEngineTransport(engine), timeout=None)
    route_realtime(engine, supabase_url)
    return await _acreate_client(supabase_url, supabase_key, _with_http(options, http, "AsyncClientOptions"))
