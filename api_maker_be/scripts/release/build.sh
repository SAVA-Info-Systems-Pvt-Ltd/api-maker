#!/usr/bin/env bash
# The full release of every platform is one command : scripts/release/release.sh (it runs this script for Linux and
# Windows).
#
# Builds a release of API Maker v4 for Linux servers, the one the installer
# (https://apimaker.dev/v4/install.sh) installs :
#
#   api_maker_be    the server (glibc 2.35 or newer : Ubuntu 22.04, 24.04, 26.04)
#   am_tools        the compilers and the libraries the server starts when code is saved or a page of the admin panel
#                   asks for one (the compiler of TypeScript, its declarations, quicktype, postman, the audit of
#                   packages, the encoders of images), and which ends when nothing asked for a while : none of them is
#                   part of the server
#   am_agent        the program of the sandboxes, linked statically : copied into every sandbox image
#   am_agent.node, libam_agent.so
#                   the core of API Maker as a library the runners of Node.js and Bun load : an addon of Node-API
#                   (crate am-napi), the door to the core, a library of functions of C (am-ffi). Both are copied into
#                   the images of the sandboxes, whose runners then answer a request where its code runs
#   libam_engine.so, am_engine.node
#                   API Maker as a library of an app : the whole engine of an app's api_maker/ folder, which the
#                   clients of every language load into the app's own process (crate am-engine), and the addon of
#                   Node-API the client of JavaScript reaches it through (am-engine-napi). The clients look for them
#                   next to the server
#   admin-panel/    the admin panel (--panel, built), served by the server itself (adminPanel.folder)
#   VERSION, README.md
#
# and, for each processor of --sandboxes (every one of --arch by default), the sandbox package : am_agent and the two
# agent libraries alone, with VERSION and README.md. A Mac and a Windows machine run their sandboxes as Linux
# containers of their processor : npm and API Maker Launchpad give them this package, never the server or the admin
# panel of Linux.
#
# With --windows=x64, the release for Windows too, cross-compiled in the same container :
#
#   api_maker_be.exe    the server (Windows 10, 11, Server 2016 or newer). Its sandboxes are Linux containers (Docker
#                       Desktop) : their agents are the ones of the sandbox package of the same processor, which npm
#                       installs next to it
#   am_tools.exe        the compilers and the libraries the server starts when it needs them
#   am_napi.dll, am_ffi.dll
#                       the same two libraries for the runners of Windows itself (code marked runOnNativeProcess),
#                       under the names cargo gives them : the server finds them next to itself
#   am_engine.dll, am_engine.node
#                       the engine as a library of an app, and its addon of Node-API
#   admin-panel/, VERSION, README.md
#
#   scripts/release/build.sh [--arch=x64,arm64] [--sandboxes=x64,arm64] [--windows=x64]
#                            --panel=<folder of a built admin panel> [--out=<folder>]
#                            [--logs=<folder>] [--profile=dist] [--no-npm] [--no-manifest] [--sequential]
#                            [--no-pgo]
#                            (--sequential : or AM_RELEASE_SEQUENTIAL=1 ; --no-pgo : or AM_RELEASE_PGO=0)
#
# The servers, the agent libraries and the libraries of the engine of Linux are built with the profiles of their runs
# (profile-guided optimization) : before they compile, scripts/release/pgo.sh builds each processor's so that they
# count what runs, trains them on scratch databases and keeps what they counted (the jobs linux-<arch> pgo, about 50
# minutes each the first time, nothing when the profiles of these sources are there already). A Linux build without
# them fails rather than ship slower programs. --no-pgo, or another --profile than dist : none made, none used. Windows
# has none.
#
# Writes into <out> (default : target/release-<version>) :
#   api-maker-<version>-linux-<arch>.tar.gz and its .sha256
#   npm/sava-info-systems-api-maker-linux-<arch>-<version>.tgz : the same files as the npm package
#        @sava-info-systems/api-maker-linux-<arch>, which the installer downloads by default
#   npm/sava-info-systems-api-maker-sandbox-linux-<arch>-<version>.tgz : the sandbox package
#        @sava-info-systems/api-maker-sandbox-linux-<arch> (not with --no-npm, nor --sandboxes=)
#   api-maker-<version>-win32-<arch>.zip and its .sha256, and
#   npm/sava-info-systems-api-maker-win32-<arch>-<version>.tgz : the release for Windows (with --windows)
#   manifest.json : the version, and the name, size and SHA-256 of every file (not with --no-manifest : release.sh
#        writes its own)
# and into <logs> (default : <out>/logs) what each step printed, with the timings of each cargo (cargo --timings).
#
# Publishing is not done here : `npm publish <the .tgz> --access public` for each architecture, then the installer
# finds the version (`--version=<version>`, or the `latest` tag of npm).
#
# Everything is compiled in one Docker container (Dockerfile.builder, scripts/release/compile_linux.sh), for both
# architectures from either kind of machine, all at once : for each architecture the server, the agent libraries,
# am_agent, am_tools and the library of the engine are five cargo builds side by side, and the server, am_tools, the
# libraries and the library of the engine for Windows four more. AM_RELEASE_JOBS
# (8) compilations at a time in all, AM_RELEASE_LTO_PLACES (2) LTO links or compilations of am-core at a time (each
# takes gigabytes) and AM_RELEASE_LTO_MEMORY (GB : the memory of the container less 2) for all of them, as much as each
# held the last time, AM_RELEASE_MEMORY (16g : the fat LTO of the linux-arm64 server held 11.9 GB, which 12g did
# not leave room for) for the container. The compiled crates stay in the release cache (scripts/release/cache.sh :
# ../____release_cache, linux-<arch>/ and, for Windows, win32-<arch>/), outside Docker : a second build compiles what
# changed, even after the volumes of Docker were removed. Each platform is packed as
# soon as its files are built and checked, while the others still compile. With --sequential (release.sh --sequential)
# one after the other instead : the server, the libraries, the agent, am_tools, the library of the engine, then the
# package, of each platform in turn. The admin panel is the one --panel names, built already. The version is the one
# of Cargo.toml ([workspace.package] version).
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
arches="x64,arm64"
# The processors whose sandbox package is made : every one of --arch, unless --sandboxes says.
sandboxes="-"
windows=""
panel=""
out=""
logs=""
profile="dist"
npm_packages=1
manifest=1
sequential="${AM_RELEASE_SEQUENTIAL:-0}"
# The profiles of the runs of Linux : made and used (1), or neither (0 : --no-pgo).
pgo="${AM_RELEASE_PGO:-1}"
for argument in "$@"; do
    case "$argument" in
        --arch=*) arches="${argument#*=}" ;;
        --sandboxes=*) sandboxes="${argument#*=}" ;;
        --windows=*) windows="${argument#*=}" ;;
        --panel=*) panel="${argument#*=}" ;;
        --out=*) out="${argument#*=}" ;;
        --logs=*) logs="${argument#*=}" ;;
        --profile=*) profile="${argument#*=}" ;;
        --no-npm) npm_packages=0 ;;
        --no-manifest) manifest=0 ;;
        --sequential) sequential=1 ;;
        --no-pgo) pgo=0 ;;
        -h | --help) sed -n '2,/^set -euo pipefail$/{/^set -euo pipefail$/!p;}' "$0"; exit 0 ;;
        *) echo "unknown argument : $argument (see --help)" >&2; exit 2 ;;
    esac
done
# The profiles are made for what is delivered (the cargo profile dist, built with `release` and its profile).
[ "$profile" = dist ] || pgo=0
case "$pgo" in 0 | 1) ;; *) echo "AM_RELEASE_PGO : 0 or 1, not $pgo" >&2; exit 2 ;; esac
for arch in ${arches//,/ }; do
    case "$arch" in x64 | arm64) ;; *) echo "unknown architecture : $arch (x64 or arm64)" >&2; exit 2 ;; esac
done
[ "$sandboxes" != "-" ] || sandboxes="$arches"
# A sandbox package is made of the files of the Linux package of its processor.
for arch in ${sandboxes//,/ }; do
    case ",$arches," in *",$arch,"*) ;; *) echo "--sandboxes=$arch needs --arch=$arch : the sandbox package is made of the files of linux-$arch" >&2; exit 2 ;; esac
done
# MinGW-w64 of the builder makes programs for x86_64 only.
for arch in ${windows//,/ }; do
    case "$arch" in x64) ;; *) echo "unknown architecture for Windows : $arch (x64)" >&2; exit 2 ;; esac
done
[ -n "$arches$windows" ] || { echo "nothing to build : --arch=x64,arm64 and/or --windows=x64" >&2; exit 2; }
[ -z "$windows" ] || command -v python3 >/dev/null || { echo "Python 3 is needed : it makes the zip archive of Windows" >&2; exit 1; }

version="$(sed -n '/^\[workspace.package\]/,/^\[/{s/^version *= *"\(.*\)"/\1/p;}' "$root/Cargo.toml")"
[ -n "$version" ] || { echo "no version in Cargo.toml" >&2; exit 1; }
out="${out:-$root/target/release-$version}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
logs="${logs:-$out/logs}"
mkdir -p "$logs"
logs="$(cd "$logs" && pwd)"
rust_version="$(cd "$root" && rustc --version 2>/dev/null | awk '{print $2}')"
rust_version="${rust_version:-stable}"
# A builder per Rust and per Dockerfile.builder : one made before that file changed lacks what it now installs.
image="am-release-builder:$rust_version-$(shasum -a 256 "$root/scripts/release/Dockerfile.builder" | cut -c1-12)"
container="am-release-linux-$$"
# Sourced here, with the trap which removes its folder : a run which stops on its arguments leaves nothing.
source "$root/scripts/release/jobs.sh"
source "$root/scripts/release/cache.sh"
trap 'docker rm -f "$container" >/dev/null 2>&1 || true; jobs_end' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
echo "API Maker $version : linux ${arches:-none}, windows ${windows:-none}, profile $profile$([ "$pgo" = 0 ] || [ -z "$arches" ] || printf ' with the profiles of the runs of Linux'), Rust $rust_version → $out (logs : $logs)"

# ---- The admin panel : built already
[ -n "$panel" ] || { echo "--panel=<folder> : the folder of a built admin panel" >&2; exit 1; }
[ -f "$panel/index.html" ] || { echo "$panel has no index.html : it is no built admin panel" >&2; exit 1; }

# ---- The builder
make_builder() {
    local other
    # Loaded from the release cache when Docker lost it (cache.sh), else made ; saved there either way.
    builder_image "$image" "$rust_version" "$root/scripts/release" >"$logs/linux-builder.log" 2>&1 \
        || { tail -40 "$logs/linux-builder.log" >&2; return 1; }
    # The builders of another Rust or of another Dockerfile.builder never serve again (one still in use stays).
    for other in $(docker images am-release-builder --format '{{.Repository}}:{{.Tag}}'); do
        [ "$other" = "$image" ] || docker rmi "$other" >/dev/null 2>&1 || true
    done
}
run_step builder-image "$logs/linux-builder.log" make_builder || exit 1

# ---- The profiles of the runs of the Linux servers, of their agent libraries and of their libraries of the engine
# (scripts/release/pgo.sh) : made before they compile, of these sources, one processor after the other (the LTO of a
# server which counts takes much of the memory of Docker : on arm64 8 GB thin, 16.3 GB fat), unless they are made of
# these sources already.
pgo_jobs=""
if [ "$pgo" = 1 ]; then
    trained="server,agents,engine"
    for arch in ${arches//,/ }; do
        start_job ${pgo_jobs:+"--after=${pgo_jobs##*,}"} "linux-$arch pgo" "$logs/linux-$arch-pgo.log" \
            bash "$root/scripts/release/pgo.sh" --platforms="linux-$arch" --for="$trained" --sources="$root"
        pgo_jobs="${pgo_jobs:+$pgo_jobs,}linux-$arch pgo"
    done
fi

# ---- Every architecture at once, in one container
compile_in_docker() {
    local volumes arch progress_mount=() folder
    volumes=()
    # One folder of the release cache (cache.sh) per architecture for the builds, one for the packages of crates.io : a
    # second build is quick, and a removal of the volumes of Docker loses nothing (the first time, what the volumes of
    # the scripts before held is copied there).
    for arch in ${arches//,/ }; do
        folder="$(cache_folder "linux-$arch" "am-release-target-$arch" "$image")" || return 1
        volumes+=(-v "$folder:/target/$arch")
    done
    for arch in ${windows//,/ }; do
        folder="$(cache_folder "win32-$arch" "am-release-target-win32-$arch" "$image")" || return 1
        volumes+=(-v "$folder:/target/win32-$arch")
    done
    folder="$(cache_folder cargo-registry am-release-registry "$image")" || return 1
    volumes+=(-v "$folder:/usr/local/cargo/registry")
    # The board of release.sh reads what the builds of the container do.
    if [ -n "${AM_RELEASE_PROGRESS:-}" ]; then
        progress_mount=(-v "$AM_RELEASE_PROGRESS:/progress" -e AM_RELEASE_PROGRESS=/progress)
    fi
    # Capped : the machine's other containers (the databases of a developer) keep their memory. Fat LTO needs the most.
    docker run --rm --init --name "$container" --memory="${AM_RELEASE_MEMORY:-16g}" \
        -e AM_ARCHES="$arches" -e AM_WINDOWS_ARCHES="$windows" -e AM_VERSION="$version" -e AM_PROFILE="$profile" \
        -e AM_RELEASE_JOBS="${AM_RELEASE_JOBS:-8}" -e AM_RELEASE_LTO_PLACES="${AM_RELEASE_LTO_PLACES:-2}" \
        -e AM_RELEASE_LTO_MEMORY="${AM_RELEASE_LTO_MEMORY:-}" -e AM_RELEASE_SEQUENTIAL="$sequential" \
        -e AM_RELEASE_PGO="$pgo" -e AM_RELEASE_PGO_LTO="${AM_RELEASE_PGO_LTO:-thin}" \
        -v "$root:/src:ro" "${volumes[@]}" \
        -v "$out:/out" -v "$logs:/logs" ${progress_mount[@]+"${progress_mount[@]}"} \
        "$image" bash /src/scripts/release/compile_linux.sh
}
# No comma in the name : jobs are named in a list (start_job --after=<job>,<job>).
compile_job="compile (linux $(printf '%s' "${arches:-none}" | tr ',' ' ') ; windows $(printf '%s' "${windows:-none}" | tr ',' ' '))"
cores="am_agent.node libam_agent.so"
# API Maker as a library of an app, and the addon of Node-API to it (compile_linux.sh).
engine_files="libam_engine.so am_engine.node"

# tgz_of <name of an npm package> : the file `npm pack` makes of it at this version.
tgz_of() {
    local name="${1#@}"
    printf '%s-%s.tgz' "${name//\//-}" "$version"
}

# ready_to_pack <stage> : in a package job : until compile_linux.sh checked the files of the stage folder
# (<stage>.staged).
ready_to_pack() {
    await_file "$1.staged" "$compile_job"
    [ -f "$panel/index.html" ] || { echo "$panel has no index.html : it is no built admin panel" >&2; return 1; }
    grep -lq "____BE_HOST_PORT____" "$panel"/main*.js || echo "warning : the admin panel names no ____BE_HOST_PORT____ : it was built for one address" >&2
    job_begins
}

# package <arch> : the archive and the npm package of the files compile_linux.sh put into the stage folder.
package() {
    local arch=$1 name="api-maker-$version-linux-$1" stage="$out/api-maker-$version-linux-$1" library tarring
    ready_to_pack "$stage"
    cp -R "$panel" "$stage/admin-panel"
    echo "$version" >"$stage/VERSION"
    # The README that ships inside every package and tar, and that npm shows : the one of this repository (how to
    # install API Maker), or a short one when it is not there.
    if [ -f "$root/README.md" ]; then
        cp "$root/README.md" "$stage/README.md"
    else
        cat >"$stage/README.md" <<EOF
# API Maker $version (Linux, $arch)

Installed by the API Maker installer : \`curl -fsSL https://apimaker.dev/v4/install.sh | sudo bash\`.

- \`api_maker_be\` : the server. \`api_maker_be --appRoot=<this folder> --envPath=<.env>\` ; its settings are read from
  the \`.env\` file and the environment (\`am__port\`, \`am__dataStore\`, …).
- \`am_tools\` : the compilers and the libraries the server starts when code is saved or a page of the admin panel asks
  for one (the server finds it next to itself) ; it ends when nothing asked for a while.
- \`am_agent\` : the program of the sandboxes, copied into every sandbox image (the server finds it next to itself).
- \`am_agent.node\`, \`libam_agent.so\` : API Maker itself as a library the runners of Node.js and Bun load, copied
  into the images of the sandboxes (the server finds them next to itself) : a request which runs code of an account is
  answered inside its sandbox.
- \`libam_engine.so\`, \`am_engine.node\` : API Maker as a library of an app, which the clients of every language
  load into the app's own process (they find it next to the server), and the addon of Node-API the client of
  JavaScript reaches it through.
- \`admin-panel/\` : the admin panel, served by the server on \`am__adminPanel__port\` when \`am__adminPanel__folder\`
  names this folder.
EOF
    fi
    chmod 755 "$stage/api_maker_be" "$stage/am_tools" "$stage/am_agent"
    for library in $cores $engine_files; do chmod 755 "$stage/$library"; done
    # The npm package is packed from the stage itself while the archive is made, which leaves its package.json out :
    # `files` names what the package holds.
    if [ "$npm_packages" = 1 ]; then
        mkdir -p "$out/npm"
        # Linux alone : `npm install -g @sava-info-systems/api-maker` on a Mac or on Windows takes the sandbox
        # package of its processor instead (package_sandbox), which holds what its sandboxes run and nothing of the
        # server or of the admin panel of Linux. The installer and the update from the admin panel read this package by
        # its name, not through npm.
        cat >"$stage/package.json" <<EOF
{
    "name": "@sava-info-systems/api-maker-linux-$arch",
    "version": "$version",
    "description": "API Maker v4 for Linux ($arch) : the server, its tools, the programs of its sandboxes, the engine as a library of an app and the admin panel. Installed by https://apimaker.dev/v4/install.sh and by @sava-info-systems/api-maker.",
    "homepage": "https://apimaker.dev",
    "author": "SAVA INFO SYSTEMS PRIVATE LIMITED",
    "license": "Apache-2.0",
    "os": ["linux"],
    "cpu": ["$arch"],
    "files": ["api_maker_be", "am_tools", "am_agent", "am_agent.node", "libam_agent.so", "libam_engine.so", "am_engine.node", "admin-panel", "VERSION", "README.md"],
    "publishConfig": { "access": "public" }
}
EOF
    fi
    # GNU tar of the builder : the tar of macOS adds its extended attributes, which GNU tar warns about on every file.
    # It packs a copy inside the container : macOS may still touch the attributes of files just copied into the stage,
    # and GNU tar stops on a file whose attributes change while it reads it through the mount.
    docker run --rm -v "$out:/out" "$image" sh -c "cp -R '/out/$name' /tmp/ \
        && tar --owner=0 --group=0 --numeric-owner --exclude='$name/package.json' -C /tmp -czf '/out/$name.tar.gz' '$name'" &
    tarring=$!
    if [ "$npm_packages" = 1 ]; then
        (cd "$out/npm" && npm pack "$stage" --pack-destination "$out/npm" >/dev/null)
        case ",$sandboxes," in *",$arch,"*) package_sandbox "$arch" ;; esac
    fi
    wait "$tarring"
    rm -f "$stage/package.json"
    (cd "$out" && shasum -a 256 "$name.tar.gz" >"$name.tar.gz.sha256")
    echo "✔ $out/$name.tar.gz ($(du -h "$out/$name.tar.gz" | cut -f1))"
    if [ "$npm_packages" = 1 ]; then echo "✔ npm package : $out/npm/$(tgz_of "@sava-info-systems/api-maker-linux-$arch")"; fi
}

# package_sandbox <arch> : the npm package of the sandboxes of a Mac and of Windows of this processor, which are Linux
# containers : am_agent and the two agent libraries of the Linux package (the stage folder of package), with VERSION
# and README.md, and nothing of the server or of the admin panel. npm installs it on a Mac and on Windows only (its
# `os`), API Maker Launchpad unpacks it into the sandbox folder of a release ; the server finds it through
# AM_SANDBOX_AGENT and AM_SANDBOX_CORE.
package_sandbox() {
    local arch=$1 stage="$out/api-maker-$version-linux-$1" sandbox="$out/api-maker-$version-sandbox-linux-$1" file
    rm -rf "$sandbox"
    mkdir -p "$sandbox"
    # Links to the files of the Linux package, in the same folder : nothing is copied.
    for file in am_agent $cores VERSION README.md; do
        ln "$stage/$file" "$sandbox/$file" 2>/dev/null || cp -p "$stage/$file" "$sandbox/$file"
    done
    cat >"$sandbox/package.json" <<EOF
{
    "name": "@sava-info-systems/api-maker-sandbox-linux-$arch",
    "version": "$version",
    "description": "API Maker v4 : what the sandboxes of a Mac or a Windows machine ($arch) run, which are Linux containers : the launcher am_agent and the agent libraries, nothing of the server. Installed by @sava-info-systems/api-maker and by API Maker Launchpad.",
    "homepage": "https://apimaker.dev",
    "author": "SAVA INFO SYSTEMS PRIVATE LIMITED",
    "license": "Apache-2.0",
    "os": ["darwin", "win32"],
    "cpu": ["$arch"],
    "files": ["am_agent", "am_agent.node", "libam_agent.so", "VERSION", "README.md"],
    "publishConfig": { "access": "public" }
}
EOF
    (cd "$out/npm" && npm pack "$sandbox" --pack-destination "$out/npm" >/dev/null)
    rm -rf "$sandbox"
    echo "✔ npm package : $out/npm/$(tgz_of "@sava-info-systems/api-maker-sandbox-linux-$arch")"
}

# package_windows <arch> : the zip archive and the npm package of the files for Windows compile_linux.sh put into the
# stage folder.
package_windows() {
    local arch=$1 name="api-maker-$version-win32-$1" stage="$out/api-maker-$version-win32-$1" zipping
    ready_to_pack "$stage"
    cp -R "$panel" "$stage/admin-panel"
    echo "$version" >"$stage/VERSION"
    if [ -f "$root/README.md" ]; then
        cp "$root/README.md" "$stage/README.md"
    else
        printf '# API Maker %s (Windows, %s)\n\nInstalled by `npm install -g @sava-info-systems/api-maker`.\n' \
            "$version" "$arch" >"$stage/README.md"
    fi
    # The npm package is packed from the stage itself while the archive is made, which leaves its package.json out.
    if [ "$npm_packages" = 1 ]; then
        mkdir -p "$out/npm"
        # Windows only : the agents of its sandboxes are the ones of the sandbox package of the same processor, which
        # npm installs next to this one (that package names Windows and macOS). The libraries are the agents of the
        # runners of Windows itself.
        cat >"$stage/package.json" <<EOF
{
    "name": "@sava-info-systems/api-maker-win32-$arch",
    "version": "$version",
    "description": "API Maker v4 for Windows ($arch) : the server, its tools, the agents of the code which runs on Windows itself, the engine as a library of an app and the admin panel ; its sandboxes run in Docker Desktop with the agents of @sava-info-systems/api-maker-sandbox-linux-$arch. Installed by @sava-info-systems/api-maker.",
    "homepage": "https://apimaker.dev",
    "author": "SAVA INFO SYSTEMS PRIVATE LIMITED",
    "license": "Apache-2.0",
    "os": ["win32"],
    "cpu": ["$arch"],
    "files": ["api_maker_be.exe", "am_tools.exe", "am_napi.dll", "am_ffi.dll", "am_engine.dll", "am_engine.node", "admin-panel", "VERSION", "README.md"],
    "publishConfig": { "access": "public" }
}
EOF
    fi
    # The folder at the top, as in the archives of Linux. Python's zipfile : what macOS keeps of a file besides its
    # bytes (its extended attributes) stays out.
    python3 - "$out" "$name" <<'PYTHON' &
import os
import sys
import zipfile

out, name = sys.argv[1], sys.argv[2]
top = os.path.join(out, name)
with zipfile.ZipFile(os.path.join(out, name + ".zip"), "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
    for folder, folders, files in os.walk(top):
        folders.sort()
        for file in sorted(files):
            if folder == top and file == "package.json":
                continue
            path = os.path.join(folder, file)
            archive.write(path, os.path.relpath(path, out))
PYTHON
    zipping=$!
    if [ "$npm_packages" = 1 ]; then
        (cd "$out/npm" && npm pack "$stage" --pack-destination "$out/npm" >/dev/null)
    fi
    wait "$zipping"
    rm -f "$stage/package.json"
    (cd "$out" && shasum -a 256 "$name.zip" >"$name.zip.sha256")
    echo "✔ $out/$name.zip ($(du -h "$out/$name.zip" | cut -f1))"
    if [ "$npm_packages" = 1 ]; then echo "✔ npm package : $out/npm/$(tgz_of "@sava-info-systems/api-maker-win32-$arch")"; fi
}

# The compilation, and the packing of each platform as soon as compile_linux.sh made its files (<stage>.staged) ; with
# --sequential, once the compilation ended, one package after the other.
rm -f "$out"/api-maker-"$version"-*.staged
start_job ${pgo_jobs:+"--after=$pgo_jobs"} "$compile_job" "$logs/linux-compile.log" compile_in_docker
previous="$compile_job"
# pack <name> <log> <command…> : the package job, with --sequential after the job before it.
pack() {
    local after=""
    [ "$sequential" = 0 ] || after="$previous"
    start_job --waits ${after:+"--after=$after"} "$@"
    previous=$1
}
for arch in ${arches//,/ }; do
    pack "linux-$arch package" "$logs/linux-$arch-package.log" package "$arch"
done
for arch in ${windows//,/ }; do
    pack "win32-$arch package" "$logs/win32-$arch-package.log" package_windows "$arch"
done
wait_jobs
rm -f "$out"/api-maker-"$version"-*.staged
[ "$manifest" = 1 ] || exit 0

# ---- What was made
(
    cd "$out"
    printf '{\n    "version": "%s",\n    "files": [\n' "$version"
    first=1
    # Only the files of Linux and Windows : release.sh builds the ones of macOS into the same folder meanwhile.
    for file in api-maker-"$version"-linux-*.tar.gz npm/*-linux-*-"$version".tgz \
        api-maker-"$version"-win32-*.zip npm/*-win32-*-"$version".tgz; do
        [ -f "$file" ] || continue
        [ $first = 1 ] || printf ',\n'
        first=0
        printf '        { "name": "%s", "bytes": %s, "sha256": "%s" }' "$file" "$(wc -c <"$file" | tr -d ' ')" "$(shasum -a 256 "$file" | cut -d' ' -f1)"
    done
    printf '\n    ]\n}\n'
) >"$out/manifest.json"
cat "$out/manifest.json"
