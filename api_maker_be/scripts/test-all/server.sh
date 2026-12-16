#!/usr/bin/env bash
# The server of this tree on 48246 (the port the API sheets call back), for the sheets. It runs with the `.env` of the
# repository and scripts/dev/settings.json5, so it reads the databases of development : the sheets make and remove their
# own accounts there.
#
#   scripts/test-all/server.sh start | stop | status
set -uo pipefail
source "$(dirname "$0")/env.sh"

is_there() { [ -n "$(lsof -ti "tcp:$1" -sTCP:LISTEN 2>/dev/null)" ]; }

case "${1:-status}" in
    stop)
        [ -f "$LOGS/server.pid" ] && kill "$(cat "$LOGS/server.pid")" 2>/dev/null
        for _ in $(seq 1 90); do
            is_there 48246 || break
            sleep 1
        done
        rm -f "$LOGS/server.pid"
        ;;
    start)
        if [ -f "$LOGS/server.pid" ] && kill -0 "$(cat "$LOGS/server.pid")" 2>/dev/null; then
            echo "the server of this run is there : $(cat "$LOGS/server.pid")"
            exit 0
        fi
        if is_there 48246; then
            echo "48246 is taken : stop the server of development first (scripts/dev/rust.sh stop)"
            exit 1
        fi
        for program in "$TARGET/debug/api_maker_be" "$TARGET/debug/am_tools"; do
            [ -x "$program" ] || {
                echo "$program is not built : run.sh build"
                exit 1
            }
        done
        cd "$BE" || exit 1
        export uniqueServerId=AMRS_SERVER uniqueProcessId=AMRS_RUST
        nohup "$TARGET/debug/api_maker_be" "--appRoot=$BE" "--settingsPath=$BE/scripts/dev/settings.json5" --am__port=48246 \
            --am__BE_HOST_PORT=http://__ip_address__:48246 --ACCESS_TOKEN=abcd_6666666666 >>"$LOGS/server.log" 2>&1 </dev/null &
        echo $! >"$LOGS/server.pid"
        for _ in $(seq 1 180); do
            is_there 48246 && break
            kill -0 "$(cat "$LOGS/server.pid")" 2>/dev/null || {
                echo "the server stopped : tail $LOGS/server.log"
                exit 1
            }
            sleep 1
        done
        echo "server $(cat "$LOGS/server.pid") listens on 48246"
        ;;
    *) is_there 48246 && echo "48246 is taken" || echo "48246 is free" ;;
esac
