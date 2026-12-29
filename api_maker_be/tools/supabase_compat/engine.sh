#!/bin/bash
# The engine of the comparison : the project of project/supabase moved to API Maker by its own command (`supabase import`), on the ports
# 21500 to 21511 of this machine, with a database and a Redis of its own in Docker.
#   engine.sh up         move the project, start the engine, write <dir>/engine.json
#   engine.sh restart    stop it and start it again (after a build). A variable of this shell stands for a setting
#                        (SUPABASE_AUTH_ENABLE_SIGNUP=false : `[auth] enable_signup`), as for Supabase's command line
#   engine.sh down       stop it, and remove its containers and its volume
# AM_COMPAT_PORTS : the first two digits of its ports (default : 21), for a second engine at the same time (place.mjs).
# AM_COMPAT_ENGINE : the program of the engine (default : target/debug/api_maker_be of this repository). AM_COMPAT_DIR : where the
# copies of the project live (default : a folder of the temporary files).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
ports="${AM_COMPAT_PORTS:-21}"
place="$([ "$ports" = 21 ] || echo "-$ports")"
project="am-compat$place"
dir="${AM_COMPAT_DIR:-${TMPDIR:-/tmp}/am-supabase-compat$place}"
at="$dir/engine"
engine="${AM_COMPAT_ENGINE:-$here/../../target/debug/api_maker_be}"
versions="${AM_COMPAT_VERSIONS:-$here/versions.json}"
# The provider of sign-ins of the stories (kit/provider.mjs).
export AM_COMPAT_PROVIDER="http://127.0.0.1:${ports}600" AM_COMPAT_REALM="http://127.0.0.1:${ports}600/realms/one"
stop() { [ ! -d "$at/api_maker" ] || "$engine" project stop --dir="$at/api_maker" | tail -1; }
tell() { "$engine" project status --dir="$at/api_maker" -o json >"$dir/engine.json"; }
case "${1:-}" in
up)
    stop
    rm -rf "$at" && mkdir -p "$at" && cp -R "$here/project/supabase" "$at/supabase"
    sed -i.before -e "s/= 214\([0-9][0-9]\)\$/= ${ports}5\1/" -e "s/^project_id = .*/project_id = \"$project\"/" "$at/supabase/config.toml" && rm "$at/supabase/config.toml.before"
    cp "$here/project/functions.env" "$at/supabase/functions/.env"
    # What is handed on to Supabase's command line uses the images of the other side.
    mkdir -p "$at/supabase/.temp"
    node -e 'const {services}=require(process.argv[1]);for(const [name,version] of Object.entries(services))require("fs").writeFileSync(`${process.argv[2]}/${name}-version`,version)' "$versions" "$at/supabase/.temp"
    docker rm -f -v "am-db-$project" "am-redis-$project" >/dev/null 2>&1 || true
    docker volume rm "am-db-$project" >/dev/null 2>&1 || true
    # (The files of the other side's Storage stay there : each story brings its own to both.)
    (cd "$at" && "$engine" project supabase import --db=fresh --no-storage --no-git --no-archive --start --redis=docker --redis-port="${ports}504")
    tell
    ;;
restart)
    stop
    (cd "$at" && "$engine" project start --dir="$at/api_maker" --detach | tail -1)
    tell
    ;;
down)
    stop
    docker rm -f -v "am-db-$project" "am-redis-$project" >/dev/null 2>&1 || true
    docker volume rm "am-db-$project" >/dev/null 2>&1 || true
    node "$here/forget.mjs" "$engine" "$at/api_maker"
    rm -rf "$at" "$dir/engine.json"
    ;;
*)
    echo "engine.sh up | restart | down" >&2
    exit 2
    ;;
esac
