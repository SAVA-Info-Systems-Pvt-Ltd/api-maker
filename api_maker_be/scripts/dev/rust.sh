#!/usr/bin/env bash
# Builds and starts API Maker for development on port 48247 : its APIs and its web sockets on that one port.
# Logs go to $AMRS_RUN_DIR/rust.log. "stop" stops it.
#
# The server runs in the folder of this repository : its settings are the `.env` file there (see env.sh), over the
# settings of development of scripts/dev/settings.json5 (AMRS_SETTINGS for another file). It is started with an access
# token (AMRS_ACCESS_TOKEN, `abcd_6666666666` unless set), the one the API test sheets of api-tests/
# send : a server for anything else than development is started without one.
set -euo pipefail
source "$(dirname "$0")/env.sh"

if [ "${1:-start}" = "stop" ]; then
    lsof -ti "tcp:$AMRS_RUST_PORT" -sTCP:LISTEN | xargs kill 2>/dev/null || true
    exit 0
fi
lsof -ti "tcp:$AMRS_RUST_PORT" -sTCP:LISTEN | xargs kill 2>/dev/null || true

export PATH="$HOME/.cargo/bin:$PATH"
# The server, and next to it am_tools : the compilers and the libraries it starts when code is saved or a page of the
# admin panel asks for one. am_tools is built alone, as the server builds it when it starts from its sources
# (crates/api-maker-be/src/sources.rs) : that build then finds nothing to do.
(cd "$AMRS_ROOT" && cargo build --profile fast --bin api_maker_be && cargo build --profile fast --package am-tools --bin am_tools)

# A second server next to the first one (another port) needs another process id : the processes of an installation
# ignore the events they published themselves.
export uniqueServerId="${AMRS_SERVER_ID:-AMRS_SERVER}" uniqueProcessId="${AMRS_PROCESS_ID:-AMRS_RUST}"
# The program of the sandboxes, built for the machine of the containers (scripts/dev/sandbox-agent.sh).
export AM_SANDBOX_AGENT="${AM_SANDBOX_AGENT:-$("$AMRS_ROOT/scripts/dev/sandbox-agent.sh" path)}"
nohup "$AMRS_ROOT/target/fast/api_maker_be" \
    "--appRoot=$AMRS_APP_ROOT" \
    "--settingsPath=${AMRS_SETTINGS:-$AMRS_ROOT/scripts/dev/settings.json5}" \
    "--am__port=$AMRS_RUST_PORT" \
    "--am__BE_HOST_PORT=http://__ip_address__:$AMRS_RUST_PORT" \
    "--ACCESS_TOKEN=${AMRS_ACCESS_TOKEN:-abcd_6666666666}" \
    > "${AMRS_RUST_LOG:-$AMRS_RUN_DIR/rust.log}" 2>&1 < /dev/null &
echo "API Maker starting on $AMRS_RUST_PORT (pid $!), log: ${AMRS_RUST_LOG:-$AMRS_RUN_DIR/rust.log}"
