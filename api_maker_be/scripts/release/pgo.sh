#!/usr/bin/env bash
# The profiles of the runs of the Linux servers, of their agent libraries and of their libraries of the engine
# (profile-guided optimization), which a release builds them with. Every release makes them : scripts/release/build.sh
# runs this for linux-x64 and linux-arm64 before it compiles them (not with release.sh --no-pgo). By hand :
#
#   scripts/release/pgo.sh [--platforms=linux-x64,linux-arm64] [--for=server,agents,engine] [--seconds=4]
#                          [--sources=<folder>]
#
# Measured on a Mac (the requests of tools/bench) : the server takes 10 to 18 % fewer cycles of the processor for each
# request (2026-11-07), routes it was not trained on included, and is 10 % smaller than the build of `release` ; the
# runner of a custom API, with its agent library, 5 to 14 % fewer instructions (2026-11-09). What ran is laid out
# together, what never ran is compiled for its size. macOS and Windows have none : they are no servers of production.
#
# For each platform it builds the server so that it counts what runs (the cargo profile `release` : with the profile of
# its runs a server is built with every crate at opt-level 3, what never ran is compiled for its size all the same),
# starts it on scratch databases, puts the load of tools/bench/pgo_train.mjs on it and stops it, on the store of API
# Maker's own data : SQLite inside API Maker (the crates am-internal-db, am-docdb, rusqlite). A last run serves a project
# of Supabase (its REST, Auth, Storage and Realtime over the network : tools/bench/pgo_train_engine.mjs with PGO_URL) :
# those paths were up to 1.3 times slower with a profile which never saw them than with none (17 Dec 2026). What the runs
# counted is merged into <triple>.profdata, in
# <rust>/pgo of linux-<arch> of the release cache (scripts/release/cache.sh : ../____release_cache, /target/<arch> in the
# builder), where compile_linux.sh looks for it.
#
# The agent libraries go the same way into <triple>.agents.profdata (--for=agents) : the core, libam_agent.so, and the
# door of Node.js, Bun and Deno to it, which the runners of the sandboxes and of the machine of the server load.
# Built so that they count what runs, they are loaded by the runners of the machine of the server (runOnNativeProcess,
# AM_NATIVE_CORE names them) : tools/bench/pgo_train_agents.mjs makes custom APIs of Node.js which run there,
# whose agents answer what the code asks of `g.sys` themselves, and puts its load on them. The agent of a sandbox runs the
# same code, and a runner of the machine needs no Docker : linux-x64 trains in the amd64 of Docker too, where the
# sandboxes of a Mac would be arm64. A runner is never told to end, it is killed (SIGKILL), and a library which counts
# writes what it counted when its process ends : so they count straight into their file (the continuous mode of LLVM,
# `%c`, with `-runtime-counter-relocation`). That mode keeps the counts of the branches and no values (the targets of
# the calls through a pointer, the sizes of the copies) : the libraries are built with `-disable-vp` when they count, and
# when they are built with what they counted.
#
# The library of the engine goes the same way into <triple>.engine.profdata (--for=engine) : the whole engine as a
# library of an app (libam_engine.so, with am_engine.node, its addon of Node-API), which the clients of every language
# load into the app's own process. Built so that it counts what runs, next to am_tools as a release delivers it, it is
# loaded by Node.js as the client of JavaScript loads it (clients/js/src/library.js) on a project of Supabase, whose
# PostgreSQL is the image the engine runs a project's database with (SUPABASE_POSTGRES_IMAGE of crates/am-supabase),
# with the Supabase baseline and the tables of tools/bench/pgo_train_engine.sql, beside a Redis :
# tools/bench/pgo_train_engine.mjs asks it what an app asks (the REST of its tables, Auth, Storage, Realtime, g.sys),
# through the library, never the network. The app ends, the library writes what it counted : the whole program, its
# values too, as the server's.
#
# The sources : with --sources, that folder as it is (build.sh names the copy the release compiles, so the profiles fit
# it) ; else a copy of the working tree as a release makes it (work/pgo/src of the release cache). Each profile keeps the print of
# the sources it was made of (<profile>.sources) : the same sources again (a release run again, or of another number, a
# sequential release resumed) find their profiles made and are not trained again. A function which changed since a profile was made has no
# profile and is built as usual.
#
# A profile is made for one target : it can not be made for a platform on another (the names of the functions carry the
# target), so linux-x64 runs in the amd64 of Docker (`docker run --platform linux/amd64` has to work : on a Mac the
# emulation of OrbStack). The servers run in node:22-bookworm of that processor (Node.js for the runners),
# which a pull of another processor than this machine's would take the name of : it is kept as
# api-maker-release-pgo-trainer:<processor>, and the name gets back what it named. A platform which fails keeps the profiles it had,
# the others go on, and the script ends with 1.
#
#   AM_RELEASE_MEMORY (16g)  the memory of the container which compiles. The thin LTO of the linux-arm64 server which
#                            counts held 8.0 GB (6 min 19 s on 4 processors, 2 Dec 2026). Its fat LTO
#                            (AM_RELEASE_PGO_LTO=fat) held 16.3 GB, all of a 16g container (7 min 52 s) : more than the
#                            one of a release, and more than the 9.4 GB a machine of Docker of 16 GB had left beside its
#                            databases (killed by the system of that machine, not by this limit). Stop what runs in
#                            Docker, or give it more memory, for that one. linux-x64 fits either way.
#   AM_RELEASE_JOBS (6)      how many crates are compiled at a time
#   AM_RELEASE_PGO_LTO (thin) the LTO of the server and of the library of the engine which count, the one
#                            compile_linux.sh links them with in the release (fat : as before 2 Dec 2026)
#   AM_PGO_DATASET           the rows of the benchmark (default : tools/bench/benchmark_dataset.json)
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
# The release cache (its target folders, the packages of crates.io, the builder) : outside Docker.
source "$root/scripts/release/cache.sh"
platforms="linux-x64,linux-arm64"
seconds=4
only=""
what="server,agents,engine"
sources_given=""
stamp=""
for argument in "$@"; do
    case "$argument" in
        --platforms=*) platforms="${argument#*=}" ;;
        --for=*) what="${argument#*=}" ;;
        --seconds=*) seconds="${argument#*=}" ;;
        --sources=*) sources_given="${argument#*=}" ;;
        # Inside : one platform and one profile, with the print of the sources (see the end of this file).
        --only=*) only="${argument#*=}" ;;
        --stamp=*) stamp="${argument#*=}" ;;
        -h | --help) sed -n '2,/^set -euo pipefail$/{/^set -euo pipefail$/!p;}' "$0"; exit 0 ;;
        *) echo "unknown argument : $argument (see --help)" >&2; exit 2 ;;
    esac
done
for one in ${what//,/ }; do
    case "$one" in
        server | agents | engine) ;;
        *) echo "--for=$what : server, agents, engine, or several of them (server,agents,engine)" >&2; exit 2 ;;
    esac
done
for platform in ${platforms//,/ } $only; do
    case "$platform" in
        linux-x64 | linux-arm64) ;;
        *) echo "no profile for $platform : linux-x64 or linux-arm64 (macOS and Windows are built without one)" >&2; exit 2 ;;
    esac
done

work="$release_cache/work/pgo"
if [ -n "$sources_given" ]; then
    copy="$(cd "$sources_given" && pwd)"
else
    copy="$work/src"
fi
jobs="${AM_RELEASE_JOBS:-6}"
memory="${AM_RELEASE_MEMORY:-16g}"
pgo_lto="${AM_RELEASE_PGO_LTO:-thin}"
case "$pgo_lto" in thin | fat) ;; *) echo "AM_RELEASE_PGO_LTO : thin or fat, not $pgo_lto" >&2; exit 2 ;; esac
port=48289
network=am-pgo
mongo=am_pgo_mongo redis_internal=am_pgo_redis_internal redis_external=am_pgo_redis_external mysql=am_pgo_mysql server=am_pgo_server
mongo_port=27159 redis_internal_port=6559 redis_external_port=6560 mysql_port=33459
# The database of the project the library of the engine is trained on.
postgres=am_pgo_postgres
# What the server is started with : only this run knows them.
secret_communication=pgoTrainingCommunication1234567 secret_jwt=pgoTrainingJWT12345678901234567 secret_database=pgoTrainingDatabase1234567890123
token=pgo_training_access_token
# The folder of the container of the server the libraries which count write into : the same for every run, since cargo
# does not see what lto_places.pl adds (a library built for another folder would look fresh to it).
counts=/pgo-agents
# What the libraries are built with when they count (see above) : the counts go straight into their file, no values ;
# the code finds its counts in the file mapped wherever the system put it.
agents_flags="-Cprofile-generate=$counts/%c -Cllvm-args=-runtime-counter-relocation -Cllvm-args=-disable-vp"

say() { printf '\n── %s\n' "$*"; }

# flags_folder <flags> : the end of the name of the target folder of a build with those flags (what lto_places.pl adds is
# invisible to cargo : other flags, another folder, or cargo would take the files of the old ones as fresh).
flags_folder() {
    printf '%s' "$1" | shasum -a 256 | cut -c1-12
}

# The sources as a release builds them (snapshot.py), at the number of Cargo.toml.
sources() {
    local number toolchain
    number="$(release_number)" && toolchain="$(rust_toolchain)" || return 1
    mkdir -p "$work"
    python3 "$root/scripts/release/snapshot.py" "$root" "$copy" --release="$number" --toolchain="$toolchain" >/dev/null
}

# sources_print <folder> : one SHA-256 of the paths and the bytes of every file of the sources, as release.sh prints its
# copy (what cargo compiled from them, a target folder at their top, is no source : the work folder of this script is
# there when the sources are the copy of a release). Without the number of the release : it is data of the programs
# (number.pl, crate am-build), in none of their functions, so the profiles of these sources fit any number.
sources_print() {
    python3 - "$1" <<'PYTHON'
import hashlib
import os
import sys

top = sys.argv[1]
number = os.path.join(top, "crates", "am-build", "src", "release-number.txt")
digest = hashlib.sha256()
for folder, folders, files in os.walk(top):
    folders[:] = sorted(entry for entry in folders if not (folder == top and entry == "target") and entry != "__pycache__")
    for name in sorted(files):
        path = os.path.join(folder, name)
        if name == ".DS_Store" or path == number:
            continue
        digest.update(os.path.relpath(path, top).encode("utf-8", "surrogateescape") + b"\0")
        if os.path.islink(path):
            digest.update(os.readlink(path).encode("utf-8", "surrogateescape"))
        else:
            with open(path, "rb") as file:
                digest.update(hashlib.sha256(file.read()).digest())
print(digest.hexdigest())
PYTHON
}

# tools_folder : a tools/ whose scripts of the trainings (tools/bench) find their packages : the one of this tree when it
# has them installed, else a copy of its scripts in the work folder, where its packages are installed (once for each
# package-lock.json) : the copy of the sources a release builds has none, and it is not to change (release.sh checks the
# copy it resumes). Said on its standard output.
tools_folder() {
    local tools="$work/tools"
    if [ -d "$root/tools/node_modules" ]; then
        echo "$root/tools"
        return 0
    fi
    # (Each step says when it fails : `set -e` does not reach into a command substitution everywhere.)
    mkdir -p "$tools/bench" || return 1
    cp "$root/tools/package.json" "$root/tools/package-lock.json" "$tools/" || return 1
    cp "$root"/tools/bench/*.mjs "$tools/bench/" || return 1
    if ! cmp -s "$tools/package-lock.json" "$tools/node_modules/.installed-from" 2>/dev/null; then
        (cd "$tools" && npm ci --no-audit --no-fund) >&2 || { echo "the packages of tools/ could not be installed in $tools" >&2; return 1; }
        cp "$tools/package-lock.json" "$tools/node_modules/.installed-from" || return 1
    fi
    echo "$tools"
}

services_up() {
    services_down
    docker network create "$network" >/dev/null
    [ "${1:-}" != engine ] || { engine_services_up; return; }
    docker run -d --rm --name "$mongo" --network "$network" -p "127.0.0.1:$mongo_port:27017" mongo:8.0 --replSet rs0 --bind_ip_all >/dev/null
    docker run -d --rm --name "$redis_internal" --network "$network" -p "127.0.0.1:$redis_internal_port:6379" redis:7.0.9-alpine >/dev/null
    docker run -d --rm --name "$redis_external" --network "$network" -p "127.0.0.1:$redis_external_port:6379" redis:7.0.9-alpine >/dev/null
    docker run -d --rm --name "$mysql" --network "$network" -e MYSQL_ROOT_PASSWORD=training -p "127.0.0.1:$mysql_port:3306" mysql:8.4 >/dev/null
    local tries
    for tries in $(seq 1 60); do
        docker exec "$mongo" mongosh --quiet --eval "rs.initiate({_id:'rs0',members:[{_id:0,host:'127.0.0.1:27017'}]})" >/dev/null 2>&1 && break
        sleep 1
    done
    for tries in $(seq 1 120); do
        docker exec "$mysql" mysqladmin -uroot -ptraining ping >/dev/null 2>&1 && return 0
        sleep 1
    done
    echo "MySQL does not answer" >&2
    return 1
}

# engine_services_up : the databases of the project of Supabase the library of the engine is trained on : PostgreSQL
# of the image the engine runs a project's database with, made as the engine makes it (the Supabase baseline when the
# image did not make auth.identities, as crates/am-core/src/supabase/machine.rs does), with the tables of the training,
# and a Redis.
engine_services_up() {
    local image tries made
    image="$(sed -n 's/^pub const SUPABASE_POSTGRES_IMAGE: &str = "\(.*\)";$/\1/p' "$copy/crates/am-supabase/src/config.rs")"
    [ -n "$image" ] || { echo "no SUPABASE_POSTGRES_IMAGE in $copy/crates/am-supabase/src/config.rs" >&2; return 1; }
    docker run -d --rm --name "$redis_internal" --network "$network" redis:7.0.9-alpine >/dev/null
    docker run -d --rm --name "$postgres" --network "$network" -e POSTGRES_PASSWORD=postgres "$image" >/dev/null
    # The image runs its own scripts first, on a server which listens on no TCP port : it is ready once it does.
    for tries in $(seq 1 120); do
        docker exec "$postgres" pg_isready -U postgres -h 127.0.0.1 -q >/dev/null 2>&1 && break
        sleep 1
    done
    docker exec "$postgres" pg_isready -U postgres -h 127.0.0.1 -q || { echo "PostgreSQL ($image) does not answer" >&2; return 1; }
    made="$(docker exec "$postgres" psql -U supabase_admin -d postgres -At -c "SELECT to_regclass('auth.identities') IS NULL")" || return 1
    if [ "$made" = t ]; then
        docker exec -i -e PGOPTIONS='-c client_min_messages=warning' "$postgres" psql -U supabase_admin -d postgres \
            -v ON_ERROR_STOP=1 -q <"$copy/crates/am-core/src/supabase/machine/supabase_baseline.sql" >/dev/null || return 1
    fi
    docker exec -i -e PGOPTIONS='-c client_min_messages=warning' "$postgres" psql -U postgres -d postgres \
        -v ON_ERROR_STOP=1 -q <"$copy/tools/bench/pgo_train_engine.sql" >/dev/null
}

# The server runs in a container : removed with it, it takes its runners along.
services_down() {
    docker rm -f "$server" "$mongo" "$redis_internal" "$redis_external" "$mysql" "$postgres" >/dev/null 2>&1 || true
    docker network rm "$network" >/dev/null 2>&1 || true
}

# trainer_image <processor of Docker : amd64, arm64> : the image the servers of the trainings run in, for that processor,
# which it then says. node:22-bookworm has Node.js for the runners of the agents ; a pull of it for another
# processor takes its name from the image of this machine, so it is kept under a name of its own, and the name gets back
# what it named before (nothing, when it named nothing). Nothing when Docker does not run it.
trainer_image() {
    local machine=$1 base=node:22-bookworm image="api-maker-release-pgo-trainer:$1" before
    # The name it had before 22 Dec 2026.
    if ! docker image inspect "$image" >/dev/null 2>&1 && docker tag "am-pgo-trainer:$machine" "$image" 2>/dev/null; then
        docker rmi "am-pgo-trainer:$machine" >/dev/null 2>&1 || true
    fi
    if ! docker image inspect "$image" >/dev/null 2>&1; then
        before="$(docker image inspect "$base" --format '{{.Id}}' 2>/dev/null || true)"
        docker pull -q --platform "linux/$machine" "$base" >/dev/null || return 1
        docker tag "$base" "$image"
        if [ -n "$before" ]; then
            docker tag "$before" "$base"
        else
            docker rmi "$base" >/dev/null
        fi
    fi
    docker run --rm --platform "linux/$machine" "$image" sh -c 'node --version' >/dev/null || return 1
    echo "$image"
}

# write_env <folder> <store : sqlite> <MongoDB> <one Redis host> <its port> <the other Redis host> <its port> :
# the settings of the server. API Maker keeps its own data and its logs in SQLite inside API Maker as every installation
# does (scripts/release/npm/bin/api-maker.js), in files of the container of the server : on a disk of Linux, not in a
# folder Docker shares from a Mac, and gone with the container.
write_env() {
    local data logs
    case "$2" in
        sqlite) data='am__dataStore="sqlite:/pgo-store/api_maker.db"' logs='am__logs__dataStore="sqlite:/pgo-store/api_maker_logs.db"' ;;
        *) echo "unknown store : $2 (sqlite)" >&2; return 2 ;;
    esac
    mkdir -p "$1"
    cat >"$1/.env" <<EOF
NODE_ENV=production
BE_HOST_PORT="http://127.0.0.1:$port"
BE_WS_HOST_PORT="ws://127.0.0.1:$port"
am__serverName=pgo_training
am__port=$port
$data
$logs
am__passCommunication=$secret_communication
am__passJWT=$secret_jwt
am__passDBEncryptDecrypt=$secret_database
am__redisInternal='{"nodes": [{port:$5, host:"$4", pass: ""}]}'
am__redisExternal='{"nodes": [{port:$7, host:"$6", pass: ""}], redisValueExpireInSeconds: 7200, maxCharsResToCache: 1000000}'
EOF
}

# train <how the server reaches MongoDB> <how it reaches MySQL> <server|agents> : the accounts of the benchmark and the
# load, on the server of $port : tools/bench/pgo_train.mjs for the server, pgo_train_agents.mjs for the agent libraries.
train() {
    local answered tries script=pgo_train.mjs tools dataset
    [ "$3" = server ] || script=pgo_train_agents.mjs
    tools="$(tools_folder)"
    dataset="${AM_PGO_DATASET:-$root/tools/bench/benchmark_dataset.json}"
    for tries in $(seq 1 120); do
        answered="$(curl -s -m 2 "http://127.0.0.1:$port/ping" || true)"
        [ -z "$answered" ] || break
        sleep 1
    done
    [ -n "$answered" ] || { echo "the server does not answer on $port" >&2; return 1; }
    # The first time it runs it sets its databases up : the admin routes answer once that is done.
    sleep 15
    (
        export AMRS_RUN_DIR="$work/bench" BENCH_ADMIN_URL="http://127.0.0.1:$port" BENCH_ACCESS_TOKEN="$token" \
            BENCH_PASS_COMMUNICATION="$secret_communication" BENCH_NO_SANDBOX=1 \
            BENCH_MONGODB="mongodb://127.0.0.1:$mongo_port/admin?replicaSet=rs0&directConnection=true" \
            BENCH_MYSQL="mysql://root:training@127.0.0.1:$mysql_port" BENCH_MONGODB_SERVER="$1" BENCH_MYSQL_SERVER="$2" \
            PGO_SECONDS="$seconds"
        mkdir -p "$AMRS_RUN_DIR"
        node "$tools/bench/setup.mjs" "$dataset"
        node "$tools/bench/$script" "http://127.0.0.1:$port"
    )
}

# counted <folder> <log of the server> : whether the libraries wrote what they counted there : a file per library, the
# core and the doors whose runtimes ran (a door alone : its runners did not load the core).
counted() {
    local files
    files="$(find "$1" -maxdepth 1 -name '*.profraw' | wc -l | tr -d ' ')"
    [ "$files" -ge 2 ] && return 0
    echo "the agent libraries wrote $files files of counts, not the core's and a door's : did the runners load them ? (the log of the server : $2)" >&2
    return 1
}

# write_project <folder> : the project of Supabase the library of the engine and the server are trained on, in
# <folder>/api_maker : its database and its Redis (engine_services_up), and the instance of its database for g.sys, as
# `api-maker init` writes it (importer::instance_yaml). The server listens on its ports ; the engine of an app on none.
write_project() {
    local project="$1/api_maker"
    mkdir -p "$project/src/instances/supabase"
    cat >"$project/config.toml" <<EOF
# The project of the training of the library of the engine (scripts/release/pgo.sh, tools/bench/pgo_train_engine.mjs).
[project]
name = "pgotraining"

[api]
port = 54321
panel_port = 54323

[db]
url = "postgresql://postgres:postgres@$postgres:5432/postgres"

[redis]
url = "redis://$redis_internal:6379"
EOF
    cat >"$project/src/instances/supabase/supabase.yaml" <<'EOF'
name: supabase
type: POSTGRE_SQL_DB
connectionString: SUPABASE_DB_URL
connectionStringSandbox: SUPABASE_DB_URL
maxPoolConnections: 10
rowLevelSecurity:
  enabled: true
  claimsFrom: authSupabase
active: true
EOF
}

# project_server <processor of Docker> <image> <folder of the run> <store.try> : the server which counts, serving the
# project of write_project (`project dev` stays in the foreground, so `docker stop` ends it as it ends the server of an
# installation), and the load of pgo_train_engine.mjs on it, from a container which shares its network.
project_server() {
    local machine=$1 image=$2 run=$3 try=$4 tries status=""
    docker run -d --rm --platform "linux/$machine" --name "$server" --network "$network" \
        -v "$run/bin:/app:ro" -v "$run/project.$try:/work" -v "$run/profiles.$try:/pgo-data" \
        "$image" /app/api_maker_be project dev --dir=/work/api_maker >/dev/null || return 1
    # The keys of the project, once it has them. (What this second process counts is no part of the profile.)
    for tries in $(seq 1 120); do
        status="$(docker exec -e LLVM_PROFILE_FILE=/tmp/status.profraw "$server" /app/api_maker_be project supabase status -o env \
            --dir=/work/api_maker 2>/dev/null || true)"
        case "$status" in *SERVICE_ROLE_KEY=*) break ;; esac
        sleep 1
    done
    project_key() { printf '%s\n' "$status" | sed -n "s/^$1=\"\{0,1\}\([^\"]*\)\"\{0,1\}\$/\1/p" | head -1; }
    [ -n "$(project_key SERVICE_ROLE_KEY)" ] || { echo "the server of the project says no keys" >&2; return 1; }
    docker run --rm --init --platform "linux/$machine" --network "container:$server" -v "$copy/tools/bench:/bench:ro" \
        -e PGO_URL=http://127.0.0.1:54321 -e PGO_SECONDS="$seconds" \
        -e PGO_SERVICE_KEY="$(project_key SERVICE_ROLE_KEY)" -e PGO_ANON_KEY="$(project_key ANON_KEY)" \
        "$image" node /bench/pgo_train_engine.mjs
}

# linux <arch> <server|agents|engine> : the build in the builder of the releases, its runs in a container of that
# processor.
linux() {
    local arch=$1 what=$2 triple machine rust_version image trainer toolchain volume run built libs registry release
    local runs=() mounted=() profile made files
    case "$arch" in
        x64) triple=x86_64-unknown-linux-gnu machine=amd64 ;;
        arm64) triple=aarch64-unknown-linux-gnu machine=arm64 ;;
        *) echo "unknown architecture : $arch" >&2; return 2 ;;
    esac
    rust_version="$(rust_version)" || return 1
    image="$(builder_name "$copy/scripts/release")"
    builder_image "$image" "$copy/scripts/release" || return 1
    # The target folder of this processor and the packages of crates.io, in the release cache (cache.sh), where
    # compile_linux.sh finds the profiles.
    volume="$(cache_folder "linux-$arch")" || return 1
    registry="$(cache_folder cargo-registry)" || return 1
    # The number of the release the copy is made for : its crates have a placeholder, what is trained says the number as
    # what is delivered does.
    release="$(root="$copy" && release_number)"
    local number="perl /src/scripts/release/number.pl $release"
    toolchain="$rust_version"
    case "$what" in
        server) profile="$triple.profdata" ;;
        agents) profile="$triple.agents.profdata" ;;
        engine) profile="$triple.engine.profdata" ;;
    esac
    # Made of these sources already (a release run again, or resumed) : as it is.
    if [ -n "$stamp" ]; then
        made="$(docker run --rm -v "$volume:/target/$arch" "$image" sh -c \
            "test -f /target/$arch/$toolchain/pgo/$profile && cat /target/$arch/$toolchain/pgo/$profile.sources" 2>/dev/null || true)"
        if [ "$made" = "$stamp" ]; then
            say "linux-$arch : $profile is the profile of these sources already : not made again"
            return 0
        fi
    fi
    trainer="$(trainer_image "$machine")" || {
        echo "Docker does not run linux/$machine here : no profile for linux-$arch" >&2
        return 1
    }
    run="$work/run/linux-$arch"
    [ "$what" = server ] || run="$run-$what"
    # Docker on a Mac (OrbStack) still sees, for minutes, what was deleted from a folder it was given : a folder made
    # again at the same place would hand the containers the files of the run before (what was counted then). So each run
    # has a folder of its own, and the ones before go.
    rm -rf "$run" "$run".*
    run="$run.$(date +%Y%m%d-%H%M%S)"
    mkdir -p "$run/bin" "$run/libs" "$run/engine"
    # am_tools, next to what counts as a release delivers it : the compilers the engine starts (the code of the default
    # secret of an account, among others) are no part of what is trained.
    local tools="AM_RELEASE_RUSTC_FLAGS= cargo build --locked --profile dist --target $triple --target-dir /target/$arch/$toolchain/tools -p am-tools --bin am_tools"
    # What counts is linked by lld on arm64, the rust-lld of the toolchain (through its gcc-ld, which gcc runs for
    # -fuse-ld=lld) : a call of arm64 reaches ±128 MB (134.2 MB), and what counts holds about as much code, 133.8 MB for
    # the server of 17 Dec 2026 (124 MB in 4.7.0), 152 MB for the library of the engine. Past that GNU ld refuses the
    # calls of the code to the runtime of the counts ("relocation truncated to fit: R_AARCH64_CALL26 against symbol
    # __llvm_profile_instrument_target", the library of the engine, 17 Dec 2026) ; lld puts a thunk between them. A call
    # of x86-64 reaches ±2 GB : GNU ld links
    # both there, as it links every program of the release. What is counted does not depend on the linker, and what the
    # release builds with the profile, without the counters, is linked by GNU ld everywhere.
    local gcc_ld='gcc_ld="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n "s/^host: //p")/bin/gcc-ld"'
    local counting="-Cprofile-generate=/pgo-data"
    [ "$arch" != arm64 ] || counting="$counting -Clink-arg=-fuse-ld=lld -Clink-arg=-B\$gcc_ld"
    if [ "$what" = engine ]; then
        # The library of the engine which counts, with its addon, linked by the LTO the library of the release gets
        # (AM_RELEASE_PGO_LTO, compile_linux.sh), as the server below.
        built="$gcc_ld \
            && AM_RELEASE_LTO=$pgo_lto AM_RELEASE_RUSTC_FLAGS=\"$counting\" \
                cargo build --locked --profile release --target $triple --target-dir /target/$arch/$toolchain/pgo-engine -p am-engine -p am-engine-napi \
            && $tools \
            && cp /target/$arch/$toolchain/pgo-engine/$triple/release/libam_engine.so /engine-out/libam_engine.so \
            && cp /target/$arch/$toolchain/pgo-engine/$triple/release/libam_engine_napi.so /engine-out/am_engine.node \
            && cp /target/$arch/$toolchain/tools/$triple/dist/am_tools /engine-out/ \
            && $number /engine-out/libam_engine.so /engine-out/am_tools"
        say "linux-$arch : the library of the engine which counts what it runs"
    else
        # The server which counts (the one of the agents too : any server of these sources would do, this one is built),
        # linked by the LTO the server of the release gets (AM_RELEASE_PGO_LTO, compile_linux.sh). What it counts is the
        # same either way : each crate is given its counters when it is compiled, before any LTO (cargo compiles them
        # alike for both), so the program of the other LTO, which cargo takes for fresh in the same folder, counts the same.
        built="$gcc_ld \
            && AM_RELEASE_LTO=$pgo_lto AM_RELEASE_RUSTC_FLAGS=\"$counting\" \
                cargo build --locked --profile release --target $triple --target-dir /target/$arch/$toolchain/pgo-server -p api-maker-be --bin api_maker_be \
            && $tools \
            && cp /target/$arch/$toolchain/pgo-server/$triple/release/api_maker_be /target/$arch/$toolchain/tools/$triple/dist/am_tools /bin-out/ \
            && $number /bin-out/api_maker_be /bin-out/am_tools"
    fi
    if [ "$what" = agents ]; then
        # In a folder of their flags ; the builds of other flags never serve again.
        libs="/target/$arch/$toolchain/pgo-libs-$(flags_folder "$agents_flags")"
        built="$built && for old in /target/$arch/$toolchain/pgo-libs*; do [ \"\$old\" = $libs ] || rm -rf \"\$old\"; done \
            && AM_RELEASE_RUSTC_FLAGS='$agents_flags' cargo build --locked --profile release --target $triple \
                --target-dir $libs -p am-napi -p am-ffi \
            && cp $libs/$triple/release/libam_napi.so $libs/$triple/release/libam_ffi.so /libs-out/ && $number /libs-out/libam_ffi.so"
        say "linux-$arch : the server and the agent libraries which count what they run"
    elif [ "$what" = server ]; then
        say "linux-$arch : the server which counts what it runs"
    fi
    sources_for_docker "$copy" | docker run -i --rm --init --memory="$memory" \
        -e CARGO_BUILD_JOBS="$jobs" \
        -e RUSTC_WRAPPER=/src/scripts/release/lto_places.pl -e AM_RELEASE_RUSTC_FLAGS=-Cprofile-generate=/pgo-data \
        -w /src -v "$registry:/usr/local/cargo/registry" -v "$volume:/target/$arch" \
        -v "$run/bin:/bin-out" -v "$run/libs:/libs-out" -v "$run/engine:/engine-out" "$image" bash -c "tar -xf - -C /src && $built"
    # A training which fails is made once more, on a server and databases started afresh : under the emulation of amd64
    # (linux-x64 on a Mac) the custom APIs of a run now and then answered no request well (2026-11-22, 0 good of 66631 ;
    # the same sources passed when trained again). Each try counts into folders of its own : what a failed try counted is
    # no profile, and a folder made again at the same place would hand the containers its files (see above).
    # The server and the agent libraries are trained on the store of API Maker's own data, on databases started afresh.
    # The library of the engine on its project of Supabase, whose own data is SQLite inside it, and the server on it too.
    local stores=(sqlite) store try trained
    [ "$what" != server ] || stores=(sqlite supabase)
    [ "$what" != engine ] || stores=(project)
    for store in "${stores[@]}"; do
        trained=""
        for try in 1 2; do
            say "linux-$arch : its runs on $store (try $try)"
            mkdir -p "$run/profiles.$store.$try" "$run/agents.$store.$try"
            if [ "$what" = engine ]; then
                # The app : Node.js with the library which counts, on the project of the training. What it counts goes to
                # /pgo-data when the app ends ; what the engine logs, to .run/app.log of the project.
                if services_up engine && write_project "$run/project.$try" && docker run --rm --init --platform "linux/$machine" \
                    --name "$server" --network "$network" -v "$run/engine:/engine:ro" -v "$copy/clients/js/src:/client:ro" \
                    -v "$copy/tools/bench:/bench:ro" -v "$run/project.$try:/work" -v "$run/profiles.$store.$try:/pgo-data" \
                    -e AM_ENGINE_LIBRARY=/engine/libam_engine.so -e AM_ENGINE_ADDON=/engine/am_engine.node \
                    -e PGO_CLIENT=/client/library.js -e PGO_SECONDS="$seconds" \
                    "$trainer" node /bench/pgo_train_engine.mjs /work/api_maker; then
                    trained=yes
                    break
                fi
                echo "linux-$arch : the training of the library of the engine failed (try $try) ; the log of the engine : $run/project.$try/api_maker/.run/app.log" >&2
                continue
            fi
            if [ "$store" = supabase ]; then
                if services_up engine && write_project "$run/project.$store.$try" && project_server "$machine" "$trainer" "$run" "$store.$try"; then
                    trained=yes
                    break
                fi
                docker logs "$server" >"$run/server.$store.$try.log" 2>&1 || true
                echo "linux-$arch : the training on a project of Supabase failed (try $try) ; the log of the server : $run/server.$store.$try.log" >&2
                docker stop -t 60 "$server" >/dev/null 2>&1 || true
                continue
            fi
            services_up
            write_env "$run/root.$store.$try" "$store" "$mongo:27017" "$redis_internal" 6379 "$redis_external" 6379
            # What the server counts goes to /pgo-data : for the agents that is no profile of anything, the folder of the
            # run keeps it. Their runners load the libraries which count, from /agents, and those count into $counts.
            runs=()
            [ "$what" = server ] || runs=(-v "$run/libs:/agents:ro" -e AM_NATIVE_CORE=/agents -v "$run/agents.$store.$try:$counts")
            docker run -d --rm --platform "linux/$machine" --name "$server" --network "$network" -p "127.0.0.1:$port:$port" \
                -v "$run/bin:/app:ro" -v "$run/root.$store.$try:/work" -v "$run/profiles.$store.$try:/pgo-data" ${runs[@]+"${runs[@]}"} \
                -e uniqueServerId=PGO -e uniqueProcessId=PGO -e am__sandbox__imageName__sandboxNode=am/sandbox-pgo-node \
                "$trainer" /app/api_maker_be --appRoot=/work "--am__port=$port" "--am__BE_HOST_PORT=http://127.0.0.1:$port" "--ACCESS_TOKEN=$token" >/dev/null
            # A training which fails keeps the log of the server too : what it answered is said there.
            if train "mongodb://$mongo:27017/admin?replicaSet=rs0&directConnection=true" "mysql://root:training@$mysql:3306" "$what"; then
                trained=yes
                break
            fi
            docker logs "$server" >"$run/server.$store.$try.log" 2>&1 || true
            echo "linux-$arch : the training on $store failed (try $try) ; the log of the server : $run/server.$store.$try.log" >&2
            docker stop -t 60 "$server" >/dev/null 2>&1 || true
        done
        [ -n "$trained" ] || return 1
        if [ "$what" = engine ]; then
            # The library and its addon, each in a file of its own.
            files="$(find "$run/profiles.$store.$try" -maxdepth 1 -name '*.profraw' | wc -l | tr -d ' ')"
            if [ "$files" -lt 2 ]; then
                echo "the library of the engine and its addon wrote $files files of counts, not one each : did the app end as it should ? (the log of the engine : $run/project.$try/api_maker/.run/app.log)" >&2
                return 1
            fi
            mounted+=(-v "$run/profiles.$store.$try:/counted/$store:ro")
            continue
        fi
        docker logs "$server" >"$run/server.$store.log" 2>&1 || true
        # It writes what it counted when it ends ; its runners are killed with it, theirs is written already.
        docker stop -t 60 "$server" >/dev/null
        # The folders of the try which passed are the ones the profile is made of.
        if [ "$what" = server ]; then
            [ -n "$(find "$run/profiles.$store.$try" -maxdepth 1 -name '*.profraw' -size +0)" ] || {
                echo "the server wrote no counts of its run on $store : did it end as it should ? (its log : $run/server.$store.log)" >&2
                return 1
            }
            mounted+=(-v "$run/profiles.$store.$try:/counted/$store:ro")
        else
            counted "$run/agents.$store.$try" "$run/server.$store.log"
            mounted+=(-v "$run/agents.$store.$try:/counted/$store:ro")
        fi
    done
    case "$what" in
        server) say "linux-$arch : its profile, of its runs on ${stores[*]}" ;;
        agents) say "linux-$arch : the profile of the agent libraries" ;;
        engine) say "linux-$arch : the profile of the library of the engine" ;;
    esac
    # Merged where the release reads it, with the print of the sources it was made of : the counts of the runs are added
    # up as they are (each kind of work ran as long as the others).
    docker run --rm "${mounted[@]}" -v "$volume:/target/$arch" -e STAMP="$stamp" "$image" bash -c "
        set -e
        profdata=\"\$(echo \"\$(rustc --print sysroot)\"/lib/rustlib/*/bin/llvm-profdata)\"
        if [ $what != server ]; then
            for raw in /counted/*/*.profraw; do echo \"\$raw :\"; \"\$profdata\" show \"\$raw\" | grep -E 'Total functions|Maximum function count'; done
        fi
        mkdir -p /target/$arch/$toolchain/pgo
        \"\$profdata\" merge -o /target/$arch/$toolchain/pgo/$profile.new /counted/*
        mv /target/$arch/$toolchain/pgo/$profile.new /target/$arch/$toolchain/pgo/$profile
        printf '%s\n' \"\$STAMP\" >/target/$arch/$toolchain/pgo/$profile.sources
        ls -la /target/$arch/$toolchain/pgo/$profile"
    services_down
}

# One platform and one profile, in a process of its own : `set -e` holds there, whatever becomes of it.
if [ -n "$only" ]; then
    trap services_down EXIT
    linux "${only#linux-}" "$what"
    exit 0
fi

trap services_down EXIT
[ -n "$sources_given" ] || sources
stamp="$(sources_print "$copy")"
say "the sources : $copy (print ${stamp:0:12})"
failed=""
for platform in ${platforms//,/ }; do
    for one in ${what//,/ }; do
        bash "$0" "--only=$platform" "--for=$one" "--seconds=$seconds" "--sources=$copy" "--stamp=$stamp" || {
            echo "no new profile of the $one for $platform" >&2
            failed="$failed $platform ($one)"
        }
    done
done
[ -z "$failed" ] || { echo "failed :$failed" >&2; exit 1; }
say "done : the next release builds these with their profiles"
