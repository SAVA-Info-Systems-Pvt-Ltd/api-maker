#!/usr/bin/env python3
"""Mirrors the files of a git working tree into a folder : what git tracks and what it does not ignore, uncommitted
changes included.

    python3 scripts/release/snapshot.py <working tree> <folder>

A release builds every program from this one copy (scripts/release/release.sh) : the server takes only the agent
libraries built from its own sources (crate am-build hashes them), and the working tree may change while the release
builds. The copy keeps the times of the files, and a file which did not change is not copied again, so cargo finds
the copy as it left it and compiles only what changed. What is no longer in the working tree leaves the copy.
"""

import os
import shutil
import subprocess
import sys


def tree_files(repository):
    """The paths git knows in the working tree (tracked or not ignored) which exist, relative to it."""
    listed = subprocess.run(
        ["git", "-C", repository, "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
        check=True,
        capture_output=True,
    ).stdout
    files = set()
    for raw in listed.split(b"\0"):
        if not raw:
            continue
        relative = os.fsdecode(raw)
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


def mirror(repository, folder):
    files = tree_files(repository)
    copied = unchanged = removed = 0
    for relative in sorted(files):
        source = os.path.join(repository, relative)
        target = os.path.join(folder, relative)
        os.makedirs(os.path.dirname(target), exist_ok=True)
        if os.path.islink(source):
            link = os.readlink(source)
            if os.path.islink(target) and os.readlink(target) == link:
                unchanged += 1
                continue
            if os.path.lexists(target):
                remove(target)
            os.symlink(link, target)
            copied += 1
            continue
        known = os.stat(source)
        if os.path.isfile(target) and not os.path.islink(target):
            there = os.stat(target)
            if there.st_size == known.st_size and there.st_mtime_ns == known.st_mtime_ns:
                unchanged += 1
                continue
        if os.path.lexists(target):
            remove(target)
        shutil.copy2(source, target)
        copied += 1
    # What the working tree no longer has. A `target` folder at the top is what cargo compiled from the copy : kept.
    for directory, folders, names in os.walk(folder, topdown=False):
        if os.path.relpath(directory, folder).split(os.sep)[0] == "target":
            continue
        if directory == folder:
            folders = [entry for entry in folders if entry != "target"]
        for name in names + [entry for entry in folders if os.path.islink(os.path.join(directory, entry))]:
            path = os.path.join(directory, name)
            if os.path.relpath(path, folder) not in files:
                os.remove(path)
                removed += 1
        for entry in folders:
            path = os.path.join(directory, entry)
            if not os.path.islink(path) and os.path.isdir(path) and not os.listdir(path):
                os.rmdir(path)
    return copied, unchanged, removed


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    repository, folder = (os.path.abspath(argument) for argument in sys.argv[1:])
    if folder == repository or folder.startswith(repository + os.sep) and not folder.startswith(
        os.path.join(repository, "target") + os.sep
    ):
        sys.exit(f"the copy {folder} would be inside the sources it copies")
    os.makedirs(folder, exist_ok=True)
    copied, unchanged, removed = mirror(repository, folder)
    print(f"sources copied to {folder} : {copied} copied, {unchanged} unchanged, {removed} removed")


if __name__ == "__main__":
    main()
