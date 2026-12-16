#!/usr/bin/env bash
# Environment of the development server : API Maker started from this repository.
#
#   API Maker : 48247, its APIs and its web sockets on one port (AMRS_RUST_PORT for another)
#
# The server runs in the folder of this repository (AMRS_APP_ROOT for another folder) : its settings are the `.env`
# file there (copy `.env.example`; it is not in git : it holds connection strings and secrets), over the settings
# of development of scripts/dev/settings.json5, its uploads the folder `uploads` there.
#
# Source this file.

AMRS_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")/../.." && pwd)"
export AMRS_ROOT
export AMRS_APP_ROOT="${AMRS_APP_ROOT:-$AMRS_ROOT}"
export AMRS_RUST_PORT="${AMRS_RUST_PORT:-48247}"
export AMRS_RUN_DIR="${AMRS_RUN_DIR:-${TMPDIR:-/tmp}/amrs-dev-$AMRS_RUST_PORT}"
mkdir -p "$AMRS_RUN_DIR"
