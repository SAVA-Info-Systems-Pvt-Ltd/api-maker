"""The engine of a project, from Python : found (AM_ENGINE_PATH, else the program on the PATH, else the npm launcher),
attached (the running one of the folder, else one started), described by its .run/engine.json."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
from pathlib import Path
from typing import Mapping, Optional

from ._names import ENGINE_PACKAGE


def project_folder(named: Optional[str] = None, cwd: Optional[str] = None) -> Optional[Path]:
    """The api_maker folder of the app : the one named, else ./api_maker. None when it holds no config.toml."""
    base = Path(cwd or os.getcwd())
    folder = (base / (named or os.environ.get("API_MAKER_PROJECT") or "api_maker")).resolve()
    return folder if (folder / "config.toml").is_file() else None


def engine_command(env: Optional[Mapping[str, str]] = None) -> list[str]:
    """How the engine's commands are run : `<program> project …` (AM_ENGINE_PATH, or api_maker_be on the PATH), else
    the npm launcher, which passes the verbs on."""
    env = os.environ if env is None else env
    named = env.get("AM_ENGINE_PATH")
    if named:
        return [named, "project"]
    program = shutil.which("api_maker_be")
    if program:
        return [program, "project"]
    if shutil.which("npx"):
        return ["npx", "--no-install", "api-maker"]
    raise RuntimeError(
        "The API Maker engine is not found : set AM_ENGINE_PATH to an api_maker_be program, or install the engine "
        f"package (npm install {ENGINE_PACKAGE})."
    )


def attach(folder: Path, env: Optional[Mapping[str, str]] = None) -> dict:
    """The running engine of a folder, else one started : what its .run/engine.json says (api, panel, keys, pid)."""
    command = engine_command(env) + ["attach", "--json", f"--dir={folder}"]
    done = subprocess.run(command, capture_output=True, text=True, env=dict(os.environ if env is None else env))
    if done.returncode != 0:
        raise RuntimeError(f"The engine could not be attached : {done.stderr.strip() or done.stdout.strip()}")
    start = done.stdout.find("{")
    if start < 0:
        raise RuntimeError(f"The engine did not describe itself : {done.stdout}")
    return json.loads(done.stdout[start:])
