#!/bin/bash
# The whole suite on a build of API Maker, from nothing to its last word : a copy of the sample is moved by the engine's own import
# (api_maker/ is made again), started with a database and a Redis of its own in Docker, asked by every test, and removed.
#   scripts/on-api-maker.sh <api_maker_be> [group …]
# AM_SAMPLE_DIR : where the copy lives (default : a folder of the temporary files). Its ports are 21800 to 21830, so a Supabase or
# another project which runs on this machine stays as it is ; AM_COMPAT_PORTS names the first two digits of other ones, for a second run
# at the same time (../../supabase_compat/place.mjs). SLOW=0 : without the group which waits for pg_cron. KEEP=1 : the engine
# and its database run on afterwards (a second run removes them).
set -uo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
engine="${1:?the program of the engine (…/api_maker_be)}"
shift
ports="${AM_COMPAT_PORTS:-21}"
place="$([ "$ports" = 21 ] || echo "-$ports")"
project="kit-teamboard$place"
at="${AM_SAMPLE_DIR:-${TMPDIR:-/tmp}/am-supabase-sample$place}/teamboard"
export AM_ENGINE_PATH="$engine" SLOW="${SLOW:-1}"

down() {
    [ ! -d "$at/api_maker" ] || "$engine" project stop --dir="$at/api_maker" >/dev/null 2>&1
    [ ! -f "$at/scripts/issuer.mjs" ] || (cd "$at" && node scripts/issuer.mjs stop >/dev/null 2>&1)
    docker rm -f -v "am-db-$project" "am-redis-$project" >/dev/null 2>&1
    docker volume rm "am-db-$project" >/dev/null 2>&1
    [ ! -f "$here/../supabase_compat/forget.mjs" ] || node "$here/../supabase_compat/forget.mjs" "$engine" "$at/api_maker"
    return 0
}

down
# (Its packages stay from one run to the next.)
mkdir -p "$at" && find "$at" -mindepth 1 -maxdepth 1 ! -name node_modules -exec rm -rf {} + || exit 1
(cd "$here" && tar -cf - --exclude node_modules --exclude api_maker --exclude .issuer --exclude .env.test.local .) | tar -xf - -C "$at" || exit 1
cd "$at" || exit 1
rm -f supabase/.env supabase/functions/.env
sed -i.before -E 's/"project_id": "teamboard"/"project_id": "'"$project"'"/; s/([^0-9])543(20|21|22|23|24|30)([^0-9]|$)/\1'"$ports"'8\2\3/g' supabase/config.jsonc supabase/.env.example
rm -f supabase/config.jsonc.before supabase/.env.example.before
if [ ! -f node_modules/.package-lock.json ] || [ package-lock.json -nt node_modules/.package-lock.json ]; then
    npm ci --no-audit --no-fund || exit 1
fi
[ "${KEEP:-0}" = 1 ] || trap down EXIT
node scripts/write-env.mjs files && node scripts/issuer.mjs start || exit 1
"$engine" project supabase import --db=fresh --no-storage --no-git --no-archive --start --redis=docker --redis-port="${ports}829" || exit 1
node scripts/write-env.mjs api-maker || exit 1
(cd api_maker && "$engine" project supabase gen types typescript --schema public,reporting) >types.made.ts || exit 1
TYPES_FILE="$at/types.made.ts" node scripts/run-tests.mjs --target=api-maker "$@"
code=$?
cp api_maker/.run/engine.log "$at/../teamboard.engine.log" 2>/dev/null
exit "$code"
