#!/usr/bin/env python3
"""The library of `g` in every client : the calls of `g.sys` the code of API Maker makes, given to the app.

The code of API Maker gets `g.sys` with its types : `types.ts` declares it, and the runner of JavaScript makes its calls
(the lists `DB_METHODS`, `STREAM_METHODS`, `SYSTEM_METHODS` and `CACHE_METHODS` of its `runner.js`). Each client gives
the app the same `g.sys` :

- the client of JavaScript takes the list of the calls, the declarations and their enums from those files : this
  writes them into it (`clients/js/src/calls.js`, `types.d.ts`, `types.js`) ;
- the client of each other language holds its own library of `g` (its package or module `am` : the typed calls,
  written from `types.ts`) : this checks that each makes the calls of the runner, every one and no other.

    python3 clients/g_library.py          writes the files of the client of JavaScript
    python3 clients/g_library.py check    says which file is not in step (the release runs it)
    python3 clients/g_library.py list     the files, and what each is made from

Run it after `types.ts` or the lists of the runner change (`tools/js/compile_types.sh` runs it). A file it writes is
never edited by hand : change what it is made from, then run this.
"""

from __future__ import annotations

import json
import re
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Callable

CLIENTS = Path(__file__).resolve().parent
ROOT = CLIENTS.parent
ASSETS = ROOT / "crates" / "am-sandbox" / "assets"
TYPES_TS = ROOT / "crates" / "am-core" / "assets" / "standalone" / "am-types" / "types.ts"


@dataclass(frozen=True)
class Copy:
    """A file of a client, and what it is made from."""

    target: Path
    sources: tuple[Path, ...]
    make: Callable[[], str]

    def relative(self) -> str:
        return str(self.target.relative_to(ROOT))


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def said_by(source: Path, comment: str, then: str = "") -> str:
    """The first line of a copy : where it comes from, in the comment of its language."""
    origin = source.relative_to(ROOT)
    return f"{comment} Written by clients/g_library.py from {origin} : change that file, then run `python3 clients/g_library.py`.{then}\n"


# ───────────────────────────────────────── JavaScript ─────────────────────────────────────────

RUNNER_JS = ASSETS / "javascript" / "runner.js"
LISTS = ["DB_METHODS", "STREAM_METHODS", "SYSTEM_METHODS", "CACHE_METHODS"]


def runner_lists() -> dict[str, list[str]]:
    """The calls of `g.sys` the runner of JavaScript makes, by part : `const DB_METHODS = ['getAll', …];`."""
    text = read(RUNNER_JS)
    found = {}
    for name in LISTS:
        match = re.search(rf"const {name} = \[(.*?)\];", text, re.S)
        if not match:
            raise SystemExit(f"{RUNNER_JS} : no `const {name} = [...]` : the runner changed, change this script too.")
        found[name] = re.findall(r"'([A-Za-z]+)'", match.group(1))
    return found


def calls_js() -> str:
    lists = runner_lists()
    lines = [said_by(RUNNER_JS, "//").rstrip("\n"), "// The calls of g.sys, by part : the ones the runner of JavaScript of the engine gives the code of an account."]
    for name in LISTS:
        lines.append(f"export const {name} = Object.freeze({json.dumps(lists[name])})")
    return "\n".join(lines) + "\n"


def types_d_ts() -> str:
    """types.ts as the declarations of the package : it declares nothing but types and enums."""
    text = read(TYPES_TS)
    bodies = re.findall(r"^(?:export )?(?:const|let|var|function|class)\b", text, re.M)
    if bodies:
        raise SystemExit(f"{TYPES_TS} : holds code ({bodies[0]}…) : it can not be the declarations of the package as it is.")
    head = said_by(TYPES_TS, "//")
    note = (
        "// The declarations of API Maker, as the code of an account has them (`import * as T from 'types'`) : what `g.sys`\n"
        "// takes and answers. Your tables : `declare module '<this package>/types' { interface IAMDatabaseTables { … } }`.\n"
    )
    return head + note + text


def enums_of_types() -> list[tuple[str, list[tuple[str, str]]]]:
    """The enums of types.ts : each member and the text of its value (`'A'`, `3`)."""
    text = read(TYPES_TS)
    enums = []
    for name, body in re.findall(r"^export enum (\w+) \{(.*?)^\}", text, re.S | re.M):
        body = re.sub(r"/\*.*?\*/", "", body, flags=re.S)
        body = re.sub(r"//[^\n]*", "", body)
        members = []
        for member in (part.strip() for part in body.split(",")):
            if not member:
                continue
            match = re.fullmatch(r"([A-Za-z_$][\w$]*|'[^']*')\s*=\s*('[^']*'|\"[^\"]*\"|-?\d+(?:\.\d+)?)", member)
            if not match:
                raise SystemExit(f"{TYPES_TS} : enum {name} has a member this script does not read : {member!r}")
            key, value = match.groups()
            members.append((key.strip("'"), value))
        enums.append((name, members))
    return enums


def types_js() -> str:
    """The enums of types.ts, as the runner of JavaScript gives them to code (`require('types')`)."""
    lines = [said_by(TYPES_TS, "//").rstrip("\n"), "// The enums of the declarations of API Maker, as values : `EEncryptionAlgorithm.AES`."]
    for name, members in enums_of_types():
        entries = []
        for key, value in members:
            if value.startswith(("'", '"')):
                entries.append(f"    {json.dumps(key)}: {json.dumps(value[1:-1])},")
            else:
                # A number : TypeScript names the member by its number too.
                entries.append(f"    {json.dumps(key)}: {value},")
                entries.append(f"    {json.dumps(value)}: {json.dumps(key)},")
        lines.append(f"export const {name} = Object.freeze({{\n" + "\n".join(entries) + "\n})")
    return "\n".join(lines) + "\n"


JS = CLIENTS / "js" / "src"


def copies() -> list[Copy]:
    """Every file this writes, in the order they are written."""
    return [
        Copy(JS / "calls.js", (RUNNER_JS,), calls_js),
        Copy(JS / "types.d.ts", (TYPES_TS,), types_d_ts),
        Copy(JS / "types.js", (TYPES_TS,), types_js),
    ]


# ───────────────────────────────────────── the other languages ─────────────────────────────────────────


@dataclass(frozen=True)
class Library:
    """The library of `g` of a client of another language : the files which make the calls of `g.sys`."""

    language: str
    folder: Path
    pattern: str

    def files(self) -> list[Path]:
        return sorted(self.folder.glob(self.pattern))

    def relative(self) -> str:
        folder = self.folder.relative_to(ROOT) if self.folder.is_relative_to(ROOT) else self.folder
        return f"{folder}/{self.pattern}"


LIBRARIES = [
    Library("Python", CLIENTS / "python" / "src" / "api_maker_client" / "am", "typed.py"),
    Library("Go", CLIENTS / "go" / "am", "typed.go"),
    Library("Rust", CLIENTS / "rust" / "src" / "am", "typed.rs"),
    Library("C#", CLIENTS / "csharp" / "ApiMaker" / "Am", "Typed.cs"),
    Library("Java and Kotlin", CLIENTS / "kotlin" / "src" / "main" / "java" / "dev" / "apimaker" / "am", "*.java"),
    Library("PHP", CLIENTS / "php" / "src" / "Am", "typed.php"),
]

# A call as the library sends it to the engine : `"db.getAll"`, `'db.gen.getAllGen'`, `"system.getLock"`.
WIRE_NAME = re.compile(r"""["'](db\.gen\.[A-Za-z]+|db\.[A-Za-z]+|system\.[A-Za-z]+|cache\.[A-Za-z]+)["']""")


def calls_of_the_runner() -> set[str]:
    """The calls of `g.sys` the runner of JavaScript makes, as the engine names them : each call of the database has its
    twin of `db.gen` too (`db.getAll`, `db.gen.getAllGen`)."""
    lists = runner_lists()
    database = lists["DB_METHODS"] + lists["STREAM_METHODS"]
    return (
        {f"db.{name}" for name in database}
        | {f"db.gen.{name}Gen" for name in database}
        | {f"system.{name}" for name in lists["SYSTEM_METHODS"]}
        | {f"cache.{name}" for name in lists["CACHE_METHODS"]}
    )


def calls_of(library: Library) -> set[str]:
    """The calls of `g.sys` a library of another language makes."""
    found: set[str] = set()
    for path in library.files():
        found.update(WIRE_NAME.findall(read(path)))
    return found


def wrong_calls(library: Library, wanted: set[str]) -> list[str]:
    """What is wrong with the calls of a library : a call of the runner it does not make, a call it makes which the
    runner does not."""
    if not library.files():
        return [f"{library.relative()} : no file"]
    made = calls_of(library)
    said = [f"{library.relative()} : no call {name}" for name in sorted(wanted - made)]
    said += [f"{library.relative()} : makes {name}, which the runner does not" for name in sorted(made - wanted)]
    return said


def main(argv: list[str]) -> int:
    verb = argv[1] if len(argv) > 1 else "write"
    made = copies()
    if verb == "list":
        for copy in made:
            print(f"{copy.relative()}  <-  {', '.join(str(source.relative_to(ROOT)) for source in copy.sources)}")
        wanted = calls_of_the_runner()
        for library in LIBRARIES:
            print(f"{library.relative()}  :  the {len(wanted)} calls of {RUNNER_JS.relative_to(ROOT)}, in {library.language}")
        return 0
    if verb == "check":
        stale = [f"not in step : {copy.relative()}" for copy in made if not copy.target.is_file() or read(copy.target) != copy.make()]
        wanted = calls_of_the_runner()
        wrong = [line for library in LIBRARIES for line in wrong_calls(library, wanted)]
        for line in stale + wrong:
            print(line)
        if stale:
            print("Run `python3 clients/g_library.py`.")
        if stale or wrong:
            return 1
        print(f"The {len(made)} files of the client of JavaScript are in step, and the {len(LIBRARIES)} libraries of the other languages make the {len(wanted)} calls of g.sys.")
        return 0
    if verb != "write":
        print(__doc__)
        return 2
    for copy in made:
        text = copy.make()
        if copy.target.is_file() and read(copy.target) == text:
            continue
        copy.target.parent.mkdir(parents=True, exist_ok=True)
        copy.target.write_text(text, encoding="utf-8")
        print(f"wrote {copy.relative()}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
