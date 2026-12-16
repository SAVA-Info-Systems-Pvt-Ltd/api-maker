"""supabase-py, with API Maker as the engine.

    from api_maker_client import create_client
    supabase = create_client(os.environ["SUPABASE_URL"], os.environ["SUPABASE_ANON_KEY"])

`create_client` takes supabase-py's arguments and gives its client. The first client of a local URL attaches the
engine of ./api_maker (started when it does not run). `api_maker={"engine": "auto" | "local" | "remote" | "off",
"project": "./api_maker"}` only when the defaults do not fit ; API_MAKER=off makes it plain supabase-py.
"""

from __future__ import annotations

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

__all__ = ["create_client", "acreate_client", "attach", "engine_command", "project_folder", "engine_url"]


def _is_local(url: str) -> bool:
    try:
        host = urlparse(url).hostname or ""
    except ValueError:
        return False
    return host in ("127.0.0.1", "localhost", "::1")


def engine_url(url: str, api_maker: Optional[dict] = None) -> str:
    """The URL the client talks to : the engine of the folder's address for a local URL (it is attached, started when
    it does not run), the URL as it is otherwise."""
    options = api_maker or {}
    mode = "off" if os.environ.get("API_MAKER") == "off" else options.get("engine", "auto")
    if mode in ("off", "remote"):
        return url
    folder = project_folder(options.get("project"))
    if folder is None or (mode == "auto" and not _is_local(url)):
        return url
    return attach(folder).get("api") or url


def create_client(supabase_url: str, supabase_key: str, options: Any = None, *, api_maker: Optional[dict] = None):
    """supabase-py's create_client, the engine of the project attached first. The keys stay the caller's."""
    url = engine_url(supabase_url, api_maker)
    return _create_client(url, supabase_key, options) if options is not None else _create_client(url, supabase_key)


async def acreate_client(supabase_url: str, supabase_key: str, options: Any = None, *, api_maker: Optional[dict] = None):
    """supabase-py's acreate_client (async), the engine of the project attached first."""
    if _acreate_client is None:
        raise RuntimeError("This supabase-py has no acreate_client")
    url = engine_url(supabase_url, api_maker)
    return await (_acreate_client(url, supabase_key, options) if options is not None else _acreate_client(url, supabase_key))
