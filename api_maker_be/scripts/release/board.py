#!/usr/bin/env python3
"""The board of a release : what scripts/release/release.sh shows while it builds, drawn in place in the terminal.

    python3 scripts/release/board.py --progress=<folder> --logs=<folder> --history=<file> --version=<version>
        --platforms=<platform>,… [--check=0|1] [--started=<seconds>] [--parent=<pid>]
        [--mode=auto|live|plain] [--context-linux=<jobs>/<places>] [--context-mac=<jobs>/<places>]
        [--sequential=0|1] [--kept=<platform>,…] [--pgo=0|1] [--profile=<cargo profile>]

One cargo build of a platform makes its server and every library, the column build. With --pgo=1 a Linux platform has the
profiles of its runs made first (the column pgo, scripts/release/pgo.sh run by build.sh) : at once, one Linux platform after
the other, and every build of Linux and Windows after them (they compile in one container). Its server, its libraries and
its library of the engine then are a build each, with a profile of their own. The one build of the other platforms stands in
the column of the server then.

With --sequential=1 the platforms build one after the other, in their order, and the builds of each platform one after
the other too, in the order of the columns, then its package ; --kept names the platforms a resumed release built before
(shown done, kept, and never timed).

Every step of a release is a task : the steps of release.sh itself, and the builds of the scripts it starts (build.sh
and compile_linux.sh in Docker, build_macos.sh), which run at once. They tell the board what they do with the files
`progress` of jobs.sh writes into the progress folder : <id>.wait (it waits for another step first), <id>.start (with
the name of its log), <id>.end (with its exit status). Each cargo build writes its messages there too (<id>.units,
--message-format=json-render-diagnostics), and lto_places.pl each of its LTO links (<id>.lto.<crate>) and of its
compilations which take a place too (<id>.heavy.<crate>, am_core) ;
release.sh writes `notes` (lines to show) and, when it ends, `finished` (its exit status).

On a terminal the board is drawn in place : the release, how much of it is done, when it started and when it should
end ; the steps before and after the builds ; one row per platform with a column per build, which run at once (○ waits
for its turn, ◔ ◑ ◕ fill while it runs, ✔ done, ✖ failed) ; and what each running step does now (the crates cargo
compiles, its LTO links). The lines above it say what ended, when. Elsewhere (a file, a pipe, AM_RELEASE_BOARD=plain)
only those lines are written, with every minute what runs.

The time a step should take is the time it took the last times on this machine (<history>), with the same numbers of
compilations and LTO places : a cargo build is compared with the builds which compiled as many crates of their own
(the crates fresh in its target folder are known in its first seconds). A cargo build which has not started compiles
as large a part of its crates as the builds of this release which started ; when its context never compiled that
many, the builds of the other contexts count too, scaled by the pace of the builds of this release which ended. With
lanes (release.sh --balanced, /lanes-<n> in the context) a cargo build starts once a lane of its machine is free.
A step never seen yet takes a time of DEFAULTS.
"""

import argparse
import json
import math
import os
import re
import shutil
import signal
import sys
import time
import traceback

SPINNER = "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏"
MARGIN = "  "
ESCAPES = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[@-_]")
LONG_PATHS = re.compile(r"(?:/[^\s/:'\"(),]+){2,}/([^\s/:'\"(),]+)")
COMPILING = re.compile(r"^\s*Compiling (\S+) v\d")
WARNINGS = re.compile(r"^warning: .*generated (\d+) warnings?")
PACKAGE_ID = re.compile(r'"package_id":"([^"]*)"')
TARGET_KIND = re.compile(r'"kind":\[([^\]]*)\]')

# The seconds a step takes when it never ran on this machine : a release of changed sources, the default settings.
DEFAULTS = {
    "tools": 2, "sources": 4, "npm-main": 3, "builder-image": 3, "rust-targets": 2,
    "agent": 60, "am_tools": 420, "package": 40, "check": 30, "publish": 10,
    # The server, the agent libraries and the library of the engine : one build of a platform.
    "build": 1500,
    # The same build with the profile quick, compiled the first time (a release of a few changed lines takes a tenth of it :
    # the history says so after one).
    "quick": 900,
    # A build of each with the profile of its runs : the library of the engine is the whole engine, as long as the server.
    "server": 600, "libraries": 900, "engine": 600,
    # The Docker image of both processors, made of the archives of Linux (scripts/release/docker/image.sh) : its
    # packages of Debian under the emulation of amd64 the first time.
    "docker-image": 300,
    # The clients of every language (scripts/release/clients.sh) : npm pack, python -m build, cargo package, dotnet
    # pack, the Maven bundle of Gradle.
    "clients": 120,
    # The profiles of the runs of a Linux platform the first time (scripts/release/pgo.sh) : its server, libraries and
    # library of the engine which count, built and trained.
    "pgo": 3000,
}

# name : (16 colors, 256 colors, 24-bit color). Colors which read on a dark and on a light terminal.
STYLES = {
    "bold": ("1", "1", None),
    "dim": ("2", "38;5;246", (139, 148, 158)),
    "faint": ("2", "38;5;239", (62, 68, 76)),
    "ok": ("32", "38;5;71", (63, 185, 80)),
    "fail": ("31", "38;5;203", (248, 81, 73)),
    "run": ("36", "38;5;75", (88, 166, 255)),
    "wait": ("33", "38;5;179", (210, 153, 34)),
    "accent": ("35", "38;5;141", (188, 140, 255)),
}
BAR_FROM = STYLES["run"][2]
BAR_TO = STYLES["ok"][2]


def clock(seconds):
    """1:02:03, 12:04, 0:07"""
    seconds = max(0, int(seconds))
    hours, rest = divmod(seconds, 3600)
    minutes, seconds = divmod(rest, 60)
    return "%d:%02d:%02d" % (hours, minutes, seconds) if hours else "%d:%02d" % (minutes, seconds)


def spoken(seconds):
    """1 h 05 min, 17 min, 40 s"""
    seconds = max(0, int(math.ceil(seconds)))
    if seconds >= 3600:
        minutes = int(math.ceil(seconds / 60.0))
        return "%d h %02d min" % (minutes // 60, minutes % 60)
    if seconds >= 60:
        return "%d min" % int(math.ceil(seconds / 60.0))
    return "%d s" % seconds


def hour(moment, seconds=False):
    return time.strftime("%H:%M:%S" if seconds else "%H:%M", time.localtime(moment))


def clean(text):
    """A line of a log as a terminal shows it : no escape sequence, what follows its last carriage return."""
    text = ESCAPES.sub("", text)
    pieces = [piece for piece in text.split("\r") if piece.strip()]
    return pieces[-1].rstrip() if pieces else ""


def shorten(text):
    """The folders of a path go : …/api-maker-4.0.0-linux-x64.tar.gz is api-maker-4.0.0-linux-x64.tar.gz."""
    return LONG_PATHS.sub(r"\1", text).strip()


def package_name(package_id):
    """The name of a package in the messages of cargo : path+file:///src/crates/am-core#4.0.0,
    registry+https://…#serde@1.0.210, or the old form `serde 1.0.210 (registry+…)`."""
    if "#" in package_id:
        location, fragment = package_id.rsplit("#", 1)
        if "@" in fragment:
            return fragment.split("@", 1)[0]
        return location.rstrip("/").rsplit("/", 1)[-1]
    return package_id.split(" ", 1)[0]


# ---- Lines : lists of (text, style), painted once they fit.

def width_of(line):
    return sum(len(text) for text, _ in line)


def fit(line, width):
    """The line cut to <width> characters, … where it was cut."""
    kept, used = [], 0
    for text, style in line:
        if used + len(text) <= width:
            kept.append((text, style))
            used += len(text)
            continue
        room = width - used
        if room > 0:
            kept.append(((text[:room - 1] + "…") if room > 1 else "…", style))
        break
    return kept


def pad(line, width):
    line = fit(line, width)
    return line + [(" " * (width - width_of(line)), None)]


class Painter:
    """The escape sequences of the colors the terminal has : none (0), 16 (1), 256 (2), 24-bit (3)."""

    def __init__(self, depth):
        self.depth = depth

    def code(self, style):
        if not style or not self.depth:
            return ""
        if isinstance(style, tuple):
            if self.depth == 3:
                return "\x1b[38;2;%d;%d;%dm" % style
            style = "run"
        codes = []
        for name in style.split("+"):
            basic, extended, rgb = STYLES[name]
            codes.append("38;2;%d;%d;%d" % rgb if self.depth == 3 and rgb else extended if self.depth >= 2 else basic)
        return "\x1b[%sm" % ";".join(codes)

    def paint(self, line):
        out = []
        for text, style in line:
            if not text:
                continue
            code = self.code(style)
            out.append(code + text + "\x1b[0m" if code else text)
        return "".join(out)


def color_depth(stream, live):
    if os.environ.get("NO_COLOR") or os.environ.get("TERM") == "dumb":
        return 0
    if not live and not stream.isatty():
        return 0
    if os.environ.get("COLORTERM", "").lower() in ("truecolor", "24bit"):
        return 3
    return 2 if "256" in os.environ.get("TERM", "") else 1


# ---- What the steps write

class Tail:
    """The lines a growing file gained since it was read last."""

    def __init__(self, path):
        self.path = path
        self.offset = 0
        self.rest = b""

    def lines(self, most=4 << 20):
        try:
            size = os.stat(self.path).st_size
            if size < self.offset:
                self.offset, self.rest = 0, b""
            if size == self.offset:
                return []
            with open(self.path, "rb") as file:
                file.seek(self.offset)
                data = file.read(most)
        except OSError:
            return []
        self.offset += len(data)
        pieces = (self.rest + data).split(b"\n")
        self.rest = pieces.pop()
        return [piece.decode("utf-8", "replace") for piece in pieces]


class Log:
    """What the log of a step says : its last line, the crates cargo compiles now, the warnings. (Not its LTO
    links : cargo prints again what rustc printed when a crate is fresh, and no link runs then. They are files of
    lto_places.pl : Board.read_links.)"""

    def __init__(self, path):
        self.tail = Tail(path)
        self.last = ""
        self.compiling = {}
        self.warnings = 0

    def read(self, now):
        for raw in self.tail.lines():
            line = clean(raw)
            if not line:
                continue
            self.last = line
            match = COMPILING.match(line)
            if match:
                self.compiling.pop(match.group(1), None)
                self.compiling[match.group(1)] = now
                continue
            match = WARNINGS.match(line)
            if match:
                self.warnings += int(match.group(1))
        partial = clean(self.tail.rest.decode("utf-8", "replace"))
        if partial:
            self.last = partial


class Units:
    """The messages of a cargo build (--message-format=json) : the units it has, fresh or built, and the packages
    built since the last read."""

    def __init__(self, path):
        self.tail = Tail(path)
        self.artifacts = self.fresh = self.dirty = self.scripts = 0
        self.finished = False

    @property
    def total(self):
        return self.artifacts + self.scripts

    def read(self):
        built = []
        for line in self.tail.lines():
            if '"reason":"compiler-artifact"' in line:
                self.artifacts += 1
                if '"fresh":true' in line:
                    self.fresh += 1
                    continue
                self.dirty += 1
                package, kind = PACKAGE_ID.search(line), TARGET_KIND.search(line)
                if package and not (kind and "custom-build" in kind.group(1)):
                    built.append(package_name(package.group(1)))
            elif '"reason":"build-script-executed"' in line:
                self.scripts += 1
            elif '"reason":"build-finished"' in line:
                self.finished = True
        return built


class Part:
    """The marks of one job : a task is one job, or several one after the other (the files of a platform checked in
    the container, then packed on this machine)."""

    def __init__(self):
        self.wait = self.start = self.end = None
        self.log = None
        self.code = None


class Task:
    def __init__(self, id, title, deps=(), parts=None, kind="step", default=10.0, context=None, machine=None):
        self.id = id
        self.title = title
        self.deps = list(deps)
        self.parts = list(parts or [id])
        self.kind = kind
        self.default = float(default)
        self.context = context
        # Where a cargo build runs (docker : Linux and Windows, in one container ; mac) and the cargo builds which run
        # at once there (release.sh --balanced : the lanes of jobs.sh in_lane ; 0 : every build at once).
        self.machine = machine
        self.lanes = lanes_of(context) if kind == "cargo" else 0


def lanes_of(context):
    """The lanes a context names (<jobs>/<places>/…/lanes-<n>, release.sh --balanced) : 0 when it names none."""
    found = re.search(r"/lanes-(\d+)(?:/|$)", context or "")
    return int(found.group(1)) if found else 0


def make_plan(arguments):
    """The tasks of the release in the order they can run (each after its dependencies), the steps before the builds,
    the columns and rows of the builds, the steps after."""
    platforms = [platform for platform in arguments.platforms.split(",") if platform]
    families = {platform.split("-", 1)[0] for platform in platforms}
    linux_context = arguments.context_linux or None
    mac_context = arguments.context_mac or None
    tasks, before, rows, after = [], [], [], []

    def add(task, place=None):
        tasks.append(task)
        if place is not None:
            place.append(task)
        return task

    sequential = arguments.sequential == "1"
    add(Task("tools", "tools", default=DEFAULTS["tools"]), before)
    add(Task("sources", "sources", ["tools"], default=DEFAULTS["sources"]), before)
    # One after the other : the npm package, then each platform once the one before it is packed.
    add(Task("npm-main", "npm package", ["sources"], default=DEFAULTS["npm-main"]), before)
    if families & {"linux", "win32"}:
        add(Task("builder-image", "builder image", ["sources"], default=DEFAULTS["builder-image"],
                 context=linux_context), before)
    if "darwin" in families:
        add(Task("rust-targets", "Rust targets", ["sources"], default=DEFAULTS["rust-targets"], context=mac_context),
            before)
    # The profiles of the runs of Linux (build.sh, before it compiles : one platform after the other) : the first column of
    # a Linux platform.
    pgo = arguments.pgo == "1" and "linux" in families
    # The cargo builds of a platform : one makes the server and every library, unless each has a profile of its runs (Linux).
    quick = arguments.profile == "quick"
    apart = ["server", "libraries"] if pgo else []
    engines = ["engine"] if pgo else []
    columns = ((["pgo"] if pgo else []) + (apart or ["build"]) + (["agent"] if "linux" in families else []) + ["am_tools"]
               + engines + ["package"])
    # At once, the builds of Linux and Windows run in one container once every profile is made : those come first.
    trainings = {}
    if pgo and not sequential:
        previous = []
        for platform in platforms:
            if platform.startswith("linux-"):
                trainings[platform] = add(Task(platform + "-pgo", platform + " pgo", ["builder-image"] + previous,
                                               default=DEFAULTS["pgo"], context=linux_context))
                previous = [trainings[platform].id]
    packages = []
    # At once, the container takes the builds of Linux before those of Windows (compile_linux.sh) : the turns of their
    # lanes (release.sh --balanced) go in that order, whatever the order of --platforms. The rows keep that order.
    order = platforms if sequential else sorted(platforms, key=lambda platform: not platform.startswith("linux-"))
    for platform in order:
        family = platform.split("-", 1)[0]
        mac = family == "darwin"
        context = mac_context if mac else linux_context
        # The build of each column.
        linux = family == "linux"
        builds = {build: build for build in apart} if apart and linux else {"server" if apart else "build": "build"}
        builds.update({build: build for build in (["agent"] if linux else []) + ["am_tools"] + (engines if linux else [])})
        first = ["rust-targets" if mac else "builder-image"] + ((packages[-1:] or ["npm-main"]) if sequential else [])
        cells = {}
        if pgo and family == "linux":
            if sequential:
                # One after the other : the first build of the platform.
                cells["pgo"] = add(Task(platform + "-pgo", platform + " pgo", first, default=DEFAULTS["pgo"],
                                        context=context))
                first = [cells["pgo"].id]
            else:
                cells["pgo"] = trainings[platform]
        if trainings and family in ("linux", "win32"):
            first = first + [task.id for task in trainings.values()]
        for column, build in builds.items():
            cells[column] = add(Task(platform + "-" + build, platform + " " + build, first, kind="cargo",
                                     default=DEFAULTS["quick" if quick and build == "build" else build],
                                     context=context, machine="mac" if mac else "docker"))
            # One after the other : the next build of the platform once this one ended.
            if sequential:
                first = [cells[column].id]
        # Linux and Windows : the files are checked in the container, then packed here.
        parts = [platform + "-package"] if mac else [platform + "-files", platform + "-package"]
        deps = [cells[column].id for column in builds]
        cells["package"] = add(Task(platform + "-package", platform + " package", deps, parts=parts,
                                    default=DEFAULTS["package"], context=context))
        packages.append(cells["package"].id)
        rows.append((platform, cells))
    if not pgo and not sequential:
        # The build of every platform starts first, then the short ones next to them (compile_linux.sh).
        first = next(index for index, task in enumerate(tasks) if task.kind == "cargo")
        long_ones = [task for task in tasks if task.kind == "cargo" and task.id.endswith("-build")]
        others = [task for task in tasks[first:] if task not in long_ones]
        tasks[first:] = long_ones + others
    rows.sort(key=lambda row: platforms.index(row[0]))
    last = packages + ["npm-main"]
    if arguments.check == "1":
        add(Task("check", "checks", last, default=DEFAULTS["check"]), after)
        last = last + ["check"]
    # The clients of every language, packed from the sources while the platforms compile ; one after the other, once the
    # platforms are packed.
    if arguments.clients == "1":
        add(Task("clients", "clients", last if sequential else ["sources"], default=DEFAULTS["clients"]),
            after if sequential else before)
        last = last + ["clients"]
    # The Docker image : made of the archives of Linux, as soon as they are packed ; one after the other, once every
    # platform is.
    if arguments.docker == "1" and "linux" in families:
        of_linux = [package for package in packages if package.startswith("linux-")]
        add(Task("docker-image", "Docker image", packages if sequential else of_linux, default=DEFAULTS["docker-image"]),
            after)
        last = last + ["docker-image"]
    add(Task("publish", "publish folder", last, default=DEFAULTS["publish"]), after)
    return tasks, before, columns, rows, after


class History:
    """The times of the steps of the last releases of this machine : {task: [{at, seconds, context, units, dirty}]}."""

    KEEP = 12

    def __init__(self, path):
        self.path = path
        try:
            with open(path, encoding="utf-8") as file:
                data = json.load(file)
            self.data = data if isinstance(data, dict) else {}
        except (OSError, ValueError):
            self.data = {}

    def observations(self, task):
        entries = [entry for entry in self.data.get(task.id, []) if isinstance(entry, dict)
                   and isinstance(entry.get("seconds"), (int, float))]
        same = [entry for entry in entries if entry.get("context") == task.context]
        return same or entries

    def counted(self, task, dirty=None):
        """The builds of a cargo task which counted their crates (units, dirty). With <dirty> : those of the same
        context when one of them compiled at least as many crates of its own, else those of every context too (the
        same context last, so that it wins at the same count) : a release which compiled nothing (every crate fresh,
        a few seconds) never stands for one which compiles a few crates or all of them."""
        entries = [entry for entry in self.data.get(task.id, []) if isinstance(entry, dict)
                   and isinstance(entry.get("seconds"), (int, float))
                   and isinstance(entry.get("units"), int) and isinstance(entry.get("dirty"), int)]
        same = [entry for entry in entries if entry.get("context") == task.context]
        if dirty is None:
            return same or entries
        if any(entry["dirty"] >= dirty for entry in same):
            return same
        return [entry for entry in entries if entry.get("context") != task.context] + same

    def record(self, task, seconds, units=None):
        entry = {"at": int(time.time()), "seconds": round(seconds, 1)}
        if task.context:
            entry["context"] = task.context
        if units is not None and units.total:
            entry["units"] = units.total
            entry["dirty"] = units.dirty
        entries = [item for item in self.data.get(task.id, []) if isinstance(item, dict)] + [entry]
        self.data[task.id] = entries[-self.KEEP:]

    def save(self):
        if not self.path:
            return
        temporary = "%s.%d" % (self.path, os.getpid())
        try:
            with open(temporary, "w", encoding="utf-8") as file:
                json.dump(self.data, file, indent=1, sort_keys=True)
            os.replace(temporary, self.path)
        except OSError:
            pass


def interpolate(observations, dirty):
    """The seconds of a build of <dirty> crates to compile, between the builds seen (by the logarithm of the count :
    5 or 9 crates is about the same build, 600 is another)."""
    latest = {}
    for entry in observations:
        latest[entry["dirty"]] = float(entry["seconds"])
    points = sorted((math.log1p(count), seconds) for count, seconds in latest.items())
    x = math.log1p(max(dirty, 0))
    if x <= points[0][0]:
        return points[0][1]
    for (x0, y0), (x1, y1) in zip(points, points[1:]):
        if x <= x1:
            return y0 + (y1 - y0) * (x - x0) / (x1 - x0) if x1 > x0 else y1
    return points[-1][1]


def alive(pid):
    if not pid:
        return True
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except OSError:
        return True
    return True


class Board:
    def __init__(self, arguments):
        self.progress = arguments.progress
        self.logs_folder = arguments.logs
        self.version = arguments.version
        # The edition the release builds, shown after the name (release.sh --edition) : none, nothing shown.
        self.edition = arguments.edition.strip()
        self.name = "API Maker v4" + (" " + self.edition if self.edition else "")
        self.platforms = [platform for platform in arguments.platforms.split(",") if platform]
        self.started = arguments.started or time.time()
        self.parent = arguments.parent
        self.tasks, self.before, self.columns, self.rows, self.after = make_plan(arguments)
        # What a resumed release built before : every task of those platforms, and the builder image or the targets of
        # Rust when only those platforms needed them.
        kept = {platform for platform in arguments.kept.split(",") if platform}
        self.kept = {task.id for platform, cells in self.rows if platform in kept for task in cells.values()}
        for step in ("builder-image", "rust-targets"):
            users = [task.id for task in self.tasks if step in task.deps]
            if users and all(user in self.kept for user in users):
                self.kept.add(step)
        self.history = History(arguments.history)
        out = sys.stdout
        mode = arguments.mode
        self.live = mode == "live" or mode == "auto" and out.isatty() and os.environ.get("TERM") != "dumb"
        self.painter = Painter(color_depth(out, self.live))
        self.out = getattr(out, "buffer", out)
        self.silent = False
        self.parts = {}
        self.seen = set()
        self.logs = {}
        self.units = {}
        self.links = {}
        for task in self.tasks:
            if task.kind == "cargo":
                for part in task.parts:
                    self.units[part] = Units(os.path.join(self.progress, part + ".units"))
        self.notes = Tail(os.path.join(self.progress, "notes"))
        self.states = {task.id: ("pending", None, None) for task in self.tasks}
        self.events = []
        self.eta = None
        self.fraction = 0.0
        self.code = None
        self.ended = None
        self.terminated = False
        self.drawn = []
        self.title = None
        self.last_status = time.time()

    # ---- Reading

    def read_marks(self, now):
        try:
            names = os.listdir(self.progress)
        except OSError:
            return
        for name in names:
            stem, _, event = name.rpartition(".")
            if event not in ("wait", "start", "end") or not stem or (stem, event) in self.seen:
                continue
            try:
                with open(os.path.join(self.progress, name), encoding="utf-8", errors="replace") as file:
                    fields = file.read().split()
            except OSError:
                continue
            if not fields:
                continue
            self.seen.add((stem, event))
            part = self.parts.setdefault(stem, Part())
            try:
                moment = min(float(fields[0]), now)
            except ValueError:
                moment = now
            if event == "wait":
                part.wait = moment
            elif event == "start":
                part.start = moment
                if len(fields) > 1:
                    part.log = os.path.basename(fields[1])
            else:
                part.end = moment
                try:
                    part.code = int(fields[1]) if len(fields) > 1 else 0
                except ValueError:
                    part.code = 1

    def read_links(self):
        """The LTO links of each cargo build, as lto_places.pl writes them : <part>.lto.<crate>, one line :
        waits <since> | runs <since> <GB> | ended <since> <seconds> <GB> <seconds waited> | killed … ; the same for
        the compilations which take a place too (<part>.heavy.<crate>), by (kind, crate)."""
        try:
            names = os.listdir(self.progress)
        except OSError:
            return
        for name in names:
            part, separator, link = name.partition(".lto.")
            kind = "lto"
            if not separator:
                part, separator, link = name.partition(".heavy.")
                kind = "heavy"
            if not separator or part not in self.units or "." in link:
                continue
            try:
                with open(os.path.join(self.progress, name), encoding="utf-8", errors="replace") as file:
                    fields = file.read().split()
                record = [fields[0]] + [float(field) for field in fields[1:]]
            except (OSError, ValueError, IndexError):
                continue
            self.links.setdefault(part, {})[(kind, link)] = record

    def links_of(self, task, state, kind="lto"):
        """The links of the task (<kind> heavy : its compilations which take a place) in <state> (waits, runs,
        ended), by crate."""
        found = {}
        for part in task.parts:
            for (of, link), record in self.links.get(part, {}).items():
                if of == kind and record[0] == state:
                    found[link] = record
        return found

    def state_now(self, task):
        """pending, waiting, running, done, failed (stopped : running or waiting when the release stopped), kept
        (built by the release before it was resumed), with when it started and ended."""
        if task.id in self.kept:
            return "kept", None, None
        parts = [self.parts.get(name) for name in task.parts]
        starts = [part.start for part in parts if part is not None and part.start is not None]
        ends = [part.end for part in parts if part is not None and part.end is not None]
        codes = [part.code for part in parts if part is not None and part.end is not None]
        begin = min(starts + ends) if starts or ends else None
        stopped = self.code is not None and self.code != 0
        if any(code != 0 for code in codes):
            return "failed", begin, max(ends)
        if len(ends) == len(parts):
            return "done", begin, max(ends)
        if begin is not None:
            return ("stopped", begin, self.ended) if stopped else ("running", begin, None)
        if any(part is not None and part.wait is not None for part in parts):
            return ("stopped", None, None) if stopped else ("waiting", None, None)
        return "pending", None, None

    def scan(self, now):
        self.read_marks(now)
        self.read_links()
        for task in self.tasks:
            for name in task.parts:
                part = self.parts.get(name)
                if part is not None and part.log and part.log not in self.logs:
                    self.logs[part.log] = Log(os.path.join(self.logs_folder, part.log))
        # The logs first : cargo says it compiles a crate before it says the crate is built.
        for log in self.logs.values():
            log.read(now)
        for name, units in self.units.items():
            built = units.read()
            part = self.parts.get(name)
            log = self.logs.get(part.log) if part is not None and part.log else None
            if log is not None:
                for package in built:
                    log.compiling.pop(package, None)
        for raw in self.notes.lines():
            self.event([(clean(raw) or " ", "")])
        for task in self.tasks:
            before = self.states[task.id][0]
            state = self.state_now(task)
            self.states[task.id] = state
            if state[0] != before and state[0] in ("done", "failed"):
                self.task_event(task, state)
        self.eta = self.estimate(now)

    def read_finished(self):
        try:
            with open(os.path.join(self.progress, "finished"), encoding="utf-8") as file:
                return int(file.read().split()[0])
        except (OSError, ValueError, IndexError):
            return None

    # ---- Times

    def expected(self, task, now):
        """The seconds the task should take."""
        if task.kind == "cargo":
            seconds = self.cargo_expected(task, now)
            if seconds is not None:
                return seconds
        observations = self.history.observations(task)
        if not observations:
            return task.default
        if task.kind == "cargo":
            return float(observations[-1]["seconds"])
        recent = sorted(entry["seconds"] for entry in observations[-3:])
        return float(recent[len(recent) // 2])

    def crates_of(self, task, now):
        """(crates of its own to compile, crates in all) of a cargo build of this release which runs (since 5 seconds :
        cargo has said which crates are fresh) or ended ; None before."""
        units = self.units.get(task.parts[0])
        state, start, _ = self.states[task.id]
        if units is None or not units.total:
            return None
        if state == "done" or units.finished:
            return units.dirty, units.total
        if state != "running" or now - start < 5:
            return None
        counted = self.history.counted(task)
        last = counted[-1]["units"] if counted else units.total
        return max(units.dirty, last - units.fresh - units.scripts), max(units.total, last)

    def cargo_expected(self, task, now):
        """The seconds a cargo build should take, by the crates it compiles (None : no build of it counted them yet).
        A running build knows them ; one which has not started yet compiles as large a part of its crates as the
        builds of this release which started (the same sources) ; with none started yet, as the last build of it which
        compiled something (a release follows a change of the sources)."""
        if not self.history.counted(task):
            return None
        state, start, _ = self.states[task.id]
        units = self.units.get(task.parts[0])
        if state == "running":
            if units is None or not units.total or now - start < 5:
                return None
            if units.finished:
                return now - start + 1
            dirty = self.crates_of(task, now)[0]
            if dirty <= 0:
                return now - start + 2
        elif state in ("pending", "waiting"):
            counted = self.history.counted(task)
            parts = [crates for other in self.tasks if other.kind == "cargo" and other is not task
                     for crates in [self.crates_of(other, now)] if crates and crates[1]]
            if parts:
                dirty = int(round(max(dirty / float(total) for dirty, total in parts) * counted[-1]["units"]))
            else:
                compiled = [entry for entry in counted if entry["dirty"] > 0]
                dirty = (compiled or counted)[-1]["dirty"]
        else:
            return None
        return interpolate(self.history.counted(task, dirty), dirty) * self.pace(task.machine)

    def pace(self, machine):
        """How much longer than the last releases the cargo builds of this release take (0.5 : half the time), on
        <machine> when one of its builds ended, else on any machine, else 1 : the time of the builds which ended,
        against what the builds before them took for as many crates (another number of compilations, lanes, a machine
        busier or less so)."""
        took = {}
        should = {}
        for task in self.tasks:
            state, start, end = self.states[task.id]
            units = self.units.get(task.parts[0])
            if task.kind != "cargo" or state != "done" or start is None or units is None or not units.total:
                continue
            counted = self.history.counted(task, units.dirty)
            if not counted:
                continue
            took[task.machine] = took.get(task.machine, 0.0) + end - start
            should[task.machine] = should.get(task.machine, 0.0) + interpolate(counted, units.dirty)
        if should.get(machine, 0) < 30:
            machine = None
            took = {None: sum(took.values())}
            should = {None: sum(should.values())}
        if should.get(machine, 0) < 30:
            return 1.0
        return min(4.0, max(0.25, took[machine] / should[machine]))

    def remaining(self, task, now):
        elapsed = now - self.states[task.id][1]
        expected = self.expected(task, now)
        # Late : it ends soon, how soon is not known.
        return max(expected - elapsed, 3 + 0.2 * max(0.0, elapsed - expected))

    def estimate(self, now):
        """When the release should end : every task after its dependencies, at the time it should take. A cargo build
        of a machine with lanes (release.sh --balanced) starts once a lane is free there too : the builds which run
        hold one each until they end, the others take the first lane free in their turn (jobs.sh in_lane)."""
        finish = {}
        lanes = {}
        for task in self.tasks:
            state, _, end = self.states[task.id]
            if state in ("done", "failed"):
                finish[task.id] = end
            elif state == "kept":
                finish[task.id] = now
            elif state == "running":
                finish[task.id] = now + self.remaining(task, now)
                if task.lanes:
                    lanes.setdefault(task.machine, []).append(finish[task.id])
        for task in self.tasks:
            if task.id in finish:
                continue
            ready = max([now] + [finish[dep] for dep in task.deps if dep in finish])
            if task.lanes:
                free = lanes.setdefault(task.machine, [])
                free.extend([now] * (task.lanes - len(free)))
                free.sort()
                ready = max(ready, free.pop(0))
                finish[task.id] = ready + self.expected(task, now)
                free.append(finish[task.id])
            else:
                finish[task.id] = ready + self.expected(task, now)
        return max(finish.values()) if finish else now

    def fraction_of(self, task, now):
        state, start, _ = self.states[task.id]
        if state == "done":
            return 1.0
        if state != "running":
            return 0.0
        return min(0.99, (now - start) / max(1.0, self.expected(task, now)))

    # ---- Pieces of the board

    def icon(self, task, state, now):
        if state == "running":
            fraction = self.fraction_of(task, now)
            return ("◔" if fraction < 1 / 3.0 else "◑" if fraction < 2 / 3.0 else "◕"), "run"
        return {
            "pending": ("○", "faint"),
            "waiting": ("◌", "wait"),
            "done": ("✔", "ok"),
            "failed": ("✖", "fail"),
            "stopped": ("⊘", "wait"),
            "kept": ("✔", "dim"),
        }[state]

    def time_of(self, task, state, start, end, now):
        if start is None:
            return None
        if state == "running":
            late = now - start > self.expected(task, now)
            return clock(now - start), "wait" if late else "run"
        if state == "failed":
            return clock(end - start), "fail"
        return clock((end or now) - start), "dim"

    def item(self, task, now):
        state, start, end = self.states[task.id]
        icon = self.icon(task, state, now)
        style = "fail" if state == "failed" else "dim" if state in ("pending", "waiting", "stopped", "kept") else ""
        line = [icon, (" ", None), (task.title, style)]
        when = self.time_of(task, state, start, end, now)
        if when:
            line += [(" ", None), when]
        elif state == "kept":
            line.append((" kept", "dim"))
        return line

    def strip(self, tasks, now, width):
        lines, current = [], []
        for task in tasks:
            item = self.item(task, now)
            if current and width_of(current) + 3 + width_of(item) > width:
                lines.append(current)
                current = []
            if current:
                current.append(("   ", None))
            current += item
        if current:
            lines.append(fit(current, width))
        return lines

    def bar(self, fraction, width, style=None):
        fraction = min(max(fraction, 0.0), 1.0)
        cells = fraction * width
        full = int(cells)
        head = full < width and cells - full >= 0.5
        line = []
        if style is None and self.painter.depth == 3:
            for index in range(full + (1 if head else 0)):
                mix = index / float(max(1, width - 1))
                color = tuple(int(a + (b - a) * mix) for a, b in zip(BAR_FROM, BAR_TO))
                line.append(("╸" if head and index == full else "━", color))
        else:
            line.append(("━" * full, style or "run"))
            if head:
                line.append(("╸", style or "run"))
        rest = width - full - (1 if head else 0)
        line.append((("━" if self.painter.depth else "─") * rest, "faint"))
        return line

    def cell(self, task, now, width):
        if task is None:
            return [(" " * width, None)]
        state, start, end = self.states[task.id]
        line = [self.icon(task, state, now)]
        when = self.time_of(task, state, start, end, now)
        if when:
            line += [(" ", None), when]
        if state == "waiting":
            line.append((" waits", "dim"))
        elif state == "kept":
            line.append((" kept", "dim"))
        elif state == "running":
            room = min(10, width - width_of(line) - 3)
            if room >= 4:
                line += [(" ", None)] + self.bar(self.fraction_of(task, now), room, "run")
        return pad(line, width)

    def matrix(self, now, width):
        label = max(len(platform) for platform, _ in self.rows) + 3
        size = max(10, min(24, (width - label) // len(self.columns)))
        lines = [fit([(" " * label, None)] + [(name.ljust(size), "dim") for name in self.columns], width)]
        for platform, cells in self.rows:
            line = [(platform.ljust(label), "bold")]
            for column in self.columns:
                line += self.cell(cells.get(column), now, size)
            lines.append(fit(line, width))
        return lines

    def running_part(self, task):
        found = None
        for name in task.parts:
            part = self.parts.get(name)
            if part is not None and part.start is not None and part.end is None:
                if found is None or part.start >= found[1].start:
                    found = (name, part)
        return found

    def detail(self, task, now):
        """What the task does now : the LTO links of its cargo, the crates it compiles, else its last line."""
        running = self.running_part(task)
        if running is None:
            return [("waits for its turn", "dim")]
        name, part = running
        log = self.logs.get(part.log) if part.log else None
        units = self.units.get(name)
        if task.kind == "cargo" and log is not None:
            running, waiting = self.links_of(task, "runs"), self.links_of(task, "waits")
            if running:
                links = sorted(running.items(), key=lambda item: item[1][1])
                text = ", ".join("%s %s%s" % (link, clock(now - record[1]), " %.1f GB" % record[2] if record[2] else "")
                                 for link, record in links)
                line = [("LTO ", "accent"), (text, "")]
                if waiting:
                    line.append(("  ·  %d waiting for a place" % len(waiting), "dim"))
                return line
            if log.compiling:
                # The crates cargo said it compiles last (a crate with a build script is said when that script
                # compiles, long before the crate itself : no time of its own).
                line = [("compiling ", "dim"), (", ".join(list(log.compiling)[-3:]), "")]
                # A crate which takes a place (am_core) : how long it has run and its memory, or that it waits.
                for link, record in sorted(self.links_of(task, "runs", "heavy").items()):
                    line.append(("  ·  %s %s%s" % (link, clock(now - record[1]),
                                                   " %.1f GB" % record[2] if record[2] else ""), "dim"))
                for link, record in sorted(self.links_of(task, "waits", "heavy").items()):
                    line.append(("  ·  %s waits for a place %s" % (link, clock(now - record[1])), "wait"))
                if units is not None and units.dirty:
                    counted = [entry for entry in self.history.observations(task) if isinstance(entry.get("units"), int)]
                    built = "%d built" % units.dirty
                    if counted:
                        built = "%d of ~%d built" % (units.dirty, max(units.dirty + len(log.compiling),
                                                                    counted[-1]["units"] - units.fresh - units.scripts))
                    line.append(("  ·  " + built, "dim"))
                return line
            if waiting:
                links = sorted(waiting.items(), key=lambda item: item[1][1])
                return [("waits for an LTO place ", "wait"), (clock(now - links[0][1][1]), ""),
                        ("  ·  " + ", ".join(link for link, _ in links), "dim")]
            if units is not None and units.total and not units.finished:
                return [("%d crates fresh" % units.fresh, "dim")]
        return [(shorten(log.last) if log is not None else "", "dim")]

    def activity(self, now, width):
        running = [task for task in self.tasks if self.states[task.id][0] == "running"]
        running.sort(key=lambda task: self.states[task.id][1])
        if not running:
            return []
        title = max(len(task.title) for task in running) + 2
        lines = []
        for index, task in enumerate(running):
            elapsed = now - self.states[task.id][1]
            expected = self.expected(task, now)
            times = "%s of ~%s" % (clock(elapsed), clock(expected))
            spin = SPINNER[(int(now * 10) + index) % len(SPINNER)]
            line = [(spin, "run"), (" ", None), (task.title.ljust(title), ""),
                    (times.ljust(17), "wait" if elapsed > expected else "dim"), (" ", None)]
            lines.append(fit(line + self.detail(task, now), width))
        return lines

    def header(self, now, width, final):
        total = len(self.tasks)
        done = sum(1 for task in self.tasks if self.states[task.id][0] in ("done", "kept"))
        separator = ("  ·  ", "dim")
        title = [("◆ ", "accent"), (self.name, "bold"), separator, ("release ", "dim"), (self.version, "bold"),
                 separator, ("  ".join(self.platforms), "dim")]
        if final and self.code == 0:
            fraction, style = 1.0, "ok"
        elif final:
            fraction, style = self.fraction, "fail"
        else:
            span = max(1.0, (self.eta or now) - self.started)
            self.fraction = max(self.fraction, min(0.99, (now - self.started) / span))
            fraction, style = self.fraction, None
        label = "%3d %%" % int(fraction * 100)
        progress = self.bar(fraction, max(10, width - len(label) - 2), style) + [("  ", None), (label, "bold")]
        started = hour(self.started, True)
        if not final:
            line = [("%d" % done, "bold"), (" of %d done" % total, "dim"), separator,
                    (clock(now - self.started), "bold"), (" elapsed", "dim")]
            if self.eta:
                line += [separator, ("ETA ", "dim"), (hour(self.eta), "bold+run"), separator,
                         ("about %s left" % spoken(self.eta - now), "dim")]
            line += [separator, ("started ", "dim"), (started, "")]
        elif self.code == 0:
            line = [("✔ ", "ok"), ("built in ", ""), (clock(self.ended - self.started), "bold+ok"), separator,
                    ("%d of %d done" % (done, total), "dim"), separator, ("started ", "dim"), (started, ""),
                    ("  ended ", "dim"), (hour(self.ended, True), "")]
            # What the release waited for most : the step to make faster.
            spans = [(end - start, task.title) for task in self.tasks
                     for state, start, end in [self.states[task.id]] if state == "done" and start is not None]
            if spans:
                longest = max(spans)
                line += [separator, ("longest ", "dim"), (longest[1] + " " + clock(longest[0]), "")]
        else:
            failed = [task.title for task in self.tasks if self.states[task.id][0] == "failed"]
            what = "failed" if failed or self.code not in (129, 130, 143, -1) else "stopped"
            line = [("✖ ", "fail"), (what + " after ", "fail"), (clock(self.ended - self.started), "bold+fail")]
            if failed:
                line += [separator, (", ".join(failed), "fail")]
            line += [separator, ("%d of %d done" % (done, total), "dim"), separator, ("started ", "dim"),
                     (started, "")]
        return [fit(title, width), fit(progress, width), fit(line, width)]

    def footer(self, width):
        return [fit([("logs ", "dim"), (self.relative(self.logs_folder), ""), ("  ·  ", "dim"),
                     ("Ctrl-C stops the release", "dim")], width)]

    def board(self, now, width, height, final):
        sections = [
            self.header(now, width, final),
            self.strip(self.before, now, width),
            self.matrix(now, width),
            self.strip(self.after, now, width),
            [] if final else self.activity(now, width),
            [] if final else self.footer(width),
        ]
        # Taller than the terminal : fewer running steps, no blank lines, then only the top.
        gaps = 1
        while True:
            present = [section for section in sections if section]
            size = sum(len(section) for section in present) + gaps * (len(present) - 1)
            if size <= height:
                break
            if len(sections[4]) > 1:
                sections[4] = sections[4][:-1]
            elif gaps:
                gaps = 0
            elif sections[5]:
                sections[5] = []
            else:
                break
        lines = []
        for section in sections:
            if not section:
                continue
            if lines and gaps:
                lines.append([])
            lines += section
        return lines[:max(1, height)]

    # ---- Output

    def write(self, text):
        if self.silent:
            return
        try:
            self.out.write(text.encode("utf-8"))
            self.out.flush()
        except (OSError, ValueError):
            self.silent = True

    def event(self, line):
        self.events.append([(hour(time.time(), True), "dim"), ("  ", None)] + line)

    def task_event(self, task, state):
        name, start, end = state
        if name == "done":
            line = [("✔ ", "ok"), (task.title, ""), ("  " + clock(end - start), "dim")]
            logs = [self.logs[part.log] for part in map(self.parts.get, task.parts)
                    if part is not None and part.log in self.logs]
            links = [(record[2], record[3]) for record in self.links_of(task, "ended").values() if len(record) >= 4]
            if links:
                longest, memory = max(seconds for seconds, _ in links), max(gigabytes for _, gigabytes in links)
                text = "LTO %s" % clock(longest) if len(links) == 1 else "%d LTO, longest %s" % (
                    len(links), clock(longest))
                line.append(("  ·  " + text + (", %.1f GB at most" % memory if memory else ""), "dim"))
            warnings = sum(log.warnings for log in logs)
            if warnings:
                line.append(("  ·  %d warning%s" % (warnings, "s" if warnings > 1 else ""), "wait"))
        else:
            line = [("✖ ", "fail"), (task.title, "bold+fail"), ("  failed after " + clock(end - start), "fail")]
        self.event(line)

    def size(self):
        """The size of the terminal now (it may change while the board runs) ; COLUMNS and LINES, else 100 × 30, when
        it says none."""
        try:
            size = os.get_terminal_size(self.out.fileno())
        except (AttributeError, OSError, ValueError):
            size = None
        if not size or size.columns <= 0 or size.lines <= 0:
            size = shutil.get_terminal_size((100, 30))
        return max(30, size.columns), max(6, size.lines)

    def draw(self, now, final=False):
        columns, rows = self.size()
        out = []
        if self.drawn:
            # Back to the first line of the board (lines longer than the terminal is wide now take several).
            taken = sum(max(1, -(-length // columns)) for length in self.drawn)
            out.append("\r" + ("\x1b[%dA" % (taken - 1) if taken > 1 else "") + "\x1b[J")
        for line in self.events:
            out.append(self.painter.paint(line) + "\n")
        self.events = []
        lines = [[(MARGIN, None)] + line if line else line
                 for line in self.board(now, columns - 1 - len(MARGIN), rows - 1, final)]
        out.append("\n".join(self.painter.paint(line) for line in lines))
        self.drawn = [width_of(line) for line in lines]
        if final:
            out.append("\n")
            self.drawn = []
        title = self.window_title(now, final)
        if title != self.title:
            self.title = title
            out.append("\x1b]2;%s\x07" % title)
        self.write("\x1b[?2026h" + "".join(out) + "\x1b[?2026l")

    def window_title(self, now, final):
        if final:
            failed = any(state[0] == "failed" for state in self.states.values())
            ended = "built" if self.code == 0 else "failed" if failed or self.code not in (129, 130, 143, -1) else "stopped"
            return "%s %s : %s" % (self.name, self.version, ended)
        return "%s %s : %d %% · ETA %s" % (self.name, self.version, int(self.fraction * 100), hour(self.eta or now))

    def print_plain(self, now, final=False):
        for line in self.events:
            self.write(self.painter.paint(line) + "\n")
        self.events = []
        running = [task for task in self.tasks if self.states[task.id][0] == "running"]
        if not final and running and now - self.last_status >= 60:
            self.last_status = now
            done = sum(1 for task in self.tasks if self.states[task.id][0] in ("done", "kept"))
            what = ", ".join("%s %s" % (task.title, clock(now - self.states[task.id][1])) for task in running)
            self.write("%s  … %d of %d done · ETA %s (about %s left) · %s\n" % (
                hour(now, True), done, len(self.tasks), hour(self.eta or now), spoken((self.eta or now) - now), what))
        if final:
            line = self.header(now, 10000, True)[2]
            self.write(self.painter.paint([(hour(now, True), "dim"), ("  ", None)] + line) + "\n")

    def relative(self, path):
        relative = os.path.relpath(path)
        return relative if len(relative) < len(path) and not relative.startswith("../..") else path

    # ---- The run

    def begin(self):
        if self.live:
            # The cursor goes while the board is drawn, the title of the window is kept to give it back.
            self.write("\x1b[?25l\x1b[22;2t")
        else:
            self.write(self.painter.paint([
                ("%s release %s" % (self.name, self.version), "bold"),
                ("  ·  %s  ·  started %s" % (", ".join(self.platforms), hour(self.started, True)), "dim"),
            ]) + "\n")

    def frame(self, now):
        if self.live:
            self.draw(now)
        else:
            self.print_plain(now)

    def finish(self, code, now):
        self.code = code
        self.ended = now
        self.scan(now)
        if self.live:
            self.draw(now, final=True)
        else:
            self.print_plain(now, final=True)
        self.report_failures()
        if self.live:
            self.write("\x1b[?25h\x1b[23;2t")
        for task in self.tasks:
            state, start, end = self.states[task.id]
            if state == "done" and start is not None:
                self.history.record(task, end - start, self.units.get(task.parts[0]) if task.kind == "cargo" else None)
        self.history.save()

    def report_failures(self):
        """The end of the log of each step which failed, under the board."""
        reported = False
        for task in self.tasks:
            if self.states[task.id][0] != "failed":
                continue
            for name in task.parts:
                part = self.parts.get(name)
                if part is None or part.end is None or part.code == 0:
                    continue
                path = os.path.join(self.logs_folder, part.log) if part.log else None
                line = [("✖ ", "fail"), (task.title, "bold+fail"), (" failed (exit %s)" % part.code, "fail")]
                if path:
                    line += [("  ·  ", "dim"), (self.relative(path), "dim")]
                self.write("\n" + self.painter.paint(line) + "\n")
                lines = last_lines(path, 30)
                if lines:
                    self.write("\n" + "".join("    " + text + "\n" for text in lines))
                reported = True
        if reported:
            try:
                open(os.path.join(self.progress, "reported"), "w").close()
            except OSError:
                pass

    def run(self):
        self.begin()
        # release.sh waits for this before it writes into its log instead of the terminal.
        try:
            open(os.path.join(self.progress, "ready"), "w").close()
        except OSError:
            pass
        next_scan = next_parent = 0.0
        while True:
            now = time.time()
            if now >= next_scan:
                next_scan = now + 0.4
                self.scan(now)
                code = self.read_finished()
                if code is None and self.terminated:
                    code = 143
                if code is None and now >= next_parent:
                    next_parent = now + 1
                    if not alive(self.parent):
                        code = -1
                if code is not None:
                    self.finish(code, now)
                    return
            self.frame(now)
            time.sleep(0.1 if self.live else 0.4)


def last_lines(path, count):
    if not path:
        return []
    try:
        with open(path, "rb") as file:
            file.seek(0, os.SEEK_END)
            file.seek(max(0, file.tell() - 65536))
            data = file.read().decode("utf-8", "replace")
    except OSError:
        return []
    lines = [clean(line) for line in data.split("\n")]
    return [line for line in lines if line][-count:]


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--progress", required=True)
    parser.add_argument("--logs", required=True)
    parser.add_argument("--history", default="")
    parser.add_argument("--version", required=True)
    parser.add_argument("--edition", default="")
    parser.add_argument("--platforms", required=True)
    parser.add_argument("--check", choices=("0", "1"), default="0")
    parser.add_argument("--started", type=float, default=0)
    parser.add_argument("--parent", type=int, default=0)
    parser.add_argument("--mode", choices=("auto", "live", "plain"), default="auto")
    parser.add_argument("--context-linux", default="")
    parser.add_argument("--context-mac", default="")
    parser.add_argument("--sequential", choices=("0", "1"), default="0")
    parser.add_argument("--kept", default="")
    parser.add_argument("--pgo", choices=("0", "1"), default="0")
    parser.add_argument("--profile", default="dist")
    parser.add_argument("--docker", choices=("0", "1"), default="0")
    parser.add_argument("--clients", choices=("0", "1"), default="0")
    arguments = parser.parse_args()
    board = Board(arguments)
    # Ctrl-C is for release.sh : it stops the builds, then tells the board it ended.
    signal.signal(signal.SIGINT, signal.SIG_IGN)
    signal.signal(signal.SIGTERM, lambda *_: setattr(board, "terminated", True))
    try:
        board.run()
    except Exception:
        # The board must not stop the release : what went wrong goes into a log, the release goes on without it.
        try:
            with open(os.path.join(arguments.logs, "board-error.log"), "a", encoding="utf-8") as file:
                file.write(traceback.format_exc())
        except OSError:
            pass
        board.write("\x1b[?25h\n" if board.live else "\n")
        board.write("(the board of the release stopped : %s)\n" % os.path.join(arguments.logs, "board-error.log"))
        while board.read_finished() is None and alive(board.parent):
            time.sleep(1)


if __name__ == "__main__":
    main()
