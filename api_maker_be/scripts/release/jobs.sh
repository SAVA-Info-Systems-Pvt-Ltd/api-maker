# Jobs which run at once, for the release scripts (release.sh, build.sh, build_macos.sh and compile_linux.sh `source`
# this file) : each job writes into its own log and says when it ends ; a job may start once others ended well
# (start_job --after) ; when one fails, the others are stopped with everything they started, and the end of its log is
# shown. Bash 3.2, the bash of macOS : there is no `wait -n`, so each job leaves its exit status in a file of its own,
# which wait_jobs looks for.
#
# Each job tells the board of release.sh (scripts/release/board.py) when it waits, starts and ends, under the name of
# the job made a word (job_slug : "linux-x64 server" is linux-x64-server), when AM_RELEASE_PROGRESS names the folder the
# board reads : the folder of release.sh, mounted into the container of build.sh. A script run by itself has none.

jobs_folder="$(mktemp -d "${TMPDIR:-/tmp}/am-release-jobs.XXXXXX")"
job_names=()
job_pids=()
job_logs=()
job_statuses=()
job_starts=()
# The job which failed (wait_jobs), for report_failed_job.
failed_job=""
failed_log=""
failed_status=""
failed_after=""

# progress <id> <event> [<word>] : what a step of the release does, for its board : wait (it waits for another step
# first), start (the first one counts ; <word> : the name of its log), end (<word> : its exit status). A file of the
# folder AM_RELEASE_PROGRESS, moved into place whole ; nothing without that folder. Never fails : the board only shows.
progress() {
    [ -n "${AM_RELEASE_PROGRESS:-}" ] || return 0
    local file="$AM_RELEASE_PROGRESS/$1.$2" temporary
    case "$2" in wait | start) [ ! -e "$file" ] || return 0 ;; esac
    temporary="$file.$$.$RANDOM"
    { printf '%s %s\n' "$(date +%s)" "${3:-}" >"$temporary" && mv -f "$temporary" "$file"; } 2>/dev/null || true
}

# job_slug <name> : the name of a job as the board knows it : lower case, a dash for a space ("linux-x64 server" is
# linux-x64-server).
job_slug() {
    printf '%s' "$1" | tr 'A-Z ' 'a-z-' | tr -c 'a-z0-9._-' '-'
}

# run_step <id> <log> <command…> : a step of the board which is no job : the command, the board told when it starts
# (and the name of the log it shows the last line of) and how it ends. Its status, for the caller to stop on : `set -e`
# does not reach into a command run this way.
run_step() {
    local id=$1 code=0
    progress "$id" start "$(basename "$2")"
    shift 2
    "$@" || code=$?
    progress "$id" end "$code"
    return "$code"
}

# duration <seconds> : 1 h 02 min, 12 min 05 s, 45 s
duration() {
    if [ "$1" -ge 3600 ]; then
        printf '%d h %02d min' $(($1 / 3600)) $(($1 % 3600 / 60))
    elif [ "$1" -ge 60 ]; then
        printf '%d min %02d s' $(($1 / 60)) $(($1 % 60))
    else
        printf '%d s' "$1"
    fi
}

# start_job [--after=<job>,<job>…] [--waits] <name> <log> <command…> : the command (a program, or a function of the
# script) in the background, its output into <log>, with `set -e` as the script has it. With --after, it starts once
# those jobs (started before it) ended well, and not at all when one of them failed. With --waits, the command waits
# for something first (a file, the admin panel) and says when its own work begins : job_begins. Inside the command,
# $job_id is the name the board knows it by.
start_job() {
    local after="" waits=0 name log index=${#job_pids[@]} status id
    while :; do
        case "${1:-}" in
            --after=*) after="${1#*=}"; shift ;;
            --waits) waits=1; shift ;;
            *) break ;;
        esac
    done
    name=$1 log=$2
    shift 2
    id="$(job_slug "$name")"
    status="$(mktemp "$jobs_folder/status.XXXXXX")"
    if [ -n "$after" ] || [ "$waits" = 1 ]; then progress "$id" wait; fi
    (
        set +e
        job_id=$id
        job_log=$log
        # A job it waits for failed : it never starts (and the board shows it stopped, not failed).
        [ -z "$after" ] || await_jobs "$after" || { echo 1 >"$status"; exit 0; }
        [ "$waits" = 1 ] || progress "$id" start "$(basename "$log")"
        (set -e; "$@") </dev/null
        code=$?
        # Ended while it still waited (what it waited for failed) : stopped, not failed.
        if [ "$waits" = 0 ] || [ -e "${AM_RELEASE_PROGRESS:-/nonexistent}/$id.start" ]; then progress "$id" end "$code"; fi
        echo "$code" >"$status"
    ) >"$log" 2>&1 &
    job_names[index]=$name
    job_pids[index]=$!
    job_logs[index]=$log
    job_statuses[index]=$status
    job_starts[index]=$SECONDS
}

# job_begins : in a job started with --waits : what it waited for is there, its work begins.
job_begins() {
    progress "$job_id" start "$(basename "$job_log")"
}

# await_jobs <job>,<job>… : in a job : until each of those jobs, started before it, ended ; 1 when one of them failed.
await_jobs() {
    local index wanted=",$1," found=0 named
    named="$(printf '%s\n' "$1" | tr ',' '\n' | grep -c .)"
    for index in "${!job_names[@]}"; do
        case "$wanted" in *",${job_names[index]},"*) found=$((found + 1)) ;; esac
    done
    # Every name is a job : a misspelt one would wait for nothing.
    [ "$found" = "$named" ] || { echo "await_jobs : '$1' names $named jobs, $found started before this one" >&2; return 1; }
    for index in "${!job_names[@]}"; do
        case "$wanted" in *",${job_names[index]},"*) ;; *) continue ;; esac
        until [ -s "${job_statuses[index]}" ]; do sleep 0.5; done
        [ "$(cat "${job_statuses[index]}")" = 0 ] || return 1
    done
}

# await_file <file> <job> : in a job : until <file> is there ; 1 when the job <job> (started before), which makes it,
# ended without it.
await_file() {
    local index="" candidate
    for candidate in "${!job_names[@]}"; do
        [ "${job_names[candidate]}" != "$2" ] || index=$candidate
    done
    [ -n "$index" ] || { echo "await_file : no job '$2' started before this one" >&2; return 1; }
    until [ -e "$1" ]; do
        if [ -s "${job_statuses[index]}" ] && [ ! -e "$1" ]; then
            echo "$2 ended without making $1" >&2
            return 1
        fi
        sleep 0.5
    done
}

# report_failed_job : the job wait_jobs found failed, and the end of its log.
report_failed_job() {
    printf '\n❌ %s failed (exit %s) after %s. The end of %s :\n\n' "$failed_job" "$failed_status" "$failed_after" \
        "$failed_log"
    tail -n 40 "$failed_log" | sed 's/^/    /'
}

# wait_jobs : until every job started has ended (0), or until one fails (1) : the others are stopped then, and the end
# of its log is shown. Every 5 minutes it says which still run.
wait_jobs() {
    local index pid status running said=$SECONDS
    [ ${#job_pids[@]} -gt 0 ] || return 0
    while :; do
        running=""
        for index in "${!job_pids[@]}"; do
            pid=${job_pids[index]}
            [ -n "$pid" ] || continue
            if [ ! -s "${job_statuses[index]}" ] && kill -0 "$pid" 2>/dev/null; then
                running="$running, ${job_names[index]} ($(duration $((SECONDS - job_starts[index]))))"
                continue
            fi
            # Ended : with the status it wrote, or none when it was killed.
            status="$(cat "${job_statuses[index]}" 2>/dev/null)"
            wait "$pid" 2>/dev/null || true
            job_pids[index]=""
            if [ "$status" = 0 ]; then
                printf '✔ %s (%s)\n' "${job_names[index]}" "$(duration $((SECONDS - job_starts[index])))"
            else
                failed_job=${job_names[index]}
                failed_log=${job_logs[index]}
                failed_status=${status:-?}
                failed_after="$(duration $((SECONDS - job_starts[index])))"
                report_failed_job >&2
                stop_jobs
                return 1
            fi
        done
        [ -n "$running" ] || return 0
        if [ $((SECONDS - said)) -ge 300 ]; then
            said=$SECONDS
            echo "… still running : ${running#, }"
        fi
        sleep 1
    done
}

# stop_jobs : every job still running, and everything it started.
stop_jobs() {
    local index
    [ ${#job_pids[@]} -gt 0 ] || return 0
    for index in "${!job_pids[@]}"; do
        [ -z "${job_pids[index]}" ] || kill_tree "${job_pids[index]}"
    done
    for index in "${!job_pids[@]}"; do
        [ -z "${job_pids[index]}" ] || wait "${job_pids[index]}" 2>/dev/null || true
        job_pids[index]=""
    done
}

# descendants <pid> : the process and every process under it (only it where there is no ps).
descendants() {
    command -v ps >/dev/null || { echo "$1"; return 0; }
    ps -A -o pid= -o ppid= | awk -v root="$1" '
        { parent[$1] = $2 }
        END {
            under[root] = 1
            for (grown = 1; grown;) {
                grown = 0
                for (pid in parent) if (!(pid in under) && (parent[pid] in under)) { under[pid] = 1; grown = 1 }
            }
            for (pid in under) print pid
        }'
}

# kill_tree <pid> : the process and everything it started. All are stopped first, twice, so that none starts another
# meanwhile, then asked to end ; whatever still runs 10 seconds later is killed.
kill_tree() {
    local tree waited=0
    tree="$(descendants "$1")"
    kill -STOP $tree 2>/dev/null || true
    tree="$(descendants "$1")"
    kill -STOP $tree 2>/dev/null || true
    kill -TERM $tree 2>/dev/null || true
    kill -CONT $tree 2>/dev/null || true
    while kill -0 "$1" 2>/dev/null && [ $waited -lt 20 ]; do
        sleep 0.5
        waited=$((waited + 1))
    done
    kill -KILL $tree 2>/dev/null || true
}

# jobs_end : what an EXIT trap calls : the jobs still running stop, the status files go.
jobs_end() {
    stop_jobs
    rm -rf "$jobs_folder"
}

# start_jobserver <folder> <compilations> <cargos> : a jobserver (the protocol of make) for the cargo processes started
# from here on, which then take their compilations from it, whichever build they belong to : <compilations> at a time
# in all, for <cargos> cargo processes at once (each runs one compilation without a token). It lives in a fifo of
# <folder>, kept open on descriptor 9 ; scripts/release/lto_places.pl gives its token back while it waits.
start_jobserver() {
    local tokens=$(($2 - $3)) i=0
    [ "$tokens" -ge 1 ] || tokens=1
    jobserver_fifo="$1/jobserver-$$"
    mkdir -p "$1"
    rm -f "$jobserver_fifo"
    mkfifo "$jobserver_fifo"
    exec 9<>"$jobserver_fifo"
    while [ $i -lt "$tokens" ]; do
        printf '+' >&9
        i=$((i + 1))
    done
    export CARGO_MAKEFLAGS="-j$2 --jobserver-fds=fifo:$jobserver_fifo --jobserver-auth=fifo:$jobserver_fifo"
}

# stop_jobserver : the fifo of start_jobserver goes.
stop_jobserver() {
    [ -z "${jobserver_fifo:-}" ] || rm -f "$jobserver_fifo"
}

# clear_other_toolchains <folder> <toolchain> : the compilations of another Rust (they never serve again : every crate
# is compiled anew for a new Rust) and of the layout of the scripts before this one go, so that the folder keeps one
# set. Only what cargo or these scripts make there : the folder may be one given by AM_RELEASE_MAC_TARGET_DIR.
clear_other_toolchains() {
    local entry
    [ -d "$1" ] || return 0
    for entry in "$1"/* "$1"/.rustc_info.json "$1"/CACHEDIR.TAG; do
        [ -e "$entry" ] || continue
        case "$(basename "$entry")" in
            "$2") ;;
            [0-9]*.[0-9]*.[0-9]* | release | debug | fast | profiling | cargo-timings | *-apple-darwin | *-linux-gnu \
                | *-linux-musl | .rustc_info.json | CACHEDIR.TAG)
                rm -rf "$entry" ;;
        esac
    done
}
