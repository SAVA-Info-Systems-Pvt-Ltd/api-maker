"""`g` in the app : `g.sys` of the code of API Maker (custom APIs, hooks, schedulers), called from the app's own
process. The same calls and the same answers as in a custom API, each with named arguments of Python.

    from api_maker_client.g import create_g

    g = create_g()
    notes = g.sys.db.gen.get_all_gen("supabase", "postgres", "public.notes", limit=10)
    notes[0].text

In a coroutine, `acreate_g` gives the same `g`, each call awaited :

    g = await acreate_g()
    notes = await g.sys.db.gen.get_all_gen("supabase", "postgres", "public.notes", limit=10)

Each call is made by the engine for the project's account, as its code makes it : it needs the project's secret key, so
`g` belongs to code which runs on a server. Nothing is reached until the first call, which finds the engine :

- with a local URL, or none, the engine of ./api_maker runs inside this process : each call is a call of the library of
  the engine (`api_maker_client.library`), never HTTP, and no key ;
- `url` and `key` (or SUPABASE_URL, and SUPABASE_SECRET_KEY or SUPABASE_SERVICE_ROLE_KEY) name an engine elsewhere,
  reached over HTTP : `POST <engine>/am/v1/sys/<call>`, the arguments as a list of JSON (clients/spec/README.md).

A call which fails raises `Errors` (`refused.errors[0].message`), as in a custom API. The library of `g` holds the calls
with their types, written from `types.ts` : `api_maker_client.am` (`clients/g_library.py` checks them).
"""

from __future__ import annotations

import asyncio
import base64
import datetime
import decimal
import enum
import http.client
import inspect
import json
import math
import os
import threading
import uuid
from typing import Any, Callable, Mapping, Optional
from urllib.parse import urlsplit

from . import am
from .am import Errors, Link, Logger, Obj
from .am import sync as _sync
from .engine import project_folder
from .library import DATA, END, Answer, Engine as _Library, engine_of as _library_engine_of

__all__ = ["AsyncG", "Errors", "G", "acreate_g", "create_g"]

#: Where the calls are made, on the engine.
PATH = "/am/v1/sys/"
#: How long a call may take : the engine gives code ten minutes.
TIMEOUT = 600.0

_decoder = json.JSONDecoder(object_hook=Obj)


def _errors(code: int, message: str) -> Errors:
    return Errors([{"code": code, "message": message}])


def _plain(value: Any, depth: int = 0) -> Any:
    """A value as plain JSON holds it : a date as its text in UTC, bytes as Base64, a
    `Decimal` as a number, a dataclass or a row of the code as its keys."""
    if depth > 200:
        raise ValueError("The value is nested too deep to be written as JSON : does it contain itself?")
    if value is None or isinstance(value, (bool, str, int)):
        return value
    if isinstance(value, float):
        return value if math.isfinite(value) else None
    if isinstance(value, Mapping):
        return {str(key): _plain(item, depth + 1) for key, item in value.items()}
    if isinstance(value, (list, tuple, set, frozenset)):
        return [_plain(item, depth + 1) for item in value]
    if isinstance(value, datetime.datetime):
        if value.tzinfo is None:
            value = value.replace(tzinfo=datetime.timezone.utc)
        return value.astimezone(datetime.timezone.utc).isoformat(timespec="milliseconds").replace("+00:00", "Z")
    if isinstance(value, datetime.date):
        return value.isoformat()
    if isinstance(value, decimal.Decimal):
        number = float(value)
        return number if math.isfinite(number) else None
    if isinstance(value, uuid.UUID):
        return str(value)
    if isinstance(value, (bytes, bytearray, memoryview)):
        return base64.b64encode(bytes(value)).decode("ascii")
    if isinstance(value, enum.Enum):
        return _plain(value.value, depth + 1)
    if hasattr(value, "__json__"):
        return _plain(value.__json__(), depth + 1)
    if hasattr(value, "_asdict"):
        return _plain(value._asdict(), depth + 1)
    if hasattr(value, "__dataclass_fields__"):
        return {name: _plain(getattr(value, name), depth + 1) for name in value.__dataclass_fields__}
    return str(value)


def _body(args: list[Any]) -> bytes:
    """The arguments of a call, as the list of JSON the engine reads."""
    return json.dumps(_plain(args), ensure_ascii=False, separators=(",", ":")).encode("utf-8")


def _is_local(url: str) -> bool:
    try:
        host = urlsplit(url).hostname or ""
    except ValueError:
        return False
    return host in ("127.0.0.1", "localhost", "::1")


class _Engine:
    """The engine the calls go to : the one of the folder inside this process, or one reached by its URL with the
    secret key it takes."""

    __slots__ = ("api", "key", "attached", "here")

    def __init__(self, api: str, key: str, attached: bool, here: Optional[_Library] = None) -> None:
        self.api = api.rstrip("/")
        self.key = key
        self.attached = attached
        #: The engine of the folder inside this process.
        self.here = here


class _Options:
    __slots__ = ("url", "key", "engine", "project", "cwd", "headers", "env", "listen")

    def __init__(self, url, key, engine, project, cwd, headers, env, listen=False) -> None:
        if engine not in ("auto", "local", "remote", "off"):
            raise ValueError(f"engine is 'auto', 'local', 'remote' or 'off' : not {engine!r}")
        self.url = url
        self.key = key
        self.engine = engine
        self.project = project
        self.cwd = cwd
        self.headers = dict(headers or {})
        self.env = env
        self.listen = listen


def _engine_of(options: _Options) -> _Engine:
    """Where the calls go : the same decisions as create_client's, and API_MAKER=off, which has no g."""
    env = {**os.environ, **(options.env or {})}
    env = {name: value for name, value in env.items() if value is not None}
    if env.get("API_MAKER") == "off" or options.engine == "off":
        raise _errors(503, "API_MAKER=off : the app runs on Supabase, which has no g. g calls the API Maker engine.")
    url = options.url or env.get("SUPABASE_URL")
    key = options.key or env.get("SUPABASE_SECRET_KEY") or env.get("SUPABASE_SERVICE_ROLE_KEY")
    if options.engine == "local" or (options.engine == "auto" and (not url or _is_local(url))):
        folder = project_folder(options.project, options.cwd)
        if folder is not None:
            try:
                here = _library_engine_of(folder, listen=options.listen, env=env)
            except (RuntimeError, OSError) as error:
                raise _errors(503, str(error)) from None
            return _Engine("", "", True, here)
        if options.engine == "local":
            raise _errors(500, f"No api_maker folder with a config.toml in {options.cwd or os.getcwd()} : `npx api-maker init` makes one.")
    if not url:
        raise _errors(500, "No engine for g : run it next to an api_maker folder, or give url and key (or SUPABASE_URL and SUPABASE_SECRET_KEY).")
    if not key:
        raise _errors(401, "No secret key for g : give key (or SUPABASE_SECRET_KEY, SUPABASE_SERVICE_ROLE_KEY). g makes the calls of the project's code, the secret key opens them.")
    return _Engine(url, key, False)


class _Here:
    """The lines of a call of the engine of this process which hands its rows over : its stream."""

    __slots__ = ("engine", "stream")

    def __init__(self, engine: _Library, stream: int) -> None:
        self.engine = engine
        self.stream = stream


def _said_here(answer: Answer) -> Any:
    """What the engine of this process answered a call : its value, or its errors raised."""
    try:
        said = _decoder.decode(answer.body.decode("utf-8"))
    except ValueError:
        said = None
    if not isinstance(said, dict) or not isinstance(said.get("ok"), bool):
        raise _errors(answer.status if answer.status >= 400 else 502, f"The engine answered {answer.status} : {answer.body[:200].decode('utf-8', 'replace')}")
    if said["ok"]:
        return said.get("value")
    raise Errors(said.get("errors") or [])


def _line_here(piece: tuple[int, bytes], name: str) -> Any:
    """A line of a call of the engine of this process which hands its rows over : `None` at the end."""
    kind, data = piece
    if kind == DATA:
        return _decoder.decode(data.decode("utf-8"))
    if kind == END:
        return None
    raise _errors(502, f"The engine stopped before the end of the rows of {name} : {data.decode('utf-8', 'replace')}")


class _Wire:
    """The calls of one `g` : the engine found at the first call ; for an engine reached by its URL, one connection
    kept for each thread."""

    def __init__(self, options: _Options) -> None:
        self._options = options
        self._found: Optional[_Engine] = None
        self._lock = threading.Lock()
        self._kept = threading.local()
        # Every connection kept, whatever its thread : `close` closes them all.
        self._all: set[http.client.HTTPConnection] = set()

    def engine(self) -> _Engine:
        with self._lock:
            if self._found is None:
                self._found = _engine_of(self._options)
            return self._found

    def _connection(self, engine: _Engine, fresh: bool) -> http.client.HTTPConnection:
        parts = urlsplit(engine.api)
        origin = (parts.scheme, parts.hostname, parts.port)
        kept = getattr(self._kept, "connection", None)
        if kept is not None and not fresh and getattr(self._kept, "origin", None) == origin:
            return kept
        if kept is not None:
            kept.close()
            with self._lock:
                self._all.discard(kept)
        kind = http.client.HTTPSConnection if parts.scheme == "https" else http.client.HTTPConnection
        connection = kind(parts.hostname or "127.0.0.1", parts.port, timeout=TIMEOUT)
        self._kept.connection = connection
        self._kept.origin = origin
        with self._lock:
            self._all.add(connection)
        return connection

    def close(self) -> None:
        """Closes the connections kept : a call after it opens one again."""
        with self._lock:
            kept, self._all = self._all, set()
        for connection in kept:
            connection.close()

    def _send(self, engine: _Engine, name: str, body: bytes, fresh: bool) -> http.client.HTTPResponse:
        connection = self._connection(engine, fresh)
        prefix = urlsplit(engine.api).path.rstrip("/")
        headers = {
            **self._options.headers,
            "apikey": engine.key,
            "content-type": "application/json",
            "accept": "application/json, application/x-ndjson",
        }
        connection.request("POST", f"{prefix}{PATH}{name}", body=body, headers=headers)
        return connection.getresponse()

    def open(self, name: str, args: list[Any]) -> http.client.HTTPResponse:
        """Sends a call to an engine reached by its URL. A kept connection the engine closed is opened again."""
        body = _body(args)
        engine = self.engine()
        fresh = False
        while True:
            try:
                return self._send(engine, name, body, fresh)
            except (http.client.RemoteDisconnected, http.client.CannotSendRequest, http.client.ResponseNotReady, BrokenPipeError, ConnectionResetError) as error:
                # A kept connection the engine had closed : nothing of the call was read there.
                if fresh:
                    raise _errors(503, f"The engine at {engine.api} did not answer : {error}") from None
                fresh = True
            except OSError as error:
                raise _errors(503, f"The engine at {engine.api} did not answer : {error}") from None

    def answer_of(self, response: http.client.HTTPResponse) -> Any:
        """What a call gives : its value, or its errors raised."""
        text = response.read()
        try:
            said = _decoder.decode(text.decode("utf-8"))
        except ValueError:
            said = None
        if not isinstance(said, dict) or not isinstance(said.get("ok"), bool):
            engine = self.engine()
            if response.status == 404:
                message = f"The engine at {engine.api} does not answer the calls of g (HTTP 404) : it needs API Maker 4.7 or newer, in project mode."
            else:
                message = f"The engine at {engine.api} answered HTTP {response.status} : {text[:200].decode('utf-8', 'replace')}"
            raise _errors(response.status if response.status >= 400 else 502, message)
        if said["ok"]:
            return said.get("value")
        raise Errors(said.get("errors") or [])

    def call(self, name: str, args: list[Any]) -> Any:
        engine = self.engine()
        if engine.here is not None:
            return _said_here(engine.here.sys(name, _body(args)))
        return self.answer_of(self.open(name, args))

    def lines(self, name: str, query: Any) -> tuple[Any, Callable[[], Any]]:
        """A call which hands its rows over as they arrive : the answer, and what reads its next line (`None` at the
        end). An answer which is no stream is an error the engine gave before the first rows."""
        engine = self.engine()
        if engine.here is not None:
            answer = engine.here.sys(name, _body([query]))
            if answer.stream is None:
                _said_here(answer)
                return None, lambda: {"done": {"ok": True, "value": None}}
            here = _Here(engine.here, answer.stream)
            return here, lambda: _line_here(here.engine.next(here.stream), name)
        response = self.open(name, [query])
        if "ndjson" not in (response.getheader("content-type") or ""):
            self.answer_of(response)
            return response, lambda: {"done": {"ok": True, "value": None}}

        def next_line() -> Any:
            while True:
                line = response.readline()
                if not line:
                    return None
                if line.strip():
                    return _decoder.decode(line.decode("utf-8"))

        return response, next_line

    def stopped(self, response: Any) -> None:
        """A stream which was not read to its end : the engine of this process lets it go, a connection goes."""
        if response is None:
            return
        if isinstance(response, _Here):
            response.engine.drop(response.stream)
            return
        response.close()
        connection = getattr(self._kept, "connection", None)
        if connection is not None:
            connection.close()
            self._kept.connection = None


def _done_of(said: Any, engine: str, name: str) -> None:
    if said is None:
        raise _errors(502, f"The engine at {engine} stopped before the end of the rows of {name}.")
    done = said.get("done") or {}
    if not done.get("ok"):
        raise Errors(done.get("errors") or [])


class _SyncLink(Link):
    """The calls of `g` in a function : each gives its answer at once."""

    __slots__ = ("_wire",)

    def __init__(self, wire: _Wire) -> None:
        self._wire = wire

    def call(self, api, args, read=None):
        value = self._wire.call(api, list(args))
        return read(value) if read is not None else value

    def stream(self, api, query, each):
        if not callable(each):
            raise _errors(400, f"g.sys.{api} takes a query and a function which gets each row.")
        response, next_line = self._wire.lines(api, query)
        try:
            while True:
                said = next_line()
                if said is None or "done" in said:
                    break
                for row in said.get("rows") or []:
                    answered = each(row)
                    if inspect.isawaitable(answered):
                        raise TypeError(f"g.sys.{api} of create_g takes a function : the function of acreate_g's g may be a coroutine.")
        except BaseException:
            self._wire.stopped(response)
            raise
        # The last line came : what is left of the answer is read, its connection is kept (the stream of the engine of
        # this process ended with it).
        if isinstance(response, http.client.HTTPResponse):
            response.read()
        _done_of(said, self._wire.engine().api or "of this process", api)


class _AsyncLink(Link):
    """The calls of `g` in a coroutine : each is awaited. The engine of this process answers into a queue the event loop
    watches ; an engine reached by its URL is called on a thread."""

    __slots__ = ("_wire",)

    def __init__(self, wire: _Wire) -> None:
        self._wire = wire

    async def _engine(self) -> _Engine:
        found = self._wire._found
        return found if found is not None else await asyncio.to_thread(self._wire.engine)

    def call(self, api, args, read=None):
        return self._called(api, list(args), read)

    async def _called(self, api, args, read):
        engine = await self._engine()
        if engine.here is not None:
            value = _said_here(await engine.here.asys(api, _body(args)))
        else:
            value = await asyncio.to_thread(self._wire.call, api, args)
        return read(value) if read is not None else value

    def stream(self, api, query, each):
        return self._streamed(api, query, each)

    async def _streamed(self, api, query, each):
        if not callable(each):
            raise _errors(400, f"g.sys.{api} takes a query and a function which gets each row.")
        engine = await self._engine()
        if engine.here is not None:
            await self._streamed_here(engine.here, api, query, each)
            return
        # The answer and its lines are read on threads : one hop for a bunch of rows, never one for a row.
        reading = await asyncio.to_thread(self._wire.lines, api, query)
        response, next_line = reading
        try:
            while True:
                said = await asyncio.to_thread(next_line)
                if said is None or "done" in said:
                    break
                for row in said.get("rows") or []:
                    answered = each(row)
                    if inspect.isawaitable(answered):
                        await answered
        except BaseException:
            self._wire.stopped(response)
            raise
        await asyncio.to_thread(response.read)
        _done_of(said, self._wire.engine().api, api)

    async def _streamed_here(self, engine: _Library, api: str, query: Any, each: Any) -> None:
        """A call of the engine of this process which hands its rows over : its lines awaited one at a time."""
        answer = await engine.asys(api, _body([query]))
        if answer.stream is None:
            _said_here(answer)
            return
        said = None
        try:
            while True:
                said = _line_here(await engine.anext(answer.stream), api)
                if said is None or "done" in said:
                    break
                for row in said.get("rows") or []:
                    answered = each(row)
                    if inspect.isawaitable(answered):
                        await answered
        except BaseException:
            engine.drop(answer.stream)
            raise
        engine.drop(answer.stream)
        _done_of(said, "of this process", api)


def _write(*parts: Any) -> None:
    """What `g.logger` writes : one line, an object as JSON, as the logger of the code of API Maker writes it."""
    written = []
    for part in parts:
        if isinstance(part, (dict, list, tuple)):
            written.append(json.dumps(_plain(part), indent=4, ensure_ascii=False))
        else:
            written.append(str(part))
    print(" ".join(written))


class G:
    """`g` of the app, in a function : `g.sys` gives each answer at once. What the code of API Maker gets, but the
    request and the answer, which the app has its own of."""

    __slots__ = ("sys", "logger", "_wire")

    def __init__(self, wire: _Wire) -> None:
        self._wire = wire
        #: The calls of the code of API Maker : `g.sys.db` (and `g.sys.db.gen`), `g.sys.system`, `g.sys.cache`.
        self.sys: _sync.Sys = am.Sys(_SyncLink(wire))  # type: ignore[assignment]
        #: Lines on the standard output, as the logger of the code of API Maker writes them.
        self.logger = Logger(_write)

    def engine(self) -> dict[str, Any]:
        """The engine the calls go to, found at the first call : `{"api": …, "attached": …, "in_process": …}` (`api` is
        None for the engine of the folder inside this process)."""
        engine = self._wire.engine()
        return {"api": engine.api or None, "attached": engine.attached, "in_process": engine.here is not None}

    def close(self) -> None:
        """Closes the connections `g` keeps to the engine (`with create_g() as g:` closes them at its end)."""
        self._wire.close()

    def __enter__(self) -> "G":
        return self

    def __exit__(self, *_: Any) -> None:
        self.close()

    def __repr__(self) -> str:
        return "<g of the app : sys, logger>"


class AsyncG:
    """`g` of the app, in a coroutine : each call of `g.sys` is awaited."""

    __slots__ = ("sys", "logger", "_wire")

    def __init__(self, wire: _Wire) -> None:
        self._wire = wire
        #: The calls of the code of API Maker, each awaited.
        self.sys: am.Sys = am.Sys(_AsyncLink(wire))
        #: Lines on the standard output, as the logger of the code of API Maker writes them.
        self.logger = Logger(_write)

    async def engine(self) -> dict[str, Any]:
        """The engine the calls go to, found at the first call : as `G.engine`."""
        engine = await asyncio.to_thread(self._wire.engine)
        return {"api": engine.api or None, "attached": engine.attached, "in_process": engine.here is not None}

    async def close(self) -> None:
        """Closes the connections `g` keeps to the engine (`async with await acreate_g() as g:` closes them)."""
        self._wire.close()

    async def __aenter__(self) -> "AsyncG":
        return self

    async def __aexit__(self, *_: Any) -> None:
        await self.close()

    def __repr__(self) -> str:
        return "<g of the app : sys, logger (async)>"


def create_g(
    url: Optional[str] = None,
    key: Optional[str] = None,
    *,
    engine: str = "auto",
    project: Optional[str] = None,
    cwd: Optional[str] = None,
    headers: Optional[Mapping[str, str]] = None,
    env: Optional[Mapping[str, Optional[str]]] = None,
    listen: bool = False,
) -> G:
    """`g` for the app, in functions : nothing is reached until the first call.

    Args:
        url: The engine's URL (default SUPABASE_URL). A URL of another machine is reached over HTTP ; a local one, or
            none, runs the engine of the api_maker folder inside this process (no HTTP, no key).
        key: The project's secret key for an engine reached by its URL, `sb_secret_…` or the service_role key (default
            SUPABASE_SECRET_KEY, else SUPABASE_SERVICE_ROLE_KEY).
        engine: "auto" (default), "local" (always the folder's), "remote" (`url` only) or "off" (no g).
        project: The api_maker folder (default ./api_maker, or API_MAKER_PROJECT).
        cwd: The folder `project` is read from (default the current folder).
        headers: Headers sent with every call (a proxy's own).
        env: Variables read before the environment's (SUPABASE_URL, SUPABASE_SECRET_KEY, API_MAKER, AM_ENGINE_LIBRARY…).
        listen: The engine in this process opens the ports of the project too (its APIs for browsers, the admin
            panel) : one process of a machine may.
    """
    return G(_Wire(_Options(url, key, engine, project, cwd, headers, env, listen)))


async def acreate_g(
    url: Optional[str] = None,
    key: Optional[str] = None,
    *,
    engine: str = "auto",
    project: Optional[str] = None,
    cwd: Optional[str] = None,
    headers: Optional[Mapping[str, str]] = None,
    env: Optional[Mapping[str, Optional[str]]] = None,
    listen: bool = False,
) -> AsyncG:
    """`g` for the app, in coroutines : each call awaited. The same arguments as `create_g`."""
    return AsyncG(_Wire(_Options(url, key, engine, project, cwd, headers, env, listen)))
