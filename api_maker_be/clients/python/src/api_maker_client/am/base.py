"""What the package `am` is written with : the values of JSON as Python holds them, the errors, what a
call takes and what it answers.

Nothing here knows the runner : a run gives its calls what they go through (`Link`).
"""

from __future__ import annotations

import dataclasses
from typing import TYPE_CHECKING, Any, Awaitable, Callable, Mapping, TypeVar, overload

T = TypeVar("T")
_G = TypeVar("_G", bound="Given")

# What says that a call is asked for its whole answer : the last of its arguments.
FULL = {"$full": True}


class Obj(dict[str, Any]):
    """An object of JSON : a dict whose keys are also its attributes (`g.req.body.id` or `g.req["body"]["id"]`). A key
    which is not there is `None`, as it is `undefined` in JavaScript."""

    __slots__ = ()

    def __getattr__(self, name: str) -> Any:
        if name.startswith("__"):
            raise AttributeError(name)
        return self.get(name)

    def __setattr__(self, name: str, value: Any) -> None:
        # What the class reads by a property is set by it : `g.res.status_code = 201` sets the key `statusCode`.
        described = getattr(type(self), name, None)
        if isinstance(described, property):
            described.__set__(self, value)
        else:
            self[name] = value

    def __delattr__(self, name: str) -> None:
        self.pop(name, None)

    if TYPE_CHECKING:
        # What a key holds is any value of JSON, `None` when the key is not there : the tools are told so, `dict.get`
        # itself does the work.
        def get(self, key: Any, default: Any = None) -> Any: ...


# A row of a table : its columns are its keys, and its attributes (`row["name"]`, `row.name`).
Row = Obj


def _as_obj(value: Any) -> Obj | None:
    """An object of JSON as an `Obj` : nothing for what is no object. The objects a call answers are `Obj` already."""
    if isinstance(value, Obj):
        return value
    return Obj(value) if isinstance(value, Mapping) else None


class Given(Obj):
    """What a call answers, where the API says which keys it has : the object of JSON it is, with a property for each
    of those keys (`changed.updated_rows_count`). A key it has besides is read as a key of any object."""

    __slots__ = ()

    @classmethod
    def of(cls: type[_G], answered: Any) -> _G:
        """What the backend answered, as this : an empty one for what is no object."""
        return cls(answered) if isinstance(answered, Mapping) else cls()


# What an error of a call is made as : the class which reads its keys, once the package has it (`am.ResponseError`).
_error_class: Callable[[Any], Any] = Obj


class Errors(Exception):
    """Errors : what a call of `g.sys` raises when it fails, and what code raises to answer with errors.

        raise Errors("The order is closed.", code=409)
        raise Errors([{"code": 400, "message": "'qty' is missing."}])

    A call which failed is caught with its errors : `refused.code`, `refused.message`, `refused.errors[0].field`.
    """

    def __init__(self, errors: Any = "Error in code.", code: int = 500) -> None:
        if isinstance(errors, str):
            errors = [{"code": code, "message": errors}]
        elif isinstance(errors, Mapping):
            errors = [errors]
        #: Every error, each with its `code`, its `message` and what else the API says of it.
        self.errors = [_error_class(error if isinstance(error, Mapping) else {"code": code, "message": str(error)}) for error in list(errors)]
        first = self.errors[0] if self.errors else {}
        super().__init__(first.get("message") or "")

    @property
    def code(self) -> int:
        """The code of the first error : 500 when it has none."""
        code = self.errors[0].get("code") if self.errors else None
        return code if isinstance(code, int) and not isinstance(code, bool) else 500

    @property
    def message(self) -> str:
        """The message of the first error."""
        return str(self)


class Params(dict[str, Any]):
    """What a call takes : the object of JSON which is sent, made of named arguments (`GetAll("mongodb", "shop",
    "products", limit=10)`). An argument which is left out, or is `None`, is no key of it."""

    __slots__ = ()

    def _first(self, key: str | None, value: Any) -> None:
        """What comes first : every key at once (a dict, as the API takes them), or the first key it is made with."""
        if isinstance(value, Mapping):
            self.update(value)
        elif value is not None:
            if key is None:
                raise TypeError(f"{type(self).__name__} takes its keys by their names, or a dict of them : not {type(value).__name__!r}.")
            self[key] = value

    def _put(self, key: str, value: Any) -> None:
        if value is not None:
            self[key] = value

    def _under(self, parent: str, key: str, value: Any) -> None:
        """A key which is written under another one : `find` under `queryParams`."""
        if value is None:
            return
        inner = self.get(parent)
        if not isinstance(inner, dict):
            inner = self[parent] = {}
        inner[key] = value

    def _more(self, other: Mapping[str, Any] | None) -> None:
        if other:
            self.update(other)


class Saved:
    """What a save answers : the row which was saved when one row was given, the rows when a list was. A save made
    with `return_data=False` answers how many rows it saved, and no row.

        saved = await g.sys.db.save_single_or_multiple("mongodb", "shop", "products", {"name": "Pen"})
        saved.row["_id"]
    """

    __slots__ = ("raw",)

    def __init__(self, raw: Any) -> None:
        #: What the API answered, as it is : an object for one row, a list for several.
        self.raw = raw

    @property
    def is_list(self) -> bool:
        """Whether several rows were saved : a list was given."""
        return isinstance(self.raw, list)

    @property
    def row(self) -> Row:
        """The saved row : the first one when several were saved. An empty row when none was."""
        rows = self.rows
        return rows[0] if rows else Row()

    @property
    def rows(self) -> list[Row]:
        """The saved rows : one when one row was saved, none when the save answered how many it saved."""
        if self.is_count:
            return []
        found = self.raw if isinstance(self.raw, list) else [self.raw]
        return [row for row in map(_as_obj, found) if row is not None]

    @property
    def is_count(self) -> bool:
        """Whether the save answered how many rows it saved, and no row (`return_data=False`)."""
        return isinstance(self.raw, dict) and list(self.raw.keys()) == ["savedRowsCount"]

    @property
    def saved_rows_count(self) -> int:
        """How many rows were saved : what a save with `return_data=False` answers, the rows answered otherwise."""
        if self.is_count:
            return int(self.raw["savedRowsCount"] or 0)
        return len(self.rows)

    def __json__(self) -> Any:
        """What is written of it as JSON : what the API answered."""
        return self.raw

    def __eq__(self, other: object) -> bool:
        return isinstance(other, Saved) and other.raw == self.raw

    def __repr__(self) -> str:
        return f"Saved({self.raw!r})"


class Link:
    """What the calls of a run go through : the runner makes one for each run. A call gives what is awaited in a
    coroutine, and its answer at once in a function (which runs on a thread of its own)."""

    __slots__ = ()

    @overload
    def call(self, api: str, args: list[Any]) -> Awaitable[Any]: ...

    @overload
    def call(self, api: str, args: list[Any], read: Callable[[Any], T]) -> Awaitable[T]: ...

    def call(self, api: str, args: list[Any], read: Callable[[Any], Any] | None = None) -> Any:
        """Calls an API of the backend by its name (`db.getAll`) : `read` makes its answer the type the call gives."""
        raise NotImplementedError

    def stream(self, api: str, query: Any, each: Callable[[Any], Any]) -> Awaitable[None]:
        """Calls an API which hands its rows over as they arrive : each goes to `each`."""
        raise NotImplementedError


class Part:
    """A part of `g.sys` (`g.sys.db`, `g.sys.system`…) : its calls are its methods. A method which is not there is
    said with the ones which are."""

    __slots__ = ("_link",)

    # How the code names the part.
    _path = "g.sys"

    def __init__(self, link: Link) -> None:
        self._link = link

    def __getattr__(self, name: str) -> Any:
        if name.startswith("_"):
            raise AttributeError(name)
        known = ", ".join(sorted(known for known in dir(type(self)) if not known.startswith("_")))
        raise AttributeError(f"{self._path} has no method '{name}'. Its methods are : {known}.")


# ───────────────────────────────────────── what reads an answer ─────────────────────────────────────────


def anything(value: Any) -> Any:
    return value


def nothing(_value: Any) -> None:
    return None


def text(value: Any) -> str:
    return value if isinstance(value, str) else ""


def text_or_none(value: Any) -> str | None:
    return value if isinstance(value, str) else None


def _is_number(value: Any) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def whole(value: Any) -> int:
    return int(value) if _is_number(value) else 0


def whole_or_none(value: Any) -> int | None:
    return int(value) if _is_number(value) else None


def number(value: Any) -> float:
    return float(value) if _is_number(value) else 0.0


def number_or_none(value: Any) -> float | None:
    return float(value) if _is_number(value) else None


def flag(value: Any) -> bool:
    return value is True


def flag_or_none(value: Any) -> bool | None:
    return value if isinstance(value, bool) else None


def row(value: Any) -> Row | None:
    """A row which may not be there : nothing for what is no object."""
    return _as_obj(value)


def object_of(value: Any) -> Obj:
    """An object : an empty one, which is not kept, when none is there."""
    found = _as_obj(value)
    return found if found is not None else Obj()


def values(value: Any) -> list[Any]:
    """A list : an empty one for what is none."""
    return value if isinstance(value, list) else []


def texts(value: Any) -> list[str]:
    return [item for item in value if isinstance(item, str)] if isinstance(value, list) else []


def listed(read: Callable[[Any], T]) -> Callable[[Any], list[T]]:
    """What reads a list : `read` reads each of its items."""

    def items(value: Any) -> list[T]:
        return [read(item) for item in value] if isinstance(value, list) else []

    return items


def args(*given: Any) -> list[Any]:
    """The arguments of a call : what was left out after the last one which was given is not sent."""
    sent = list(given)
    while sent and sent[-1] is None:
        sent.pop()
    return sent


# ───────────────────────────────────────── a row as a class of the code ─────────────────────────────────────────


def to(kind: Callable[..., T], value: Any) -> Any:
    """A value of JSON as a class of the code : a row as a dataclass whose fields are its columns, rows as a list of
    them.

        @dataclass
        class Product:
            name: str
            price: float = 0

        products = to(Product, await g.sys.db.get_all("mongodb", "shop", "products"))

    A dataclass is given the keys it has fields for, any other class every key as a named argument. Nothing stays
    nothing.
    """
    if value is None:
        return None
    if isinstance(value, (list, tuple)):
        return [to(kind, item) for item in value]
    if not isinstance(value, Mapping):
        return kind(value)
    if dataclasses.is_dataclass(kind):
        names = {field.name for field in dataclasses.fields(kind) if field.init}
        return kind(**{key: item for key, item in value.items() if key in names})
    return kind(**value)
