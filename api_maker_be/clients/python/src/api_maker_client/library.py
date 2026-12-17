"""The engine of the app's project folder, inside this process : the library of the engine (libam_engine), called with
ctypes, without the network. Every request of supabase-py, every call of g and every socket of Realtime of the local
engine goes through here : no HTTP between the app and its engine.

    from api_maker_client.library import engine_of

    engine = engine_of("api_maker")
    answer = engine.fetch("GET", "/rest/v1/notes?select=*", [("apikey", key)])

Where the library is : AM_ENGINE_LIBRARY names it ; else it is the one next to AM_ENGINE_PATH, next to `api_maker_be`
on the PATH, or in the npm package of the engine for this machine (`node_modules/<engine package>-<platform>-<arch>`,
looked for from the current folder up).

A call which waits (`fetch`, `sys`, `next`) lets go of the GIL while the engine works : other threads of Python run. A
coroutine (`afetch`, `asys`, `anext`) gets its answer through a queue of the library whose descriptor the event loop
watches (a thread where the loop watches none : asyncio on Windows) : no thread of the engine ever enters Python.
"""

from __future__ import annotations

import asyncio
import atexit
import ctypes
import itertools
import json
import os
import platform
import shutil
import signal
import struct
import sys
import threading
import weakref
from pathlib import Path
from typing import Any, Iterable, Mapping, Optional

from ._names import ENGINE_PACKAGE

__all__ = ["ABI", "Answer", "Engine", "LIBRARY_FILE", "engine_of", "library_path"]

#: The file of the library of the engine on this system.
LIBRARY_FILE = {"win32": "am_engine.dll", "darwin": "libam_engine.dylib"}.get(sys.platform, "libam_engine.so")
#: The version of the functions of the library this client calls (`am_engine_abi`).
ABI = 1

# What the library writes (crates/am-library/src/wire.rs) : a body in pieces, the kinds of the pieces.
STREAMED = 1
END = 0
DATA = 1
BINARY = 2
FAILED = 3
#: The calls of g in the form of the runner of JavaScript : the clients of Python send plain JSON.
TAGGED = 1

#: How long the end of the app waits while its engines finish what their requests left behind, in milliseconds.
STOP_PATIENCE = 5000
#: How long a thread waits for the answers of a queue at a time, in milliseconds (it looks whether it stops between).
TAKE_PATIENCE = 250


class _Bytes(ctypes.Structure):
    """Bytes the library made : given back with am_engine_free."""

    _fields_ = [("ptr", ctypes.POINTER(ctypes.c_uint8)), ("len", ctypes.c_size_t), ("cap", ctypes.c_size_t)]


def _platform_key() -> str:
    """This machine as npm names the packages of the engine : `darwin-arm64`, `linux-x64`, `win32-x64`."""
    machine = platform.machine().lower()
    arch = {"x86_64": "x64", "amd64": "x64", "aarch64": "arm64", "arm64": "arm64"}.get(machine, machine)
    system = "win32" if sys.platform == "win32" else sys.platform
    return f"{system}-{arch}"


def library_path(env: Optional[Mapping[str, str]] = None, cwd: Optional[str] = None) -> Path:
    """The library of the engine : AM_ENGINE_LIBRARY, else next to AM_ENGINE_PATH, next to `api_maker_be` on the PATH,
    or in the npm package of the engine for this machine."""
    env = os.environ if env is None else env
    named = env.get("AM_ENGINE_LIBRARY")
    if named:
        path = Path(named).resolve()
        if not path.is_file():
            raise RuntimeError(f"AM_ENGINE_LIBRARY names {path}, which is not there : the file of the API Maker engine library ({LIBRARY_FILE}).")
        return path
    places: list[Path] = []
    if env.get("AM_ENGINE_PATH"):
        places.append(Path(env["AM_ENGINE_PATH"]).resolve().parent / LIBRARY_FILE)
    program = shutil.which("api_maker_be", path=env.get("PATH"))
    if program:
        places.append(Path(program).resolve().parent / LIBRARY_FILE)
    package = f"{ENGINE_PACKAGE}-{_platform_key()}"
    folder = Path(cwd or os.getcwd()).resolve()
    for above in (folder, *folder.parents):
        places.append(above / "node_modules" / Path(*package.split("/")) / LIBRARY_FILE)
    for place in places:
        if place.is_file():
            return place
    raise RuntimeError(
        f"The API Maker engine library ({LIBRARY_FILE}) is not found : npm install {ENGINE_PACKAGE} in the app's folder "
        "(or set AM_ENGINE_LIBRARY to the file of the library)."
    )


#: The function of the app an answer may go to (`AmDone`) : Python never gives one (no thread of the engine enters
#: Python), so it is a pointer which stays null : the answers go into a queue.
_NO_FUNCTION = ctypes.c_void_p


class _Library:
    """The library of the engine, loaded once : the functions of `include/am_engine.h`."""

    def __init__(self, path: Path) -> None:
        self.path = path
        lib = ctypes.CDLL(str(path))
        u8p, size, u64, u32, i32 = ctypes.POINTER(ctypes.c_uint8), ctypes.c_size_t, ctypes.c_uint64, ctypes.c_uint32, ctypes.c_int32
        out = ctypes.POINTER(_Bytes)

        def declare(name: str, restype: Any, *argtypes: Any) -> Any:
            function = getattr(lib, name)
            function.restype = restype
            function.argtypes = list(argtypes)
            return function

        abi = declare("am_engine_abi", u32)
        found = abi()
        if found != ABI:
            raise RuntimeError(f"The API Maker engine library at {path} speaks version {found} of its functions, this client {ABI} : update both.")
        self.build = declare("am_engine_build", ctypes.c_char_p)
        self.free = declare("am_engine_free", None, _Bytes)
        self.open = declare("am_engine_open", u64, u8p, size, out)
        self.wait = declare("am_engine_wait", i32, u64, u32, out)
        self.close = declare("am_engine_close", None, u64, u32)
        self.describe = declare("am_engine_describe", i32, u64, out)
        self.fetch = declare("am_engine_fetch", i32, u64, u8p, size, u8p, size, u64, _NO_FUNCTION, ctypes.c_void_p, u64)
        self.fetch_wait = declare("am_engine_fetch_wait", None, u64, u8p, size, u8p, size, out)
        self.sys = declare("am_engine_sys", i32, u64, u8p, size, u8p, size, u32, u64, _NO_FUNCTION, ctypes.c_void_p, u64)
        self.sys_wait = declare("am_engine_sys_wait", None, u64, u8p, size, u8p, size, u32, out)
        self.socket = declare("am_engine_socket", i32, u64, u8p, size, u64, _NO_FUNCTION, ctypes.c_void_p, u64)
        self.socket_wait = declare("am_engine_socket_wait", None, u64, u8p, size, out)
        self.send = declare("am_engine_send", i32, u64, u32, u8p, size)
        self.next = declare("am_engine_next", i32, u64, u64, _NO_FUNCTION, ctypes.c_void_p, u64)
        self.next_wait = declare("am_engine_next_wait", None, u64, out)
        self.drop = declare("am_engine_drop", None, u64)
        self.queue = declare("am_engine_queue", u64)
        self.take = declare("am_engine_take", i32, u64, u32, ctypes.POINTER(u64), out)
        self.poll = declare("am_engine_poll", i32, u64, ctypes.POINTER(u64), out)
        self.signal = declare("am_engine_signal", i32, u64)
        self.queue_close = declare("am_engine_queue_close", None, u64)

    def taken(self, given: _Bytes) -> bytes:
        """The bytes the library gave, copied and given back."""
        if not given.ptr:
            return b""
        try:
            return ctypes.string_at(given.ptr, given.len)
        finally:
            self.free(given)


_loaded: Optional[_Library] = None
_loading = threading.Lock()


def _library(env: Optional[Mapping[str, str]] = None) -> _Library:
    global _loaded
    with _loading:
        if _loaded is None:
            _loaded = _Library(library_path(env))
        return _loaded


def _bytes(data: bytes) -> Any:
    """Bytes as the library takes them : a pointer to them (the library copies what it keeps before it returns)."""
    if not data:
        return None
    return ctypes.cast(ctypes.c_char_p(data), ctypes.POINTER(ctypes.c_uint8))


def write_head(method: str, target: str, headers: Iterable[tuple[str, str]]) -> bytes:
    """The head of a request, as the library reads it : the method, the target, the headers ; lengths little-endian."""
    parts = []

    def text(value: str) -> None:
        encoded = value.encode("utf-8")
        parts.append(struct.pack("<I", len(encoded)))
        parts.append(encoded)

    text(method)
    text(target)
    pairs = list(headers)
    parts.append(struct.pack("<I", len(pairs)))
    for name, value in pairs:
        text(name)
        text(value)
    return b"".join(parts)


class Answer:
    """An answer of the engine : its status, its headers, the stream of its body when it comes in pieces, its body."""

    __slots__ = ("status", "headers", "stream", "body")

    def __init__(self, status: int, headers: list[tuple[str, str]], stream: Optional[int], body: bytes) -> None:
        self.status = status
        self.headers = headers
        self.stream = stream
        self.body = body

    def header(self, name: str) -> Optional[str]:
        """The value of a header : the first of that name, case aside."""
        name = name.lower()
        return next((value for named, value in self.headers if named.lower() == name), None)

    def json(self) -> Any:
        return json.loads(self.body)

    def __repr__(self) -> str:
        return f"<answer {self.status}{' streamed' if self.stream is not None else ''}, {len(self.body)} bytes>"


def read_answer(data: bytes) -> Answer:
    """An answer as the library writes it."""
    status, flags, count = struct.unpack_from("<HHI", data, 0)
    at = 8
    headers = []
    for _ in range(count):
        (length,) = struct.unpack_from("<I", data, at)
        name = data[at + 4 : at + 4 + length].decode("utf-8")
        at += 4 + length
        (length,) = struct.unpack_from("<I", data, at)
        value = data[at + 4 : at + 4 + length].decode("utf-8")
        at += 4 + length
        headers.append((name, value))
    stream = None
    if flags & STREAMED:
        (stream,) = struct.unpack_from("<Q", data, at)
        at += 8
    return Answer(status, headers, stream, data[at:])


class _Loop:
    """The answers of one event loop : a queue of the library, taken when its descriptor is readable (or by a thread),
    each answer handed to the future which waits for it."""

    def __init__(self, library: _Library, loop: asyncio.AbstractEventLoop) -> None:
        self._library = library
        self._loop = loop
        self.queue = library.queue()
        self._futures: dict[int, asyncio.Future] = {}
        self._numbers = itertools.count(1)
        self._thread: Optional[threading.Thread] = None
        self._stopped = threading.Event()
        signal = library.signal(self.queue)
        watched = False
        if signal >= 0 and sys.platform != "win32":
            try:
                loop.add_reader(signal, self._drain)
                watched = True
            except (NotImplementedError, RuntimeError):
                watched = False
        self._signal = signal if watched else -1
        if not watched:
            self._thread = threading.Thread(target=self._take, name="am-engine-answers", daemon=True)
            self._thread.start()

    def ask(self, send: Any) -> asyncio.Future:
        """Sends something whose answer comes into the queue : the future of its answer (bytes)."""
        number = next(self._numbers)
        future = self._loop.create_future()
        self._futures[number] = future
        if send(self.queue, number) != 1:
            del self._futures[number]
            future.set_exception(RuntimeError("The API Maker engine of this process could not be asked."))
        return future

    def _settle(self, number: int, data: bytes) -> None:
        future = self._futures.pop(number, None)
        if future is not None and not future.done():
            future.set_result(data)

    def _drain(self) -> None:
        """The descriptor is readable : every answer which waits is handed over, in one turn of the loop."""
        number = ctypes.c_uint64()
        while True:
            given = _Bytes()
            if self._library.poll(self.queue, ctypes.byref(number), ctypes.byref(given)) != 1:
                return
            self._settle(number.value, self._library.taken(given))

    def _take(self) -> None:
        """A thread which waits for the answers (asyncio on Windows), each handed to the loop."""
        number = ctypes.c_uint64()
        while not self._stopped.is_set():
            given = _Bytes()
            taken = self._library.take(self.queue, TAKE_PATIENCE, ctypes.byref(number), ctypes.byref(given))
            if taken == 1:
                data = self._library.taken(given)
                try:
                    self._loop.call_soon_threadsafe(self._settle, number.value, data)
                except RuntimeError:
                    return
            elif taken < 0:
                return

    def close(self) -> None:
        self._stopped.set()
        if self._signal >= 0:
            try:
                self._loop.remove_reader(self._signal)
            except (RuntimeError, ValueError):
                pass
        self._library.queue_close(self.queue)


class Engine:
    """The engine of a project folder, in this process (`engine_of` gives it)."""

    def __init__(self, library: _Library, folder: Path, listen: bool, log: str) -> None:
        self._library = library
        self.folder = folder
        self.listen = listen
        self.pid = os.getpid()
        options = json.dumps({"project": str(folder), "listen": listen, "log": log}).encode("utf-8")
        error = _Bytes()
        self.id = library.open(_bytes(options), len(options), ctypes.byref(error))
        if self.id == 0:
            raise RuntimeError(library.taken(error).decode("utf-8", "replace"))
        self._described: Optional[dict] = None
        self._loops: "weakref.WeakKeyDictionary[asyncio.AbstractEventLoop, _Loop]" = weakref.WeakKeyDictionary()
        self._loops_lock = threading.Lock()

    def wait(self, timeout: float = 300.0) -> bool:
        """Waits at most `timeout` seconds until the engine answers : True once it does, False while it still starts.
        Raises why it could not start."""
        error = _Bytes()
        waited = self._library.wait(self.id, int(timeout * 1000), ctypes.byref(error))
        if waited < 0:
            raise RuntimeError(self._library.taken(error).decode("utf-8", "replace"))
        return waited == 1

    def describe(self) -> dict:
        """What the engine says of itself : its project, its keys, `api` (where it answers). Waits until it answers."""
        if self._described is None:
            given = _Bytes()
            said = self._library.describe(self.id, ctypes.byref(given))
            text = self._library.taken(given).decode("utf-8", "replace")
            if said != 1:
                raise RuntimeError(text)
            self._described = json.loads(text)
        return self._described

    # ── waited for on the thread which asks

    def fetch(self, method: str, target: str, headers: Iterable[tuple[str, str]] = (), body: bytes = b"") -> Answer:
        """A request : its answer (the GIL is let go while the engine works)."""
        head = write_head(method, target, headers)
        given = _Bytes()
        self._library.fetch_wait(self.id, _bytes(head), len(head), _bytes(body), len(body), ctypes.byref(given))
        return read_answer(self._library.taken(given))

    def sys(self, call: str, args: bytes, tagged: bool = False) -> Answer:
        """A call of g.sys : `args` the list of its arguments as JSON. A call which hands its rows over has a stream."""
        name = call.encode("utf-8")
        given = _Bytes()
        self._library.sys_wait(self.id, _bytes(name), len(name), _bytes(args), len(args), TAGGED if tagged else 0, ctypes.byref(given))
        return read_answer(self._library.taken(given))

    def next(self, stream: int) -> tuple[int, bytes]:
        """The next piece of a stream or of a socket : its kind (END once there is none) and its bytes."""
        given = _Bytes()
        self._library.next_wait(stream, ctypes.byref(given))
        piece = self._library.taken(given)
        return (piece[0], piece[1:]) if piece else (END, b"")

    def socket(self, target: str, headers: Iterable[tuple[str, str]] = ()) -> Answer:
        """Opens a socket of Realtime : 101 and its stream, or why it was refused."""
        head = write_head("GET", target, headers)
        given = _Bytes()
        self._library.socket_wait(self.id, _bytes(head), len(head), ctypes.byref(given))
        return read_answer(self._library.taken(given))

    def send(self, socket: int, data: bytes, binary: bool = False) -> bool:
        """Says a message on a socket : False once it is closed."""
        return self._library.send(socket, 1 if binary else 0, _bytes(data), len(data)) == 1

    def drop(self, stream: int) -> None:
        """Lets a stream go before its end, or closes a socket : a piece which is awaited comes at once, as END."""
        self._library.drop(stream)

    # ── awaited in a coroutine

    def _loop(self) -> _Loop:
        loop = asyncio.get_running_loop()
        with self._loops_lock:
            found = self._loops.get(loop)
            if found is None:
                found = _Loop(self._library, loop)
                self._loops[loop] = found
                weakref.finalize(loop, found.close)
            return found

    async def afetch(self, method: str, target: str, headers: Iterable[tuple[str, str]] = (), body: bytes = b"") -> Answer:
        """`fetch`, awaited."""
        head = write_head(method, target, headers)
        data = await self._loop().ask(
            lambda queue, number: self._library.fetch(self.id, _bytes(head), len(head), _bytes(body), len(body), queue, None, None, number)
        )
        return read_answer(data)

    async def asys(self, call: str, args: bytes, tagged: bool = False) -> Answer:
        """`sys`, awaited."""
        name = call.encode("utf-8")
        flags = TAGGED if tagged else 0
        data = await self._loop().ask(
            lambda queue, number: self._library.sys(self.id, _bytes(name), len(name), _bytes(args), len(args), flags, queue, None, None, number)
        )
        return read_answer(data)

    async def anext(self, stream: int) -> tuple[int, bytes]:
        """`next`, awaited."""
        piece = await self._loop().ask(lambda queue, number: self._library.next(stream, queue, None, None, number))
        return (piece[0], piece[1:]) if piece else (END, b"")

    async def asocket(self, target: str, headers: Iterable[tuple[str, str]] = ()) -> Answer:
        """`socket`, awaited."""
        head = write_head("GET", target, headers)
        data = await self._loop().ask(lambda queue, number: self._library.socket(self.id, _bytes(head), len(head), queue, None, None, number))
        return read_answer(data)

    def close(self, timeout: float = STOP_PATIENCE / 1000) -> None:
        """Closes this open of the engine : the last one stops it, waiting at most `timeout` seconds."""
        with _engines_lock:
            if _engines.get(self.folder) is self:
                del _engines[self.folder]
        with self._loops_lock:
            loops, self._loops = list(self._loops.values()), weakref.WeakKeyDictionary()
        for loop in loops:
            loop.close()
        self._library.close(self.id, int(timeout * 1000))

    def __repr__(self) -> str:
        return f"<engine of {self.folder} in this process{' (listening)' if self.listen else ''}>"


_engines: dict[Path, Engine] = {}
_engines_lock = threading.Lock()


def engine_of(folder: Any, *, listen: bool = False, log: str = "file", env: Optional[Mapping[str, str]] = None) -> Engine:
    """The engine of a project folder in this process : opened the first time, the same one after (in each process :
    a process made by `fork` opens its own). `listen` opens the ports of the project too (its APIs for browsers, the
    admin panel) : one process of a machine may."""
    path = Path(folder).resolve()
    with _engines_lock:
        known = _engines.get(path)
        if known is not None and known.pid == os.getpid():
            if known.listen != listen:
                raise RuntimeError(f"The API Maker engine of {path} runs in this process {'with' if known.listen else 'without'} its ports : open it the same way.")
            return known
        engine = Engine(_library(env), path, listen, log)
        _engines[path] = engine
    _stop_on_sigterm()
    return engine


@atexit.register
def _stop_all() -> None:
    """The engines finish what their requests left behind as the app ends : the locks of their schedulers and of
    Realtime go at once, their sandboxes are removed."""
    with _engines_lock:
        engines = [engine for engine in _engines.values() if engine.pid == os.getpid()]
    for engine in engines:
        try:
            engine.close()
        except Exception:  # noqa: BLE001 : the app ends whatever an engine says
            pass


def _stop_on_sigterm() -> None:
    """Ended by SIGTERM which the app does not handle (a service manager, `docker stop`), Python would end without
    `atexit` : the engines are closed first, then the signal does what it does. An app (or a server of workers) which
    handles it ends its own way, and `atexit` closes them. Only the main thread may set it."""
    if threading.current_thread() is not threading.main_thread() or not hasattr(signal, "SIGTERM"):
        return
    try:
        if signal.getsignal(signal.SIGTERM) is not signal.SIG_DFL:
            return

        def ending(number: int, _frame: Any) -> None:
            _stop_all()
            signal.signal(number, signal.SIG_DFL)
            os.kill(os.getpid(), number)

        signal.signal(signal.SIGTERM, ending)
    except (ValueError, OSError):
        pass
