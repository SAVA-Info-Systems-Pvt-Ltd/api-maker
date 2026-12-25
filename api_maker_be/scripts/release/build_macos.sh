#!/usr/bin/env bash
# Builds a release of API Maker v4 for macOS, the package `npm install` takes on a Mac :
#
#   api_maker_be        the server (macOS 11 or newer)
#   am_tools            the compilers and the libraries the server starts when code is saved or a page of the admin
#                       panel asks for one, next to it
#   libam_napi.dylib, libam_ffi.dylib
#                       the core of API Maker as the library the runners of Node.js, Bun and Deno load, for code which
#                       runs on the Mac itself (runOnNativeProcess) : the server finds them next to itself under these names
#   libam_engine.dylib, am_engine.node
#                       API Maker as a library of an app : the whole engine of an app's api_maker/ folder, which the
#                       clients of every language load into the app's own process (crate am-engine), and the addon of
#                       Node-API the client of JavaScript reaches it through (am-engine-napi). The clients look for them
#                       next to the server
#   admin-panel/, VERSION, README.md
#
# The sandboxes of a Mac are Linux containers : their agent (am_agent) and their libraries are the ones of the sandbox
# package of the same processor (scripts/release/build.sh, package_sandbox : those files of the Linux build alone), which
# `npm install` puts next to this one and the launcher of @sava-info-systems/api-maker hands to the server
# (AM_SANDBOX_AGENT, AM_SANDBOX_CORE). Nothing of the server or of the admin panel of Linux comes to the Mac.
#
#   scripts/release/build_macos.sh --panel=<folder of a built admin panel> [--arch=arm64,x64]
#                                  [--out=<folder>] [--logs=<folder>] [--profile=dist] [--sequential]
#                                  (--sequential : or AM_RELEASE_SEQUENTIAL=1)
#
# Writes <out>/npm/sava-info-systems-api-maker-darwin-<arch>-<version>.tgz (default <out> : target/release-<version>),
# and into <logs> (default : <out>/logs) what each build printed, with its timings (cargo --timings). A processor is whole
# once <out>/darwin-<arch>.done is there.
#
# Compiled on this Mac (the Xcode command line tools, the rustup targets aarch64-apple-darwin and x86_64-apple-darwin),
# every architecture at once, and for each the server, the agent libraries, am_tools and the library of the engine side
# by side : four cargo builds, each in its folder of AM_RELEASE_MAC_TARGET_DIR (default darwin/ of the release cache,
# scripts/release/cache.sh : never target/debug, which a development server runs from). They share no compiled crate
# anyway (see compile_linux.sh). AM_RELEASE_MAC_JOBS
# (8) compilations at a time in all, AM_RELEASE_MAC_LTO_PLACES (2) fat LTO links or compilations of am-core at a time :
# each takes gigabytes ; AM_RELEASE_MAC_LANES (0 : every build at once ; release.sh --balanced : that many cargo
# builds at once, the others in turn). Each processor is packed as soon as its four builds ended. With --sequential (release.sh
# --sequential) one after the other instead : the server, the libraries, am_tools, the library of the engine, then the
# package, of each processor in turn.
#
# With --profile=quick (release.sh --no-pgo) the server, the agent libraries and the library of the engine are one cargo
# build, next to am_tools : API Maker itself is compiled once for all of them, incrementally (compile_linux.sh says more).
#
# No profile of the runs (profile-guided optimization) : only the servers of Linux and their agent libraries, which run
# in production, are built with one (scripts/release/build.sh, pgo.sh).
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
source "$root/scripts/release/jobs.sh"
arches="arm64,x64"
panel=""
out=""
logs=""
profile="dist"
sequential="${AM_RELEASE_SEQUENTIAL:-0}"
for argument in "$@"; do
    case "$argument" in
        --arch=*) arches="${argument#*=}" ;;
        --panel=*) panel="${argument#*=}" ;;
        --out=*) out="${argument#*=}" ;;
        --logs=*) logs="${argument#*=}" ;;
        --profile=*) profile="${argument#*=}" ;;
        --sequential) sequential=1 ;;
        -h | --help) sed -n '2,/^set -euo pipefail$/{/^set -euo pipefail$/!p;}' "$0"; exit 0 ;;
        *) echo "unknown argument : $argument (see --help)" >&2; exit 2 ;;
    esac
done

[ "$(uname -s)" = Darwin ] || { echo "the macOS packages are built on a Mac" >&2; exit 1; }
# The release cache (cache.sh : ../____release_cache), outside target/ : a cargo clean of the repository loses nothing.
source "$root/scripts/release/cache.sh"
version="$(release_number)"
[ -n "$version" ] || { echo "no version in Cargo.toml" >&2; exit 1; }
# The number of the release for the crates which say it : the copy of the sources has a placeholder (lto_places.pl).
export AM_RELEASE_VERSION="$version"
[ -n "$panel" ] || { echo "--panel=<folder> : the folder of a built admin panel" >&2; exit 1; }
[ -f "$panel/index.html" ] || { echo "--panel=<folder> names no built admin panel (no index.html in '$panel')" >&2; exit 1; }
out="${out:-$root/target/release-$version}"
mkdir -p "$out/npm"
out="$(cd "$out" && pwd)"
logs="${logs:-$out/logs}"
mkdir -p "$logs"
logs="$(cd "$logs" && pwd)"
target_dir="${AM_RELEASE_MAC_TARGET_DIR:-$release_cache/darwin}"
xcrun --show-sdk-path >/dev/null 2>&1 || { echo "no macOS SDK : xcode-select --install" >&2; exit 1; }
readme="$root/README.md"
[ -f "$readme" ] || { echo "no README.md in $root" >&2; exit 1; }
toolchain="$(cd "$root" && rustc --version | awk '{print $2}')"
base="$target_dir/$toolchain"
trap 'stop_jobserver; jobs_end' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

# The agent libraries for code which runs on the Mac, as cargo names them : the server looks for these names.
cores="libam_napi.dylib libam_ffi.dylib"
# API Maker as a library of an app, and the addon of Node-API to it, under the names the clients look for next to the
# server (the addon is the library cargo names after am-engine-napi).
engine_files="libam_engine.dylib am_engine.node"

triple_of() {
    case "$1" in
        arm64) echo aarch64-apple-darwin ;;
        x64) echo x86_64-apple-darwin ;;
        *) echo "unknown architecture : $1 (arm64 or x64)" >&2; exit 2 ;;
    esac
}
# The targets first, one after the other : rustup is not run twice at once. In the sources : the toolchain they name.
add_targets() {
    local arch triple installed
    installed="$(cd "$root" && rustup target list --installed)" || return 1
    for arch in ${arches//,/ }; do
        triple="$(triple_of "$arch")" || return 1
        echo "$installed" | grep -qx "$triple" || (cd "$root" && rustup target add "$triple") \
            >>"$logs/darwin-targets.log" 2>&1 || { tail -20 "$logs/darwin-targets.log" >&2; return 1; }
    done
}
run_step rust-targets "$logs/darwin-targets.log" add_targets || exit 1

# Every crate is compiled anew for another Rust : what another one compiled (and the layout of the scripts before
# these, one target folder for both processors) goes.
clear_other_toolchains "$target_dir" "$toolchain"
for arch in ${arches//,/ }; do rm -f "$out/darwin-$arch.done"; done
mkdir -p "$base"
# The builds of the profile quick : one for the server and every library, linked by the rust-lld this Rust brings (the
# linker of Xcode takes longer). A program exports nothing : else every function of it counts as used, and stays.
quick_flags=""
program_flags=""
if [ "$profile" = quick ]; then
    gcc_ld="$(cd "$root" && rustc --print sysroot)/lib/rustlib/$(cd "$root" && rustc -vV | sed -n 's/^host: //p')/bin/gcc-ld"
    [ -x "$gcc_ld/ld64.lld" ] || { echo "no $gcc_ld/ld64.lld : this Rust brings no rust-lld" >&2; exit 1; }
    quick_flags="-Clink-arg=--ld-path=$gcc_ld/ld64.lld"
    program_flags="-Clink-arg=-Wl,-no_exported_symbols"
fi
# The cargo processes which run at once : one, one after the other.
builds=$(echo ${arches//,/ } | wc -w)
cargos=$((builds * $([ "$profile" = quick ] && echo 2 || echo 4)))
# With AM_RELEASE_MAC_LANES (release.sh --balanced) that many at once, the others in turn (jobs.sh in_lane). With the
# profile quick the build of every processor, and a lane more for am_tools, which the count of the compilations at once
# leaves out (seconds, when nothing of it changed).
lanes="${AM_RELEASE_MAC_LANES:-0}"
case "$lanes" in '' | *[!0-9]*) lanes=0 ;; esac
[ "$sequential" = 0 ] || lanes=0
if [ "$profile" = quick ] && [ "$lanes" -gt 0 ]; then
    lanes=$((builds + 1))
    [ "$lanes" -lt "$cargos" ] || lanes=0
    cargos=$((builds))
else
    [ "$lanes" -lt "$cargos" ] || lanes=0
    [ "$lanes" = 0 ] || cargos=$lanes
fi
[ "$sequential" = 0 ] || cargos=1
lanes_start "$base" "$lanes"
start_jobserver "$base" "${AM_RELEASE_MAC_JOBS:-8}" "$cargos"
export RUSTC_WRAPPER="$root/scripts/release/lto_places.pl" AM_RELEASE_LTO_LOCKS="$base/lto-places" \
    AM_RELEASE_LTO_PLACES="${AM_RELEASE_MAC_LTO_PLACES:-2}"
# Cargo reads the .cargo/config.toml of every folder above the sources too, and of the home folder : none gives the
# release other rustflags (`-Z threads=8` of the working tree is refused by stable), an empty CARGO_ENCODED_RUSTFLAGS
# wins over every build.rustflags.
export CARGO_ENCODED_RUSTFLAGS=""
# macOS 11 for both processors : the C code of the dependencies is compiled for the same version as the Rust code.
export MACOSX_DEPLOYMENT_TARGET=11.0

# compile <arch> <build> <arguments of cargo build…> : in a job : the messages of cargo (the crates it has, fresh or
# compiled) go to the board of release.sh as $job_id.units, its fat LTO links as $job_id.lto.<crate>, its compilation
# of am-core as $job_id.heavy.am_core (lto_places.pl).
compile() {
    local folder="$base/$1-$2" timings="$logs/darwin-$1-$2-timings.html" units=/dev/null format=human
    shift 2
    if [ -n "${AM_RELEASE_PROGRESS:-}" ]; then
        units="$AM_RELEASE_PROGRESS/$job_id.units"
        format=json-render-diagnostics
    fi
    export AM_RELEASE_JOB="${job_id:-}" AM_RELEASE_RUSTC_FLAGS="$quick_flags" AM_RELEASE_PROGRAM_FLAGS="$program_flags"
    (cd "$root" && cargo_build "$folder" cargo build --locked --timings --message-format="$format" \
        --target-dir "$folder" "$@" >"$units")
    cp "$folder/cargo-timings/cargo-timing.html" "$timings" 2>/dev/null || true
}

# package <arch>
package() {
    local arch=$1 triple machine package file said="" library server=server libs=libs engine=engine
    # The profile quick : one build for all of them.
    [ "$profile" != quick ] || { server=quick libs=quick engine=quick; }
    [ -f "$panel/index.html" ] || { echo "--panel=<folder> names no built admin panel (no index.html in '$panel')" >&2; exit 1; }
    job_begins
    triple="$(triple_of "$arch")"
    case "$arch" in arm64) machine=arm64 ;; x64) machine=x86_64 ;; esac
    package="$out/npm/darwin-$arch"
    rm -rf "$package"
    mkdir -p "$package"
    cp "$base/$arch-$server/$triple/$profile/api_maker_be" "$package/api_maker_be"
    cp "$base/$arch-tools/$triple/$profile/am_tools" "$package/am_tools"
    for library in $cores; do cp "$base/$arch-$libs/$triple/$profile/$library" "$package/$library"; done
    cp "$base/$arch-$engine/$triple/$profile/libam_engine.dylib" "$package/libam_engine.dylib"
    cp "$base/$arch-$engine/$triple/$profile/libam_engine_napi.dylib" "$package/am_engine.node"
    # Each file for this processor, signed as the linker signs it (macOS runs no program of Apple silicon without a
    # signature), and the server and am_tools start : they say their version.
    for file in api_maker_be am_tools $cores $engine_files; do
        lipo -archs "$package/$file" | grep -qx "$machine" || { echo "$file is not built for $machine : $(lipo -archs "$package/$file")" >&2; exit 1; }
        codesign --verify "$package/$file" 2>/dev/null || codesign --force --sign - "$package/$file"
    done
    if [ "$arch" = arm64 ] && [ "$(uname -m)" = arm64 ]; then
        said="$("$package/api_maker_be" --version)"
    elif [ "$arch" = x64 ] && arch -x86_64 /usr/bin/true 2>/dev/null; then
        said="$(arch -x86_64 "$package/api_maker_be" --version)"
    fi
    if [ -n "$said" ]; then
        [ "$said" = "api_maker_be $version" ] || { echo "api_maker_be says '$said', not 'api_maker_be $version'" >&2; exit 1; }
        echo "$said : runs"
        if [ "$arch" = arm64 ]; then said="$("$package/am_tools" --version)"; else said="$(arch -x86_64 "$package/am_tools" --version)"; fi
        [ "$said" = "am_tools $version" ] || { echo "am_tools says '$said', not 'am_tools $version'" >&2; exit 1; }
        echo "$said : runs"
    else
        echo "darwin-$arch : not started on this Mac (no Rosetta) : built and checked for $machine"
    fi
    cp -R "$panel" "$package/admin-panel"
    echo "$version" >"$package/VERSION"
    cp "$readme" "$package/README.md"
    chmod 755 "$package/api_maker_be" "$package/am_tools"
    for library in $cores $engine_files; do chmod 755 "$package/$library"; done
    cat >"$package/package.json" <<EOF
{
    "name": "@sava-info-systems/api-maker-darwin-$arch",
    "version": "$version",
    "description": "API Maker v4 for macOS ($arch) : the server, its tools, the agents for code which runs on the Mac, the engine as a library of an app, and the admin panel ; its sandboxes run in Docker with the agents of @sava-info-systems/api-maker-sandbox-linux-$arch. Installed by @sava-info-systems/api-maker.",
    "homepage": "https://apimaker.dev",
    "author": "SAVA INFO SYSTEMS PRIVATE LIMITED",
    "license": "Apache-2.0",
    "os": ["darwin"],
    "cpu": ["$arch"],
    "files": ["api_maker_be", "am_tools", "libam_napi.dylib", "libam_ffi.dylib", "libam_engine.dylib", "am_engine.node", "admin-panel", "VERSION", "README.md"],
    "publishConfig": { "access": "public" }
}
EOF
    # (level 9 takes twice the time of level 6, for half a percent)
    python3 -B "$root/scripts/release/archives.py" npm "$package" "$out/npm" --level="$([ "$profile" = quick ] && echo 6 || echo 9)" >/dev/null
    rm -rf "$package"
    touch "$out/darwin-$arch.done"
    echo "✔ npm package : $(ls "$out"/npm/*"darwin-$arch-$version.tgz")"
}

# job [--after=<job>,…] [--waits] <name> <log> <command…> : start_job ; with --sequential, after the job started before
# it instead (which itself started only after the ones before it ended well).
previous=""
job() {
    local after="" waits=()
    while :; do
        case "$1" in
            --after=*) after="${1#*=}"; shift ;;
            --waits) waits=(--waits); shift ;;
            *) break ;;
        esac
    done
    [ "$sequential" = 0 ] || [ -z "$previous" ] || after="$previous"
    # With lanes, a cargo build (the command compile) waits for a lane first.
    lane_prefix=()
    [ "$3" != compile ] || lane_args
    [ ${#lane_prefix[@]} = 0 ] || waits=(--waits)
    start_job ${waits[@]+"${waits[@]}"} ${after:+"--after=$after"} "$1" "$2" ${lane_prefix[@]+"${lane_prefix[@]}"} "${@:3}"
    previous=$1
}

echo "API Maker $version : darwin $arches, profile $profile, Rust $toolchain → $out (logs : $logs)"
# The server alone, the libraries alone : so that the features the libraries ask of their dependencies (the allocator
# of a library loaded by a runner) are not the server's.
# (The profile quick : all of them are one build, see above.)
for arch in ${arches//,/ }; do
    triple="$(triple_of "$arch")"
    if [ "$profile" = quick ]; then
        programs="darwin-$arch build,darwin-$arch am_tools"
        job "darwin-$arch build" "$logs/darwin-$arch-build.log" \
            compile "$arch" quick --profile quick --target "$triple" -p api-maker-be -p am-engine -p am-engine-napi \
            -p am-napi -p am-ffi
    else
        programs="darwin-$arch server,darwin-$arch libraries,darwin-$arch am_tools,darwin-$arch engine"
        job "darwin-$arch server" "$logs/darwin-$arch-server.log" \
            compile "$arch" server --profile "$profile" --target "$triple" -p api-maker-be --bin api_maker_be
        job "darwin-$arch libraries" "$logs/darwin-$arch-libs.log" \
            compile "$arch" libs --profile "$profile" --target "$triple" -p am-napi -p am-ffi
    fi
    job "darwin-$arch am_tools" "$logs/darwin-$arch-am_tools.log" \
        compile "$arch" tools --profile "$profile" --target "$triple" -p am-tools --bin am_tools
    # API Maker as a library of an app, with the addon of Node-API to it : a build of their own, as the libraries.
    [ "$profile" = quick ] || job "darwin-$arch engine" "$logs/darwin-$arch-engine.log" \
        compile "$arch" engine --profile "$profile" --target "$triple" -p am-engine -p am-engine-napi
    # Packed as soon as they are built, while the other processor still compiles.
    job --after="$programs" --waits \
        "darwin-$arch package" "$logs/darwin-$arch-package.log" package "$arch"
done
wait_jobs
