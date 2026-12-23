# What the releases keep from one build to the next, in one folder on the disk of this machine, not in Docker : a
# removal of the containers, volumes or images of Docker loses none of it. Sourced by release.sh, build.sh, pgo.sh and
# build_macos.sh once `root` is set (and by scripts/dev/sandbox-core.sh, for the name of the builder : nothing is made
# before a release needs it). The folder (AM_RELEASE_CACHE, default ../____release_cache next to this repository :
# API_Maker_Full/____release_cache) holds :
#
#   work/                      what release.sh works in : the copy of the sources every program is compiled from (src/),
#                              the logs, the times of the steps, the platforms and the admin panel built so far
#   linux-x64/, linux-arm64/   the cargo target folders of Linux (compile_linux.sh mounts them at /target/<arch>), the
#                              profiles of the runs of each (<rust>/pgo, scripts/release/pgo.sh) with them
#   win32-x64/                 the cargo target folder of Windows (/target/win32-x64)
#   darwin/                    the cargo target folders of macOS (build_macos.sh)
#   rust-client/               the cargo target folder of the client of Rust (clients.sh)
#   cargo-registry/            the packages of crates.io the builder downloaded (/usr/local/cargo/registry)
#   images/                    the builder of the releases (docker save) : loaded again when Docker lost it, instead of
#                              made again (AM_RELEASE_IMAGES : another folder)
#
# Nothing of it is a source : the whole folder can be removed, the next release then compiles everything once.
#
# release.sh exports AM_RELEASE_CACHE : build.sh and pgo.sh then run from the copy of the sources, whose `..` is not
# next to this repository.

release_cache="${AM_RELEASE_CACHE:-$(cd "$root/.." && pwd)/____release_cache}"
case "$release_cache" in /*) ;; *) release_cache="$PWD/$release_cache" ;; esac
export AM_RELEASE_CACHE="$release_cache"

# cache_folder <name> : the folder <name> of the cache, made when it is not there.
cache_folder() {
    mkdir -p "$release_cache/$1" || return 1
    printf '%s\n' "$release_cache/$1"
}

# release_number : the number of the release built from $root : the one snapshot.py wrote into the copy of the sources,
# whose crates have a placeholder for a version, else the version of Cargo.toml.
release_number() {
    local file="$root/crates/am-build/src/release-number.txt"
    if [ -s "$file" ]; then
        tr -d '[:space:]' <"$file"
    else
        sed -n '/^\[workspace.package\]/,/^\[/{s/^version *= *"\(.*\)"/\1/p;}' "$root/Cargo.toml"
    fi
}

# ---- The Rust of the releases : the number in scripts/release/rust-version, in the builder and on this Mac. Never the
# stable of the day : a new stable (every six weeks, and the fixes between) compiles every crate anew, for every
# platform, and a release would meet it unasked. To move to another one, write its number into that file.

# rust_version : that number.
rust_version() {
    local number
    number="$(sed -n 's/^\([0-9][0-9.]*\)[[:space:]]*$/\1/p' "$root/scripts/release/rust-version" 2>/dev/null | head -n 1)"
    [ -n "$number" ] || { echo "no scripts/release/rust-version : the number of the Rust the releases are compiled with" >&2; return 1; }
    printf '%s\n' "$number"
}

# rust_toolchain : the name rustup has that Rust under on this machine : stable while stable is that number (nothing to
# download then), else the number itself, which rustup installs the first time it is asked for.
rust_toolchain() {
    local number
    number="$(rust_version)" || return 1
    if [ "$(rustup run stable rustc --version 2>/dev/null | awk '{print $2}')" = "$number" ]; then
        echo stable
    else
        printf '%s\n' "$number"
    fi
}

# ---- The builder of the releases : the Docker image Linux and Windows are compiled in (Dockerfile.builder)

# builder_name <folder of Dockerfile.builder> : api-maker-release-builder:rust-<version>-<Dockerfile.builder>. The end is
# a hash of what that file does, not of its comments : the same steps are the same image, whichever repository they are
# in. Keep the image : a release starts at once with it.
builder_name() {
    printf 'api-maker-release-builder:rust-%s-%s\n' "$(rust_version)" \
        "$(sed -e '/^[[:space:]]*#/d' -e '/^[[:space:]]*$/d' "$1/Dockerfile.builder" | shasum -a 256 | cut -c1-12)"
}

# builder_image <image> <folder of Dockerfile.builder> : that builder, there when this returns. Loaded from images/ of the
# cache when Docker does not have it, else made ; saved there either way.
builder_image() {
    local image=$1 context=$2 images="${AM_RELEASE_IMAGES:-$release_cache/images}" saved
    saved="$images/$(printf '%s' "$image" | tr ':/' '__').tar"
    if ! docker image inspect "$image" >/dev/null 2>&1; then
        if [ -f "$saved" ] && docker load -i "$saved" >/dev/null && docker image inspect "$image" >/dev/null 2>&1; then
            echo "the builder $image : loaded from $saved"
        else
            echo "making the builder $image"
            docker build -t "$image" --build-arg "RUST_VERSION=$(rust_version)" -f "$context/Dockerfile.builder" "$context" \
                || return 1
        fi
    fi
    if [ ! -f "$saved" ]; then
        mkdir -p "$images"
        echo "saving the builder $image into $saved"
        docker save -o "$saved.tmp" "$image" && mv -f "$saved.tmp" "$saved" || { rm -f "$saved.tmp"; return 1; }
    fi
    touch "$saved"
    old_builders "$images" "$saved"
}

# old_builders <images/> <the file of the builder in use> : the builders no release used for 30 days go, with their
# images, and the ones under the name of the scripts before (am-release-builder), in images/ of the cache too when
# AM_RELEASE_IMAGES is another folder. A builder of another Rust, or of the Dockerfile.builder of another repository,
# which a release used since then stays : they are used in turn.
old_builders() {
    local file image
    for file in "$1"/*.tar.tmp "$1"/am-release-builder_*.tar "$release_cache"/images/am-release-builder_*.tar; do
        [ ! -e "$file" ] || rm -f "$file"
    done
    for image in $(docker images am-release-builder --format '{{.Repository}}:{{.Tag}}'); do
        docker rmi "$image" >/dev/null 2>&1 || true
    done
    find "$1" -maxdepth 1 -name 'api-maker-release-builder_*.tar' -mtime +30 2>/dev/null | while IFS= read -r file; do
        [ "$file" != "$2" ] || continue
        image="$(basename "$file" .tar)"
        echo "removing the builder ${image/_/:} : no release used it for 30 days"
        docker rmi "${image/_/:}" >/dev/null 2>&1 || true
        rm -f "$file"
    done
    return 0
}

# ---- The sources a container compiles : sent to it as a tar, which it unpacks into /src, not mounted. On a Mac (OrbStack)
# a container sees for a while what was there before : started right after a change, 23 of 100 read the old text of a
# source, which cargo then takes for compiled ; most of them for a tenth of a second, one for more than a minute (23 Dec
# 2026). For the same reason a container can not make a file whose name this machine just removed ("No such file or
# directory", for up to ten seconds) : every release has folders of a name of its own (release.sh).

# sources_for_docker <folder of the sources> : that tar : what cargo and the scripts of the container read, with their
# times, by which cargo knows what did not change.
sources_for_docker() {
    python3 - "$1" <<'PYTHON'
import os
import sys
import tarfile

top = sys.argv[1]
NAMES = ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml", ".cargo", "crates", "vendor", "scripts")


def plain(entry):
    entry.uid = entry.gid = 0
    entry.uname = entry.gname = ""
    return None if os.path.basename(entry.name) in ("__pycache__", ".DS_Store") else entry


try:
    with tarfile.open(fileobj=sys.stdout.buffer, mode="w|", bufsize=1 << 20, format=tarfile.PAX_FORMAT) as archive:
        for name in NAMES:
            if os.path.lexists(os.path.join(top, name)):
                archive.add(os.path.join(top, name), name, filter=plain)
    sys.stdout.buffer.flush()
except BrokenPipeError:
    # The container ended before it had them all : it says why.
    os.dup2(os.open(os.devnull, os.O_WRONLY), sys.stdout.fileno())
    sys.exit(1)
PYTHON
}
