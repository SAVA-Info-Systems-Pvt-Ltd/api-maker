#!/usr/bin/env python3
"""Mirrors the files of a git working tree into a folder : what git tracks and what it does not ignore, uncommitted
changes included, what Python compiled of the scripts (__pycache__) left out.

    python3 scripts/release/snapshot.py <working tree> <folder> [--release=<number> --toolchain=<name>
                                                                 [--lines-stay=<Rust>]]
    python3 scripts/release/snapshot.py --print <working tree>      one SHA-256 of those files, nothing copied

A release builds every program from this one copy (scripts/release/release.sh) : the server takes only the agent
libraries built from its own sources (crate am-build hashes them), and the working tree may change while the release
builds. A file with the bytes the copy has already is not written : it keeps its time, whatever time the working tree
gives it, and cargo compiles only what depends on a file which changed. A file which changed gets the time it is written
at, never an older one of the working tree (a file taken from another branch, or from a backup) : cargo compares times,
and would not see it. What is no longer in the working tree leaves the copy.

With --release, the copy is what a release compiles :

- stable Rust (--toolchain : the name rustup knows it by, scripts/release/cache.sh), not the nightly of
  rust-toolchain.toml : what only nightly knows goes (the cranelift code generator of the profiles dev and fast, the
  threads of the front end in .cargo/config.toml).
- the crates of the workspace say COPY_VERSION in Cargo.toml and Cargo.lock, whatever the number of the release is. Cargo
  puts the version of a crate into the name of everything it compiles of it : with the number there, a new number alone
  would compile every crate of the workspace again, for every platform. The number of the release reaches the programs
  another way : scripts/release/lto_places.pl gives it to rustc (AM_RELEASE_VERSION) in place of COPY_VERSION. Cargo does
  not see that : when the number is another one than the copy had, the sources which read it (CARGO_PKG_VERSION : crate
  am-version, where every other one takes it from) get a new time, and are compiled again.
- crates/am-build/src/release-number.txt holds the number : two releases of the same sources do not have the same name
  (crate am-build hashes that folder).
- with --lines-stay (a release which compiles incrementally, the profile quick), the lines of am-core which did not
  change stand where they do in the copy, when that one was made for the same Rust (another compiles everything again) :
  a function which only moved is not compiled again (lines.py).
"""

import hashlib
import os
import re
import shutil
import stat
import subprocess
import sys

import lines

# The version of the crates of the workspace in the copy a release compiles : scripts/release/lto_places.pl looks for it.
COPY_VERSION = "0.0.0-release"
# Where the copy keeps the number of the release : a folder crate am-build hashes.
NUMBER = "crates/am-build/src/release-number.txt"
# What a source of the workspace reads the number of the release with. In vendor/ it is the version of that crate.
READS_NUMBER = b"CARGO_PKG_VERSION"
CRATES = "crates/"
# The sources whose lines stay with --lines-stay, and where the copy says which Rust they stand there for.
STAY = re.compile(r"crates/am-core/src/.+\.rs")
STAY_FOR = ".lines-stay"
# What Python compiled of the scripts : written by the scripts which run, this one included, so the print of a tree would
# change while nobody changed anything (git may track such a file).
COMPILED = "__pycache__"


def tree_files(repository):
    """The paths git knows in the working tree (tracked or not ignored) which exist, relative to it."""
    listed = subprocess.run(
        ["git", "-C", repository, "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
        check=True,
        capture_output=True,
    ).stdout
    files = set()
    for raw in listed.split(b"\0"):
        relative = os.fsdecode(raw)
        if not raw or COMPILED in relative.split("/"):
            continue
        source = os.path.join(repository, relative)
        # A file deleted from the working tree but still in the index is no source any more.
        if os.path.islink(source) or os.path.isfile(source):
            files.add(relative)
    return files


def remove(path):
    if os.path.isdir(path) and not os.path.islink(path):
        shutil.rmtree(path)
    else:
        os.remove(path)


def read(path):
    with open(path, "rb") as file:
        return file.read()


def without_lines(text, pattern):
    return "".join(line for line in text.splitlines(keepends=True) if not re.match(pattern, line))


def release_files(repository, files, release, toolchain):
    """The files a release compiles in place of the ones of the working tree : {path : its bytes}."""
    import projects

    try:
        crates = projects.crates_at(repository, COPY_VERSION)
    except projects.Refused as refused:
        sys.exit(f"✖  {refused}")
    made = {
        "Cargo.toml": without_lines(crates["Cargo.toml"][0], r"\s*(cargo-features|codegen-backend)\s*="),
        "Cargo.lock": crates["Cargo.lock"][0],
        "rust-toolchain.toml": f'[toolchain]\nchannel = "{toolchain}"\n',
        NUMBER: release + "\n",
    }
    if ".cargo/config.toml" in files:
        config = read(os.path.join(repository, ".cargo/config.toml")).decode()
        made[".cargo/config.toml"] = without_lines(config, r'\s*rustflags\s*=.*"-Z"')
    return {relative: text.encode() for relative, text in made.items()}


def put(target, data, mode):
    """<data> into the file <target> : True when it was not there already. A file with those bytes keeps its time."""
    if os.path.isfile(target) and not os.path.islink(target):
        there = os.stat(target)
        if stat.S_IMODE(there.st_mode) != mode:
            os.chmod(target, mode)
        if there.st_size == len(data) and read(target) == data:
            return False
    elif os.path.lexists(target):
        remove(target)
    with open(target, "wb") as file:
        file.write(data)
    os.chmod(target, mode)
    return True


def mirror(repository, folder, release=None, toolchain=None, stay_for=None):
    files = tree_files(repository)
    made = release_files(repository, files, release, toolchain) if release else {}
    stay = False
    if stay_for:
        made[STAY_FOR] = f"{stay_for}\n".encode()
        there = os.path.join(folder, STAY_FOR)
        stay = os.path.isfile(there) and read(there) == made[STAY_FOR]
    numbered = os.path.join(folder, NUMBER)
    # Another number than the copy has (or a copy which has none yet) : the sources which read it are compiled again.
    renumbered = bool(release) and os.path.isfile(numbered) and read(numbered) != made[NUMBER]
    copied = unchanged = removed = 0
    for relative in sorted(files | set(made)):
        source = os.path.join(repository, relative)
        target = os.path.join(folder, relative)
        os.makedirs(os.path.dirname(target), exist_ok=True)
        if relative not in made and os.path.islink(source):
            link = os.readlink(source)
            if os.path.islink(target) and os.readlink(target) == link:
                unchanged += 1
                continue
            if os.path.lexists(target):
                remove(target)
            os.symlink(link, target)
            copied += 1
            continue
        mode = stat.S_IMODE(os.stat(source).st_mode) if relative in files else 0o644
        data = made[relative] if relative in made else read(source)
        if stay and STAY.fullmatch(relative) and os.path.isfile(target):
            data = lines.stay(read(target).decode(), data.decode()).encode()
        if put(target, data, mode):
            copied += 1
        elif renumbered and relative.startswith(CRATES) and relative.endswith(".rs") and READS_NUMBER in data:
            os.utime(target)
            copied += 1
        else:
            unchanged += 1
    # What the working tree no longer has. A `target` folder at the top is what cargo compiled from the copy : kept.
    for directory, folders, names in os.walk(folder, topdown=False):
        if os.path.relpath(directory, folder).split(os.sep)[0] == "target":
            continue
        if directory == folder:
            folders = [entry for entry in folders if entry != "target"]
        for name in names + [entry for entry in folders if os.path.islink(os.path.join(directory, entry))]:
            path = os.path.join(directory, name)
            relative = os.path.relpath(path, folder)
            if relative not in files and relative not in made:
                os.remove(path)
                removed += 1
        for entry in folders:
            path = os.path.join(directory, entry)
            if not os.path.islink(path) and os.path.isdir(path) and not os.listdir(path):
                os.rmdir(path)
    return copied, unchanged, removed


def tree_print(repository):
    """One SHA-256 of the paths and the bytes of the files git knows in the working tree."""
    digest = hashlib.sha256()
    for relative in sorted(tree_files(repository)):
        source = os.path.join(repository, relative)
        data = os.fsencode(os.readlink(source)) if os.path.islink(source) else read(source)
        digest.update(os.fsencode(relative) + b"\0" + hashlib.sha256(data).digest())
    return digest.hexdigest()


def main():
    if len(sys.argv) == 3 and sys.argv[1] == "--print":
        print(tree_print(os.path.abspath(sys.argv[2])))
        return
    options = {"--release": None, "--toolchain": None, "--lines-stay": None}
    paths = []
    for argument in sys.argv[1:]:
        name, separator, value = argument.partition("=")
        if separator and name in options and value:
            options[name] = value
        else:
            paths.append(argument)
    if len(paths) != 2 or any(path.startswith("-") for path in paths) or (options["--release"] is None) != (
        options["--toolchain"] is None
    ) or (options["--lines-stay"] and not options["--release"]):
        sys.exit(__doc__)
    repository, folder = (os.path.abspath(path) for path in paths)
    if folder == repository or folder.startswith(repository + os.sep) and not folder.startswith(
        os.path.join(repository, "target") + os.sep
    ):
        sys.exit(f"the copy {folder} would be inside the sources it copies")
    os.makedirs(folder, exist_ok=True)
    copied, unchanged, removed = mirror(
        repository, folder, options["--release"], options["--toolchain"], options["--lines-stay"]
    )
    print(f"sources copied to {folder} : {copied} changed, {unchanged} unchanged, {removed} removed")


if __name__ == "__main__":
    main()
