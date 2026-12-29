#!/usr/bin/env bash
# Every test of this repository on this machine. README.md says what each stage runs and needs.
#
#   scripts/test-all/run.sh                 the stages
#   scripts/test-all/run.sh all             all of them, one after the other
#   scripts/test-all/run.sh quick           lint and other : what needs neither Docker nor a server
#   scripts/test-all/run.sh cargo sheets    these stages
#   scripts/test-all/run.sh sheets -- GIT_TESTS COUNT       a stage, with what it is asked for after --
#   scripts/test-all/run.sh cargo -- -p am-core --lib git::
#   scripts/test-all/run.sh live -- postgres-tls writers
#   scripts/test-all/run.sh summary         what the last runs of each step said
#
# A line per step while it runs ; the whole output is in target/test-all/logs/<step>.log. It ends with 1 when a step failed.
set -uo pipefail
source "$(dirname "$0")/env.sh"

SHEETS_REPO="$BE/api-tests"
RESULTS="$WORK/results.tsv"
FAILED=0
BUILT=0

# What a log says of its tests, whatever ran them : cargo, node --test, jest or mocha.
counts_of() {
    local log="$1" plain
    plain="$(sed 's/\x1b\[[0-9;]*m//g' "$log" 2>/dev/null)"
    if grep -q '^test result: ' <<<"$plain"; then
        grep '^test result: ' <<<"$plain" | awk '{ pass += $4; fail += $6; skipped += $8 } END { printf "%d passed, %d failed, %d ignored", pass, fail, skipped }'
    elif grep -qE '^\s+[0-9]+ passing' <<<"$plain"; then
        grep -E '^\s+[0-9]+ (passing|failing|pending)' <<<"$plain" | sed -E 's/^ +//; s/ \(.*//' | tr '\n' ' '
    elif grep -qE '^# pass ' <<<"$plain"; then
        grep -E '^# (pass|fail|skipped) ' <<<"$plain" | sed 's/^# //' | tr '\n' ' '
    elif grep -qE '^Tests: ' <<<"$plain"; then
        grep -E '^Tests: ' <<<"$plain" | tail -1
    elif grep -qE ' : [0-9]+ of [0-9]+ the same, ' <<<"$plain"; then
        grep -E ' : [0-9]+ of [0-9]+ the same, ' <<<"$plain" | sed -E 's/^.* : ([0-9]+) of ([0-9]+) the same, ([0-9]+) different on purpose, ([0-9]+) wrong.*/\1 \2 \3 \4/' \
            | awk '{ same += $1; all += $2; purpose += $3; wrong += $4 } END { printf "%d of %d the same, %d different on purpose, %d wrong", same, all, purpose, wrong }'
    elif grep -qE '━━━ (PASSED|FAILED)' <<<"$plain"; then
        grep -E '━━━ (PASSED|FAILED)' <<<"$plain" | tail -1 | sed 's/━//g; s/^ *//'
    fi
}

# step <name> <command...> : one step, its output in its log, one line of result.
step() {
    local name="$1" started=$SECONDS code took counts state
    shift
    printf '%s  %-30s ' "$(date +%H:%M:%S)" "$name"
    "$@" >"$LOGS/$name.log" 2>&1
    code=$?
    took=$((SECONDS - started))
    counts="$(counts_of "$LOGS/$name.log")"
    if [ "$code" -eq 0 ]; then state=ok; else
        state="FAILED ($code)"
        FAILED=1
    fi
    printf '%-11s %5d s  %s\n' "$state" "$took" "$counts"
    grep -v "^$name	" "$RESULTS" 2>/dev/null >"$RESULTS.new"
    printf '%s\t%s\t%s\t%s\t%s\n' "$name" "$state" "$took" "$(date '+%F %H:%M')" "$counts" >>"$RESULTS.new"
    mv "$RESULTS.new" "$RESULTS"
    [ "$code" -eq 0 ] || failures_of "$name"
    return "$code"
}

# What failed in the log of a step, in a few lines.
failures_of() {
    local log="$LOGS/$1.log"
    sed 's/\x1b\[[0-9;]*m//g' "$log" | grep -E '^test .* FAILED$|^error(\[|:)|^not ok |^\s+[0-9]+\) |✘|^FAIL ' | cut -c1-170 | head -30 | sed 's/^/          /'
    case "$1" in
        sheets*) python3 "$AM_ALL_HERE/sheet-failures.py" "$log" 0 20 | sed 's/^/          /' ;;
    esac
    echo "          the whole of it : $log"
}

at() {
    local folder="$1"
    shift
    (cd "$folder" && "$@")
}

# The packages of a project, the first time.
modules() {
    [ -d "$1/node_modules" ] || at "$1" npm ci
}

docker_room() {
    local free
    free="$(docker run --rm alpine df -k / 2>/dev/null | awk 'NR==2 { print int($4 / 1048576) }')"
    [ -n "$free" ] || {
        echo "Docker does not answer : start it"
        exit 1
    }
    [ "$free" -ge 15 ] || echo "Docker has $free GB free : a run needs about 15 GB, and its disk is the free space of this one"
}

services_up() {
    docker_room
    step services "$AM_ALL_HERE/services.sh" up || exit 1
}

# cargo <what> <arguments...> with the folder of this run, whose place in the arguments comes before the ones of the tests.
cargo_in_target() {
    local what="$1"
    shift
    CARGO_TARGET_DIR="$TARGET" nice -n 5 cargo "$what" "$@"
}

# The server and am_tools alone : what a stage needs which runs no sandbox.
SERVER_BUILT=0
stage_server() {
    [ "$SERVER_BUILT" -eq 1 ] && return 0
    SERVER_BUILT=1
    step build-server cargo_in_target build -p api-maker-be -p am-tools || exit 1
}

# The agents, the server and am_tools of this tree as it is now : the name of a build hashes the sources, and an agent of
# other sources is left out by a server. With nothing changed it finds nothing to do.
stage_build() {
    [ "$BUILT" -eq 1 ] && return 0
    BUILT=1
    step build-core-linux env "AMRS_CORE_OUT=$SANDBOX_CORE" AMRS_CORE_JOBS=6 nice -n 10 "$BE/scripts/dev/sandbox-core.sh" || exit 1
    step build-core-native env CARGO_PROFILE_FAST_CODEGEN_BACKEND=llvm CARGO_PROFILE_FAST_OPT_LEVEL=3 nice -n 10 \
        cargo build --profile fast -p am-napi -p am-ffi --target-dir "$TARGET" || exit 1
    stage_server
}

# The server of this tree : started again when it was built after it started.
server_up() {
    stage_build
    if [ -f "$LOGS/server.pid" ] && [ "$TARGET/debug/api_maker_be" -nt "$LOGS/server.pid" ]; then
        "$AM_ALL_HERE/server.sh" stop
    fi
    "$AM_ALL_HERE/server.sh" start || exit 1
}

stage_services() {
    services_up
}

stage_cargo() {
    services_up
    stage_build
    # Agents built above and the tests of this run : the same sources.
    if [ $# -eq 0 ]; then
        step cargo cargo_in_target test --no-fail-fast --workspace
    else
        step cargo cargo_in_target test --no-fail-fast "$@"
    fi
}

# The engine of the comparison with Supabase (tools/supabase_compat), its project below the folder of this run.
supabase_engine() {
    AM_COMPAT_DIR="$WORK/supabase" AM_COMPAT_ENGINE="$TARGET/debug/api_maker_be" "$BE/tools/supabase_compat/engine.sh" "$1"
}

supabase_answers() {
    AM_COMPAT_DIR="$WORK/supabase" AM_COMPAT_ENGINE="$TARGET/debug/api_maker_be" node "$BE/tools/supabase_compat/run.mjs" --replay --show "$@"
}

# A whole app made for Supabase (tools/supabase_to_api_maker_project), moved by the engine's own import, and its tests : they hold what
# Supabase answered too.
supabase_sample() {
    AM_SAMPLE_DIR="$WORK/sample" "$BE/tools/supabase_to_api_maker_project/scripts/on-api-maker.sh" "$TARGET/debug/api_maker_be"
}

# What Supabase answered, asked of the engine of this tree. Passed whole, it is noted : release.sh asks for that.
stage_supabase() {
    local failed_before="$FAILED" compared
    FAILED=0
    docker_room
    compared="$("$AM_ALL_HERE/supabase-passed.sh" sources)"
    step supabase-gate python3 "$AM_ALL_HERE/test_supabase_passed.py"
    stage_server
    step supabase-lists node "$BE/tools/supabase_compat/surface.mjs"
    if step supabase-engine supabase_engine up; then
        step supabase-answers supabase_answers "$@"
    fi
    # (What the engine said meanwhile goes with its project.)
    cp "$WORK/supabase/engine/api_maker/.run/engine.log" "$LOGS/supabase-engine-said.log" 2>/dev/null
    supabase_engine down >/dev/null 2>&1
    [ $# -eq 0 ] && step supabase-sample supabase_sample
    [ "$FAILED" -eq 0 ] && [ $# -eq 0 ] && step supabase-note "$AM_ALL_HERE/supabase-passed.sh" note "$compared"
    [ "$FAILED" -eq 1 ] || FAILED="$failed_before"
}

# A newer Supabase than the one the comparison is made with : what it is, for whoever keeps the comparison up to date.
supabase_watch() {
    node "$BE/tools/supabase_compat/watch.mjs"
}

# Supabase's own tests of its clients, against the engine of this tree.
supabase_clients() {
    AM_COMPAT_DIR="$WORK/supabase" AM_COMPAT_ENGINE="$TARGET/debug/api_maker_be" node "$BE/tools/supabase_compat/clients.mjs" get &&
        AM_COMPAT_DIR="$WORK/supabase" AM_COMPAT_ENGINE="$TARGET/debug/api_maker_be" node "$BE/tools/supabase_compat/clients.mjs"
}

deny() {
    if [ ! -x "$TOOLS/bin/cargo-deny" ]; then
        # Out of the repository, whose toolchain and flags are for its own crates.
        at "${TMPDIR:-/tmp}" env -u CARGO_PROFILE_DEV_CODEGEN_BACKEND RUSTUP_TOOLCHAIN=stable cargo install cargo-deny --locked --root "$TOOLS" || return 1
    fi
    PATH="$TOOLS/bin:$PATH" cargo deny check bans
}

# 2 : a driver kept in vendor/ has a newer version. The log says which, nothing is wrong.
vendored() {
    "$BE/scripts/dev/vendored-drivers.sh"
    local code=$?
    [ "$code" -eq 2 ] && return 0
    return "$code"
}

stage_lint() {
    cd "$BE" || exit 1
    step fmt cargo fmt --all --check
    step clippy cargo_in_target clippy --workspace --all-targets -- -D warnings
    step deny deny
    step vendored vendored
}

stage_other() {
    modules "$BE/local-client"
    step local-client at "$BE/local-client" npx jest
    step local-client-tsc at "$BE/local-client" npx tsc --noEmit
    step launcher at "$BE" node --test scripts/release/npm/test/api-maker.test.js
    modules "$SHEETS_REPO"
    step sheets-tsc at "$SHEETS_REPO" npx tsc --noEmit -p tsconfig.json
}

# A run of the sheets, its output on its own output. It stays open once mocha said how it went when a grep found nothing,
# so it is closed then.
sheets_step() {
    local grep="$1" plain="$LOGS/sheets-run.$$.log"
    # What ts-node compiled, out of the folder of temporary files : the bodies of the sheets are loaded as their rows run,
    # and a run which loses that folder loses every row of the sheets after it.
    export TS_NODE_CACHE_DIRECTORY="$WORK/ts-node"
    if [ -n "$grep" ]; then
        (cd "$SHEETS_REPO" && AM_TEST_KEEP_GOING=1 npm run test-single -- --grep "$grep") >"$plain" 2>&1 &
    else
        (cd "$SHEETS_REPO" && AM_TEST_KEEP_GOING=1 npm run test-single) >"$plain" 2>&1 &
    fi
    local running=$! waited=0
    while kill -0 "$running" 2>/dev/null; do
        if sed 's/\x1b\[[0-9;]*m//g' "$plain" | grep -qE '^\s+[0-9]+ passing'; then
            waited=$((waited + 1))
            [ "$waited" -gt 30 ] && pkill -f 'test/RunSingle.ts'
        fi
        sleep 1
    done
    wait "$running"
    cat "$plain"
    local said code=0
    said="$(sed 's/\x1b\[[0-9;]*m//g' "$plain")"
    rm -f "${plain:?}"
    grep -qE '^\s+[1-9][0-9]* passing' <<<"$said" || code=1
    grep -qE '^\s+[0-9]+ failing' <<<"$said" && code=1
    return "$code"
}

stage_sheets() {
    modules "$SHEETS_REPO"
    server_up
    if [ $# -eq 0 ]; then
        step sheets sheets_step ""
    else
        local sheet
        for sheet in "$@"; do
            step "sheets-$sheet" sheets_step "^$sheet "
        done
    fi
}

# A PostgreSQL which takes TLS with the self-signed certificate of its image, and every way of connecting to it.
postgres_tls() {
    docker rm -f am_test_all_pg_tls >/dev/null 2>&1
    docker run -d --rm --name am_test_all_pg_tls -e POSTGRES_PASSWORD=scratch -p 127.0.0.1:54418:5432 pgvector/pgvector:pg17 \
        -c ssl=on -c ssl_cert_file=/etc/ssl/certs/ssl-cert-snakeoil.pem -c ssl_key_file=/etc/ssl/private/ssl-cert-snakeoil.key >/dev/null || return 1
    for _ in $(seq 1 60); do
        docker exec am_test_all_pg_tls pg_isready -U postgres >/dev/null 2>&1 && break
        sleep 1
    done
    sleep 2
    local server='postgres:scratch@127.0.0.1:54418/postgres' cases="$WORK/pg-tls-cases.json" said="$WORK/pg-tls-said.log" code
    cat >"$cases" <<JSON
[
    ["require", "postgres://$server?sslmode=require", "select ssl from pg_stat_ssl where pid = pg_backend_pid()"],
    ["no-verify", "postgres://$server?sslmode=no-verify", "select ssl from pg_stat_ssl where pid = pg_backend_pid()"],
    ["disable", "postgres://$server?sslmode=disable", "select ssl from pg_stat_ssl where pid = pg_backend_pid()"],
    ["wrong password", "postgres://postgres:nope@127.0.0.1:54418/postgres?sslmode=no-verify", "select 1"]
]
JSON
    AMRS_PG_TLS_CASES="$cases" cargo_in_target test -p am-core --lib engine::postgres::tests::connections_of_a_file_of_cases -- --ignored --exact --nocapture | tee "$said"
    code=${PIPESTATUS[0]}
    docker rm -f am_test_all_pg_tls >/dev/null 2>&1
    [ "$code" -eq 0 ] || return "$code"
    python3 "$AM_ALL_HERE/pg-tls-check.py" "$said"
}

measures() {
    cargo_in_target test -p am-core --lib -- --ignored --nocapture lean_parity::measured validation::tests::time_of_the_validations || return 1
    cargo_in_target test -p am-jslib --lib -- --ignored --nocapture lean::tests::measured_steps || return 1
    cargo_in_target test -p am-sandbox --test runner -- --ignored --nocapture a_call_of_a_function_takes
}

# The files the server carries, written again : the same bytes, or they were stale.
writers() {
    local before after
    before="$(git -C "$BE" status --short; git -C "$BE" diff | shasum)"
    [ -d "$BE/tools/node_modules" ] || at "$BE/tools" npm install
    export CARGO_TARGET_DIR="$TARGET"
    "$BE/tools/js/compile_types.sh" || return 1
    "$BE/tools/js/copy_editor_types.sh" || return 1
    "$BE/tools/js/bundle_local_client.sh" || return 1
    after="$(git -C "$BE" status --short; git -C "$BE" diff | shasum)"
    [ "$before" = "$after" ] && return 0
    echo "these files were stale, they are written now :"
    diff <(echo "$before") <(echo "$after")
    return 1
}

# A package of a release on this disk, as release.sh left it : nothing is built or published here.
packages() {
    local package unpacked="$WORK/package" code
    package="$(ls -t "$BE"/../____publish_rust/tar/*.tar.gz 2>/dev/null | head -1)"
    [ -n "$package" ] || {
        echo "no package in ____publish_rust/tar : nothing to look at"
        return 0
    }
    echo "the package : $package"
    AM_TEST_PACKAGE="$package" cargo_in_target test -p am-core --lib self_update::tests::a_package_of_a_release_is_unpacked_whole -- --exact --nocapture || return 1
    rm -rf "${unpacked:?}"
    mkdir -p "$unpacked" && tar -xzf "$package" -C "$unpacked" --strip-components=1 || return 1
    AM_TEST_SANDBOX_PACKAGE="$unpacked" cargo_in_target test -p am-sandbox --test sandbox_package
    code=$?
    rm -rf "${unpacked:?}"
    return "$code"
}

native_languages() {
    AM_TEST_NATIVE_LANGUAGES_LIVE=1 AM_TEST_NATIVE_LANGUAGES_LIVE_INSTALL=all \
        AM_TEST_NATIVE_LANGUAGES_FOLDER="${XDG_CACHE_HOME:-$HOME/.cache}/am-test-all/native-languages" \
        cargo_in_target test -p am-core --lib native_languages::live_tests -- --nocapture
}

# What only runs on purpose : releases of the runtimes on the internet, TLS, measures, the files generated, packages.
stage_live() {
    cd "$BE" || exit 1
    services_up
    stage_build
    local name
    for name in ${*:-native-languages postgres-tls measures writers packages supabase-clients supabase-watch}; do
        step "$name" "$(tr - _ <<<"$name")"
    done
}

stage_down() {
    "$AM_ALL_HERE/server.sh" stop
    "$AM_ALL_HERE/services.sh" down
    echo "the server and the services are stopped"
}

stage_summary() {
    [ -f "$RESULTS" ] || {
        echo "nothing ran yet"
        return 0
    }
    awk -F'\t' '{ printf "%-30s %-12s %6s s  %s  %s\n", $1, $2, $3, $4, $5 }' "$RESULTS"
    grep -q 'FAILED' "$RESULTS" && FAILED=1
    return 0
}

usage() {
    sed -n '2,13p' "$AM_ALL_HERE/run.sh" | sed 's/^# \{0,1\}//'
    cat <<'TEXT'

The stages :
  services   the scratch databases and Redis
  build      the agents, the server and am_tools of this tree
  cargo      every test of the Rust workspace, every gate on
  supabase   what Supabase answered (tools/supabase_compat/recorded), asked of the engine of this tree
  lint       cargo fmt, clippy, cargo deny, the drivers of vendor/
  other      local client, launcher, type check of the API sheets
  sheets     the API sheets of api-tests/ against the server of this tree
  live       releases of the runtimes, TLS, measures, writers, packages on disk
  down       stops the server and the services
  summary    what the last run of each step said
TEXT
}

mkdir -p "$WORK"
if [ $# -eq 0 ]; then
    usage
    exit 0
fi
stages=()
while [ $# -gt 0 ] && [ "$1" != "--" ]; do
    case "$1" in
        all) stages+=(cargo supabase lint other sheets live down) ;;
        quick) stages+=(lint other) ;;
        *) stages+=("$1") ;;
    esac
    shift
done
[ "${1:-}" = "--" ] && shift
last=$((${#stages[@]} - 1))
for position in $(seq 0 "$last"); do
    stage="${stages[$position]}"
    if ! declare -F "stage_$stage" >/dev/null; then
        echo "no stage $stage"
        usage
        exit 1
    fi
    echo "── $stage"
    # Cargo finds the workspace, its toolchain and its flags by the folder it is called in : run.sh is called from any.
    cd "$BE" || exit 1
    # What follows -- is for the last stage named.
    if [ "$position" -eq "$last" ]; then
        "stage_$stage" "$@"
    else
        "stage_$stage"
    fi
done
exit "$FAILED"
