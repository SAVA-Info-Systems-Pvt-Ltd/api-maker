#!/usr/bin/env python3
"""The archives of a release, compressed by several threads : a release of a few changed lines waits for them.

    python3 scripts/release/archives.py tar <folder> <file>.tar.gz [--level=6]
    python3 scripts/release/archives.py zip <folder> <file>.zip [--level=6]
    python3 scripts/release/archives.py npm <folder> <folder of the packages> [--level=9]

tar and zip hold the folder under its own name, without the package.json at its top, which is for npm alone. npm makes
the file `npm pack <folder>` makes, under the same name : the files its package.json names in `files`, package.json
itself, a README and a LICENSE, below package/, with the same modes and the same time (npm pack compresses on one thread).

What macOS keeps of a file besides its bytes (its extended attributes, .DS_Store) stays out of all three.
"""

import argparse
import collections
import concurrent.futures
import json
import os
import struct
import sys
import tarfile
import zipfile
import zlib

# Two archives of a platform are made at once : 8 processors at most.
THREADS = 4
PIECE = 1 << 20
WINDOW = 1 << 15
# The time npm gives every file of a package.
NPM_TIME = 499162500


def compress_piece(data, before, level, last):
    settings = (level, zlib.DEFLATED, -zlib.MAX_WBITS, zlib.DEF_MEM_LEVEL, zlib.Z_DEFAULT_STRATEGY)
    made = zlib.compressobj(*settings, before) if before else zlib.compressobj(*settings)
    return made.compress(data) + made.flush(zlib.Z_FINISH if last else zlib.Z_SYNC_FLUSH)


class Deflate:
    """One stream of deflate made by threads, the way pigz makes it : pieces of 1 MB, each compressed with the 32 KB
    before it as its dictionary and ended at a whole byte, the last one with the end of the stream. Every program which
    reads deflate reads it. It has the two methods of a compressor of zlib."""

    def __init__(self, pool, level):
        self.pool = pool
        self.level = level
        self.rest = bytearray()
        self.before = b""
        self.making = collections.deque()

    def start(self, piece, last=False):
        self.making.append(self.pool.submit(compress_piece, piece, self.before, self.level, last))
        self.before = piece[-WINDOW:]

    def made(self, waiting):
        """What is compressed already, in order ; it waits while more than `waiting` pieces are not."""
        pieces = []
        while self.making and (len(self.making) > waiting or self.making[0].done()):
            pieces.append(self.making.popleft().result())
        return b"".join(pieces)

    def compress(self, data):
        self.rest += data
        while len(self.rest) >= PIECE:
            self.start(bytes(self.rest[:PIECE]))
            del self.rest[:PIECE]
        return self.made(4 * THREADS)

    def flush(self):
        self.start(bytes(self.rest), last=True)
        self.rest = bytearray()
        return self.made(0)


class Gzip:
    """A .gz file being written, for tarfile."""

    def __init__(self, file, deflate):
        self.file = file
        self.deflate = deflate
        self.sum = 0
        self.size = 0
        file.write(b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x00\x03")

    def write(self, data):
        self.sum = zlib.crc32(data, self.sum)
        self.size += len(data)
        self.file.write(self.deflate.compress(data))
        return len(data)

    def tell(self):
        return self.size

    def close(self):
        self.file.write(self.deflate.flush() + struct.pack("<II", self.sum, self.size & 0xFFFFFFFF))


def write_tar(path, level, kind, entries):
    """The .tar.gz `path` of (file or folder, its name in the archive, what changes its entry)."""
    with concurrent.futures.ThreadPoolExecutor(THREADS) as pool, open(path, "wb") as file:
        packed = Gzip(file, Deflate(pool, level))
        with tarfile.open(fileobj=packed, mode="w", format=kind, copybufsize=PIECE) as archive:
            for source, name, change in entries:
                archive.add(source, name, recursive=False, filter=change)
        packed.close()


def owned_by_nobody(entry):
    entry.uid = entry.gid = 0
    entry.uname = entry.gname = ""
    return entry


def as_npm(entry):
    entry.mode = (entry.mode | 0o600) & ~0o22
    entry.mtime = NPM_TIME
    return owned_by_nobody(entry)


def is_of_macos(name):
    return name == ".DS_Store" or name.startswith("._")


def below(folder):
    """Every folder and file below `folder`, a folder before what it holds, sorted : (path, is it a folder)."""
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if is_of_macos(name):
            continue
        if os.path.isdir(path) and not os.path.islink(path):
            yield path, True
            yield from below(path)
        else:
            yield path, False


def of_the_release(folder):
    """What tar and zip hold of the folder : (path, its name in the archive, is it a folder)."""
    top = os.path.dirname(folder)
    yield folder, os.path.basename(folder), True
    for path, is_folder in below(folder):
        if path != os.path.join(folder, "package.json"):
            yield path, os.path.relpath(path, top), is_folder


def make_tar(folder, path, level):
    write_tar(path, level, tarfile.GNU_FORMAT,
              ((source, name, owned_by_nobody) for source, name, _ in of_the_release(folder)))


def make_zip(folder, path, level):
    with concurrent.futures.ThreadPoolExecutor(THREADS) as pool:
        # zipfile asks this function of its own for the compressor of each file. A Python without it compresses on one
        # thread : the same archive, later.
        own = getattr(zipfile, "_get_compressor", None)
        if own:
            zipfile._get_compressor = lambda *_, **__: Deflate(pool, level)
        try:
            with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED, compresslevel=level) as archive:
                for source, name, is_folder in of_the_release(folder):
                    if not is_folder:
                        archive.write(source, name)
        finally:
            if own:
                zipfile._get_compressor = own


def make_npm(folder, packages, level):
    with open(os.path.join(folder, "package.json"), encoding="utf-8") as file:
        package = json.load(file)
    chosen = {"package.json"}
    for name in package["files"]:
        path = os.path.join(folder, name)
        if not os.path.exists(path):
            raise SystemExit(f"{path} is not there : `files` of package.json names it")
        if os.path.isdir(path):
            chosen.update(os.path.relpath(found, folder) for found, is_folder in below(path) if not is_folder)
        else:
            chosen.add(os.path.normpath(name))
    # npm takes these of every package, named in `files` or not.
    for name in os.listdir(folder):
        if name.split(".")[0].upper() in ("README", "LICENSE", "LICENCE") and os.path.isfile(os.path.join(folder, name)):
            chosen.add(name)
    names = ["package.json"] + sorted(chosen - {"package.json"})
    path = os.path.join(packages, f"{package['name'].lstrip('@').replace('/', '-')}-{package['version']}.tgz")
    write_tar(path, level, tarfile.PAX_FORMAT, ((os.path.join(folder, name), f"package/{name}", as_npm) for name in names))
    print(path)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("kind", choices=("tar", "zip", "npm"))
    parser.add_argument("folder")
    parser.add_argument("to")
    parser.add_argument("--level", type=int, choices=range(1, 10))
    said = parser.parse_args()
    folder = os.path.abspath(said.folder)
    if said.kind == "npm":
        make_npm(folder, said.to, said.level or 9)
    elif said.kind == "zip":
        make_zip(folder, said.to, said.level or 6)
    else:
        make_tar(folder, said.to, said.level or 6)
    return 0


if __name__ == "__main__":
    sys.exit(main())
