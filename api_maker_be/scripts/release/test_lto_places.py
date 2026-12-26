"""Tests of lto_places.pl, the rustc of the release builds : what it adds to a compilation, and what it does when rustc falls ;
and of cargo_build of jobs.sh : what it leaves of the builds before, and when it builds once more.
python3 -m unittest scripts/release/test_lto_places.py (from the root of the repository).

Nothing is compiled : a stand-in for rustc writes down how it was called, says what a test told it to and ends as told."""

from __future__ import annotations

import fcntl
import json
import os
import shlex
import signal
import subprocess
import tempfile
import threading
import time
import unittest
from pathlib import Path

WRAPPER = Path(__file__).resolve().parent / "lto_places.pl"
# Its nth run says the nth text of `says` on its stderr, takes `takes` seconds and ends with the nth code of `ends` (below
# zero : a signal).
RUSTC = """#!/usr/bin/env python3
import json, os, sys, time
seen = os.environ["AM_TEST_SEEN"]
runs = json.load(open(seen)) if os.path.exists(seen) else []
runs.append({"arguments": sys.argv[1:], "environment": dict(os.environ)})
json.dump(runs, open(seen, "w"))
told = json.loads(os.environ["AM_TEST_TOLD"])
sys.stderr.write(told["says"][len(runs) - 1])
sys.stderr.flush()
time.sleep(told["takes"])
runs[-1]["ended"] = time.time()
json.dump(runs, open(seen, "w"))
end = told["ends"][len(runs) - 1]
if end < 0:
    # As a shell : macOS shows a dialog for each app which ends by itself with such a signal, and its Python is an app.
    os.execv("/bin/sh", ["sh", "-c", f"kill -{-end} $$"])
sys.exit(end)
"""
ARTIFACT = '{"$message_type":"artifact","artifact":"/target/libam_core.rmeta","emit":"metadata"}\n'


class WrapperTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        self.rustc = self.folder / "rustc"
        self.rustc.write_text(RUSTC)
        self.rustc.chmod(0o755)
        # What rustc kept of two crates.
        self.state = self.folder / "incremental"
        for kept in ("am_core-1a2b", "am_core-3c4d", "am_core_tools-5e6f", "am_server-7a8b"):
            (self.state / kept / "s-1").mkdir(parents=True)

    def compile(self, crate, *arguments, incremental=True, says=("",), ends=(0,), takes=0.0, **environment):
        """The wrapper asked for one compilation : how it ended, and the runs of rustc it made."""
        seen = self.folder / "seen.json"
        seen.unlink(missing_ok=True)
        state = ["-C", f"incremental={self.state}"] if incremental else []
        kept = {name: value for name, value in os.environ.items() if not name.startswith(("AM_RELEASE_", "CARGO", "RUSTC"))}
        told = {"says": says, "ends": ends, "takes": takes}
        ended = subprocess.run(
            ["perl", str(WRAPPER), str(self.rustc), "--crate-name", crate, "--target", "x86_64-unknown-linux-gnu", *state, *arguments],
            env={**kept, "AM_TEST_SEEN": str(seen), "AM_TEST_TOLD": json.dumps(told), **environment},
            capture_output=True, text=True, check=False)
        return ended, json.loads(seen.read_text())

    def kept(self):
        return sorted(folder.name for folder in self.state.iterdir())

    def test_a_crate_says_the_number_of_the_release_in_place_of_the_one_of_the_copy(self):
        _, (run,) = self.compile("am_core", CARGO_PKG_VERSION="0.0.0-release", AM_RELEASE_VERSION="4.9.1-rc.2")
        said = {name: run["environment"][f"CARGO_PKG_VERSION{name}"] for name in ("", "_MAJOR", "_MINOR", "_PATCH", "_PRE")}
        self.assertEqual(said, {"": "4.9.1-rc.2", "_MAJOR": "4", "_MINOR": "9", "_PATCH": "1", "_PRE": "rc.2"})
        # The crates of crates.io keep theirs.
        _, (run,) = self.compile("serde", incremental=False, CARGO_PKG_VERSION="1.0.228", AM_RELEASE_VERSION="4.9.1")
        self.assertEqual(run["environment"]["CARGO_PKG_VERSION"], "1.0.228")

    def test_the_symbols_of_a_crate_compiled_incrementally_have_short_names(self):
        _, (run,) = self.compile("am_core")
        self.assertIn("-Csymbol-mangling-version=hashed", run["arguments"])
        self.assertEqual(run["environment"]["RUSTC_BOOTSTRAP"], "1")
        _, (run,) = self.compile("am_core", incremental=False)
        self.assertNotIn("-Csymbol-mangling-version=hashed", run["arguments"])
        self.assertNotIn("RUSTC_BOOTSTRAP", run["environment"])

    def test_a_crate_rustc_falls_on_is_compiled_once_more_without_what_was_kept_of_it(self):
        # It ends with 101, or aborts (a panic while it handles one).
        in_places = {"AM_RELEASE_LTO_LOCKS": str(self.folder / "locks"), "AM_RELEASE_LTO_PLACES": "2"}
        for places, end in (({}, 101), (in_places, 101), ({}, -signal.SIGABRT), (in_places, -signal.SIGABRT)):
            with self.subTest(places=bool(places), end=end):
                (self.state / "am_core-1a2b").mkdir(exist_ok=True)
                fell = ARTIFACT + "error: internal compiler error: found an unstable fingerprint\n"
                ended, runs = self.compile("am_core", says=(fell, ARTIFACT + "compiled\n"), ends=(end, 0), **places)
                self.assertEqual((ended.returncode, len(runs)), (0, 2), ended.stderr)
                self.assertEqual(self.kept(), ["am_core_tools-5e6f", "am_server-7a8b"])
                self.assertIn("release : rustc fell while it compiled am_core", ended.stderr)
                self.assertTrue(ended.stderr.rstrip().splitlines()[-1].startswith(("compiled", "release : ")), ended.stderr)
                # Cargo is told of a file once.
                self.assertEqual(ended.stderr.count(ARTIFACT), 1)

    def test_a_mistake_in_the_sources_is_said_once_and_costs_nothing_kept(self):
        ended, runs = self.compile("am_core", says=("error[E0425]: cannot find value `x`\n",), ends=(1,))
        self.assertEqual((ended.returncode, len(runs)), (1, 1))
        self.assertIn("E0425", ended.stderr)
        self.assertEqual(len(self.kept()), 4)
        # Without a state there is nothing to try again without.
        ended, runs = self.compile("serde", incremental=False, says=("error: internal compiler error\n",), ends=(101,))
        self.assertEqual((ended.returncode, len(runs)), (101, 1))

    def test_a_crate_of_which_only_what_changed_is_compiled_books_the_memory_of_that(self):
        locks, peaks = self.folder / "locks", self.folder / "peaks"
        locks.mkdir()
        peaks.mkdir()
        whole = peaks / "heavy.am_core.x86_64-unknown-linux-gnu"
        # 10 of 17 GB are taken : the 7 left are three quarters of what all of it held, and 2 for what rustc keeps.
        taken = [open(locks / f"gb-{number}", "a") for number in range(1, 11)]
        for lock in taken:
            self.addCleanup(lock.close)

        def compile_form(form, free_after):
            whole.write_text("6.5\n")
            for lock in taken:
                fcntl.flock(lock, fcntl.LOCK_EX)
            free = threading.Timer(free_after, lambda: [fcntl.flock(lock, fcntl.LOCK_UN) for lock in taken])
            free.start()
            self.addCleanup(free.join)
            ended, _ = self.compile("am_core", "-C", f"metadata={form}", takes=1.5, AM_RELEASE_LTO_LOCKS=str(locks),
                                    AM_RELEASE_LTO_PLACES="4", AM_RELEASE_LTO_MEMORY="17", AM_RELEASE_LTO_PEAKS=str(peaks))
            self.assertEqual(ended.returncode, 0, ended.stderr)
            free.join()
            return "waits" in ended.stderr

        # What was kept is of another form (its dependencies changed) : all of it is compiled, for its 6.5 GB and a tenth.
        self.assertTrue(compile_form("aa", 1))
        self.assertFalse((peaks / "heavy-warm.am_core.x86_64-unknown-linux-gnu").exists())
        # The state rustc wrote serves the same form.
        self.assertFalse(compile_form("aa", 4))
        self.assertTrue((peaks / "heavy-warm.am_core.x86_64-unknown-linux-gnu").exists())
        self.assertEqual(whole.read_text(), "6.5\n")
        self.assertTrue(compile_form("bb", 1))

    def test_a_compilation_which_ended_is_not_waited_for(self):
        # From the end of rustc to the end of the wrapper, not the time to start both : the machine can be busy. The best of
        # three, for the same reason.
        waited = []
        for _ in range(3):
            _, (run,) = self.compile("am_server", takes=0.2)
            waited.append(time.time() - run["ended"])
        self.assertLess(min(waited), 0.4)


class OldStatesTests(unittest.TestCase):
    def test_what_an_earlier_form_of_a_crate_left_goes_after_a_build(self):
        with tempfile.TemporaryDirectory() as folder:
            quick = Path(folder) / "a b" / "x86_64-unknown-linux-gnu" / "quick"

            def compiled(days, name, what=None):
                """What rustc kept (incremental/<crate>-<hash>), or what cargo keeps of <what> of a package."""
                (quick / name / "fingerprint").mkdir(parents=True)
                for file in [f"{what}.json", "invoked.timestamp"] if what else []:
                    (quick / name / "fingerprint" / file).touch()
                    os.utime(quick / name / "fingerprint" / file, (time.time() - days * 86400,) * 2)
                os.utime(quick / name, (time.time() - (40 if what else days) * 86400,) * 2)

            # The dependencies of am-core changed twice, the second time today.
            compiled(40, "incremental/am_core-old1")
            compiled(3, "incremental/am_core-old2")
            compiled(0, "incremental/am_core-new")
            compiled(3, "build/am-core/old", "lib-am_core")
            compiled(0, "build/am-core/new", "lib-am_core")
            compiled(0.1, "build/am-core/new2", "lib-am_core")
            # A program and a library of one package ; the only form there is ; a crate of crates.io, in two forms.
            compiled(9, "build/am-tools/library", "lib-am_tools")
            compiled(0, "build/am-tools/program", "bin-am_tools")
            compiled(40, "incremental/am_edge-one")
            compiled(40, "build/serde/one", "lib-serde")
            compiled(0, "build/serde/two", "lib-serde")
            before = {str(path.relative_to(quick)) for path in [*quick.glob("incremental/*"), *quick.glob("build/*/*")]}
            done = subprocess.run(["bash", "-c", '. "$1"; trap jobs_end EXIT; cargo_build "$2" true', "bash", str(WRAPPER.parent / "jobs.sh"),
                                   str(quick.parent.parent)], capture_output=True, text=True, check=False)
            self.assertEqual((done.returncode, done.stderr), (0, ""))
            left = {str(path.relative_to(quick)) for path in [*quick.glob("incremental/*"), *quick.glob("build/*/*")]}
            self.assertEqual(before - left, {"incremental/am_core-old1", "incremental/am_core-old2", "build/am-core/old"})

    def test_a_build_runs_once_more_only_where_that_helps(self):
        # What the first run says, whether there is a second one, and whether that has what rustc kept.
        for said, again, kept in (("error: internal compiler error: found an unstable fingerprint", True, False),
                                  ("error[E0463]: can't find crate for `tracing_subscriber`", True, True),
                                  ("rust-lld: error: cannot open /target/libam_core.rlib: No such file or directory", True, True),
                                  ("error[E0425]: cannot find value `x` in this scope", False, True)):
            with self.subTest(said=said), tempfile.TemporaryDirectory() as folder:
                state = Path(folder) / "x86_64-unknown-linux-gnu" / "quick" / "incremental" / "am_core-1"
                state.mkdir(parents=True)
                log, runs, cargo = (Path(folder) / name for name in ("log", "runs", "cargo"))
                log.write_text("error: internal compiler error (of the build before)\n")
                cargo.write_text(f"echo run >>{runs}\n[ $(wc -l <{runs}) = 1 ] || exit 0\n"
                                 f"echo {shlex.quote(said)} >>{log}\nexit 101\n")
                done = subprocess.run(["bash", "-c", '. "$1"; trap jobs_end EXIT; sleep() { :; }; job_log=$2 cargo_build "$3" bash "$4"', "bash",
                                       str(WRAPPER.parent / "jobs.sh"), str(log), folder, str(cargo)],
                                      capture_output=True, text=True, check=False)
                self.assertEqual((done.returncode, len(runs.read_text().split())), (0, 2) if again else (1, 1), done.stderr)
                self.assertEqual(state.is_dir(), kept)


if __name__ == "__main__":
    unittest.main()
