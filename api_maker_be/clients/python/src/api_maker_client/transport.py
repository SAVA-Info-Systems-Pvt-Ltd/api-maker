"""supabase-py on the engine of the app's project folder, inside this process : httpx sends its requests to the library
of the engine instead of a socket (`EngineTransport`, `AsyncEngineTransport`), and Realtime's socket is one of the
engine (`route_realtime`). Nothing goes over the network.

    import httpx
    from api_maker_client.library import engine_of
    from api_maker_client.transport import EngineTransport

    http = httpx.Client(transport=EngineTransport(engine_of("api_maker")))
    http.get("http://127.0.0.1:54321/rest/v1/notes", headers={"apikey": key})

`create_client` and `acreate_client` give supabase-py these for a local URL : nothing has to be done by hand.
"""

from __future__ import annotations

from typing import Any, AsyncIterator, Iterator, Optional
from urllib.parse import urlsplit

import httpx

from .library import BINARY, DATA, END, Answer, Engine

__all__ = ["AsyncEngineTransport", "EngineConnection", "EngineTransport", "route_realtime"]

#: What a request asks of a network which the engine of this process has not : it compresses nothing for it.
_LEFT_OUT = {"accept-encoding", "connection", "keep-alive", "transfer-encoding", "upgrade"}


def _head_of(request: httpx.Request) -> tuple[str, list[tuple[str, str]]]:
    """The target (path and query) and the headers of a request of httpx, as the engine reads them."""
    target = request.url.raw_path.decode("ascii")
    headers = [
        (name.decode("latin-1"), value.decode("latin-1"))
        for name, value in request.headers.raw
        if name.decode("latin-1").lower() not in _LEFT_OUT
    ]
    return target, headers


def _without_framing(headers: list[tuple[str, str]]) -> list[tuple[str, str]]:
    """The headers of an answer of the engine : the ones of the framing of HTTP are of no use, the body is whole."""
    return [(name, value) for name, value in headers if name.lower() not in ("transfer-encoding", "connection", "content-length")]


class _Pieces(httpx.SyncByteStream):
    """A body which comes in pieces : each read from the engine as httpx asks for it."""

    def __init__(self, engine: Engine, stream: int) -> None:
        self._engine = engine
        self._stream: Optional[int] = stream

    def __iter__(self) -> Iterator[bytes]:
        while self._stream is not None:
            kind, data = self._engine.next(self._stream)
            if kind in (DATA, BINARY):
                yield data
                continue
            self._stream = None
            if kind != END:
                raise httpx.ReadError(data.decode("utf-8", "replace"))

    def close(self) -> None:
        if self._stream is not None:
            self._engine.drop(self._stream)
            self._stream = None


class _AsyncPieces(httpx.AsyncByteStream):
    """A body which comes in pieces, awaited."""

    def __init__(self, engine: Engine, stream: int) -> None:
        self._engine = engine
        self._stream: Optional[int] = stream

    async def __aiter__(self) -> AsyncIterator[bytes]:
        while self._stream is not None:
            kind, data = await self._engine.anext(self._stream)
            if kind in (DATA, BINARY):
                yield data
                continue
            self._stream = None
            if kind != END:
                raise httpx.ReadError(data.decode("utf-8", "replace"))

    async def aclose(self) -> None:
        if self._stream is not None:
            self._engine.drop(self._stream)
            self._stream = None


def _response(engine: Engine, answer: Answer, request: httpx.Request, asynchronous: bool) -> httpx.Response:
    headers = _without_framing(answer.headers)
    if answer.stream is not None:
        stream: Any = _AsyncPieces(engine, answer.stream) if asynchronous else _Pieces(engine, answer.stream)
        return httpx.Response(answer.status, headers=headers, stream=stream, request=request)
    return httpx.Response(answer.status, headers=headers, content=answer.body, request=request)


class EngineTransport(httpx.BaseTransport):
    """The transport of httpx which sends every request to the engine of this process : the address of the URL is not
    looked at, its path and query are the engine's."""

    def __init__(self, engine: Engine) -> None:
        self.engine = engine

    def handle_request(self, request: httpx.Request) -> httpx.Response:
        target, headers = _head_of(request)
        answer = self.engine.fetch(request.method, target, headers, request.read())
        return _response(self.engine, answer, request, asynchronous=False)


class AsyncEngineTransport(httpx.AsyncBaseTransport):
    """`EngineTransport` for `httpx.AsyncClient` : each request awaited."""

    def __init__(self, engine: Engine) -> None:
        self.engine = engine

    async def handle_async_request(self, request: httpx.Request) -> httpx.Response:
        target, headers = _head_of(request)
        answer = await self.engine.afetch(request.method, target, headers, await request.aread())
        return _response(self.engine, answer, request, asynchronous=True)


class _Protocol:
    """What realtime-py reads of the protocol of a connection which closed."""

    def __init__(self) -> None:
        self.close_exc: Optional[Exception] = None


class EngineConnection:
    """A socket of Realtime of the engine of this process, as realtime-py uses the connections of `websockets` :
    iterated for its messages, `send`, `close`, `close_code`."""

    def __init__(self, engine: Engine, stream: int) -> None:
        self._engine = engine
        self._stream = stream
        self.close_code: Optional[int] = None
        self.protocol = _Protocol()

    def __aiter__(self) -> "EngineConnection":
        return self

    async def __anext__(self) -> Any:
        if self.close_code is not None:
            raise StopAsyncIteration
        kind, data = await self._engine.anext(self._stream)
        if kind == DATA:
            return data.decode("utf-8")
        if kind == BINARY:
            return data
        if self.close_code is None:
            self.close_code = 1000 if kind == END else 1011
            self.protocol.close_exc = ConnectionError(f"the socket of the engine closed ({self.close_code})")
        raise StopAsyncIteration

    async def recv(self) -> Any:
        return await self.__anext__()

    async def send(self, message: Any) -> None:
        binary = not isinstance(message, str)
        data = bytes(message) if binary else message.encode("utf-8")
        if not self._engine.send(self._stream, data, binary):
            raise ConnectionError("the socket of the engine is closed")

    async def close(self, code: int = 1000, reason: str = "") -> None:
        if self.close_code is None:
            self.close_code = code
        self._engine.drop(self._stream)


#: The addresses whose sockets of Realtime are the engine's of this process : `(scheme, host, port)` → engine.
_routed: dict[tuple[str, str, Optional[int]], Engine] = {}
_patched = False


def _origin(url: str) -> tuple[str, str, Optional[int]]:
    parts = urlsplit(url)
    scheme = {"https": "wss", "http": "ws"}.get(parts.scheme, parts.scheme)
    port = parts.port or {"ws": 80, "wss": 443}.get(scheme)
    return scheme, parts.hostname or "", port


def route_realtime(engine: Engine, url: str) -> None:
    """The sockets of Realtime of the address `url` (the one supabase-py was given) open in the engine of this process :
    realtime-py's `connect` is given them, and keeps the network for every other address."""
    global _patched
    _routed[_origin(url)] = engine
    if _patched:
        return
    try:
        from realtime._async import client as realtime_client
    except ImportError:
        return
    network = realtime_client.connect

    async def connect(uri: str, *args: Any, **kwargs: Any) -> Any:
        engine_here = _routed.get(_origin(uri))
        if engine_here is None:
            return await network(uri, *args, **kwargs)
        parts = urlsplit(uri)
        target = parts.path + (f"?{parts.query}" if parts.query else "")
        answer = await engine_here.asocket(target)
        if answer.status != 101 or answer.stream is None:
            raise ConnectionError(f"the engine refused the socket of Realtime ({answer.status}) : {answer.body.decode('utf-8', 'replace')}")
        return EngineConnection(engine_here, answer.stream)

    realtime_client.connect = connect
    _patched = True
