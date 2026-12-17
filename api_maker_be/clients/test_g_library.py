"""Tests of g_library.py : the files of the client of JavaScript are made of the runner and of types.ts (the calls, the
declarations, the enums), and the library of `g` of every other client makes the calls of the runner, every one and no
other, under the client's own namespace.

    python3 -m unittest clients/test_g_library.py
"""

from __future__ import annotations

import io
import json
import re
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import g_library  # noqa: E402


class Copies(unittest.TestCase):
    def test_every_file_is_in_step_and_every_library_makes_the_calls(self):
        said = io.StringIO()
        with redirect_stdout(said):
            self.assertEqual(g_library.main(["g_library.py", "check"]), 0, said.getvalue())
        self.assertIn("are in step", said.getvalue())
        self.assertIn(f"make the {len(g_library.calls_of_the_runner())} calls of g.sys", said.getvalue())

    def test_each_file_says_where_it_comes_from_and_is_made_of_it(self):
        for copy in g_library.copies():
            text = copy.make()
            self.assertIn("Written by clients/g_library.py from crates/", text[:400], copy.relative())
            self.assertTrue(copy.target.is_relative_to(g_library.JS), copy.relative())
            for source in copy.sources:
                self.assertTrue(source.is_file(), f"{copy.relative()} is made of {source}, which is in this repository")

    def test_the_calls_of_javascript_are_the_runners_lists(self):
        lists = g_library.runner_lists()
        self.assertIn("getAll", lists["DB_METHODS"])
        self.assertEqual(lists["STREAM_METHODS"], ["getAllByStream", "queryByStream"])
        self.assertIn("emitEventWS", lists["SYSTEM_METHODS"])
        self.assertIn("setKey", lists["CACHE_METHODS"])
        written = (g_library.JS / "calls.js").read_text()
        for name, methods in lists.items():
            self.assertIn(f"export const {name} = Object.freeze({json.dumps(methods)})", written)

    def test_the_declarations_and_the_enums_are_the_ones_of_types_ts(self):
        source = g_library.read(g_library.TYPES_TS)
        self.assertTrue(g_library.types_d_ts().endswith(source))
        enums = g_library.enums_of_types()
        self.assertEqual(len(enums), len(re.findall(r"^export enum ", source, re.M)))
        script = g_library.types_js()
        self.assertIn('export const EEncryptionAlgorithm = Object.freeze({\n    "AES": "AES",', script)
        numbered = dict(enums)["EStatusCode"]
        self.assertIn(("OK", "200"), numbered)
        self.assertIn('"200": "OK",', script, "a number names its member too, as TypeScript makes it")

    def test_the_enums_run_as_the_runner_of_javascript_has_them(self):
        node = subprocess.run(["node", "--version"], capture_output=True, text=True)
        if node.returncode != 0:
            self.skipTest("no Node.js")
        runner = g_library.ASSETS / "javascript" / "types.js"
        check = (
            f"const runner = require({json.dumps(str(runner))});"
            f"import({json.dumps((g_library.JS / 'types.js').as_uri())}).then(made => {{"
            "for (const name of Object.keys(made)) { if (JSON.stringify(made[name]) !== JSON.stringify(runner[name])) { console.log(name); process.exit(1) } }"
            "console.log(Object.keys(made).length) })"
        )
        done = subprocess.run(["node", "-e", check], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertGreater(int(done.stdout.strip()), 30)


class Libraries(unittest.TestCase):
    def test_the_calls_of_the_runner_are_each_call_and_its_twin_of_db_gen(self):
        calls = g_library.calls_of_the_runner()
        lists = g_library.runner_lists()
        database = lists["DB_METHODS"] + lists["STREAM_METHODS"]
        self.assertEqual(len(calls), 2 * len(database) + len(lists["SYSTEM_METHODS"]) + len(lists["CACHE_METHODS"]))
        self.assertTrue({"db.getAll", "db.gen.getAllGen", "db.queryByStream", "db.gen.queryByStreamGen"} <= calls)
        self.assertTrue({"system.getLock", "system.releaseLock", "cache.resetCacheDB"} <= calls)

    def test_every_language_has_its_library_and_each_makes_every_call_of_the_runner_and_no_other(self):
        self.assertEqual(
            [library.language for library in g_library.LIBRARIES],
            ["Python", "Go", "Rust", "C#", "Java and Kotlin", "PHP"],
        )
        wanted = g_library.calls_of_the_runner()
        for library in g_library.LIBRARIES:
            self.assertTrue(library.files(), library.relative())
            self.assertEqual(g_library.calls_of(library), wanted, library.language)
            self.assertEqual(g_library.wrong_calls(library, wanted), [], library.language)

    def test_a_call_too_many_or_one_missing_is_told(self):
        wanted = g_library.calls_of_the_runner()
        with tempfile.TemporaryDirectory() as folder:
            calls = sorted(wanted - {"system.getLock"}) + ["system.noSuchCall"]
            Path(folder, "typed.py").write_text("\n".join(f"link.call({json.dumps(call)}, args)" for call in calls))
            library = g_library.Library("Python", Path(folder), "typed.py")
            said = g_library.wrong_calls(library, wanted)
        self.assertEqual(len(said), 2, said)
        self.assertTrue(said[0].endswith(": no call system.getLock"), said)
        self.assertTrue(said[1].endswith(": makes system.noSuchCall, which the runner does not"), said)
        with tempfile.TemporaryDirectory() as folder:
            empty = g_library.Library("Go", Path(folder), "typed.go")
            self.assertEqual(len(g_library.wrong_calls(empty, wanted)), 1, "a library without its file")

    def test_a_call_is_read_in_the_quotes_of_every_language(self):
        text = """call("db.getAll") call('db.gen.getAllGen') "system.getLock" 'cache.setKey' "test.mock" db.count "req.body\""""
        self.assertEqual(
            set(g_library.WIRE_NAME.findall(text)),
            {"db.getAll", "db.gen.getAllGen", "system.getLock", "cache.setKey"},
            "the calls of g.sys only, in quotes",
        )

    def test_each_library_is_in_the_namespace_of_its_client(self):
        def text(*parts: str) -> str:
            return g_library.CLIENTS.joinpath(*parts).read_text()

        self.assertIn("\nnamespace ApiMaker.Am;\n", text("csharp", "ApiMaker", "Am", "Am.cs"))
        self.assertIn("\nnamespace ApiMaker.Am;\n", text("csharp", "ApiMaker", "Am", "Typed.cs"))
        for java in (g_library.CLIENTS / "kotlin" / "src" / "main" / "java" / "dev" / "apimaker" / "am").glob("*.java"):
            self.assertIn("\npackage dev.apimaker.am;\n", "\n" + java.read_text(), java.name)
        php = text("php", "src", "Am", "am.php")
        self.assertTrue(php.startswith("<?php\n/**\n"), "the tag of PHP comes first")
        self.assertIn("declare(strict_types=1);\n\nnamespace ApiMaker\\Am;\n\nuse ArrayAccess;", php)
        rust = text("rust", "src", "am", "typed.rs")
        self.assertIn("use crate::am::{", rust)
        self.assertNotRegex(rust, r"(?<!\$)crate::(?!am::)", "every path of the crate is the module's")
        self.assertNotIn("#[macro_export]", text("rust", "src", "am", "mod.rs"), "the macros stay inside the module")
        go = text("go", "am", "am.go")
        self.assertRegex(go, r"^// Package am ", "the comment of the package comes first")
        self.assertIn("Calls func(api string, args []any) (M, error)", go, "a client carries the calls")
        self.assertIn("from .typed import", text("python", "src", "api_maker_client", "am", "__init__.py"))

    def test_no_library_names_what_this_repository_has_not(self):
        for library in g_library.LIBRARIES:
            for path in library.folder.rglob("*"):
                if not path.is_file():
                    continue
                said = path.read_text()
                for word in ("Written by clients/g_library.py", "copy_types.sh", "crates/am-sandbox/assets/", "the code of an account written in"):
                    self.assertNotIn(word, said, f"{path.relative_to(g_library.ROOT)} : {word}")


if __name__ == "__main__":
    unittest.main()
