#!/bin/sh
# ======================================================================================================================
#  The entrypoint of the image of API Maker v4 (savainfosystems/api-maker).
#
#      docker run … savainfosystems/api-maker                    API Maker, what lasts in $AM_HOME (/var/lib/api-maker)
#      docker run … savainfosystems/api-maker --am.port=8080     the same, with settings of the command line
#      docker run … savainfosystems/api-maker --version          what the program says
#      docker run … savainfosystems/api-maker store info …       a command of api_maker_be (store)
#      docker run … savainfosystems/api-maker sh                 anything else, as it is
#
#  The first start makes in $AM_HOME what API Maker needs, once : .env (its settings, with new secrets : the data is
#  encrypted with one of them, so the file is never written again), data/ and uploads/. A setting in the environment of
#  the container (am__port=…) wins over .env.
#  Who names its own files (--appRoot=, --envPath= : API Maker Launchpad) gets the program as it is.
#
#  Before another version of API Maker opens the files of SQLite of data/, they are copied into backups/<version
#  before>-<time> (the last AM_KEEP_BACKUPS, 3, are kept ; AM_KEEP_BACKUPS=0 : none) : an older image can not open a
#  newer format, the copy goes back with it.
#
#  The first start reads (none needed) : AM_API_PORT (38246), AM_PANEL_PORT (4626), AM_BE_HOST_PORT (where browsers
#  reach the APIs : http://<the address the admin panel was opened with>:<AM_API_PORT>), AM_SERVER_NAME (the name of
#  the host), AM_REDIS_HOST (127.0.0.1), AM_REDIS_PORT (7479), AM_REDIS_PASSWORD (none).
#
#  AM_REDIS_PASSWORD_FILE (the Compose file sets it) : the file of the password of the Redis of the Compose file, which
#  that Redis writes at its first start (letters and digits). Read at every start, before AM_REDIS_PASSWORD : the start
#  waits for it (60 s), and the password of the Redis lines of .env (am__redisInternal, am__redisExternal) is kept equal
#  to it. Remove the variable when API Maker uses another Redis.
# ======================================================================================================================
set -eu

program=/opt/api-maker/api_maker_be
home=${AM_HOME:-/var/lib/api-maker}

say() { printf '[api-maker image] %s\n' "$*"; }

case "${1:-}" in
    store | -V | --version | -h | --help) exec "$program" "$@" ;;
    "" | -*) ;;
    # Another program (sh, bash, api_maker_be with arguments of its own, the command of API Maker Launchpad).
    *) exec "$@" ;;
esac

# The files of API Maker are named on the command line : its own layout (API Maker Launchpad), nothing made here.
for argument in "$@"; do
    case "$argument" in --appRoot=* | --envPath=*) exec "$program" "$@" ;; esac
done

# random <characters> : letters and digits.
random() {
    LC_ALL=C tr -dc 'A-Za-z0-9' </dev/urandom | head -c "$1"
}

# json_text <text> : the text as a string of JSON5 (" and \ escaped).
json_text() {
    printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g'
}

mkdir -p "$home" "$home/data" "$home/uploads"

# The folder of what lasts : a folder of the server (or a volume), not the container itself.
device() { stat -c %d "$1" 2>/dev/null || echo none; }
if [ "$(device "$home")" = "$(device /)" ]; then
    say "⚠️  $home is inside this container : the data goes with the container. Mount a folder of the server there, at the same path :"
    say "      -v $home:$home        (docker run)      or      - $home:$home        (volumes: of docker compose)"
fi
# The sandboxes : the code of the custom APIs runs in containers API Maker starts through Docker.
if [ ! -S /var/run/docker.sock ] && [ -z "${DOCKER_HOST:-}" ]; then
    say "⚠️  Docker is not reachable (no /var/run/docker.sock) : the code of the custom APIs runs in containers API Maker starts."
    say "      -v /var/run/docker.sock:/var/run/docker.sock"
fi
# The network of the server : API Maker reaches its sandboxes on 127.0.0.1. A container of its own network has only lo
# and eth0.
interfaces=$(ls /sys/class/net 2>/dev/null | tr '\n' ' ')
case "$interfaces" in
    "eth0 lo " | "lo eth0 ")
        say "⚠️  This container has a network of its own : run it on the network of the server (--network host, or network_mode: host)."
        say "      API Maker reaches its sandboxes on 127.0.0.1."
        ;;
esac

# ---- The password of the Redis of the Compose file : its own file
if [ -n "${AM_REDIS_PASSWORD_FILE:-}" ]; then
    waited=0
    while [ ! -s "$AM_REDIS_PASSWORD_FILE" ]; do
        if [ "$waited" -ge 60 ]; then
            say "✖  No password of Redis in $AM_REDIS_PASSWORD_FILE after 60 s : its Redis writes it when it starts. Is it running ?"
            exit 1
        fi
        [ "$waited" != 0 ] || say "Waiting for the password of Redis in ${AM_REDIS_PASSWORD_FILE}…"
        sleep 1
        waited=$((waited + 1))
    done
    AM_REDIS_PASSWORD=$(tr -d '\r\n' <"$AM_REDIS_PASSWORD_FILE")
    case "$AM_REDIS_PASSWORD" in
        *[!A-Za-z0-9]*)
            say "✖  The password of Redis in $AM_REDIS_PASSWORD_FILE has other characters than letters and digits."
            exit 1
            ;;
    esac
fi

# ---- The first start : .env
if [ ! -f "$home/.env" ]; then
    api_port=${AM_API_PORT:-38246}
    panel_port=${AM_PANEL_PORT:-4626}
    redis_host=${AM_REDIS_HOST:-127.0.0.1}
    redis_port=${AM_REDIS_PORT:-7479}
    redis_password=$(json_text "${AM_REDIS_PASSWORD:-}")
    server_name=${AM_SERVER_NAME:-$(hostname 2>/dev/null || echo server1)}
    redis_nodes="[{port: $redis_port, host: \"$(json_text "$redis_host")\", pass: \"$redis_password\"}]"
    (
        umask 077
        cat >"$home/.env.new" <<EOF
# The settings of API Maker v4, written by its Docker image at its first start (docker-entrypoint.sh) : they override the
# defaults of the "am" settings ("__" goes into an object : am__logs__enableLogs=false is am.logs.enableLogs). A
# variable of the environment of the container wins over this file. Restart the container after a change.
# Every setting : https://docs.apimaker.dev/v4/docs/am-resources/api-maker-configurations.html

# Where the admin panel (and the browsers of your users) reach API Maker : its web sockets too, ws:// or wss://.
# __ip_address__ is the address the admin panel was opened with.
BE_HOST_PORT="${AM_BE_HOST_PORT:-http://__ip_address__:$api_port}"

am__serverName=$server_name
am__port=$api_port # the APIs and the web sockets
am__adminPanel__folder="/opt/api-maker/admin-panel" # API Maker serves its admin panel from this folder of the image…
am__adminPanel__port=$panel_port # …on this port
am__dataStore="sqlite:$home/data/api_maker.db" # 👈 API Maker's data : SQLite inside API Maker (keep the folder : it is the data)
am__logs__dataStore="sqlite:$home/data/api_maker_logs.db" # the logs, in a file of their own
am__redisInternal='{"nodes": $redis_nodes}'
am__redisExternal='{"nodes": $redis_nodes, redisValueExpireInSeconds: 7200, maxCharsResToCache: 1000000}'
am__passCommunication="$(random 20)"
am__passJWT="$(random 32)"
am__passDBEncryptDecrypt="$(random 32)" # 👈 32 characters : the data of the databases and of the git repositories is encrypted with it. Never change it.
EOF
    )
    mv -f "$home/.env.new" "$home/.env"
    say "First start : the settings and the new secrets of API Maker are in $home/.env (keep that file with the data)."
fi

# ---- The Redis of the Compose file : the password of .env follows its file (a new folder of Redis : a new password)
if [ -n "${AM_REDIS_PASSWORD_FILE:-}" ]; then
    (
        umask 077
        sed -E "/^am__redis(Internal|External)=/ s/pass: \"([^\"\\\\]|\\\\.)*\"/pass: \"$AM_REDIS_PASSWORD\"/g" "$home/.env" >"$home/.env.new"
    )
    if cmp -s "$home/.env" "$home/.env.new"; then
        rm -f "$home/.env.new"
    else
        mv -f "$home/.env.new" "$home/.env"
        say "The password of Redis of $home/.env is the one of $AM_REDIS_PASSWORD_FILE now."
    fi
fi

# ---- Another version than the one which ran last : its files of SQLite are copied first
version=unknown
[ ! -f /opt/api-maker/VERSION ] || version=$(tr -d '[:space:]' </opt/api-maker/VERSION)
last=""
[ ! -f "$home/.image-version" ] || last=$(tr -d '[:space:]' <"$home/.image-version")
keep=${AM_KEEP_BACKUPS:-3}
if [ -n "$last" ] && [ "$last" != "$version" ] && [ "$keep" != 0 ]; then
    files=""
    for file in "$home"/data/api_maker.db "$home"/data/api_maker.db-wal "$home"/data/api_maker_logs.db "$home"/data/api_maker_logs.db-wal; do
        [ ! -e "$file" ] || files="$files $file"
    done
    if [ -n "$files" ]; then
        backup="$home/backups/$last-$(date -u +%Y%m%d-%H%M%S)"
        mkdir -p "$backup"
        chmod 700 "$home/backups"
        # (no process of API Maker runs : the container of the version before stopped)
        # shellcheck disable=SC2086 # (the files are paths without spaces, made here)
        cp -p $files "$backup/"
        printf '%s\n' "$last" >"$backup/.version"
        say "API Maker $last → $version : the files of SQLite of $last are copied in $backup"
        # The last $keep copies stay.
        # shellcheck disable=SC2012 # (folders named here : a version and a time)
        ls -1dt "$home"/backups/*/ 2>/dev/null | tail -n +"$((keep + 1))" | while IFS= read -r old; do rm -rf "$old"; done
    fi
fi
printf '%s\n' "$version" >"$home/.image-version"

exec "$program" "--appRoot=$home" "--envPath=$home/.env" "$@"
