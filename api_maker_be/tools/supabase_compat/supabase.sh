#!/bin/bash
# The real Supabase of the comparison : Supabase's own command line starts its services from project/supabase, on the ports 21400 to
# 21411 of this machine. The versions are the ones of versions.json (or of the file AM_COMPAT_VERSIONS names).
#   supabase.sh up                start it (the images it lacks are pulled by Supabase's command line), write <dir>/supabase.json
#   supabase.sh settings [file]   start Auth again, with the variables of a file over the ones it has (none : as it was)
#   supabase.sh down              stop it, and remove its containers and its volumes
# AM_COMPAT_DIR : where the copies of the project live (default : a folder of the temporary files). SUPABASE_CLI : the command line
# (default : npx supabase@<the version of versions.json>). AM_COMPAT_PORTS : the engine it is compared with stands elsewhere (place.mjs).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
ports="${AM_COMPAT_PORTS:-21}"
dir="${AM_COMPAT_DIR:-${TMPDIR:-/tmp}/am-supabase-compat$([ "$ports" = 21 ] || echo "-$ports")}"
at="$dir/supabase"
export SUPABASE_TELEMETRY_DISABLED=1 DO_NOT_TRACK=1
# The provider of sign-ins of the stories (kit/provider.mjs), as a container calls this machine.
export AM_COMPAT_PROVIDER="http://host.docker.internal:${ports}600" AM_COMPAT_REALM="http://host.docker.internal:${ports}600/realms/one"
versions="${AM_COMPAT_VERSIONS:-$here/versions.json}"
read -r -a cli <<<"${SUPABASE_CLI:-npx --yes supabase@$(node -p "require('$versions').cli")}"
# Starts Auth again with the variables of files : the last one which names a variable counts.
auth() {
    local auth=supabase_auth_am-compat network image alias mount run
    of() { docker inspect "$auth" --format "$1"; }
    network="$(of '{{range $name, $one := .NetworkSettings.Networks}}{{$name}}{{end}}')"
    image="$(of '{{.Config.Image}}')"
    cat "$@" | node -e 'const all=new Map(require("fs").readFileSync(0,"utf8").split("\n").filter(Boolean).map((line)=>[line.split("=")[0],line]));console.log([...all.values()].join("\n"))' >"$dir/auth.now.env"
    run=(--name "$auth" --network "$network" --env-file "$dir/auth.now.env" --label com.supabase.cli.project=am-compat --label com.docker.compose.project=am-compat --add-host host.docker.internal:host-gateway)
    for alias in $(of '{{range .NetworkSettings.Networks}}{{range .Aliases}}{{println .}}{{end}}{{end}}'); do run+=(--network-alias "$alias"); done
    for mount in $(of '{{range .Mounts}}{{println .Source .Destination}}{{end}}' | tr ' ' ':'); do run+=(-v "$mount"); done
    docker rm -f "$auth" >/dev/null
    docker run -d --pull=never "${run[@]}" "$image" auth >/dev/null
    for _ in $(seq 1 60); do curl -sf http://127.0.0.1:21400/auth/v1/health >/dev/null && break || sleep 0.5; done
}
case "${1:-}" in
up)
    mkdir -p "$at"
    rm -rf "$at/supabase" && cp -R "$here/project/supabase" "$at/supabase"
    cp "$here/project/functions.env" "$at/supabase/functions/.env"
    mkdir -p "$at/supabase/.temp"
    node -e 'const {services}=require(process.argv[1]);for(const [name,version] of Object.entries(services))require("fs").writeFileSync(`${process.argv[2]}/${name}-version`,version)' "$versions" "$at/supabase/.temp"
    # Studio, the logs and the pooler are nothing an app asks.
    "${cli[@]}" start --workdir "$at" --yes -x studio,postgres-meta,logflare,vector,supavisor ${AM_COMPAT_LEAVE_OUT:+-x "$AM_COMPAT_LEAVE_OUT"}
    "${cli[@]}" status --workdir "$at" -o json 2>/dev/null >"$dir/supabase.json"
    # Auth once more, with the settings the command line has no word for (SAML).
    docker inspect supabase_auth_am-compat --format '{{range .Config.Env}}{{println .}}{{end}}' | grep -E '^(GOTRUE|API)_' >"$dir/auth.env"
    cat "$here/project/auth.env" >>"$dir/auth.env"
    auth "$dir/auth.env"
    # (run.mjs keeps answers of a Supabase which no story was told yet.)
    : >"$dir/supabase.fresh"
    ;;
settings) auth "$dir/auth.env" ${2:+"$2"} ;;
down) "${cli[@]}" stop --workdir "$at" --no-backup --yes ;;
*)
    echo "supabase.sh up | settings [file] | down" >&2
    exit 2
    ;;
esac
