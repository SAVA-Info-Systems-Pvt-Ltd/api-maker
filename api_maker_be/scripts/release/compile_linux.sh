#!/usr/bin/env bash
# Runs inside the builder (Dockerfile.builder), started by build.sh, never by hand : compiles the Linux release of every
# architecture of AM_ARCHES at once, and for each of them three builds at once, each in a target folder of its own so
# that none waits for the lock of another's :
#
#   whole       everything the engine is in : the server, api_maker_be ; libam_engine.so, API Maker as a library of an app
#               (the engine of an app's api_maker/ folder, which the clients of every language load into the app's own
#               process, crate am-engine), with am_engine.node, the addon of Node-API the client of JavaScript reaches it
#               through (am-engine-napi) ; and the two agent libraries, which the runners load. One build : they stand on
#               the same crates, so API Maker itself (am-core, minutes and 10 GB) is compiled once for all of them, and
#               their LTO links run side by side. So the agent libraries hold the embedded store too (SQLite, which the
#               server asks of am-core), which they never open : 2 MB
#   agent       am_agent, the program of the sandboxes (musl, linked statically)
#   tools       am_tools, the compilers and the libraries the server starts when code is saved or a page asks for one
#               (swc, the declarations of TypeScript, quicktype, postman, the audit, the encoders of images)
#
# and with them, for every architecture of AM_WINDOWS_ARCHES, two builds for Windows (MinGW-w64) : the server
# (api_maker_be.exe) with the library of the engine and its addon (am_engine.dll, am_engine.node) and the two agent
# libraries as DLLs, for the runners of the machine itself (runOnNativeProcess), and am_tools.exe. The sandboxes of
# Windows are Linux containers, whose agents are the Linux ones.
#
# With the profiles of their runs the server, the agent libraries and the library of the engine of Linux are a build each
# (five in all) : each is compiled with a profile of its own. scripts/release/pgo.sh
# made them with this Rust (/target/<arch>/<rust>/pgo/<triple>.profdata, <triple>.agents.profdata,
# <triple>.engine.profdata ; build.sh runs it first), each build has a folder of its own (server-pgo-<hash>, libs-pgo-<hash>,
# engine-pgo-<hash>). AM_RELEASE_PGO=1 (build.sh) : a profile which is not there stops the build before it compiles ;
# 0 (--no-pgo) : none is used ; not set : each is used when it is there.
# Such a server is linked by a thin LTO (AM_RELEASE_PGO_LTO, thin by default ; fat : as before 2 Dec 2026, in
# server-pgo-<hash> then, the thin one in server-pgo-thin-<hash>) : with the profile, the fat LTO inlined every hot call
# of the whole program on one core, 36 min on x64 and 58 min on arm64 (15.9 GB) ; the thin one takes 2 min (3.9 and
# 6.1 GB) on several, for a server as fast : an A/B of the two arm64 servers of 4.4.2 (the same crates, the same profile,
# 12 rounds of the reads of tools/bench/pgo_train.mjs on scratch databases) gave the thin one 0.98 of the CPU a request
# of the fat one (the rounds of one server alone spread ±5 %). The library of the engine is the whole engine too : it
# is linked the same way (engine-pgo-thin-<hash>).
#
# With AM_PROFILE=quick (a release with --no-pgo) the one build (`build`, in the folder quick) compiles every crate by itself
# (no LTO across crates : it compiles the whole program again for one changed line), and rust-lld links each program in
# about a second. The crates of crates.io never change
# there, and the crates of API Maker are compiled incrementally : a release of a few changed lines compiles those lines.
#
# With AM_RELEASE_SEQUENTIAL=1 (build.sh --sequential, which release.sh --sequential gives) one build after the other
# instead, in that order : the server with every library, the agent, am_tools (with the profiles of their runs the server,
# the libraries, the agent, am_tools, the library of the engine), then the files ; the next only once the one before ended
# well.
#
# With AM_RELEASE_LANES=<n> (release.sh --balanced) at most <n> of those cargo builds at once, in that order, each
# starting as soon as one before it ended : the jobserver counts <n> cargos, so AM_RELEASE_JOBS stays the compilations at
# once, and the memory holds <n> builds, not every build at once. Where one build makes the server and every library, the
# one of every platform starts first, and one more lane takes the short ones (the agents, am_tools), whatever <n> is.
#
# Every cargo takes its compilations from one jobserver (AM_RELEASE_JOBS at a time, the processors of the container by
# default), and its LTO links and its compilations of am-core from AM_RELEASE_LTO_PLACES places (2 :
# scripts/release/lto_places.pl) and from AM_RELEASE_LTO_MEMORY GB (the memory of the container less 2 GB), as many as
# each held the last time (/target/<volume>/peaks) : the memory of the container holds only so many. As soon as the
# builds of a platform ended, its files go into
# /out/api-maker-<version>-linux-<arch> (checked for the glibc they ask for and for the storage of threads a runner can
# load) or /out/api-maker-<version>-win32-<arch> (the server for Windows and its libraries, checked for the DLLs they
# load), then the mark <that folder>.staged.<AM_RELEASE_RUN> : build.sh packs them while the other platforms still
# compile. Each build writes into /logs/<platform>-<build>.log (linux-x64-server, win32-x64-server, …), and its timings
# (cargo --timings) into /logs/<platform>-<build>-timings.html ; the files of a platform into
# /logs/<platform>-files.log. With /progress
# (AM_RELEASE_PROGRESS), the board of release.sh is told what each does, and cargo writes its messages there.
#
#   /src    the sources (build.sh sent them)  /target/<arch>          linux-<arch> of the release cache (cache.sh)
#   /out    the output folder of build.sh    /target/win32-<arch>    win32-<arch> of the release cache
#   /logs   its log folder                   /progress               the folder of the board, when there is one
set -euo pipefail

source /src/scripts/release/jobs.sh
trap 'stop_jobserver; jobs_end' EXIT
version="$AM_VERSION"
profile="$AM_PROFILE"
toolchain="$RUSTUP_TOOLCHAIN"
arches="${AM_ARCHES//,/ }"
windows_arches="${AM_WINDOWS_ARCHES:-}"
windows_arches="${windows_arches//,/ }"
cd /src

triples() {
    case "$1" in
        x64) triple=x86_64-unknown-linux-gnu; musl=x86_64-unknown-linux-musl; machine=x86-64 ;;
        arm64) triple=aarch64-unknown-linux-gnu; musl=aarch64-unknown-linux-musl; machine=aarch64 ;;
        *) echo "unknown architecture : $1 (x64 or arm64)" >&2; exit 2 ;;
    esac
}
windows_triple() {
    case "$1" in
        x64) triple=x86_64-pc-windows-gnu; machine=x86-64 ;;
        *) echo "unknown architecture for Windows : $1 (x64)" >&2; exit 2 ;;
    esac
}

# Every crate is compiled anew for another Rust : what another one compiled (and the layout of the scripts before
# these, one target folder for everything) goes, the volume keeps one set.
for volume in $arches ${windows_arches:+$(printf 'win32-%s ' $windows_arches)}; do
    clear_other_toolchains "/target/$volume" "$toolchain"
    one_build_of_all "/target/$volume/$toolchain/" "/target/$volume/peaks"
done

sequential="${AM_RELEASE_SEQUENTIAL:-0}"
pgo="${AM_RELEASE_PGO:-}"
# The LTO of a server built with the profile of its runs (see above).
pgo_lto="${AM_RELEASE_PGO_LTO:-thin}"
case "$pgo_lto" in thin | fat) ;; *) echo "AM_RELEASE_PGO_LTO : thin or fat, not $pgo_lto" >&2; exit 2 ;; esac
# The profiles of the runs a release asked for : every one, before anything compiles.
if [ "$pgo" = 1 ] && [ "$profile" = dist ]; then
    for arch in $arches; do
        triples "$arch"
        for needed in "$triple.profdata" "$triple.engine.profdata" "$triple.agents.profdata"; do
            [ -f "/target/$arch/$toolchain/pgo/$needed" ] || {
                echo "linux-$arch : no /target/$arch/$toolchain/pgo/$needed, the profile of the runs it is to be built with (scripts/release/pgo.sh : build.sh runs it first)" >&2
                exit 1
            }
        done
    done
fi
# The one build of the server and of every library : the folder it has. (With the profiles of their runs Linux has more.)
one_build=whole
[ "$profile" != quick ] || one_build=quick
# The packages of the whole engine : the server, and the library of an app with its addon. Then the libraries the runners
# load.
whole_packages="-p api-maker-be -p am-engine -p am-engine-napi"
libs_packages="-p am-napi -p am-ffi"
# What the profile quick adds for the crates of a platform (see above) : the ones of Linux are linked by rust-lld, which
# this Rust brings (gcc is told where it is), in about a second ; the ones of Windows by the linker of MinGW-w64, as in
# every other build.
quick_flags_linux=""
if [ "$profile" = quick ]; then
    gcc_ld="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/^host: //p')/bin/gcc-ld"
    [ -x "$gcc_ld/ld.lld" ] || { echo "no $gcc_ld/ld.lld : this Rust brings no rust-lld" >&2; exit 1; }
    quick_flags_linux="-Clink-arg=-fuse-ld=lld -Clink-arg=-B$gcc_ld"
fi
# The memory of the container (its cgroup, else the machine's), in bytes.
memory_bytes="$(cat /sys/fs/cgroup/memory.max 2>/dev/null || echo max)"
[ "$memory_bytes" != max ] || memory_bytes=$(($(awk '/^MemTotal:/ { print $2 }' /proc/meminfo) * 1024))
export RUSTC_WRAPPER=/src/scripts/release/lto_places.pl AM_RELEASE_LTO_LOCKS=/tmp/lto-places \
    AM_RELEASE_LTO_PLACES="${AM_RELEASE_LTO_PLACES:-2}" \
    AM_RELEASE_LTO_MEMORY="${AM_RELEASE_LTO_MEMORY:-$((memory_bytes / 1073741824 - 2))}"

# compile <volume> <platform> <build> <arguments of cargo build…> : into /target/<volume>/<toolchain>/<build>. In a job :
# the messages of cargo (the crates it has, fresh or compiled) go to the board as $job_id.units, its LTO links
# as $job_id.lto.<crate> and its compilation of am-core as $job_id.heavy.am_core (lto_places.pl). The most memory each
# of those held stays in /target/<volume>/peaks, for every Rust.
compile() {
    local folder="/target/$1/$toolchain/$3" timings="/logs/$2-$3-timings.html" units=/dev/null format=human
    local peaks="/target/$1/peaks"
    shift 3
    if [ -n "${AM_RELEASE_PROGRESS:-}" ]; then
        units="$AM_RELEASE_PROGRESS/$job_id.units"
        format=json-render-diagnostics
    fi
    export AM_RELEASE_JOB="${job_id:-}" AM_RELEASE_LTO_PEAKS="$peaks"
    cargo_build "$folder" cargo build --locked --timings --message-format="$format" --target-dir "$folder" "$@" >"$units"
    cp "$folder/cargo-timings/cargo-timing.html" "$timings" 2>/dev/null || true
}

# clear_other_profiles <folder> <server-pgo|libs-pgo> <build> : the builds of the profiles before this one go. Each takes
# gigabytes of the release cache, and none serves again : a profile is a new folder (server_build, libs_build).
clear_other_profiles() {
    local old
    for old in "$1/$2"-*; do
        [ -d "$old" ] && [ "$old" != "$1/$3" ] || continue
        echo "removing $old : the build of another profile"
        rm -rf "$old"
    done
}

# whole_profile <volume> <triple> <server|engine> : the file of the profile of the runs of the whole engine, as the
# server or as the library of the engine (scripts/release/pgo.sh).
whole_profile() {
    case "$3" in
        server) echo "/target/$1/$toolchain/pgo/$2.profdata" ;;
        engine) echo "/target/$1/$toolchain/pgo/$2.engine.profdata" ;;
        *) echo "unknown build of the whole engine : $3 (server or engine)" >&2; exit 2 ;;
    esac
}

# whole_build <volume> <triple> <server|engine> : the folder of the build of the server (the library of the engine) : the
# one build, or one per profile of its runs when scripts/release/pgo.sh made one with this Rust (cargo does not
# see what lto_places.pl adds, so a new profile is a new folder, and so is the other LTO : server-pgo-thin-<hash>,
# server-pgo-<hash> for fat).
whole_build() {
    local file
    file="$(whole_profile "$1" "$2" "$3")"
    if [ -f "$file" ] && [ "$profile" = dist ] && [ "$pgo" != 0 ]; then
        echo "$3-pgo-$([ "$pgo_lto" = fat ] || printf 'thin-')$(sha256sum "$file" | cut -c1-12)"
    else
        echo "$one_build"
    fi
}

# server_build <volume> <triple> : the folder of the build of the server (whole_build).
server_build() {
    whole_build "$1" "$2" server
}

# build_profile <build> : the cargo profile of a build. With the profile of its runs it is `release`, every crate at
# opt-level 3 : what never ran is compiled for its size all the same, and `opt-level = "s"` would hold back the code
# which does run (10 to 11 % fewer cycles a request against 4 to 11 %).
build_profile() {
    case "$1" in
        *-pgo-*) echo release ;;
        *) echo "$profile" ;;
    esac
}

# compile_whole <volume> <platform> <triple> <server|engine> <arguments of cargo build…> : the server, or the library of
# the engine, in a build of its own : with the profile of its runs when it has one, then linked by the LTO of
# AM_RELEASE_PGO_LTO : the library is the whole engine too, its fat LTO with a profile as long as the server's.
compile_whole() {
    local volume=$1 platform=$2 triple=$3 kind=$4 build flags="" lto="" name=server
    shift 4
    [ "$kind" = server ] || name="library of the engine"
    build="$(whole_build "$volume" "$triple" "$kind")"
    if [ "$build" != "$one_build" ]; then
        echo "the $name of $platform is built with the profile of its runs (scripts/release/pgo.sh), linked by a $pgo_lto LTO"
        clear_other_profiles "/target/$volume/$toolchain" "$kind-pgo" "$build"
        flags="-Cprofile-use=$(whole_profile "$volume" "$triple" "$kind") -Cllvm-args=-no-pgo-warn-mismatch"
        lto="$pgo_lto"
    fi
    AM_RELEASE_LTO="$lto" AM_RELEASE_RUSTC_FLAGS="$flags" compile "$volume" "$platform" "$build" \
        --profile "$(build_profile "$build")" "$@"
}

# libs_build <volume> <triple> : the folder of the build of the agent libraries : the one build, or one per profile of their
# runs when scripts/release/pgo.sh made one with this Rust (<triple>.agents.profdata).
libs_build() {
    local file="/target/$1/$toolchain/pgo/$2.agents.profdata"
    if [ -f "$file" ] && [ "$profile" = dist ] && [ "$pgo" != 0 ]; then
        echo "libs-pgo-$(sha256sum "$file" | cut -c1-12)"
    else
        echo "$one_build"
    fi
}

# in_one_build <volume> <triple> : whether one build makes the server and every library of a platform of Linux : no profile
# of their runs is used.
in_one_build() {
    [ "$(whole_build "$1" "$2" server) $(whole_build "$1" "$2" engine) $(libs_build "$1" "$2")" = "$one_build $one_build $one_build" ]
}

# compile_libs <volume> <platform> <triple> <arguments of cargo build…> : with the profile of their runs when they have
# one. That profile counts no values (pgo.sh : the runners are killed, so the libraries count straight into their
# file) : `-disable-vp` here too, or every function which calls through a pointer would say its profile is stale.
compile_libs() {
    local volume=$1 platform=$2 triple=$3 build flags=""
    shift 3
    build="$(libs_build "$volume" "$triple")"
    if [ "$build" != "$one_build" ]; then
        echo "the agent libraries of $platform are built with the profile of their runs (scripts/release/pgo.sh)"
        clear_other_profiles "/target/$volume/$toolchain" libs-pgo "$build"
        flags="-Cprofile-use=/target/$volume/$toolchain/pgo/$triple.agents.profdata -Cllvm-args=-no-pgo-warn-mismatch"
        flags="$flags -Cllvm-args=-disable-vp"
    fi
    AM_RELEASE_RUSTC_FLAGS="$flags" compile "$volume" "$platform" "$build" --profile "$(build_profile "$build")" "$@"
}

# quick_flags <platform> : what the profile quick adds for the crates of a platform (see above), nothing with another one.
quick_flags() {
    case "$profile $1" in "quick linux-"*) echo "$quick_flags_linux" ;; esac
}

# compile_one_build <volume> <platform> <triple> : the server, API Maker as a library of an app with the addon of Node-API to
# it, and the libraries the runners load (from the same sources, so that the server takes them : crate am-build). The
# libraries ask for an allocator which can be loaded while a program runs (`local_dynamic_tls` of mimalloc) : in the server
# the linker makes of it what it makes of the other one, the storage of a thread at a place known in advance.
compile_one_build() {
    AM_RELEASE_RUSTC_FLAGS="$(quick_flags "$2")" compile "$1" "$2" "$one_build" --profile "$profile" --target "$3" \
        $whole_packages $libs_packages
}

# compile_tools <volume> <platform> <triple> : am_tools, the compilers and the libraries the server starts when it needs
# them.
compile_tools() {
    AM_RELEASE_RUSTC_FLAGS="$(quick_flags "$2")" compile "$1" "$2" tools --profile "$profile" --target "$3" \
        -p am-tools --bin am_tools
}

# The core of API Maker as the runner of each language loads it (am_sandbox::CoreKind : the server looks for these
# names next to itself).
cores="am_agent.node libam_agent.so"
# The libraries for the runners of Windows itself, under the names cargo gives them.
windows_cores="am_napi.dll am_ffi.dll"
# API Maker as a library of an app, and the addon of Node-API to it, under the names the clients look for next to the
# server (crates/am-library/include/am_engine.h ; the addon is the library cargo names after am-engine-napi).
engine_files="libam_engine.so am_engine.node"
windows_engine_files="am_engine.dll am_engine.node"

# stage_linux <arch> : the files of Linux for <arch> into /out/api-maker-<version>-linux-<arch>, checked, then
# <that folder>.staged.<AM_RELEASE_RUN>, which build.sh waits for to pack them.
stage_linux() {
    local arch=$1 stage built program newest library server libs engine said
    triples "$arch"
    stage="/out/api-maker-$version-linux-$arch"
    built="/target/$arch/$toolchain"
    rm -rf "$stage"
    mkdir -p "$stage"
    server="$(server_build "$arch" "$triple")"
    cp "$built/$server/$triple/$(build_profile "$server")/api_maker_be" "$stage/api_maker_be"
    libs="$(libs_build "$arch" "$triple")"
    libs="$built/$libs/$triple/$(build_profile "$libs")"
    cp "$libs/libam_napi.so" "$stage/am_agent.node"
    cp "$libs/libam_ffi.so" "$stage/libam_agent.so"
    cp "$built/agent/$musl/release/am_agent" "$stage/am_agent"
    cp "$built/tools/$triple/$profile/am_tools" "$stage/am_tools"
    engine="$(whole_build "$arch" "$triple" engine)"
    engine="$built/$engine/$triple/$(build_profile "$engine")"
    cp "$engine/libam_engine.so" "$stage/libam_engine.so"
    cp "$engine/libam_engine_napi.so" "$stage/am_engine.node"
    # Compiled with a placeholder for the number of the release : what says it gets it now.
    (cd "$stage" && perl /src/scripts/release/number.pl "$version" api_maker_be am_tools libam_agent.so libam_engine.so)
    (cd "$stage" && file api_maker_be am_tools am_agent $cores $engine_files)
    for program in api_maker_be am_tools $engine_files; do
        file "$stage/$program" | grep -q "$machine" || { echo "$program is not built for $machine" >&2; exit 1; }
    done
    # The ones of this processor start, and say it.
    if [ "$(uname -m)" = "${triple%%-*}" ]; then
        for program in api_maker_be am_tools; do
            said="$("$stage/$program" --version)"
            [ "$said" = "$program $version" ] || { echo "linux-$arch : $program says '$said', not '$program $version'" >&2; exit 1; }
            echo "$said : runs"
        done
    fi
    # What they need of the glibc : nothing newer than 2.35 (Ubuntu 22.04).
    for program in api_maker_be am_tools $cores $engine_files; do
        newest=$(objdump -T "$stage/$program" | { grep -o 'GLIBC_[0-9.]*' || true; } | sort -t. -k2,2n -k3,3n | tail -1)
        echo "$program : newest glibc asked for : $newest"
        case $newest in GLIBC_2.3[6-9]* | GLIBC_2.[4-9]*) echo "linux-$arch : $program asks for a glibc newer than 2.35" >&2; exit 1 ;; esac
    done
    # A library is loaded by a program while it runs (a runner, an app) : nothing of it may ask for a place in the
    # storage of the threads of the program (it then says "cannot allocate memory in static TLS block").
    for library in $cores $engine_files; do
        if readelf -rW "$stage/$library" | grep -q 'TLS_TPREL\|TLS_TPOFF'; then
            echo "linux-$arch : $library keeps storage of threads the way a program does : a program can not load it while it runs" >&2
            exit 1
        fi
    done
    echo "✔ linux-$arch : the files are in $stage"
    touch "$stage.staged.$AM_RELEASE_RUN"
}

# stage_windows <arch> : the files of Windows for <arch> into /out/api-maker-<version>-win32-<arch>, checked, then
# <that folder>.staged.<AM_RELEASE_RUN>.
stage_windows() {
    local arch=$1 stage built library program dlls dll
    windows_triple "$arch"
    stage="/out/api-maker-$version-win32-$arch"
    built="/target/win32-$arch/$toolchain"
    rm -rf "$stage"
    mkdir -p "$stage"
    cp "$built/$one_build/$triple/$profile/api_maker_be.exe" "$stage/api_maker_be.exe"
    cp "$built/tools/$triple/$profile/am_tools.exe" "$stage/am_tools.exe"
    for library in $windows_cores; do
        cp "$built/$one_build/$triple/$profile/$library" "$stage/$library"
    done
    cp "$built/$one_build/$triple/$profile/am_engine.dll" "$stage/am_engine.dll"
    cp "$built/$one_build/$triple/$profile/am_engine_napi.dll" "$stage/am_engine.node"
    # The number of the release, into what says it.
    (cd "$stage" && perl /src/scripts/release/number.pl "$version" api_maker_be.exe am_tools.exe am_ffi.dll am_engine.dll)
    (cd "$stage" && file api_maker_be.exe am_tools.exe $windows_cores $windows_engine_files)
    for program in api_maker_be.exe am_tools.exe; do
        file "$stage/$program" | grep -q "PE32+ executable.*$machine" || { echo "$program is not a program of Windows for $machine" >&2; exit 1; }
    done
    for library in $windows_cores $windows_engine_files; do
        file "$stage/$library" | grep -q "PE32+ executable (DLL).*$machine" || { echo "$library is not a library of Windows for $machine" >&2; exit 1; }
    done
    # Only the DLLs of Windows itself : none of MinGW (libgcc_s_seh-1.dll, libwinpthread-1.dll), which Windows has not,
    # nor libnode.dll (the addons find Node-API in the program which loads them).
    for program in api_maker_be.exe am_tools.exe $windows_cores $windows_engine_files; do
        dlls="$(x86_64-w64-mingw32-objdump -p "$stage/$program" | sed -n 's/^[[:space:]]*DLL Name: //p' | tr '[:upper:]' '[:lower:]' | sort -u)"
        echo "$program loads :" $dlls
        for dll in $dlls; do
            case "$dll" in lib*) echo "win32-$arch : $program loads $dll, which Windows does not have" >&2; exit 1 ;; esac
        done
    done
    echo "✔ win32-$arch : the files are in $stage"
    touch "$stage.staged.$AM_RELEASE_RUN"
}

# job [--after=<job>,…] <name> <log> <command…> : start_job ; with AM_RELEASE_SEQUENTIAL=1, after the job started
# before it instead (which itself started only after the ones before it ended well). With lanes, a cargo build (the
# command compile…) waits for a lane first.
previous=""
job() {
    local after="" waits=()
    case "$1" in --after=*) after="${1#*=}"; shift ;; esac
    [ "$sequential" = 0 ] || [ -z "$previous" ] || after="$previous"
    lane_prefix=()
    case "$3" in compile*) lane_args ;; esac
    [ ${#lane_prefix[@]} = 0 ] || waits=(--waits)
    start_job ${waits[@]+"${waits[@]}"} ${after:+"--after=$after"} "$1" "$2" ${lane_prefix[@]+"${lane_prefix[@]}"} "${@:3}"
    previous=$1
}

# The one build of a platform. The addons of Node-API find it in the program which loads them, node.exe, bun.exe or deno.exe
# (crates/am-napi and crates/am-engine-napi).
build_linux() {
    triples "$1"
    job "linux-$1 build" "/logs/linux-$1-build.log" compile_one_build "$1" "linux-$1" "$triple"
}
build_windows() {
    windows_triple "$1"
    job "win32-$1 build" "/logs/win32-$1-build.log" compile_one_build "win32-$1" "win32-$1" "$triple"
}

# The cargo processes which run at once : one, one after the other ; with AM_RELEASE_LANES (release.sh --balanced),
# that many, the others waiting for a lane in the order below (jobs.sh in_lane). Each platform has the one build and am_tools,
# Linux the agent too ; with the profiles of their runs the server, the libraries and the library of the engine apart.
cargos=0
all_in_one=1
for arch in $arches; do
    triples "$arch"
    if in_one_build "$arch" "$triple"; then cargos=$((cargos + 3)); else all_in_one=0 cargos=$((cargos + 5)); fi
done
for arch in $windows_arches; do cargos=$((cargos + 2)); done
lanes="${AM_RELEASE_LANES:-0}"
case "$lanes" in '' | *[!0-9]*) lanes=0 ;; esac
[ "$sequential" = 0 ] || lanes=0
if [ "$all_in_one" = 1 ] && [ "$lanes" -gt 0 ]; then
    # The one build of every platform at once, and a lane more for the short ones next to them (the agents, am_tools), which
    # the count of the compilations at once leaves out.
    platforms=$(($(echo $arches | wc -w) + $(echo $windows_arches | wc -w)))
    lanes=$((platforms + 1))
    [ "$lanes" -lt "$cargos" ] || lanes=0
    cargos=$platforms
else
    [ "$lanes" -lt "$cargos" ] || lanes=0
    [ "$lanes" = 0 ] || cargos=$lanes
fi
[ "$sequential" = 0 ] || cargos=1
lanes_start /tmp "$lanes"
start_jobserver /tmp "${AM_RELEASE_JOBS:-$(nproc)}" "$cargos"

# At once, the one build of every platform starts first : the others are short next to it.
builds_first=0
if [ "$all_in_one" = 1 ] && [ "$sequential" = 0 ]; then
    builds_first=1
    for arch in $arches; do build_linux "$arch"; done
    for arch in $windows_arches; do build_windows "$arch"; done
fi
for arch in $arches; do
    triples "$arch"
    # Whether the library of the engine has a build of its own, next to the server's : with the profiles of their runs.
    engine_apart=0
    if in_one_build "$arch" "$triple"; then
        builds="linux-$arch build,linux-$arch agent,linux-$arch am_tools"
        [ "$builds_first" = 1 ] || build_linux "$arch"
    else
        builds="linux-$arch server,linux-$arch libraries,linux-$arch agent,linux-$arch am_tools"
        if [ "$(whole_build "$arch" "$triple" server) $(whole_build "$arch" "$triple" engine)" = "$one_build $one_build" ]; then
            # (Only the agent libraries have a profile.)
            job "linux-$arch server" "/logs/linux-$arch-server.log" \
                compile "$arch" "linux-$arch" "$one_build" --profile "$profile" --target "$triple" $whole_packages
        else
            engine_apart=1
            builds="$builds,linux-$arch engine"
            # The server alone (-p) : its profile fits the crates as pgo.sh compiled them, for the server alone.
            job "linux-$arch server" "/logs/linux-$arch-server.log" \
                compile_whole "$arch" "linux-$arch" "$triple" server --target "$triple" -p api-maker-be --bin api_maker_be
        fi
        # The core of API Maker as the libraries the runners load : from the same sources, so that the server takes them
        # (crate am-build).
        job "linux-$arch libraries" "/logs/linux-$arch-libs.log" \
            compile_libs "$arch" "linux-$arch" "$triple" --target "$triple" $libs_packages
    fi
    job "linux-$arch agent" "/logs/linux-$arch-agent.log" \
        compile "$arch" "linux-$arch" agent --release --target "$musl" -p am-agent --bin am_agent
    # The compilers and the libraries the server starts when it needs them : no crate of them is in the server.
    job "linux-$arch am_tools" "/logs/linux-$arch-am_tools.log" \
        compile_tools "$arch" "linux-$arch" "$triple"
    # API Maker as a library of an app, with the addon of Node-API to it, with the profile of its own runs.
    [ "$engine_apart" = 0 ] || job "linux-$arch engine" "/logs/linux-$arch-engine.log" \
        compile_whole "$arch" "linux-$arch" "$triple" engine --target "$triple" -p am-engine -p am-engine-napi
    # Its files as soon as its builds ended : build.sh packs them while the others still compile.
    job --after="$builds" "linux-$arch files" "/logs/linux-$arch-files.log" stage_linux "$arch"
done
for arch in $windows_arches; do
    [ "$builds_first" = 1 ] || build_windows "$arch"
    windows_triple "$arch"
    job "win32-$arch am_tools" "/logs/win32-$arch-am_tools.log" \
        compile_tools "win32-$arch" "win32-$arch" "$triple"
    job --after="win32-$arch build,win32-$arch am_tools" "win32-$arch files" "/logs/win32-$arch-files.log" stage_windows "$arch"
done
wait_jobs
