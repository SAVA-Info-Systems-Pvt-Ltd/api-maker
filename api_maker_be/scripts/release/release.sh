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
#  Every program is built from one copy of the sources taken when the release starts (work/src of the release cache,
#  below) : a server takes only the agent libraries built from its own sources, and the working tree may change
#  meanwhile.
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
#  Everything is built at once : the clients, Linux (both processors) and Windows (x64) in one Docker container,
#  macOS (Apple silicon, arm64) on this Mac, and for each platform the server (with every library) and am_tools side by
#  side ; each
#  platform is packed as soon as its own builds end, and the Docker image is made as soon as the archives of Linux are
#  there, while the others go on. A Mac and Windows run their sandboxes as Linux containers : their
#  packages need the Linux build of their processor, whose launcher and agent libraries alone make the sandbox package
#  of that processor (npm installs it next to theirs). What each build prints goes into work/logs of the release cache
#  (`tail -f ../____release_cache/work/logs/*.log` to follow it), with the timings of each cargo (*-timings.html).
#
#  What a release compiled stays for the next one in the release cache, ../____release_cache (next to this
#  engine, or AM_RELEASE_CACHE ; scripts/release/cache.sh) : the copy of the sources, the target folders of Linux,
#  Windows and macOS, the profiles of the runs of Linux, the packages of crates.io and the builder (the Docker image
#  api-maker-release-builder:rust-<version>-<Dockerfile.builder>, saved there too). It is on the disk of this Mac, not in
#  Docker nor in target/ : a removal of everything in either loses none of it. The next release compiles only what
#  changed :
#      - the crates of crates.io once, until Cargo.lock names another version of one ;
#      - the crates of this repository when their sources changed ; for another number of the release only the small ones
#        which hold the name of the build (am-build, am-server), never am-core (snapshot.py : the copy has a placeholder for
#        the number ; number.pl writes it into the programs once they are linked) ;
#      - everything once more for another Rust, which is why it is pinned (scripts/release/rust-version), and never the
#        stable of the day.
#
#  With --no-pgo the programs are built with the cargo profile quick, and a release of a few changed lines takes minutes :
#  each crate is compiled by itself, incrementally (the functions which changed, not the crate), and nothing is linked with
#  an LTO, which compiles the whole program again for one changed line (5 minutes and 6 GB, twice for each platform). The
#  price : the programs are larger, and each
#  request takes about 17 % more of the processor than with --no-pgo --profile=dist, which has the LTO (that one 10 to 18 %
#  more than with the profiles below).
#
#  The clients are packed with the tools of the build assets, ../____build_assets (next to this engine, or
#  AM_BUILD_ASSETS ; scripts/release/build_assets.sh) : Python, a JDK, Gradle and the .NET SDK, downloaded there once,
#  whatever this machine has installed.
#
#  On a terminal, a board (scripts/release/board.py) shows the release while it builds : how much of it is done, when
#  it started and when it should end, every step (○ waits for its turn, the circle fills while it runs, ✔ done, ✖
#  failed), the builds which run at once side by side, and what each does now : the crates cargo compiles, its LTO
#  links. When it should end is learnt from the releases before on this machine (work/history.json of the release cache).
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
#  A release which stopped (a failure, Ctrl-C, the machine restarted) is resumed with --resume : the platforms which were
#  packed are kept (`built` of its folder work/run.<date> of the release cache, which work/state names), the others build again,
#  from what they had compiled. A resumed release builds the copy of the sources it started with : a change of the
#  working tree since needs a new release. With the profile quick that new release starts by itself : it takes minutes.
#
#  With --sequential everything is built one after the other instead : the npm package, then the platforms in the
#  order of --platforms, each packed before the next starts, and the builds of a platform one after the other too : its
#  server with every library, its agent (Linux), am_tools, then its package. (With the profiles of the runs the agent
#  libraries of Linux and its library of the engine are builds of their own.)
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
#      --profile=dist|quick    the cargo profile (see Cargo.toml) : dist, the smallest and fastest programs, by default ;
#                              quick, compiled in minutes after a small change, by default with --no-pgo
#      --check                 then check the release : the tests of the api-maker command, the files of each package,
#                              every program built from the same sources (not done by default)
#      --sequential            one platform after the other, and one build of it after the other (the server with
#                              its libraries, the agent, am_tools, the package).
#                              When a release stopped before, it asks first (on a terminal) whether to resume it
#      --balanced[=<percent>]  steady instead of all at once : the builds take <percent> (80 by default) of the
#                              processors of this machine and of its memory, no more, all the way through. Linux and
#                              Windows (in Docker) and macOS (on this Mac) still build side by side, each with its
#                              share of those processors (as much as its builds are of all of them), but each machine
#                              runs only a few cargo builds at once (lanes : in Docker one for each platform and one
#                              more, on the Mac one for two processors ; with the profiles of the runs about one for two
#                              processors in Docker too, with the profile quick one more on the Mac), the
#                              next starting as soon as one ends, platform by platform,
#                              so that every processor of the share stays busy without more compilations than
#                              processors, and the memory holds a few builds, not every build at once (fewer
#                              out-of-memory kills, each of which redoes a compilation). The Docker container gets
#                              that share of the memory less what
#                              the Mac builds keep (8 GB a lane). With --sequential (one cargo build at a time
#                              already, one platform after the other) : each platform alone takes the whole
#                              share, its compilations at once that share of the processors and the Docker container
#                              that share of the memory (no lanes). A resumed release takes the --balanced of its new
#                              command, not of the command it started with. A variable of the environment below
#                              still wins
#      --resume                resumes the release which stopped : its number, its platforms, its profile, its admin
#                              panel and its copy of the sources. When there is none, or it can not be resumed (an
#                              option given which says otherwise, its copy of the sources changed since, and with the
#                              profile quick the working tree too), a new release starts instead : it can be given
#                              every time
#      --no-supabase-check     releases sources the comparison with Supabase did not pass for (scripts/test-all/run.sh
#                              supabase notes for which ones it did : without the note a release stops before it changes
#                              anything). For a release which can not wait ; what it answers another way is found by
#                              whoever moves an app from Supabase then
#      --no-pgo                Linux without the profiles of its runs : none made, none used, and every platform built
#                              with the cargo profile quick unless --profile says (above) : a release in minutes, whose
#                              servers take more of the processor for each request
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
#  the Mac AM_RELEASE_MAC_JOBS (8) and AM_RELEASE_MAC_LTO_PLACES (2) ; with --balanced AM_RELEASE_LANES and
#  AM_RELEASE_MAC_LANES (the cargo builds at once in Docker, on the Mac) ; AM_RELEASE_BOARD :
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
# What a release builds when --platforms names nothing. A stopped release which started with a platform no longer in
# this list (darwin-x64, before 12 Nov 2026) drops it when it is resumed, unless it was named (--platforms).
default_platforms="linux-x64,linux-arm64,darwin-arm64,win32-x64"
platforms="$default_platforms"
panel=""
# The cargo profile : dist, what a release delivers, or quick without the profiles of the runs (--no-pgo), unless
# --profile says.
profile=""
check=0
release=""
git_mode=1
sequential=0
resume=0
# The profiles of the runs of Linux (scripts/release/pgo.sh) : made and used (1), or neither (0 : --no-pgo).
pgo=1
# The comparison with Supabase has to have passed for these sources (1), or not (0 : --no-supabase-check).
supabase_check=1
# The Docker image of the release (scripts/release/docker/image.sh) : made (1), or not (0 : --no-docker, a release
# without Linux).
docker_image=1
# The clients of the release (scripts/release/clients.sh) : packed (1), or not (0 : --no-clients).
clients=1
# --balanced : the share of this machine the builds take, in percent ('' : not balanced).
balanced=""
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
        --no-supabase-check) supabase_check=0 ;;
        --no-pgo) pgo=0; fixed="$fixed --no-pgo" ;;
        --no-docker) docker_image=0 ;;
        --no-clients) clients=0 ;;
        --sequential) sequential=1 ;;
        --resume) resume=1 ;;
        --balanced) balanced=80 ;;
        --balanced=*) balanced="${argument#*=}" ;;
        -h | --help) sed -n '2,/^# ====/p' "$0"; exit 0 ;;
        *) echo "unknown argument : $argument (see --help)" >&2; exit 2 ;;
    esac
done

if [ -z "$profile" ]; then
    profile=dist
    [ "$pgo" = 1 ] || profile=quick
fi

case "$balanced" in
    '') ;;
    *[!0-9]* | 0*) echo "--balanced=<percent> : a whole number from 10 to 100, not $balanced" >&2; exit 2 ;;
    *) [ "$balanced" -ge 10 ] && [ "$balanced" -le 100 ] || { echo "--balanced=<percent> : from 10 to 100, not $balanced" >&2; exit 2; } ;;
esac

started=$(date +%s)
# The name of the edition built, shown after « API Maker v4 » (AM_RELEASE_EDITION : none, nothing shown).
edition="${AM_RELEASE_EDITION:-}"
board_pid=""
current_step=""
# 1 once the release keeps what it builds : one which stops then says how to resume it.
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
# The release cache (scripts/release/cache.sh : ../____release_cache) : the copy of the sources, the target folders of
# every platform, the packages of crates.io and the builder, outside Docker. Exported : build.sh, build_macos.sh and
# pgo.sh run from the copy of the sources, whose `..` is not next to this repository.
source "$root/scripts/release/cache.sh"
# The tools the clients are packed with (scripts/release/build_assets.sh : ../____build_assets) : Python, a JDK, Gradle,
# the .NET SDK, downloaded there once. Exported : clients.sh runs from the copy of the sources.
export AM_BUILD_ASSETS="${AM_BUILD_ASSETS:-$(cd "$root/.." && pwd)/____build_assets}"

# board_start : the board of the release (scripts/release/board.py), on the terminal of this script, which itself writes
# into the log release.log meanwhile. Each step tells it what it does (`progress` of jobs.sh) through the folder
# AM_RELEASE_PROGRESS, which the builds in Docker see too.
board_start() {
    local mode="${AM_RELEASE_BOARD:-auto}" waited=0 one_by_one="" linux_lanes="" mac_lanes=""
    case "$mode" in auto | live | plain) ;; off) return 0 ;; *) fail "AM_RELEASE_BOARD : live, plain or off, not $mode" ;; esac
    # A build alone takes another time than beside the others : the times of sequential releases are learnt apart
    # (one-by-one : since each build of a platform runs alone too, not beside the other builds of its platform).
    [ "$sequential" = 0 ] || one_by_one=/one-by-one
    # The profile quick too : what it compiles takes a part of the time.
    [ "$profile" != quick ] || one_by_one="$one_by_one/quick"
    # A balanced release (--balanced) too : its builds run a few at a time (lanes). A sequential one has no lanes.
    if [ -n "$balanced" ] && [ "$sequential" = 0 ]; then
        linux_lanes="/lanes-${AM_RELEASE_LANES:-0}"
        mac_lanes="/lanes-${AM_RELEASE_MAC_LANES:-0}"
    fi
    # A folder of its own each time, for a resumed release too.
    AM_RELEASE_PROGRESS="$(mktemp -d "$run/progress.XXXXXX")"
    export AM_RELEASE_PROGRESS
    python3 "$root/scripts/release/board.py" --mode="$mode" --progress="$AM_RELEASE_PROGRESS" --logs="$log_folder" \
        --history="$work/history.json" --version="$version" --platforms="$platforms" \
        --check="$check" --started="$started" --parent=$$ --sequential="$sequential" --kept="$kept" --pgo="$pgo" \
        --docker="$docker_image" --clients="$clients" --profile="$profile" --edition="$edition" \
        --context-linux="${AM_RELEASE_JOBS:-8}/${AM_RELEASE_LTO_PLACES:-2}${AM_RELEASE_MEMORY:+/$AM_RELEASE_MEMORY}$one_by_one$linux_lanes" \
        --context-mac="${AM_RELEASE_MAC_JOBS:-8}/${AM_RELEASE_MAC_LTO_PLACES:-2}$one_by_one$mac_lanes" &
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
            "$(built_status "$platforms")" "$0" >&2
    fi
}
trap 'release_end $?' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP

version="$(release_number)"
[ -n "$version" ] || fail "no version in Cargo.toml"
# In the release cache, not in target/ : the copy of the sources keeps its times from one release to the next, whatever
# happens to target/ (a copy made anew would compile every crate of the workspace again).
work="$release_cache/work"
source_copy="$work/src/$(basename "$root")"

# tree_print <working tree> : one SHA-256 of the files git knows there, uncommitted changes included.
tree_print() {
    python3 "$root/scripts/release/snapshot.py" --print "$1"
}

toolchain="$(rust_toolchain)" || fail "no Rust to compile the release with (above)"

# ---- What a release keeps until it is in its publish folder is in a folder of its own, $run : `logs`, and `built`, what
# each platform made, <platform>.done once it is whole (build.sh, build_macos.sh). A name no release had before, never the
# folder of the one before made anew : on a Mac a container can not make the files this machine removed (cache.sh).
# `state` says where it is (saved_run), what the release builds (saved_version, saved_platforms, saved_profile, saved_git,
# saved_panel : the admin panel given) and from which sources (saved_sources : sources_print of the copy, saved_trees :
# trees_print of what was copied, saved_copied : when).
run="$work/run.$(date +%Y%m%d-%H%M%S)-$$"
built="$run/built"
state="$work/state"

# platforms_within <platforms> <saved platforms> : every one of the first is one of the second, in the same order.
platforms_within() {
    local platform rest=",$2,"
    for platform in ${1//,/ }; do
        case "$rest" in *",$platform,"*) rest=",${rest#*,"$platform",}" ;; *) return 1 ;; esac
    done
}

# built_status <platforms> : "built : linux-x64 ; left : linux-arm64, darwin-arm64"
built_status() {
    local platform made="" left=""
    for platform in ${1//,/ }; do
        if [ -e "$built/$platform.done" ]; then
            made="${made:+$made, }$platform"
        else
            left="${left:+$left, }$platform"
        fi
    done
    printf 'built : %s ; left : %s' "${made:-none}" "${left:-none}"
}

# trees_print : one print of what this release is made of : this working tree, and the files of the admin panel given.
trees_print() {
    tree_print "$root"
    (cd "$panel" && find . -type f | LC_ALL=C sort | tr '\n' '\0' | xargs -0 shasum -a 256 | shasum -a 256)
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

# A release which stopped : resumed when it can be (--resume, or yes on a terminal to --sequential) ; else, or when there
# is none, a new release starts (and replaces it).
if [ "$resume$sequential" != 00 ] && [ -f "$state" ]; then
    . "$state"
    built="$saved_run/built"
    if [ "$resume" = 0 ] && [ -t 0 ]; then
        printf '\n\033[1mThe release %s stopped\033[0m (%s).\n' "$saved_version" "$(built_status "$saved_platforms")"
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
        # The profile quick compiles a change in minutes : a release of the sources as they are now is worth more than
        # what the one of before built (the same command run again once an error was corrected is that release).
        [ -n "$why" ] || [ "$saved_profile" != quick ] || [ "$(panel="${panel:-$saved_panel}" && trees_print)" = "$saved_trees" ] \
            || why="the working tree changed since"
        if [ -n "$why" ]; then
            printf '\n\033[33mThe release %s which stopped is not resumed : %s. A new release starts.\033[0m\n' \
                "$saved_version" "$why"
            resume=0
        fi
    fi
elif [ "$resume" = 1 ]; then
    printf '\nNo release to resume : a new release starts.\n'
    resume=0
fi
[ "$resume" = 0 ] || run="$saved_run"
built="$run/built"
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
        sed "s|^saved_platforms=.*|saved_platforms=$(printf '%q' "$platforms" | sed 's/[|&\\]/\\&/g')|" "$state" \
            >"$state.tmp" && mv -f "$state.tmp" "$state"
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
    # What a server of this release answers is what Supabase answers : the comparison passed for these sources.
    if [ "$supabase_check" = 1 ]; then
        bash "$root/scripts/test-all/supabase-passed.sh" check \
            || fail "nothing changed : run the comparison with Supabase above (or give --no-supabase-check), then run the release again"
    fi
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
# (A resumed release has the logs of the platforms it built before there.)
log_folder="$run/logs"
mkdir -p "$log_folder"
# Where a person looks for them : the ones of the last release.
rm -rf "$work/logs"
ln -s "${log_folder#"$work"/}" "$work/logs"
command -v python3 >/dev/null || fail "Python 3 is needed."
# What a resumed release has already : the platforms it built (for the board : kept).
kept=""
if [ "$resume" = 1 ]; then
    for platform in ${platforms//,/ }; do
        [ ! -e "$built/$platform.done" ] || kept="${kept:+$kept,}$platform"
    done
fi
# ---- The platforms named (--platforms) : built as fast as this machine builds them. The container of Linux and Windows
# then takes the memory of Docker less 1 GB, never less than 16g (the 16g of a release by default leaves the rest of
# Docker to the other containers of the machine),
# a compilation at a time for every processor of Docker, and as many LTO links at once as there are processors :
# the memory each held the last time alone decides how many run together (lto_places.pl), so that the link of the
# server runs beside the link of a library instead of alone. A variable of the environment still wins. Not with
# --sequential, which builds one thing at a time anyway.
full_speed=""
if [ "$named_platforms" = 1 ] && [ "$sequential" = 0 ] && [ -z "$balanced" ] && [ -n "$linux$windows" ]; then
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
# ---- --balanced : <percent> of the processors and of the memory of this machine, all the way through (see the options).
# Docker (Linux and Windows) and the Mac build side by side : each gets the share of those processors its builds are of
# all of them (a Linux platform has 3 cargo builds, 5 with the profiles of their runs, Windows and a Mac 2), the Mac never
# less than 2. Each machine runs its builds a few at a time (lanes, jobs.sh in_lane) : on the Mac as many as half its
# processors, at least 1 ; in Docker one for each platform, whose server and libraries are one long build, and one more for
# the short ones (the agents, am_tools), or with the profiles of their runs as many as half its processors, rounded up. As
# many LTO links or compilations of am-core at once as lanes, and no more
# memory than the share : the Docker container gets the share of the memory less 8 GB for each lane of the Mac, never
# less than 16g (what pgo.sh needs).
# With the profile quick the Mac has a lane more for its short build too, and 6 GB for each of its platforms.
# A sequential release (--sequential) builds one platform at a time, one cargo build at a time : the platform which
# builds takes the whole share (its compilations at once, the memory of the container), no lanes.
balanced_line=""
if [ -n "$balanced" ]; then
    host_cpus="$(sysctl -n hw.ncpu 2>/dev/null || getconf _NPROCESSORS_ONLN 2>/dev/null || echo 8)"
    host_bytes="$(sysctl -n hw.memsize 2>/dev/null || awk '/^MemTotal:/ { print $2 * 1024 }' /proc/meminfo 2>/dev/null || echo 17179869184)"
    cpu_share=$((host_cpus * balanced / 100))
    [ "$cpu_share" -ge 2 ] || cpu_share=2
    memory_share=$((host_bytes / 1073741824 * balanced / 100))
    docker_builds=$(($(echo ${linux//,/ } | wc -w) * (3 + 2 * pgo) + $(echo ${windows//,/ } | wc -w) * 2))
    mac_builds=$(($(echo ${mac//,/ } | wc -w) * 2))
    docker_jobs=0
    mac_jobs=0
    if [ "$sequential" = 1 ]; then
        [ "$mac_builds" = 0 ] || mac_jobs=$cpu_share
        [ "$docker_builds" = 0 ] || docker_jobs=$cpu_share
    elif [ "$mac_builds" -gt 0 ] && [ "$docker_builds" -gt 0 ]; then
        mac_jobs=$(((cpu_share * mac_builds + (docker_builds + mac_builds) / 2) / (docker_builds + mac_builds)))
        [ "$mac_jobs" -ge 2 ] || mac_jobs=2
        docker_jobs=$((cpu_share - mac_jobs))
        [ "$docker_jobs" -ge 2 ] || docker_jobs=2
    elif [ "$mac_builds" -gt 0 ]; then
        mac_jobs=$cpu_share
    else
        docker_jobs=$cpu_share
    fi
    mac_lanes=0
    mac_memory=0
    if [ "$mac_jobs" -gt 0 ] && [ "$sequential" = 1 ]; then
        export AM_RELEASE_MAC_JOBS="${AM_RELEASE_MAC_JOBS:-$mac_jobs}"
        balanced_line="Mac $AM_RELEASE_MAC_JOBS compilations, one cargo build at a time"
    elif [ "$mac_jobs" -gt 0 ]; then
        mac_lanes=$((mac_jobs / 2))
        [ "$mac_lanes" -ge 1 ] || mac_lanes=1
        mac_memory=$((mac_lanes * 8))
        # With the profile quick the long build of a platform holds 6 GB, and compiles on one processor for much of its time.
        if [ "$profile" = quick ]; then
            mac_lanes=$(($(echo ${mac//,/ } | wc -w) + 1))
            mac_memory=$(((mac_lanes - 1) * 6))
        fi
        export AM_RELEASE_MAC_JOBS="${AM_RELEASE_MAC_JOBS:-$mac_jobs}"
        export AM_RELEASE_MAC_LANES="${AM_RELEASE_MAC_LANES:-$mac_lanes}"
        export AM_RELEASE_MAC_LTO_PLACES="${AM_RELEASE_MAC_LTO_PLACES:-$AM_RELEASE_MAC_LANES}"
        balanced_line="Mac $AM_RELEASE_MAC_JOBS compilations, cargo builds at once : $AM_RELEASE_MAC_LANES"
    fi
    if [ "$docker_jobs" -gt 0 ]; then
        docker_cpus=""
        docker_bytes=""
        read -r docker_cpus docker_bytes <<<"$(docker info --format '{{.NCPU}} {{.MemTotal}}' 2>/dev/null || true)" || true
        case "$docker_cpus:$docker_bytes" in
            *[!0-9:]* | :* | *:) docker_cpus=$docker_jobs; docker_bytes=$((memory_share * 1073741824 + 1073741824)) ;;
        esac
        [ "$docker_jobs" -le "$docker_cpus" ] || docker_jobs=$docker_cpus
        docker_lanes=$(((docker_jobs + 1) / 2))
        [ "$pgo" = 1 ] || docker_lanes=$(($(echo ${linux//,/ } ${windows//,/ } | wc -w) + 1))
        docker_gb=$((memory_share - mac_memory))
        [ "$docker_gb" -le $((docker_bytes / 1073741824 - 1)) ] || docker_gb=$((docker_bytes / 1073741824 - 1))
        [ "$docker_gb" -ge 16 ] || docker_gb=16
        export AM_RELEASE_JOBS="${AM_RELEASE_JOBS:-$docker_jobs}"
        export AM_RELEASE_MEMORY="${AM_RELEASE_MEMORY:-${docker_gb}g}"
        if [ "$sequential" = 1 ]; then
            balanced_line="Docker $AM_RELEASE_JOBS compilations, one cargo build at a time, $AM_RELEASE_MEMORY${balanced_line:+ ; $balanced_line}"
        else
            export AM_RELEASE_LANES="${AM_RELEASE_LANES:-$docker_lanes}"
            export AM_RELEASE_LTO_PLACES="${AM_RELEASE_LTO_PLACES:-$AM_RELEASE_LANES}"
            balanced_line="Docker $AM_RELEASE_JOBS compilations, cargo builds at once : $AM_RELEASE_LANES, $AM_RELEASE_MEMORY${balanced_line:+ ; $balanced_line}"
        fi
    fi
    balanced_line="$balanced % of $host_cpus processors : $balanced_line"
fi
board_start

printf '\033[1m'
echo "════════════════════════════════════════════════════════════════════════════════"
echo "  API Maker v4${edition:+ $edition} release $version"
echo "  platforms : ${platforms//,/, }"
[ "$sequential" = 0 ] || echo "              one after the other"
[ "$resume" = 0 ] || echo "  resumed   : $(built_status "$platforms")"
if [ "$pgo" = 1 ]; then
    echo "  pgo       : linux-${linux//,/, linux-} with the profiles of their runs, servers linked by a $pgo_lto LTO"
else
    echo "  pgo       : none (the cargo profile $profile)"
    [ "$profile" != quick ] \
        || echo "              built in minutes ; a request takes about 17 % more of the processor than with --profile=dist"
fi
[ -z "$full_speed" ] || echo "  speed     : $full_speed"
[ -z "$balanced_line" ] || echo "  balanced  : $balanced_line"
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
    note "$(built_status "$platforms")"
    note "Rust : $(cd "$source_copy" && rustc --version 2>/dev/null || echo "$(rust_version) (rustup is not on this machine : the Linux builder has it)")"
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
    # What the release before kept goes : its state first, a release which stops here is not resumed.
    rm -rf "$state"
    for folder in "$work"/run.*; do [ "$folder" = "$run" ] || rm -rf "$folder"; done
    trees="$(trees_print)"
    # What a release compiles : stable Rust, a placeholder for the version of its crates (snapshot.py says why). A file
    # which did not change keeps its time : cargo compiles what depends on the ones which did.
    stay=()
    # The lines which did not change stay where the last build has them, for what is compiled incrementally (lines.py).
    [ "$profile" != quick ] || stay=(--lines-stay="$(rust_version)")
    copied="$(python3 "$root/scripts/release/snapshot.py" "$root" "$source_copy" --release="$version" --toolchain="$toolchain" \
        ${stay[@]+"${stay[@]}"})" \
        || fail "the sources are not copied (see above)"
    note "${copied//$root\//}"
    note "Rust : $(cd "$source_copy" && rustc --version 2>/dev/null || echo "$(rust_version) (rustup is not on this machine : the Linux builder has it)")"
    {
        printf 'saved_run=%q\n' "$run"
        printf 'saved_version=%q\n' "$version"
        printf 'saved_platforms=%q\n' "$platforms"
        printf 'saved_named=%q\n' "$named_platforms"
        printf 'saved_profile=%q\n' "$profile"
        printf 'saved_git=%q\n' "$git_mode"
        printf 'saved_pgo=%q\n' "$pgo"
        printf 'saved_panel=%q\n' "${panel:+$(cd "$panel" 2>/dev/null && pwd || echo "$panel")}"
        printf 'saved_sources=%q\n' "$(sources_print)"
        printf 'saved_trees=%q\n' "$trees"
        printf 'saved_copied=%q\n' "$(date '+%Y-%m-%d %H:%M')"
    } >"$state.tmp"
    mv -f "$state.tmp" "$state"
fi
resumable=1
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

# pack_clients : the clients of every language (scripts/release/clients.sh), packed from the copy of the sources at the
# number of the release, into a folder of their own until the release is in its publish folder.
clients_folder="$work/clients"
pack_clients() {
    rm -rf "$clients_folder"
    # What cargo compiles to check the client of Rust is kept : of this Rust alone, as every other target folder.
    clear_other_toolchains "$release_cache/rust-client" "$(rust_version)"
    AM_CLIENTS_RUST_TARGET="$release_cache/rust-client/$(rust_version)" \
        bash "$source_copy/scripts/release/clients.sh" --version="$version" --out="$clients_folder"
}

# left <processors> <system> : the ones of them which are not built yet (a resumed release keeps those it built).
left() {
    local arch list=""
    for arch in ${1//,/ }; do
        [ -e "$built/$2-$arch.done" ] || list="${list:+$list,}$arch"
    done
    printf '%s' "$list"
}

# within <processors> <processors> : the first ones which are one of the second.
within() {
    local arch list=""
    for arch in ${1//,/ }; do
        case ",$2," in *",$arch,"*) list="${list:+$list,}$arch" ;; esac
    done
    printf '%s' "$list"
}

# publish_file <file> <folder> : linked, not copied, on one disk : what was built stays until the release is whole, one which
# stops before is resumed.
publish_file() {
    ln -f "$1" "$2/" 2>/dev/null || cp -p "$1" "$2/"
}

# When the release was built, for its manifest and for its Docker image, and the commit it was built from.
built_at="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
revision="$(git -C "$root" rev-parse HEAD 2>/dev/null || true)"
# make_docker_image : in a job : the Docker image (scripts/release/docker/image.sh), as soon as the archives of Linux are
# whole. image.sh works in a folder which holds what it reads of a publish folder ; what it makes there goes into the publish
# folder once that is written.
image_folder="$run/docker-image"
# The job which makes the archives of Linux (none when they were built before).
linux_job=""
make_docker_image() {
    local arch
    for arch in ${linux//,/ }; do
        [ -e "$built/linux-$arch.done" ] || await_file "$built/linux-$arch.done" "$linux_job"
    done
    job_begins
    rm -rf "$image_folder"
    mkdir -p "$image_folder/tar"
    for arch in ${linux//,/ }; do publish_file "$built/api-maker-$version-linux-$arch.tar.gz" "$image_folder/tar"; done
    printf '{ "version": "%s", "built": "%s" }\n' "$version" "$built_at" >"$image_folder/manifest.json"
    bash "$source_copy/scripts/release/docker/image.sh" --out="$image_folder" --revision="$revision"
}

# ---- Everything at once : the package above, the clients, Linux and Windows, macOS, the Docker image ; with --sequential,
# one after the other : the package, then each platform, then the clients and the Docker image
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
    # build_platform <platform> : that platform alone, one build after the other (AM_RELEASE_SEQUENTIAL : build.sh and
    # build_macos.sh --sequential).
    build_platform() {
        local arch=${1#*-}
        export AM_RELEASE_SEQUENTIAL=1
        case "$1" in
            linux-*) build_docker "$arch" "" ;;
            win32-*) build_docker "" "$arch" ;;
            darwin-*) build_mac "$arch" ;;
        esac
    }
fi
# build_docker <processors of Linux> <of Windows> : Windows is cross-compiled in the container of Linux, one jobserver
# and one memory for both.
build_docker() {
    bash "$source_copy/scripts/release/build.sh" --arch="$1" --sandboxes="$(within "$sandboxes" "$1")" --windows="$2" \
        --panel="$panel" --out="$built" --logs="$log_folder" --profile="$profile" --no-manifest
}
build_mac() {
    env AM_RELEASE_MAC_TARGET_DIR="$release_cache/darwin" bash "$source_copy/scripts/release/build_macos.sh" --arch="$1" \
        --panel="$panel" --out="$built" --logs="$log_folder" --profile="$profile"
}
for platform in ${kept//,/ }; do note "✔ $platform : built before, kept"; done
if [ "$sequential" = 1 ]; then
    for platform in ${platforms//,/ }; do
        [ ! -e "$built/$platform.done" ] || continue
        start_job "$platform" "$log_folder/$platform.log" build_platform "$platform"
        wait_jobs || fail "$platform did not build : every log is in $log_folder"
    done
    if [ "$clients" = 1 ]; then start_job --optional "clients" "$log_folder/clients.log" pack_clients; fi
    if [ "$docker_image" = 1 ]; then
        start_job --waits --optional "docker image" "$log_folder/docker-image.log" make_docker_image
    fi
else
    linux_left="$(left "$linux" linux)"
    windows_left="$(left "$windows" win32)"
    mac_left="$(left "$mac" darwin)"
    if [ -n "$linux_left$windows_left" ]; then
        linux_job="Linux (${linux_left:-none}) and Windows (${windows_left:-none}), in Docker"
        start_job "$linux_job" "$log_folder/linux.log" build_docker "$linux_left" "$windows_left"
    fi
    if [ -n "$mac_left" ]; then
        start_job "macOS ($mac_left, on this Mac)" "$log_folder/macos.log" build_mac "$mac_left"
    fi
    if [ "$clients" = 1 ]; then start_job --optional "clients" "$log_folder/clients.log" pack_clients; fi
    if [ "$docker_image" = 1 ]; then
        start_job --waits --optional "docker image" "$log_folder/docker-image.log" make_docker_image
    fi
fi
wait_jobs || fail "the release did not build : every log is in $log_folder"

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
        # The programs and the libraries which say the number of the release (number.pl).
        for file in $required; do
            numbers="$(LC_ALL=C grep -aoE 'AM-VERSION-NUMBER:[0-9A-Za-z.+-]+' "$folder/package/$file" | sort -u || true)"
            [ "${numbers:-AM-VERSION-NUMBER:$version}" = "AM-VERSION-NUMBER:$version" ] || fail "$platform : $file says $numbers, not $version"
        done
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
for file in "$built"/npm/*.tgz; do
    [ ! -f "$file" ] || publish_file "$file" "$out/npm"
done
for file in "$built"/api-maker-*-linux-*.tar.gz "$built"/api-maker-*-linux-*.tar.gz.sha256; do
    [ ! -f "$file" ] || publish_file "$file" "$out/tar"
done
for file in "$built"/api-maker-*-win32-*.zip "$built"/api-maker-*-win32-*.zip.sha256; do
    [ ! -f "$file" ] || publish_file "$file" "$out/zip"
done
cp "$source_copy/README.md" "$out/README.md"
# The clients, with the script which publishes them. The release is built without them : when some could not be packed,
# npm is published all the same, and clients.sh packs them later.
clients_result=""
if [ "$clients" = 1 ]; then
    clients_result=packed
    case ",$optional_failed," in *,clients,*) clients_result=failed ;; esac
    for file in clients publish-clients.sh; do
        [ ! -e "$clients_folder/$file" ] || mv "$clients_folder/$file" "$out/"
    done
fi
cp -R "$log_folder" "$out/logs"
# Each file is read once, all at once : SHA256SUMS (in the order of their names), then manifest.json from it.
(
    cd "$out"
    for file in npm/*.tgz tar/*.tar.gz zip/*.zip; do [ ! -f "$file" ] || printf '%s\n' "$file"; done \
        | xargs -n 1 -P 8 shasum -a 256 | sort -k 2 >SHA256SUMS
)
(
    cd "$out"
    printf '{\n    "version": "%s",\n    "built": "%s",\n    "platforms": ["%s"],\n    "licenseChecks": %s,\n    "files": [\n' \
        "$version" "$built_at" "${platforms//,/\", \"}" false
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

# The Docker image, made meanwhile (make_docker_image), with the script which publishes it. The release is whole without it :
# when it failed, npm is published all the same, and image.sh makes it later from the publish folder.
docker_result=""
if [ "$docker_image" = 1 ]; then
    docker_result=built
    case ",$optional_failed," in *",docker image,"*) docker_result=failed ;; esac
    for file in docker publish-to-docker.sh; do
        [ ! -e "$image_folder/$file" ] || mv "$image_folder/$file" "$out/"
    done
fi

# The release is in its publish folder : nothing is left to resume. (The copy of the sources and what cargo compiled stay :
# the next release starts from them.)
rm -rf "$state" "$built" "$clients_folder" "$image_folder"
resumable=0

step_end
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
