"""Tests of the plan of board.py : the builds it shows and times are the ones the scripts of a release start.
python3 -m unittest scripts/release/test_board.py (from the root of the repository)."""

from __future__ import annotations

import re
import sys
import types
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import board  # noqa: E402

PLATFORMS = ("linux-x64", "linux-arm64", "darwin-arm64", "win32-x64")


def plan(**more: str) -> dict[str, dict[str, str]]:
    """The builds of each platform, in the order the board shows them : the column of each, and its name."""
    arguments = {"platforms": ",".join(PLATFORMS), "context_linux": "", "context_mac": "", "sequential": "0", "panel": "build",
                 "check": "0", "clients": "0", "docker": "0", "profile": "dist", "pgo": "0", **more}
    _, _, columns, rows, _ = board.make_plan(types.SimpleNamespace(**arguments))
    for platform, cells in rows:
        assert [column for column in columns if column in cells] == list(cells), f"{platform} : {list(cells)} in {columns}"
    return {platform: {column: task.id.removeprefix(platform + "-") for column, task in cells.items()} for platform, cells in rows}


def jobs(script: str, family: str) -> set[str]:
    """The names of the cargo builds a script starts for a platform of this family."""
    text = (HERE / script).read_text()
    return set(re.findall(rf'job "{family}-\$(?:arch|1) (\w+)" "[^"]+" \\?\s*compile', text))


class PlanTests(unittest.TestCase):
    def test_one_build_makes_the_server_and_every_library(self):
        for profile in ("dist", "quick"):
            with self.subTest(profile):
                shown = plan(profile=profile)
                self.assertEqual(list(shown["linux-x64"].values()), ["build", "agent", "am_tools", "package"])
                self.assertEqual(shown["linux-arm64"], shown["linux-x64"])
                self.assertEqual(list(shown["win32-x64"].values()), ["build", "am_tools", "package"])
                self.assertEqual(shown["darwin-arm64"], shown["win32-x64"])

    def test_with_the_profiles_of_their_runs_linux_has_a_build_of_each(self):
        shown = plan(pgo="1")
        self.assertEqual(list(shown["linux-x64"].values()), ["pgo", "server", "libraries", "agent", "am_tools", "engine", "package"])
        # The others keep their one build, in the column of the server.
        self.assertEqual(shown["win32-x64"], {"server": "build", "am_tools": "am_tools", "package": "package"})
        self.assertEqual(shown["darwin-arm64"], shown["win32-x64"])

    def test_the_builds_are_the_ones_the_scripts_start(self):
        # Every build of a release with the profiles of the runs, and of one without them.
        for platform, script in zip(PLATFORMS, ("compile_linux.sh", "compile_linux.sh", "build_macos.sh", "compile_linux.sh")):
            with self.subTest(platform):
                shown = {build for pgo in "01" for build in plan(pgo=pgo)[platform].values()}
                self.assertEqual(shown - {"pgo", "package"}, jobs(script, platform.split("-")[0]))


if __name__ == "__main__":
    unittest.main()
