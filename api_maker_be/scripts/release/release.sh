#!/usr/bin/env bash
# ======================================================================================================================
#  One command builds a full release of API Maker, every platform, ready to publish, with the admin panel built
#  already (its folder holds index.html) :
#
#      bash scripts/release/release.sh --panel=<folder>
#
#  into ../____publish_rust (API_Maker_Full/____publish_rust, next to this repository) :
#
#      npm/sava-info-systems-api-maker-<version>.tgz                 the package people install : the `api-maker`
#                                                                         command, which starts the build of its machine
#      npm/sava-info-systems-api-maker-<platform>-<version>.tgz      one package per platform : linux-x64,
#                                                                         linux-arm64, darwin-arm64, win32-x64 (no
#                                                                         darwin-x64 : an Intel Mac is not built for),
#                                                                         each with the engine as a library of an app
#                                                                         (libam_engine, am_engine.node), which the
#                                                                         clients load into the app's own process
#      npm/sava-info-systems-api-maker-sandbox-linux-<arch>-<version>.tgz
#                                                                         what the sandboxes of a Mac and of Windows run
#                                                                         (Linux containers) : am_agent and the agent
#                                                                         libraries alone
#      tar/api-maker-<version>-linux-<arch>.tar.gz (+ .sha256)            the archive of a Linux server : unpacked, or
#                                                                         the upload of "Deploy API Maker"
#      zip/api-maker-<version>-win32-x64.zip (+ .sha256)                  the server for Windows, without npm
#      README.md, PUBLISH.md, manifest.json, SHA256SUMS
#      publish-to-npm.sh                                                   publishes every package, in order
#      docker/                                                             the Docker image savainfosystems/api-maker of
#                                                                         the release, linux/amd64 and linux/arm64, made
#                                                                         of the archives of tar/ (scripts/release/docker :
#                                                                         its Dockerfile, its build in docker/cache, the
#                                                                         page of Docker Hub) ; this Mac's processor is
#                                                                         in Docker too, savainfosystems/api-maker:<version>
#      publish-to-docker.sh                                                pushes it to Docker Hub, with its tags (4.6.0,
#                                                                         4.6, 4, latest ; beta for a prerelease)
#      clients/                                                            the clients of every language, packed for their
#                                                                         registries at the number of the release, under the
#                                                                         names of clients/names.json (api-maker-client) :
#                                                                         scripts/release/clients.sh
#      publish-clients.sh                                                  publishes them : npm, PyPI, crates.io, NuGet,
#                                                                         Maven Central, Go modules, Packagist
#      publish.sh                                                          all at once : Docker Hub beside npm, then the
#                                                                         clients
#
#  then publishing is one more command :   cd ../____publish_rust && ./publish.sh   (or publish-to-npm.sh,
#  publish-to-docker.sh and publish-clients.sh, one after the other, or in terminals of their own)
#
#  Every program is built from one copy of the sources taken when the release starts (target/am-release/src) : a
#  server takes only the agent libraries built from its own sources, and the working tree may change meanwhile.
#
#  The script first asks for the release number (4.0.1, 4.1.0-beta.1) and keeps this repository at it
#  (scripts/release/projects.py) : it writes the number into the files which name it (Cargo.toml and Cargo.lock, the
#  package.json of local-client and tools, the examples of the Docker files), then commits every uncommitted change on
#  master and pushes master to origin. When the release is built, the branch <number> is made at that commit, and
#  pushed to origin with master ; master stays checked out. A release which does not build
#  pushes no branch : run it again with the same number (a push of master which failed is done again then). A number
#  built before but never published to npm is built again the same way : at the end, its old branch <number> is removed
#  from origin and from here, then made again at the commit of the new release. Once npm has the number, the release is
#  refused.
#
#  Everything is built at once : Linux (both processors) and Windows (x64) in one Docker container,
#  macOS (Apple silicon, arm64) on this Mac, and for each platform the server and the agent libraries side by side ; each
#  platform is packed as soon as its own builds end. A Mac and Windows run their sandboxes as Linux containers : their
#  packages need the Linux build of their processor, whose launcher and agent libraries alone make the sandbox package
#  of that processor (npm installs it next to theirs). What each build prints goes into target/am-release/logs
#  (`tail -f target/am-release/logs/*.log` to follow it), with the timings of each cargo (*-timings.html).
#
#  What cargo compiled stays from one release to the next in the release cache, ../____release_cache (next to this
#  engine, or AM_RELEASE_CACHE ; scripts/release/cache.sh) : the target folders of Linux,
#  Windows and macOS, the profiles of the runs of Linux, the packages of crates.io and the builder image. It is on the
#  disk of this Mac, not in Docker : a removal of the containers, volumes or images of Docker loses none of it, and the
#  next release compiles only what changed. The first release with it copies what the Docker volumes of the scripts
#  before held (am-release-target-*, am-release-registry) ; the volumes stay until removed by hand.
#
#  The clients are packed with the tools of the build assets, ../____build_assets (next to this engine, or
#  AM_BUILD_ASSETS ; scripts/release/build_assets.sh) : Python, a JDK, Gradle and the .NET SDK, downloaded there once,
#  whatever this machine has installed.
#
#  On a terminal, a board (scripts/release/board.py) shows the release while it builds : how much of it is done, when
#  it started and when it should end, every step (○ waits for its turn, the circle fills while it runs, ✔ done, ✖
#  failed), the builds which run at once side by side, and what each does now : the crates cargo compiles, its LTO
#  links. When it should end is learnt from the releases before on this machine (target/am-release/history.json).
#  Elsewhere (a file, a pipe) it writes a line when each step ends.
#
#  The servers of Linux, their agent libraries and their libraries of the engine are built with the profiles of their
#  runs (profile-guided optimization : fewer cycles a request, scripts/release/pgo.sh) : before Linux compiles, each
#  processor's are built so that they count what runs, trained on scratch databases in Docker, and what they counted is
#  kept (the steps linux-<arch> pgo : about 50 minutes each the first time, nothing when the profiles of the same
#  sources are there already). macOS and Windows have none. The servers and the libraries of the engine of Linux are
#  linked by a thin LTO (AM_RELEASE_PGO_LTO), the ones which count too : the linux-arm64 server which counts holds
#  8 GB. Its fat LTO holds 16.3 GB, more than a machine of Docker of 16 GB has left beside its databases : stop them,
#  or give Docker more memory, for that one.
#
#  With --sequential everything is built one after the other instead : the npm package, then the platforms in the
#  order of --platforms, each packed before the next starts, and the builds of a platform one after
#  the other too : its server, its libraries, its agent (Linux), am_tools, its library of the engine, then its
#  package. What each platform built stays in a folder of its own (target/am-release/sequential), and the release
#  keeps there what it builds : its
#  number, its platforms, the copy of the sources it builds and which platforms are built. A release which stopped (a
#  failure, Ctrl-C, the machine restarted) is resumed with --resume : the platforms built are kept, the one which was
#  building starts again from its beginning, then the ones after it. A resumed release builds the copy of the sources it
#  started with : a change of the working tree since needs a new release.
#
#  Options :
#      --version=<number>      the release number, instead of asking for it (then nothing is asked)
#      --no-git                a trial build : the version of Cargo.toml, no file changed, nothing committed or pushed
#      --platforms=linux-x64,linux-arm64,darwin-arm64,win32-x64
#                              what to build (all by default ; a release to publish has them all). darwin-x64 (an
#                              Intel Mac) is built only when named here, never by default. One platform
#                              alone : --platforms=linux-x64 (with --no-git, unless it is a release
#                              to publish). A Mac and Windows need the Linux build of their processor too :
#                              --platforms=linux-arm64,darwin-arm64
#                              Named, they are built as fast as the machine builds them : the container of Linux and
#                              Windows takes all of Docker (its memory less 1 GB, every processor, the LTO links
#                              as many at once as that memory holds), not the share a full release leaves to the other
#                              containers. Not with --sequential
#      --panel=<folder>        the admin panel, built (its folder holds index.html) : needed
#      --out=<folder>          another folder than ../____publish_rust (it is emptied first)
#      --profile=dist          the cargo profile (dist : what is delivered, see Cargo.toml)
#      --check                 then check the release : the tests of the api-maker command, the files of each package,
#                              every program built from the same sources (not done by default)
#      --sequential            one platform after the other, and one build of it after the other (the server, the
#                              libraries, the agent, am_tools, the library of the engine, the package), each platform
#                              kept once built, so that the release can be resumed.
#                              When a sequential release stopped before, it asks first (on a terminal) whether to
#                              resume it
#      --resume                resumes the sequential release which stopped : its number, its platforms, its profile,
#                              its admin panel and its copy of the sources. When there is none, or it can not be
#                              resumed (an option given which says otherwise, its copy of the sources changed since),
#                              a new sequential release starts instead
#      --no-pgo                Linux without the profiles of its runs : none made, none used (a quicker trial ; a
#                              release to publish has them)
#      --no-docker             no Docker image (scripts/release/docker/image.sh makes it later from the publish folder).
#      --no-clients            no clients (scripts/release/clients.sh packs them later : --version=<number>
#                              --out=<publish folder>)
#      -h | --help
#
#  Environment : the Docker container (Linux and Windows) AM_RELEASE_JOBS (8 compilations at a time),
#  AM_RELEASE_LTO_PLACES (2 LTO links or compilations of am-core at a time : each takes gigabytes),
#  AM_RELEASE_LTO_MEMORY (GB for all of them, as much as each held the last time : the container's less 2),
#  AM_RELEASE_MEMORY (16g) ; with --platforms : the processors of Docker, as many, and the memory of Docker less 1 GB ;
#  AM_RELEASE_PGO_LTO (thin : the LTO of the Linux servers built with the profiles of their runs ; fat : as before
#  2 Dec 2026, 36 to 58 minutes a server where thin takes 2) ;
#  the Mac AM_RELEASE_MAC_JOBS (8) and AM_RELEASE_MAC_LTO_PLACES (2) ; AM_RELEASE_BOARD :
#  live (the board, on a terminal), plain (a line for each step which ends), off (what the script itself says, as
#  before the board) ; AM_DOCKER_REPOSITORY (savainfosystems/api-maker : the repository of the image on Docker Hub) ;
#  AM_RELEASE_EDITION (none : the name of the edition built, shown after « API Maker v4 » and on the board).
#  Needs Docker (with buildx, and the emulation of amd64 on an arm64 machine : the image of each processor runs its
#  steps there), Node.js and npm, Python 3, the Xcode command line tools and rustup.
# ======================================================================================================================
set -euo pipefail
# One group, read whole before it runs : bash reads a script while it runs it, and the working tree changes while a
# release builds (an edit of this file would then make the running release read the middle of another line).
{

root="$(cd "$(dirname "$0")/../.." && pwd)"
# ../____publish_rust (once the options are known).
out=""
# What a release builds when --platforms names nothing. A sequential release which started with a platform no longer in
# this list (darwin-x64, before 12 Nov 2026) drops it when it is resumed, unless it was named (--platforms).
default_platforms="linux-x64,linux-arm64,darwin-arm64,win32-x64"
platforms="$default_platforms"
panel=""
profile="dist"
check=0
release=""
git_mode=1
sequential=0
resume=0
# The profiles of the runs of Linux (scripts/release/pgo.sh) : made and used (1), or neither (0 : --no-pgo).
pgo=1
# The Docker image of the release (scripts/release/docker/image.sh) : made (1), or not (0 : --no-docker, a release
# without Linux).
docker_image=1
# The clients of the release (scripts/release/clients.sh) : packed (1), or not (0 : --no-clients).
clients=1
# 1 when --platforms names what to build : the build in Docker then takes the whole of Docker (full_speed below).
named_platforms=0
# The options a resumed release takes from the release it resumes, when given too.
fixed=""
for argument in "$@"; do
    case "$argument" in
        --platforms=*) platforms="${argument#*=}"; fixed_platforms="$platforms"; named_platforms=1; fixed="$fixed --platforms" ;;
        --panel=*) panel="${argument#*=}"; fixed="$fixed --panel" ;;
        --out=*) out="${argument#*=}" ;;
        --profile=*) profile="${argument#*=}"; fixed="$fixed --profile" ;;
        --check) check=1 ;;
        --version=*) release="${argument#*=}"; fixed="$fixed --version" ;;
        --no-git) git_mode=0; fixed="$fixed --no-git" ;;
        --no-pgo) pgo=0; fixed="$fixed --no-pgo" ;;
        --no-docker) docker_image=0 ;;
        --no-clients) clients=0 ;;
        --sequential) sequential=1 ;;
        --resume) sequential=1; resume=1 ;;
        -h | --help) sed -n '2,/^# ====/p' "$0"; exit 0 ;;
        *) echo "unknown argument : $argument (see --help)" >&2; exit 2 ;;
    esac
done

started=$(date +%s)
# The name of the edition built, shown after « API Maker v4 » (AM_RELEASE_EDITION : none, nothing shown).
edition="${AM_RELEASE_EDITION:-}"
board_pid=""
current_step=""
# 1 once a sequential release keeps what it builds : one which stops then says how to resume it.
resumable=0
# step <id> <title> : the steps of this script itself, one after the other : the one before ends well, this one starts
# (the board knows it by <id>).
step() {
    step_end
    current_step=$1
    progress "$1" start release.log
    printf '\n\033[36m━━━━ %s\033[0m\n' "$2"
}
step_end() {
    [ -z "$current_step" ] || progress "$current_step" end 0
    current_step=""
}
# note <line> : what the board shows above itself, and the log of this script keeps.
note() {
    echo "$*"
    [ -z "$board_pid" ] || printf '%s\n' "$*" >>"$AM_RELEASE_PROGRESS/notes"
}
fail() {
    [ -z "$current_step" ] || progress "$current_step" end 1
    current_step=""
    board_stop 1
    # The board showed the end of the log of the build which failed ; else the end of the log of the job which failed.
    [ -n "$failed_job" ] && [ ! -e "${AM_RELEASE_PROGRESS:-.}/reported" ] && report_failed_job >&2
    printf '\n\033[31m✖  %s\033[0m\n' "$*" >&2
    exit 1
}
source "$root/scripts/release/jobs.sh"
# The release cache (scripts/release/cache.sh : ../____release_cache) : the target folders of every platform, the packages
# of crates.io and the builder, outside Docker. Exported : build.sh, build_macos.sh and pgo.sh run from the copy of the
# sources, whose `..` is not next to this repository.
source "$root/scripts/release/cache.sh"
# The tools the clients are packed with (scripts/release/build_assets.sh : ../____build_assets) : Python, a JDK, Gradle,
# the .NET SDK, downloaded there once. Exported : clients.sh runs from the copy of the sources.
export AM_BUILD_ASSETS="${AM_BUILD_ASSETS:-$(cd "$root/.." && pwd)/____build_assets}"

# board_start : the board of the release (scripts/release/board.py), on the terminal of this script, which itself writes
# into the log release.log meanwhile. Each step tells it what it does (`progress` of jobs.sh) through the folder
# AM_RELEASE_PROGRESS, which the builds in Docker see too.
board_start() {
    local mode="${AM_RELEASE_BOARD:-auto}" waited=0 one_by_one=""
    case "$mode" in auto | live | plain) ;; off) return 0 ;; *) fail "AM_RELEASE_BOARD : live, plain or off, not $mode" ;; esac
    # A build alone takes another time than beside the others : the times of sequential releases are learnt apart
    # (one-by-one : since each build of a platform runs alone too, not beside the other builds of its platform).
    [ "$sequential" = 0 ] || one_by_one=/one-by-one
    export AM_RELEASE_PROGRESS="$work/progress"
    rm -rf "$AM_RELEASE_PROGRESS"
    mkdir -p "$AM_RELEASE_PROGRESS"
    python3 "$root/scripts/release/board.py" --mode="$mode" --progress="$AM_RELEASE_PROGRESS" --logs="$log_folder" \
        --history="$work/history.json" --version="$version" --platforms="$platforms" \
        --check="$check" --started="$started" --parent=$$ --sequential="$sequential" --kept="$kept" --pgo="$pgo" \
        --docker="$docker_image" --clients="$clients" --edition="$edition" \
        --context-linux="${AM_RELEASE_JOBS:-8}/${AM_RELEASE_LTO_PLACES:-2}${AM_RELEASE_MEMORY:+/$AM_RELEASE_MEMORY}$one_by_one" \
        --context-mac="${AM_RELEASE_MAC_JOBS:-8}/${AM_RELEASE_MAC_LTO_PLACES:-2}$one_by_one" &
    board_pid=$!
    # A board which could not start (another Python, …) : the script says what it does itself, as without one.
    while [ ! -e "$AM_RELEASE_PROGRESS/ready" ] && [ $waited -lt 100 ]; do
        if ! kill -0 "$board_pid" 2>/dev/null; then
            board_pid=""
            echo "(no board : scripts/release/board.py stopped)" >&2
            return 0
        fi
        sleep 0.05
        waited=$((waited + 1))
    done
    exec 3>&1 4>&2 >>"$log_folder/release.log" 2>&1
}

# board_stop <exit status> : the board draws itself once more, as the release ended, and goes ; this script writes on
# its terminal again.
board_stop() {
    local waited=0
    [ -n "$board_pid" ] || return 0
    { printf '%s\n' "$1" >"$AM_RELEASE_PROGRESS/finished.$$" && mv -f "$AM_RELEASE_PROGRESS/finished.$$" \
        "$AM_RELEASE_PROGRESS/finished"; } 2>/dev/null || true
    while kill -0 "$board_pid" 2>/dev/null && [ $waited -lt 100 ]; do
        sleep 0.1
        waited=$((waited + 1))
    done
    kill "$board_pid" 2>/dev/null || true
    wait "$board_pid" 2>/dev/null || true
    board_pid=""
    exec 1>&3 2>&4 3>&- 4>&-
    # The cursor, whatever happened to the board.
    [ ! -t 1 ] || printf '\033[?25h'
}

# release_end <exit status> : however the script ends (a failure, Ctrl-C), the builds it started end with it and the
# board says so. A command which failed under `set -e` stopped it : the end of release.log says which.
release_end() {
    # A second Ctrl-C while this runs would end the script before its builds : they would go on alone.
    trap '' INT TERM HUP
    jobs_end
    if [ -n "$board_pid" ]; then
        [ -z "$current_step" ] || progress "$current_step" end "$1"
        board_stop "$1"
        case "$1" in
            0 | 129 | 130 | 143) ;;
            *)
                printf '\n\033[31m✖  release.sh stopped (exit %s). The end of %s :\033[0m\n\n' "$1" "$log_folder/release.log" >&2
                tail -n 20 "$log_folder/release.log" | sed 's/^/    /' >&2
                ;;
        esac
    fi
    if [ "$1" != 0 ] && [ "$resumable" = 1 ]; then
        printf '\n\033[33m⏸  The release %s is kept (%s). Resume it :  bash %s --resume\033[0m\n' "$version" \
            "$(sequential_status "$platforms")" "$0" >&2
    fi
}
trap 'release_end $?' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP

version="$(sed -n '/^\[workspace.package\]/,/^\[/{s/^version *= *"\(.*\)"/\1/p;}' "$root/Cargo.toml")"
[ -n "$version" ] || fail "no version in Cargo.toml"
work="$root/target/am-release"
# The target folders of macOS were in target/am-release/cargo-darwin before the release cache : moved there once.
if [ -d "$work/cargo-darwin" ] && [ ! -e "$release_cache/darwin" ]; then
    echo "moving $work/cargo-darwin into $release_cache/darwin (once : the release cache is kept there now)"
    mv "$work/cargo-darwin" "$release_cache/darwin"
fi
source_copy="$work/src/$(basename "$root")"

# ---- A sequential release (--sequential) : each platform builds into a folder of its own there, <platform>.done once
# it is built ; `state` says what the release builds (saved_version, saved_platforms, saved_profile, saved_git,
# saved_panel : the admin panel given) and from which sources
# (saved_sources : sources_print of the copy, saved_copied : when it was copied).
sequential_folder="$work/sequential"
sequential_state="$sequential_folder/state"

# platforms_within <platforms> <saved platforms> : every one of the first is one of the second, in the same order.
platforms_within() {
    local platform rest=",$2,"
    for platform in ${1//,/ }; do
        case "$rest" in *",$platform,"*) rest=",${rest#*,"$platform",}" ;; *) return 1 ;; esac
    done
}

# sequential_status <platforms> : "built : linux-x64 ; left : linux-arm64, darwin-arm64"
sequential_status() {
    local platform built="" left=""
    for platform in ${1//,/ }; do
        if [ -e "$sequential_folder/$platform.done" ]; then
            built="${built:+$built, }$platform"
        else
            left="${left:+$left, }$platform"
        fi
    done
    printf 'built : %s ; left : %s' "${built:-none}" "${left:-none}"
}

# sources_print : one SHA-256 of the paths and the bytes of every file of the copy of the sources. Another release.sh
# which copied the working tree into it meanwhile gives another : a resumed release would build other sources than the
# platforms it kept (a server takes only the agent libraries of its own sources).
sources_print() {
    python3 - "$source_copy" <<'PYTHON'
import hashlib
import os
import sys

top = sys.argv[1]
digest = hashlib.sha256()
for folder, folders, files in os.walk(top):
    # What cargo compiled from the copy (a target folder at its top) is no source.
    folders[:] = sorted(entry for entry in folders if not (folder == top and entry == "target") and entry != "__pycache__")
    for name in sorted(files):
        if name == ".DS_Store":
            continue
        path = os.path.join(folder, name)
        digest.update(os.path.relpath(path, top).encode("utf-8", "surrogateescape") + b"\0")
        if os.path.islink(path):
            digest.update(os.readlink(path).encode("utf-8", "surrogateescape"))
        else:
            with open(path, "rb") as file:
                digest.update(hashlib.sha256(file.read()).digest())
print(digest.hexdigest())
PYTHON
}

# A sequential release which stopped : resumed when it can be (--resume, or yes on a terminal to --sequential) ; else,
# or when there is none, a new sequential release starts (and replaces it).
if [ "$sequential" = 1 ] && [ -f "$sequential_state" ]; then
    . "$sequential_state"
    if [ "$resume" = 0 ] && [ -t 0 ]; then
        printf '\n\033[1mThe sequential release %s stopped\033[0m (%s).\n' "$saved_version" "$(sequential_status "$saved_platforms")"
        printf 'Resume it? No starts a new release, and what that one built goes. [Y/n] '
        read -r answer || true
        case "$answer" in n | N | no | NO) ;; *) resume=1 ;; esac
    fi
    if [ "$resume" = 1 ]; then
        # Resumed, it builds what it started with : the options it started with may be given again (the same command
        # run again), not others ; its copy of the sources must be the one it built its platforms from.
        why=""
        for option in $fixed; do
            case "$option" in
                # The platforms it started with, or fewer of them (one it does not build any more left out).
                --platforms) [ "$platforms" = "$saved_platforms" ] || platforms_within "$platforms" "$saved_platforms" ;;
                --profile) [ "$profile" = "$saved_profile" ] ;;
                --no-git) [ "$saved_git" = 0 ] ;;
                --no-pgo) [ "${saved_pgo:-1}" = 0 ] ;;
                --version) [ "$saved_git" = 1 ] && [ "${release#v}" = "$saved_version" ] ;;
                --panel) [ "$(cd "$panel" 2>/dev/null && pwd)" = "$saved_panel" ] ;;
            esac || { why="it started without this $option"; break; }
        done
        [ -n "$why" ] || [ "$(sources_print)" = "$saved_sources" ] \
            || why="its copy of the sources changed since (another release.sh copied the working tree into $source_copy)"
        if [ -n "$why" ]; then
            printf '\n\033[33mThe sequential release %s can not be resumed : %s. A new sequential release starts.\033[0m\n' \
                "$saved_version" "$why"
            resume=0
        fi
    fi
elif [ "$resume" = 1 ]; then
    printf '\n\033[33mNo sequential release to resume : a new sequential release starts.\033[0m\n'
    resume=0
fi
if [ "$resume" = 1 ]; then
    version="$saved_version"
    platforms="$saved_platforms"
    profile="$saved_profile"
    git_mode="$saved_git"
    panel="$saved_panel"
    pgo="${saved_pgo:-1}"
    if [ "$named_platforms" = 1 ]; then
        # Named again, the same ones or fewer : those (checked above).
        platforms="${fixed_platforms}"
    elif [ "${saved_named:-0}" = 0 ]; then
        # Started with the platforms of a release by default : a platform which is no longer one of them is not built.
        dropped=""
        resumed_platforms=""
        for platform in ${platforms//,/ }; do
            case ",$default_platforms," in
                *",$platform,"*) resumed_platforms="${resumed_platforms:+$resumed_platforms,}$platform" ;;
                *) dropped="${dropped:+$dropped, }$platform" ;;
            esac
        done
        platforms="$resumed_platforms"
    fi
    if [ "$platforms" != "$saved_platforms" ]; then
        [ -z "${dropped:-}" ] || printf '\n\033[33mResumed without %s : no release builds it by default any more.\033[0m\n' "$dropped"
        # Kept for the next resume.
        sed "s|^saved_platforms=.*|saved_platforms=$(printf '%q' "$platforms" | sed 's/[|&\\]/\\&/g')|" "$sequential_state" \
            >"$sequential_state.tmp" && mv -f "$sequential_state.tmp" "$sequential_state"
        saved_platforms="$platforms"
    fi
fi
# The admin panel, built already : looked at before anything is changed or committed.
[ -n "$panel" ] || fail "--panel=<folder> : the admin panel, built (its folder holds index.html)"
[ -f "$panel/index.html" ] || fail "$panel has no index.html : it is no built admin panel"
[ -n "$out" ] || out="$(cd "$root/.." && pwd)/____publish_rust"
linux=""
mac=""
windows=""
for platform in ${platforms//,/ }; do
    case "$platform" in
        linux-x64 | linux-arm64) linux="${linux:+$linux,}${platform#linux-}" ;;
        darwin-arm64 | darwin-x64) mac="${mac:+$mac,}${platform#darwin-}" ;;
        win32-x64) windows="${windows:+$windows,}${platform#win32-}" ;;
        *) fail "unknown platform : $platform (linux-x64, linux-arm64, darwin-arm64, darwin-x64, win32-x64)" ;;
    esac
done
# A Mac and Windows run their sandboxes as Linux containers of their own processor : their package needs the Linux one
# of it.
for arch in ${mac//,/ }; do
    case ",$linux," in *",$arch,"*) ;; *) fail "darwin-$arch needs linux-$arch : the agents of the sandboxes of a Mac are the Linux ones of its processor" ;; esac
done
for arch in ${windows//,/ }; do
    case ",$linux," in *",$arch,"*) ;; *) fail "win32-$arch needs linux-$arch : the agents of the sandboxes of Windows are the Linux ones of its processor" ;; esac
done
# The Docker image is made of the archives of Linux.
[ -n "$linux" ] || docker_image=0
# The sandbox package of each processor of a Mac or of Windows : its launcher and its agent libraries are the ones of
# the Linux build of that processor (build.sh --sandboxes), without the server and the admin panel of Linux.
sandboxes=""
for arch in ${mac//,/ } ${windows//,/ }; do
    case ",$sandboxes," in *",$arch,"*) ;; *) sandboxes="${sandboxes:+$sandboxes,}$arch" ;; esac
done
# The profiles of the runs of Linux are made for what is delivered (the cargo profile dist). build.sh makes them before
# Linux compiles, and is told in the environment (a resumed release runs the scripts of its copy, which may be older).
[ "$profile" = dist ] || pgo=0
export AM_RELEASE_PGO="$pgo"
# The LTO of the Linux servers built with those profiles (compile_linux.sh, pgo.sh), checked before anything is changed
# or committed.
pgo_lto="${AM_RELEASE_PGO_LTO:-thin}"
case "$pgo_lto" in thin | fat) ;; *) fail "AM_RELEASE_PGO_LTO : thin or fat, not $pgo_lto" ;; esac

# The publish folder is emptied at the end : only a folder of its own, empty or holding an earlier release.
check_out() {
    mkdir -p "$out"
    out="$(cd "$out" && pwd)"
    # The folder is emptied : only a folder of its own, empty or holding an earlier release, never one with other files.
    case "$root/" in "$out"/*) fail "$out holds this repository : it can not be the publish folder" ;; esac
    case "$out" in "$root"/* | / | "$HOME") fail "$out can not be the publish folder" ;; esac
    [ ! -e "$out/.git" ] || fail "$out is a git repository : it can not be the publish folder"
    for entry in "$out"/* "$out"/.[!.]*; do
        [ -e "$entry" ] || continue
        case "$(basename "$entry")" in
            npm | tar | zip | logs | docker | clients | README.md | PUBLISH.md | manifest.json | SHA256SUMS \
                | publish-to-npm.sh | publish-to-docker.sh | publish-clients.sh | publish.sh | .DS_Store \
                | admin-panel-build.log | api-maker-*-linux-* \
                | api-maker-*-win32-* | api-maker-*.tgz*) ;;
            *) fail "$out holds $(basename "$entry"), which no release wrote : give an empty folder (--out=…) or empty it" ;;
        esac
    done
}
check_out

# ---- The release number : asked, written into every project, committed on its master and pushed to origin (the branch
# of the number is made and pushed when the release is built, at the end)
projects="$root/scripts/release/projects.py"
# A resumed release was asked for, written and committed when it started.
if [ "$git_mode" = 1 ] && [ "$resume" = 0 ]; then
    command -v python3 >/dev/null || fail "Python 3 is needed."
    asked=0
    if [ -z "$release" ]; then
        [ -t 0 ] || fail "no terminal to ask for the release number : give --version=<number> (or --no-git for a trial build)"
        printf '\n\033[1mRelease number\033[0m (the version now is %s) : ' "$version"
        read -r release || true
        asked=1
    fi
    release="${release#v}"
    [ -n "$release" ] || fail "no release number"
    printf '\n\033[36m━━━━ %s\033[0m\n' "The projects of release $release"
    python3 "$projects" check "$release" || fail "nothing changed : fix the projects above, then run the release again"
    if [ $asked = 1 ]; then
        printf '\nEvery uncommitted change of these projects is committed on their master and pushed to origin now ; once\n'
        printf 'the release is built, the branch %s is made in each and pushed to origin too.  Go on? [y/N] ' "$release"
        read -r answer || true
        case "$answer" in y | Y | yes | YES) ;; *) fail "stopped : nothing changed" ;; esac
    fi
    printf '\n\033[36m━━━━ %s\033[0m\n' "Writing $release into the projects, committing them on master, pushing master to origin"
    python3 "$projects" bump "$release" || fail "the release number is not written into every file (see above) : nothing is committed"
    python3 "$projects" commit "$release" || fail "not every project is committed and pushed (see above) : fix it, then run the release again with $release"
    version="$release"
elif [ -n "$release" ] && [ "$git_mode" = 0 ]; then
    fail "--version and --no-git : a trial build (--no-git) builds the version of Cargo.toml, $version"
fi

mkdir -p "$work"
log_folder="$work/logs"
# A resumed release keeps the logs of the platforms it built before.
[ "$resume" = 1 ] || rm -rf "$log_folder"
mkdir -p "$log_folder"
# What a resumed release has already : the platforms it built (for the board : kept).
kept=""
if [ "$resume" = 1 ]; then
    for platform in ${platforms//,/ }; do
        [ ! -e "$sequential_folder/$platform.done" ] || kept="${kept:+$kept,}$platform"
    done
fi
command -v python3 >/dev/null || fail "Python 3 is needed."
# ---- The platforms named (--platforms) : built as fast as this machine builds them. The container of Linux and Windows
# then takes the memory of Docker less 1 GB, never less than 16g (the 16g of a release by default leaves the rest of
# Docker to the other containers of the machine),
# a compilation at a time for every processor of Docker, and as many LTO links at once as there are processors :
# the memory each held the last time alone decides how many run together (lto_places.pl), so that the link of the
# server runs beside the link of a library instead of alone. A variable of the environment still wins. Not with
# --sequential, which builds one thing at a time anyway.
full_speed=""
if [ "$named_platforms" = 1 ] && [ "$sequential" = 0 ] && [ -n "$linux$windows" ]; then
    docker_cpus=""
    docker_bytes=""
    read -r docker_cpus docker_bytes <<<"$(docker info --format '{{.NCPU}} {{.MemTotal}}' 2>/dev/null || true)" || true
    # No Docker : the defaults, and the step tools says it does not answer.
    case "$docker_cpus:$docker_bytes" in
        *[!0-9:]* | :* | *:) ;;
        *)
            docker_gb=$((docker_bytes / 1073741824 - 1))
            [ "$docker_gb" -gt 16 ] || docker_gb=16
            export AM_RELEASE_JOBS="${AM_RELEASE_JOBS:-$docker_cpus}"
            export AM_RELEASE_LTO_PLACES="${AM_RELEASE_LTO_PLACES:-$docker_cpus}"
            export AM_RELEASE_MEMORY="${AM_RELEASE_MEMORY:-${docker_gb}g}"
            full_speed="Docker whole : $AM_RELEASE_JOBS compilations, $AM_RELEASE_LTO_PLACES LTO links at a time, $AM_RELEASE_MEMORY"
            ;;
    esac
fi
board_start

printf '\033[1m'
echo "════════════════════════════════════════════════════════════════════════════════"
echo "  API Maker v4${edition:+ $edition} release $version"
echo "  platforms : ${platforms//,/, }"
[ "$sequential" = 0 ] || echo "              one after the other$([ "$resume" = 0 ] || printf ', resumed : %s' "$(sequential_status "$platforms")")"
if [ "$pgo" = 1 ]; then
    echo "  pgo       : linux-${linux//,/, linux-} with the profiles of their runs, servers linked by a $pgo_lto LTO"
else
    echo "  pgo       : none$([ "$profile" = dist ] && printf ' (--no-pgo)' || printf ' (the profile %s)' "$profile")"
fi
[ -z "$full_speed" ] || echo "  speed     : $full_speed"
if [ "$docker_image" = 1 ]; then
    docker_platforms=""
    for arch in ${linux//,/ }; do docker_platforms="${docker_platforms:+$docker_platforms, }linux/${arch/x64/amd64}"; done
    echo "  docker    : ${AM_DOCKER_REPOSITORY:-savainfosystems/api-maker}:$version ($docker_platforms, made of the archives of Linux)"
fi
[ "$clients" = 0 ] || echo "  clients   : $(python3 "$root/clients/names.py" get name 2>/dev/null || echo 'clients/names.json'), every language (scripts/release/clients.sh)"
echo "  into      : $out"
echo "════════════════════════════════════════════════════════════════════════════════"
printf '\033[0m'

# ---- What the machine needs
step tools "Checking the tools"
command -v docker >/dev/null && docker info >/dev/null 2>&1 || fail "Docker does not answer : start it."
command -v node >/dev/null && command -v npm >/dev/null || fail "Node.js and npm are needed."
if [ -n "$mac" ]; then
    [ "$(uname -s)" = Darwin ] || fail "the macOS packages are built on a Mac : --platforms=linux-x64,linux-arm64 elsewhere"
    xcrun --show-sdk-path >/dev/null 2>&1 || fail "no macOS SDK : xcode-select --install"
    command -v rustup >/dev/null || fail "rustup is needed."
fi
note "docker $(docker version --format '{{.Server.Version}}' 2>/dev/null), node $(node --version), npm $(npm --version), $(python3 --version)"

# ---- The sources : one copy for every platform
if [ "$resume" = 1 ]; then
    # The copy the release started with, as it was : a change of the working tree since is not in this release.
    step sources "The sources the release started with (copied $saved_copied)"
    note "${source_copy#$root/} : the copy of $saved_copied, unchanged (the working tree is not copied again)"
    note "$(sequential_status "$platforms")"
    note "Rust : $(cd "$source_copy" && rustc --version 2>/dev/null || echo "stable (rustup is not on this machine : the Linux builder installs it)")"
else
    step sources "Copying the sources (the working tree, uncommitted changes included)"
    describe() {
        local repository=$1 name=$2 changed line
        changed="$(git -C "$repository" status --porcelain 2>/dev/null | wc -l | tr -d ' ')"
        note "$name : $(git -C "$repository" rev-parse --short HEAD 2>/dev/null || echo '?') on $(git -C "$repository" rev-parse --abbrev-ref HEAD 2>/dev/null || echo '?'), $changed uncommitted change(s)"
        if [ "$changed" != 0 ]; then
            git -C "$repository" status --porcelain | head -40 | while IFS= read -r line; do note "    $line"; done
        fi
    }
    # The repository of the engine : the engine alone, or a folder above it which holds its admin panel too.
    describe "$(git -C "$root" rev-parse --show-toplevel 2>/dev/null || echo "$root")" \
        "$(basename "$(git -C "$root" rev-parse --show-toplevel 2>/dev/null || echo "$root")")"
    # The files patched below keep the time they had when their text is the one the release before left : a build script
    # runs again when a file it watches gets another time (am-build watches Cargo.toml and Cargo.lock), and every crate
    # after it is then compiled and linked again (minutes of fat LTO per program, for every platform), the same sources
    # or not.
    patched="Cargo.toml Cargo.lock .cargo/config.toml rust-toolchain.toml"
    before="$work/patched-before"
    rm -rf "$before"
    for file in $patched; do
        [ ! -f "$source_copy/$file" ] || { mkdir -p "$(dirname "$before/$file")" && cp -p "$source_copy/$file" "$before/$file"; }
    done
    copied="$(python3 "$root/scripts/release/snapshot.py" "$root" "$source_copy")"
    note "${copied//$root\//}"
    # The release is built with stable Rust, not the nightly of rust-toolchain.toml : the copy drops what only nightly
    # knows (the cranelift code generator of the profiles dev and fast, the threads of the front end in .cargo/config.toml)
    # and names stable as its toolchain. The working tree keeps nightly.
    perl -i -ne 'print unless /^\s*(cargo-features|codegen-backend)\s*=/' "$source_copy/Cargo.toml"
    [ ! -f "$source_copy/.cargo/config.toml" ] || perl -i -ne 'print unless /^\s*rustflags\s*=.*"-Z"/' "$source_copy/.cargo/config.toml"
    printf '[toolchain]\nchannel = "stable"\ncomponents = ["rustfmt", "clippy"]\n' >"$source_copy/rust-toolchain.toml"
    # A number the copy does not have yet : it goes into the copy alone, where cargo reads it (the crates of Cargo.toml
    # and Cargo.lock) ; the working tree keeps its own.
    if [ "$version" != "$(sed -n '/^\[workspace.package\]/,/^\[/{s/^version *= *"\(.*\)"/\1/p;}' "$source_copy/Cargo.toml")" ]; then
        said="$(python3 "$projects" bump-copy "$version" "$source_copy")" \
            || fail "the number $version is not written into the copy of the sources (see above)"
        note "$said"
    fi
    for file in $patched; do
        if [ -f "$before/$file" ] && cmp -s "$before/$file" "$source_copy/$file"; then mv -f "$before/$file" "$source_copy/$file"; fi
    done
    rm -rf "$before"
    note "Rust : $(cd "$source_copy" && rustc --version 2>/dev/null || echo "stable (rustup is not on this machine : the Linux builder installs it)")"
    if [ "$sequential" = 1 ]; then
        # A new sequential release : what another one kept goes.
        rm -rf "$sequential_folder"
        mkdir -p "$sequential_folder"
        {
            printf 'saved_version=%q\n' "$version"
            printf 'saved_platforms=%q\n' "$platforms"
            printf 'saved_named=%q\n' "$named_platforms"
            printf 'saved_profile=%q\n' "$profile"
            printf 'saved_git=%q\n' "$git_mode"
            printf 'saved_pgo=%q\n' "$pgo"
            printf 'saved_panel=%q\n' "${panel:+$(cd "$panel" 2>/dev/null && pwd || echo "$panel")}"
            printf 'saved_sources=%q\n' "$(sources_print)"
            printf 'saved_copied=%q\n' "$(date '+%Y-%m-%d %H:%M')"
        } >"$sequential_state.tmp"
        mv -f "$sequential_state.tmp" "$sequential_state"
    fi
fi
[ "$sequential" = 0 ] || resumable=1

built="$work/built"
rm -rf "$built"
mkdir -p "$built/npm"
step_end

# ---- The package people install : the `api-maker` command (a job : packed while the platforms compile)
main_package() {
    local main="$built/npm/main" optional="" platform
    rm -rf "$main"
    mkdir -p "$main/bin"
    cp "$source_copy/scripts/release/npm/bin/api-maker.js" "$main/bin/api-maker.js"
    chmod 755 "$main/bin/api-maker.js"
    cp "$source_copy/README.md" "$main/README.md"
    for platform in ${platforms//,/ } $(for arch in ${sandboxes//,/ }; do echo "sandbox-linux-$arch"; done); do
        optional="${optional:+$optional,
}        \"@sava-info-systems/api-maker-$platform\": \"$version\""
    done
    cat >"$main/package.json" <<EOF
{
    "name": "@sava-info-systems/api-maker",
    "version": "$version",
    "description": "Open source Supabase alternative, written in Rust. A self-hosted, drop-in replacement for Supabase (keep supabase-js), plus instant REST APIs for PostgreSQL, MySQL, MariaDB and MongoDB.",
    "homepage": "https://apimaker.dev",
    "repository": {
        "type": "git",
        "url": "git+https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker.git",
        "directory": "api_maker_be"
    },
    "bugs": {
        "url": "https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker/issues"
    },
    "author": "SAVA INFO SYSTEMS PRIVATE LIMITED",
    "contributors": [
        "SAVA Info Systems Pvt. Ltd. <savainfosystems4@gmail.com> (https://savainfosystems.com)"
    ],
    "license": "Apache-2.0",
    "keywords": [
        "api maker",
        "supabase",
        "supabase alternative",
        "supabase-js",
        "drop-in replacement",
        "self-hosted supabase",
        "backend as a service",
        "baas",
        "postgrest",
        "open source",
        "rust backend",
        "realtime",
        "edge functions",
        "row level security",
        "authentication",
        "backend solution",
        "backend engine for the ai era",
        "self-hosted backend",
        "automatic api generator",
        "rest api generator",
        "custom apis",
        "websocket notifications",
        "schedulers",
        "graphql alternative",
        "firebase alternative",
        "xano alternative",
        "automatic caching",
        "database migration scripts",
        "git integration",
        "low code backend",
        "mongodb apis generator",
        "mysql apis generator",
        "postgresql apis generator",
        "mariadb apis generator",
        "rust"
    ],
    "bin": {
        "api-maker": "bin/api-maker.js"
    },
    "os": ["linux", "darwin", "win32"],
    "cpu": ["x64", "arm64"],
    "engines": {
        "node": ">=18"
    },
    "optionalDependencies": {
$optional
    },
    "files": ["bin", "README.md"],
    "publishConfig": { "access": "public" }
}
EOF
    (cd "$built/npm" && npm pack ./main --pack-destination "$built/npm" >/dev/null)
    rm -rf "$main"
    echo "✔ npm package : $(ls "$built"/npm/sava-info-systems-api-maker-"$version".tgz)"
}

# ---- Everything at once : the package above, Linux and Windows, macOS ; with --sequential, one after the other : the
# package, then each platform
if [ "$sequential" = 0 ]; then
    printf '\n\033[36m━━━━ %s\033[0m\n' "Building the npm package, ${platforms//,/, } at once (logs : $log_folder)"
    start_job "npm main" "$log_folder/npm-main.log" main_package
else
    printf '\n\033[36m━━━━ %s\033[0m\n' "Building the npm package, then ${platforms//,/, }, one after the other (logs : $log_folder)"
fi
[ -n "$panel" ] || fail "--panel=<folder> : the admin panel, built (its folder holds index.html)"
[ -f "$panel/index.html" ] || fail "$panel has no index.html : it is no built admin panel"
panel="$(cd "$panel" && pwd)"
if [ "$sequential" = 1 ]; then
    start_job "npm main" "$log_folder/npm-main.log" main_package
    wait_jobs || fail "the npm package did not build : its log is $log_folder/npm-main.log"
    # build_platform <platform> : that platform alone, into its folder of the sequential release, one build after the
    # other (AM_RELEASE_SEQUENTIAL : build.sh and build_macos.sh --sequential. In the environment, not as an argument :
    # the scripts of the copy a resumed release started with may be older, and stop on an argument they do not know).
    build_platform() {
        local arch=${1#*-} folder="$sequential_folder/$1" sandbox=""
        export AM_RELEASE_SEQUENTIAL=1
        case ",$sandboxes," in *",$arch,"*) sandbox=$arch ;; esac
        case "$1" in
            linux-*)
                bash "$source_copy/scripts/release/build.sh" --arch="$arch" --sandboxes="$sandbox" --windows= \
                    --panel="$panel" --out="$folder" --logs="$log_folder" --profile="$profile" --no-manifest
                ;;
            win32-*)
                bash "$source_copy/scripts/release/build.sh" --arch= --sandboxes= --windows="$arch" \
                    --panel="$panel" --out="$folder" --logs="$log_folder" --profile="$profile" --no-manifest
                ;;
            darwin-*)
                env AM_RELEASE_MAC_TARGET_DIR="$release_cache/darwin" bash "$source_copy/scripts/release/build_macos.sh" \
                    --arch="$arch" --panel="$panel" --out="$folder" --logs="$log_folder" --profile="$profile"
                ;;
        esac
    }
    for platform in ${platforms//,/ }; do
        if [ -e "$sequential_folder/$platform.done" ]; then
            note "✔ $platform : built before, kept"
            continue
        fi
        # From its beginning : what it made before the release stopped goes.
        rm -rf "${sequential_folder:?}/$platform"
        start_job "$platform" "$log_folder/$platform.log" build_platform "$platform"
        wait_jobs || fail "$platform did not build : every log is in $log_folder"
        touch "$sequential_folder/$platform.done"
    done
    # What each platform made, where the checks and the publish folder read it : linked, so that the platforms keep
    # theirs until the release is in the publish folder.
    for platform in ${platforms//,/ }; do
        for file in "$sequential_folder/$platform"/npm/*.tgz "$sequential_folder/$platform"/api-maker-*.tar.gz* \
            "$sequential_folder/$platform"/api-maker-*.zip*; do
            [ -f "$file" ] || continue
            case "$file" in */npm/*) into="$built/npm" ;; *) into="$built" ;; esac
            ln -f "$file" "$into/" 2>/dev/null || cp -p "$file" "$into/"
        done
    done
else
    if [ -n "$linux" ]; then
        # Windows is cross-compiled in the container of Linux : one jobserver and one memory for both.
        in_docker="Linux ($linux)"
        [ -z "$windows" ] || in_docker="$in_docker and Windows ($windows)"
        start_job "$in_docker, in Docker" "$log_folder/linux.log" bash "$source_copy/scripts/release/build.sh" \
            --arch="$linux" --sandboxes="$sandboxes" --windows="$windows" --panel="$panel" --out="$built" \
            --logs="$log_folder" --profile="$profile" --no-manifest
    fi
    if [ -n "$mac" ]; then
        start_job "macOS ($mac, on this Mac)" "$log_folder/macos.log" env AM_RELEASE_MAC_TARGET_DIR="$release_cache/darwin" \
            bash "$source_copy/scripts/release/build_macos.sh" --arch="$mac" --panel="$panel" \
            --out="$built" --logs="$log_folder" --profile="$profile"
    fi
    wait_jobs || fail "the release did not build : every log is in $log_folder"
fi

# ---- The checks : only with --check
if [ "$check" = 1 ]; then
    step check "Checking the release"
    node --test "$source_copy/scripts/release/npm/test/api-maker.test.js" >"$log_folder/launcher-tests.log" 2>&1 \
        || { tail -40 "$log_folder/launcher-tests.log" >&2; fail "the tests of the api-maker command failed (log : $log_folder/launcher-tests.log)"; }
    echo "✔ the tests of the api-maker command pass"
    check_folder="$work/check"
    rm -rf "$check_folder"
    mkdir -p "$check_folder"
    # Every agent library of every platform from the same sources, and every server of those sources : the name of the
    # sources (crate am-build) is in the bytes of each library, and in the bytes of each server.
    names=""
    for platform in ${platforms//,/ }; do
        folder="$check_folder/$platform"
        mkdir -p "$folder"
        tar -xzf "$built/npm/sava-info-systems-api-maker-$platform-$version.tgz" -C "$folder"
        # The library of the engine (an app loads it) and its addon of Node-API, next to the server.
        case "$platform" in
            linux-*) libraries="am_agent.node libam_agent.so"; engine="libam_engine.so am_engine.node"; required="api_maker_be am_tools am_agent $libraries $engine" ;;
            darwin-*) libraries="libam_napi.dylib libam_ffi.dylib"; engine="libam_engine.dylib am_engine.node"; required="api_maker_be am_tools $libraries $engine" ;;
            win32-*) libraries="am_napi.dll am_ffi.dll"; engine="am_engine.dll am_engine.node"; required="api_maker_be.exe am_tools.exe $libraries $engine" ;;
        esac
        for file in $required admin-panel/index.html VERSION README.md package.json; do
            [ -e "$folder/package/$file" ] || fail "$platform : the package has no $file"
        done
        [ "$(tr -d '[:space:]' <"$folder/package/VERSION")" = "$version" ] || fail "$platform : VERSION is not $version"
        for library in $libraries; do
            name="$(LC_ALL=C grep -aoE 'AM-BUILD-NAME:[0-9a-f]{16}:' "$folder/package/$library" | head -1 | cut -d: -f2)"
            [ -n "$name" ] || fail "$platform : $library carries no name of its sources"
            names="$names $name"
        done
    done
    # Each sandbox package : the launcher and the two agent libraries of its processor, with VERSION, README.md and
    # package.json, and nothing else (no server, no admin panel), for macOS and Windows alone. The launcher carries no
    # name of the sources of the core (the server refuses a program which does as the program of a container) ; the
    # libraries carry the one of every other.
    for arch in ${sandboxes//,/ }; do
        folder="$check_folder/sandbox-linux-$arch"
        mkdir -p "$folder"
        tar -xzf "$built/npm/sava-info-systems-api-maker-sandbox-linux-$arch-$version.tgz" -C "$folder"
        held="$(cd "$folder/package" && find . -mindepth 1 | sed 's|^\./||' | LC_ALL=C sort | tr '\n' ' ')"
        wanted="README.md VERSION am_agent am_agent.node libam_agent.so package.json "
        [ "$held" = "$wanted" ] || fail "sandbox-linux-$arch : the package holds $held, not $wanted"
        [ "$(tr -d '[:space:]' <"$folder/package/VERSION")" = "$version" ] || fail "sandbox-linux-$arch : VERSION is not $version"
        ! LC_ALL=C grep -aq 'AM-BUILD-NAME:' "$folder/package/am_agent" || fail "sandbox-linux-$arch : am_agent carries the name of the sources of the core"
        [ -x "$folder/package/am_agent" ] || fail "sandbox-linux-$arch : am_agent is not executable"
        for library in am_agent.node libam_agent.so; do
            name="$(LC_ALL=C grep -aoE 'AM-BUILD-NAME:[0-9a-f]{16}:' "$folder/package/$library" | head -1 | cut -d: -f2)"
            [ -n "$name" ] || fail "sandbox-linux-$arch : $library carries no name of its sources"
            names="$names $name"
            cmp -s "$folder/package/$library" "$check_folder/linux-$arch/package/$library" \
                || fail "sandbox-linux-$arch : $library is not the one of linux-$arch"
        done
        node -e '
        const p = require(process.argv[1]);
        const want = { os: ["darwin", "win32"], cpu: [process.argv[2]] };
        for (const key of Object.keys(want)) if (JSON.stringify(p[key]) !== JSON.stringify(want[key])) { console.error(key + " is " + JSON.stringify(p[key])); process.exit(1); }
        ' "$folder/package/package.json" "$arch" || fail "sandbox-linux-$arch : the package is not for macOS and Windows of $arch"
    done
    for arch in ${linux//,/ }; do
        node -e 'const p = require(process.argv[1]); if (JSON.stringify(p.os) !== "[\"linux\"]") { console.error("os is " + JSON.stringify(p.os)); process.exit(1); }' \
            "$check_folder/linux-$arch/package/package.json" || fail "linux-$arch : the package is not for Linux alone"
    done
    sources="$(echo "$names" | tr ' ' '\n' | sed '/^$/d' | sort -u)"
    [ "$(echo "$sources" | wc -l | tr -d ' ')" = 1 ] || fail "the agent libraries were built from different sources : $(echo "$sources" | tr '\n' ' ')"
    for platform in ${platforms//,/ }; do
        # The server keeps the name as a constant of 16 characters : in its data, or (x86-64) as two immediates of 8
        # bytes in its code. Both halves found is the same name : two given runs of 8 hexadecimal digits are not there
        # by chance. The library of the engine is the whole engine too : it starts the same agents and am_tools.
        for program in api_maker_be api_maker_be.exe libam_engine.so libam_engine.dylib am_engine.dll; do
            file="$check_folder/$platform/package/$program"
            [ -f "$file" ] || continue
            LC_ALL=C grep -aq "$sources" "$file" \
                || { LC_ALL=C grep -aq "${sources:0:8}" "$file" && LC_ALL=C grep -aq "${sources:8:8}" "$file"; } \
                || fail "$platform : $program is not built from the sources of its agents ($sources)"
        done
    done
    echo "✔ every server, every library of the engine and every agent library is built from the sources $sources"
    tar -xzf "$built/npm/sava-info-systems-api-maker-$version.tgz" -C "$check_folder"
    named_packages="$platforms$(for arch in ${sandboxes//,/ }; do printf ',sandbox-linux-%s' "$arch"; done)"
    node -e '
    const p = require(process.argv[1]);
    const want = process.argv[2].split(",");
    const named = Object.keys(p.optionalDependencies || {}).map((name) => name.replace("@sava-info-systems/api-maker-", ""));
    if (want.join() !== named.join()) { console.error("optionalDependencies name " + named + ", not " + want); process.exit(1); }
    for (const [name, version] of Object.entries(p.optionalDependencies)) if (version !== p.version) { console.error(name + " is " + version); process.exit(1); }
    ' "$check_folder/package/package.json" "$named_packages" || fail "the main package does not name every platform package at its version"
    echo "✔ @sava-info-systems/api-maker names the packages of ${named_packages//,/, } at $version"
    rm -rf "$check_folder"
fi

# ---- The publish folder
step publish "Writing $out"
check_out
find "$out" -mindepth 1 -maxdepth 1 -exec rm -rf {} +
mkdir -p "$out/npm" "$out/tar"
[ -z "$windows" ] || mkdir -p "$out/zip"
# Moved, not copied : the build folder and the publish folder are on one disk, and the build folder goes anyway.
mv "$built"/npm/*.tgz "$out/npm/"
for file in "$built"/api-maker-*-linux-*.tar.gz "$built"/api-maker-*-linux-*.tar.gz.sha256; do
    [ ! -f "$file" ] || mv "$file" "$out/tar/"
done
for file in "$built"/api-maker-*-win32-*.zip "$built"/api-maker-*-win32-*.zip.sha256; do
    [ ! -f "$file" ] || mv "$file" "$out/zip/"
done
cp "$source_copy/README.md" "$out/README.md"
cp -R "$log_folder" "$out/logs"
# What was built is in the publish folder now : the copy of the build goes (it is made again by the next release).
rm -rf "$built"
# Each file is read once, all at once : SHA256SUMS (in the order of their names), then manifest.json from it.
(
    cd "$out"
    for file in npm/*.tgz tar/*.tar.gz zip/*.zip; do [ ! -f "$file" ] || printf '%s\n' "$file"; done \
        | xargs -n 1 -P 8 shasum -a 256 | sort -k 2 >SHA256SUMS
)
(
    cd "$out"
    printf '{\n    "version": "%s",\n    "built": "%s",\n    "platforms": ["%s"],\n    "licenseChecks": %s,\n    "files": [\n' \
        "$version" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "${platforms//,/\", \"}" false
    first=1
    while read -r sum file; do
        file="${file#\*}"
        [ $first = 1 ] || printf ',\n'
        first=0
        printf '        { "name": "%s", "bytes": %s, "sha256": "%s" }' "$file" "$(wc -c <"$file" | tr -d ' ')" "$sum"
    done <SHA256SUMS
    printf '\n    ]\n}\n'
) >"$out/manifest.json"

cat >"$out/publish-to-npm.sh" <<'SCRIPT'
#!/usr/bin/env bash
# Publishes API Maker v4 to npm : the package of each platform first, then @sava-info-systems/api-maker, which
# names them (so that `npm install -g @sava-info-systems/api-maker` never meets a platform package missing).
#
#     ./publish-to-npm.sh                  publish (the npm tag : latest, or the name of a prerelease : 4.1.0-beta.1 → beta)
#     ./publish-to-npm.sh --tag=next       publish on another tag
#     ./publish-to-npm.sh --otp=123456     the one-time password of npm, else npm asks for it
#     ./publish-to-npm.sh --dry-run        what npm would publish, nothing is sent
#
# Log in first (`npm login`), as a user who may publish to @sava-info-systems. A version npm has already is skipped, so
# a publish which stopped half way is finished by running this again.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
tag=""
otp=""
dry=0
for argument in "$@"; do
    case "$argument" in
        --tag=*) tag="${argument#*=}" ;;
        --otp=*) otp="${argument#*=}" ;;
        --dry-run) dry=1 ;;
        -h | --help) sed -n '2,11p' "$0"; exit 0 ;;
        *) echo "unknown argument : $argument (see --help)" >&2; exit 2 ;;
    esac
done
version="$(node -p 'require(process.argv[1]).version' "$here/manifest.json")"
if [ -z "$tag" ]; then
    # npm publishes a prerelease only with a tag : the first word after "-" (beta, rc), "next" when it is a number.
    prerelease="${version#*-}"
    if [ "$prerelease" = "$version" ]; then
        tag=latest
    else
        tag="${prerelease%%.*}"
        case "$tag" in *[!0-9]*) ;; *) tag=next ;; esac
    fi
fi
shopt -s nullglob
main="$here/npm/sava-info-systems-api-maker-$version.tgz"
platforms=()
for package in "$here"/npm/sava-info-systems-api-maker-*-"$version".tgz; do
    [ "$package" = "$main" ] || platforms+=("$package")
done
[ -f "$main" ] || { echo "no $main" >&2; exit 1; }
[ ${#platforms[@]} -gt 0 ] || { echo "no platform package in $here/npm" >&2; exit 1; }
[ "$dry" = 1 ] || npm whoami >/dev/null 2>&1 || { echo "Not logged in to npm : npm login" >&2; exit 1; }
echo "API Maker $version → npm, tag '$tag'"
for package in "${platforms[@]}" "$main"; do
    name="@sava-info-systems/$(basename "$package" "-$version.tgz" | sed 's/^sava-info-systems-//')"
    if [ "$dry" = 0 ] && [ "$(npm view "$name@$version" version 2>/dev/null)" = "$version" ]; then
        echo "✔ $name@$version is published already"
        continue
    fi
    arguments=(publish "$package" --access public --tag "$tag")
    [ -n "$otp" ] && arguments+=(--otp "$otp")
    [ "$dry" = 1 ] && arguments+=(--dry-run)
    echo "──── $name@$version"
    npm "${arguments[@]}"
done
if [ "$dry" = 1 ]; then
    echo "✔ Dry run : nothing was sent. Run it again without --dry-run to publish."
else
    echo "✔ API Maker $version is published : npm install -g @sava-info-systems/api-maker@$version"
fi
SCRIPT
chmod 755 "$out/publish-to-npm.sh"

# Both at once : npm and Docker Hub take the same files, neither waits for the other.
cat >"$out/publish.sh" <<'SCRIPT'
#!/usr/bin/env bash
# Publishes this release of API Maker v4 to npm and to Docker Hub at once : Docker Hub in the background (what it says
# goes into logs/publish-to-docker.log), npm in front (it may ask for its one-time password), then the clients of
# every language (publish-clients.sh : npm, PyPI, crates.io, NuGet, Maven Central, Go modules, Packagist).
#
#     ./publish.sh                  publish
#     ./publish.sh --dry-run        what each would publish, nothing is sent
#     ./publish.sh --otp=123456     the one-time password of npm, for the engine (the clients ask for their own)
#     ./publish.sh --readme         also the page of the repository on Docker Hub (DOCKERHUB_TOKEN)
#
# Log in first : npm login, docker login -u savainfosystems, and what clients/README.md says for each registry of the
# clients. Each can be run again alone : ./publish-to-npm.sh, ./publish-to-docker.sh, ./publish-clients.sh (a version a
# registry has already is not sent again).
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
npm_options=()
docker_options=()
client_options=()
for argument in "$@"; do
    case "$argument" in
        --dry-run) npm_options+=("$argument"); docker_options+=("$argument"); client_options+=("$argument") ;;
        --otp=* | --tag=*) npm_options+=("$argument") ;;
        --readme) docker_options+=("$argument") ;;
        -h | --help) sed -n '2,13p' "$0"; exit 0 ;;
        *) echo "unknown argument : $argument (see --help)" >&2; exit 2 ;;
    esac
done
docker_pid=""
mkdir -p "$here/logs"
docker_log="$here/logs/publish-to-docker.log"
if [ -x "$here/publish-to-docker.sh" ] && [ -f "$here/docker/image.json" ]; then
    echo "──── Docker Hub, in the background : tail -f $docker_log"
    "$here/publish-to-docker.sh" ${docker_options[@]+"${docker_options[@]}"} >"$docker_log" 2>&1 </dev/null &
    docker_pid=$!
else
    echo "──── Docker Hub : no image in this folder (docker/image.json) : bash <this repository>/scripts/release/docker/image.sh --out=$here"
fi
echo "──── npm"
npm_status=0
"$here/publish-to-npm.sh" ${npm_options[@]+"${npm_options[@]}"} || npm_status=$?
clients_status=0
if [ -x "$here/publish-clients.sh" ]; then
    echo "──── the clients"
    "$here/publish-clients.sh" ${client_options[@]+"${client_options[@]}"} || clients_status=$?
else
    echo "──── the clients : not packed (bash <this repository>/scripts/release/clients.sh --version=<number> --out=$here)"
fi
docker_status=0
if [ -n "$docker_pid" ]; then
    kill -0 "$docker_pid" 2>/dev/null && echo "──── waiting for Docker Hub ($docker_log)"
    wait "$docker_pid" || docker_status=$?
    if [ "$docker_status" = 0 ]; then
        tail -n 1 "$docker_log"
    else
        echo "✖ Docker Hub (exit $docker_status). The end of $docker_log :" >&2
        tail -n 25 "$docker_log" | sed 's/^/    /' >&2
    fi
fi
[ "$npm_status" = 0 ] && echo "✔ npm" || echo "✖ npm (exit $npm_status)" >&2
[ "$clients_status" = 0 ] && echo "✔ the clients" || echo "✖ the clients (exit $clients_status)" >&2
[ "$npm_status" = 0 ] && [ "$clients_status" = 0 ] && [ "$docker_status" = 0 ]
SCRIPT
chmod 755 "$out/publish.sh"

tarballs="$(cd "$out" && ls tar/*.tar.gz 2>/dev/null | sed 's/^/    /' || true)"
zips="$(cd "$out" && ls zip/*.zip 2>/dev/null | sed 's/^/    /' || true)"
cat >"$out/PUBLISH.md" <<EOF
# API Maker v4 $version

Built by \`scripts/release/release.sh\` on $(date -u '+%Y-%m-%d %H:%M UTC'), for ${platforms//,/, }.

## Publish to npm

\`\`\`sh
npm login                     # once, as a user who may publish to @sava-info-systems
./publish-to-npm.sh           # every package of npm/, platforms first ; --dry-run to see, --otp=123456 for 2FA
\`\`\`

A prerelease (\`4.1.0-beta.1\`) goes on its own tag (\`beta\`) and never becomes \`latest\` : \`--tag=…\` chooses another.

## Publish the clients

\`\`\`sh
./publish-clients.sh --dry-run    # what each registry would get
./publish-clients.sh              # npm, PyPI, crates.io, NuGet, Maven Central, Go modules, Packagist
\`\`\`

\`clients/\` holds the clients of every language at $version, under the names of \`clients/names.json\` ;
\`clients/README.md\` says what each registry needs first (a login, a token, the key which signs the bundle of Maven
Central). A client a registry has already is not sent again.

## Publish to Docker Hub

\`\`\`sh
docker login -u savainfosystems   # once : the password is a personal access token of Docker Hub (Read & Write)
./publish-to-docker.sh            # --dry-run to see the tags, --readme for the page of the repository (DOCKERHUB_TOKEN)
./publish.sh                      # or both at once : Docker Hub in the background, npm in front
\`\`\`

The image \`${AM_DOCKER_REPOSITORY:-savainfosystems/api-maker}:$version\` (linux/amd64 and linux/arm64) is made of the archives of
\`tar/\` (\`docker/\` : its Dockerfile, what it is made of in \`docker/cache\`, \`docker/image.json\`). It is pushed with the
tags of its version : \`4.6.0\`, and \`4.6\`, \`4\`, \`latest\` when no newer release of theirs is there ; a prerelease
takes \`beta\` (its word), never \`latest\`. A version Docker Hub has already is never pushed again. Before publishing,
this Mac's Docker has the image of its processor under the same name : API Maker Launchpad (its Docker architecture),
\`docker compose\` and \`docker run\` use it as it is. Test a login first : \`bash scripts/release/dockerhub-test.sh\`
(this repository).

People then install with \`npm install -g @sava-info-systems/api-maker\` : npm takes the package of their system
and processor (a Mac and Windows the sandbox package of their processor too, \`-sandbox-linux-<x64|arm64>\` : the
launcher and the agent libraries their sandboxes run, nothing of the server of Linux). API Maker Launchpad unpacks
the sandbox package into the \`sandbox\` folder of a release on a Mac and on Windows.

Each package of a platform also holds the engine as a library of an app (\`libam_engine.so\`, \`libam_engine.dylib\`,
\`am_engine.dll\`, with \`am_engine.node\`) : the clients of every language find it in the package of the app's machine
(\`npm install @sava-info-systems/api-maker\` in the app's folder, which the client of JavaScript depends on) and
run the engine of the app's \`api_maker/\` folder inside the app's own process.

## Give the archive instead

The archives of \`tar/\` hold the same files as the Linux packages of npm, for a server without npm or internet :

$tarballs

- run it : unpack the archive, then start \`api_maker_be\` in the folder of the installation (its \`.env\`)
- upgrade from the admin panel : **Deploy API Maker** → upload the archive

Each archive has its \`.sha256\` ; \`SHA256SUMS\` and \`manifest.json\` list every file with its size and checksum.
EOF
if [ -n "$zips" ]; then
    cat >>"$out/PUBLISH.md" <<EOF

## Windows without npm

The archives of \`zip/\` hold the same files as the Windows package of npm : the server (\`api_maker_be.exe\`), the
agents of the code which runs on Windows itself (\`am_*.dll\`, found next to the server), the engine as a library of an
app (\`am_engine.dll\`, \`am_engine.node\`) and the admin panel. Run the
server in the folder of the installation (its \`.env\`), with
\`--am.adminPanel.folder=<the unzipped folder>\\admin-panel\`. Its sandboxes are Linux containers of Docker Desktop :
\`AM_SANDBOX_AGENT\` and \`AM_SANDBOX_CORE\` name the files of the sandbox package of its processor
(\`npm/sava-info-systems-api-maker-sandbox-linux-x64-$version.tgz\`, unpacked : \`am_agent\` and its folder), as
\`api-maker\` of npm does by itself.

$zips
EOF
fi

# A sequential release is built : nothing is left to resume.
if [ "$sequential" = 1 ]; then
    rm -rf "$sequential_folder"
    resumable=0
fi

step_end

# ---- The clients of every language (scripts/release/clients.sh), packed from the copy of the sources at the number
# of the release. The release is built without them : when they fail, npm is published all the same, and clients.sh
# packs them later.
clients_result=""
if [ "$clients" = 1 ]; then
    printf '\n\033[36m━━━━ %s\033[0m\n' "The clients of $version"
    start_job "clients" "$log_folder/clients.log" bash "$source_copy/scripts/release/clients.sh" \
        --version="$version" --out="$out"
    if wait_jobs; then
        clients_result=packed
    else
        clients_result=failed
        # (said above with the end of its log : the release itself is built)
        failed_job=""
    fi
    cp "$log_folder/clients.log" "$out/logs/" 2>/dev/null || true
fi

# ---- The Docker image, made of the archives of Linux of the publish folder (scripts/release/docker/image.sh). The
# release is built without it : when it fails, npm is published all the same, and image.sh (or publish-to-docker.sh)
# makes it later.
docker_result=""
if [ "$docker_image" = 1 ]; then
    printf '\n\033[36m━━━━ %s\033[0m\n' "The Docker image ${AM_DOCKER_REPOSITORY:-savainfosystems/api-maker}:$version"
    start_job "docker image" "$log_folder/docker-image.log" bash "$source_copy/scripts/release/docker/image.sh" \
        --out="$out" --revision="$(git -C "$root" rev-parse HEAD 2>/dev/null || true)"
    if wait_jobs; then
        docker_result=built
    else
        docker_result=failed
        # (said above with the end of its log : the release itself is built)
        failed_job=""
    fi
    cp "$log_folder/docker-image.log" "$out/logs/" 2>/dev/null || true
fi
board_stop 0

# ---- The branch of the release in every project, at the commit it was built from, pushed with master
if [ "$git_mode" = 1 ]; then
    printf '\n\033[36m━━━━ %s\033[0m\n' "The branch $version in every project, pushed to origin with master"
    python3 "$projects" branch "$version" \
        || fail "the release is built in $out, but not every project is pushed : fix it, then python3 $projects branch $version"
fi

elapsed=$(( $(date +%s) - started ))
printf '\n\033[1;32m'
echo "════════════════════════════════════════════════════════════════════════════════"
echo "  ✔ API Maker v4 $version is ready in $out  ($((elapsed / 60)) min $((elapsed % 60)) s)"
echo "════════════════════════════════════════════════════════════════════════════════"
printf '\033[0m'
(cd "$out" && find . -type f ! -name '.*' ! -path './logs/*' ! -path './docker/cache/*' ! -path './clients/crates/*/*' ! -path './clients/go/*' ! -path './clients/php/*' | sort | sed 's|^\./||' | while read -r file; do printf '    %-72s %8s\n' "$file" "$(du -h "$file" | cut -f1)"; done)
[ ! -d "$out/docker/cache" ] || printf '    %-72s %8s\n' "docker/cache/ : what the Docker image is made of (both processors)" "$(du -sh "$out/docker/cache" | cut -f1)"
printf '    %-72s %8s\n' "logs/ : what each step printed ($(find "$out/logs" -type f | wc -l | tr -d ' ') files)" "$(du -sh "$out/logs" | cut -f1)"
echo
echo "  Publish to npm :          cd \"$out\" && ./publish-to-npm.sh"
case "$docker_result" in
    built)
        echo "  Publish to Docker Hub :   cd \"$out\" && ./publish-to-docker.sh"
        echo "  Both at once :            cd \"$out\" && ./publish.sh      (Docker Hub in the background, npm in front)"
        echo "  Try the image first :     docker run --rm ${AM_DOCKER_REPOSITORY:-savainfosystems/api-maker}:$version --version"
        ;;
    failed)
        printf '  \033[33mThe Docker image did not build\033[0m (logs/docker-image.log). Again :  bash %s --out="%s"\n' \
            "$root/scripts/release/docker/image.sh" "$out"
        echo "  then :                    cd \"$out\" && ./publish-to-docker.sh   (or ./publish.sh for both)"
        ;;
    *)
        echo "  No Docker image (--no-docker, or no Linux) : bash $root/scripts/release/docker/image.sh --out=\"$out\""
        ;;
esac
case "$clients_result" in
    packed) echo "  Publish the clients :     cd \"$out\" && ./publish-clients.sh   (clients/README.md : what each registry needs)" ;;
    failed)
        printf '  \033[33mNot every client is packed\033[0m (logs/clients.log). Again :  AM_BUILD_ASSETS="%s" bash %s --version=%s --out="%s"\n' "$AM_BUILD_ASSETS" \
            "$root/scripts/release/clients.sh" "$version" "$out"
        ;;
    *) echo "  No clients (--no-clients) :  AM_BUILD_ASSETS=\"$AM_BUILD_ASSETS\" bash $root/scripts/release/clients.sh --version=$version --out=\"$out\"" ;;
esac
echo
exit
}
