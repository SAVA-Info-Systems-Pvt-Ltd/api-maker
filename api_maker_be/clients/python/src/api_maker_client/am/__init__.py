"""The library of `g` in Python : the calls of `g.sys` with their types (`typed.py`, written from `types.ts`), the
values of JSON as Python holds them, and the errors. The app gets `g` from `api_maker_client.g` (`create_g`,
`acreate_g`) : a call takes named arguments, each with its type, and what it answers has a type : rows are a
`list[Row]`, a count an `int`, what an API describes a class with a property for each key.
"""

from __future__ import annotations

from typing import Any, Callable

from . import base
from .base import Errors, Given, Link, Obj, Params, Row, Saved, to
from .typed import *  # noqa: F403 - every class `types.ts` declares
from .typed import Cache, Db, Request, Response, ResponseError, System, Tests
from .typed import __all__ as _typed

# The errors of a call are read by their keys : `refused.errors[0].field`.
base._error_class = ResponseError  # noqa: SLF001 - the class is written after the errors are


class Sys:
    """`g.sys` : the calls of the server, each with its types. A part is made when the code first names it."""

    __slots__ = ("_link", "_db", "_system", "_cache", "_test")

    def __init__(self, link: Link) -> None:
        self._link = link
        self._db: Db | None = None
        self._system: System | None = None
        self._cache: Cache | None = None
        self._test: Tests | None = None

    @property
    def db(self) -> Db:
        """The calls of the tables : `g.sys.db.get_all(…)`, `g.sys.db.gen` for the generated APIs."""
        if self._db is None:
            self._db = Db(self._link)
        return self._db

    @property
    def system(self) -> System:
        """The calls of the system : secrets, tokens, events, indexes, other APIs."""
        if self._system is None:
            self._system = System(self._link)
        return self._system

    @property
    def cache(self) -> Cache:
        """The cache : keys with a time to live, and the cached answers of the APIs."""
        if self._cache is None:
            self._cache = Cache(self._link)
        return self._cache

    @property
    def test(self) -> Tests:
        """What a test case uses : it runs a custom API, and mocks the calls of `g.sys`."""
        if self._test is None:
            self._test = Tests(self._link)
        return self._test

    def call(self, api: str, *args: Any) -> Any:
        """Calls an API of the backend by its name, with its arguments as they are : `g.sys.call("db.getById",
        {"collection": "users", "id": 5})`. What is answered is given as it is."""
        return self._link.call(api, list(args))

    def __getattr__(self, name: str) -> Any:
        if name.startswith("_"):
            raise AttributeError(name)
        raise AttributeError(f"g.sys has no part '{name}'. Its parts are : db, system, cache, test.")


class Logger:
    """`g.logger` : what it is given goes to the logs of the answer. Several values are written on one line, an object
    or a list as JSON."""

    __slots__ = ("_write",)

    def __init__(self, write: Callable[..., None]) -> None:
        self._write = write

    def log(self, *parts: Any) -> None:
        self._write(*parts)

    def debug(self, *parts: Any) -> None:
        self._write(*parts)

    def info(self, *parts: Any) -> None:
        self._write(*parts)

    def warn(self, *parts: Any) -> None:
        self._write(*parts)

    def warning(self, *parts: Any) -> None:
        self._write(*parts)

    def error(self, *parts: Any) -> None:
        self._write(*parts)


class G:
    """What the code of an account gets : `g.req`, `g.res`, `g.sys`, `g.logger`, `g.shared`."""

    Errors = Errors

    def __init__(self, req: Request, res: Response, link: Link, write: Callable[..., None], shared: Obj) -> None:
        #: The request : `g.req.body`, `g.req.query`, `g.req.params`, `g.req.headers`.
        self.req = req
        #: The answer : `g.res.status_code = 201`, `g.res.headers["x-one"] = "a"`.
        self.res = res
        #: The calls of the server : `g.sys.db`, `g.sys.system`, `g.sys.cache`, `g.sys.test`.
        self.sys = Sys(link)
        #: The logs of the answer.
        self.logger = Logger(write)
        #: What all the code of the sandbox shares : one dict for every run.
        self.shared = shared

    def __repr__(self) -> str:
        return "<g : req, res, sys, logger, shared>"


__all__ = ["Errors", "G", "Given", "Link", "Logger", "Obj", "Params", "Row", "Saved", "Sys", "to", *_typed]
