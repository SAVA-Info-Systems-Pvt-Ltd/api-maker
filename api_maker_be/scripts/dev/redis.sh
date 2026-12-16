#!/usr/bin/env bash
# Starts (or stops, with "stop") a Redis of its own for the tests which make an installation of their own
# (AM_TEST_REDIS=127.0.0.1:6479, see "Build and test" of internal/README.md) : what they keep never meets the Redis of a
# server which runs.
set -euo pipefail
image="${AMRS_REDIS_IMAGE:-redis:7.0.9-alpine}"
name=amrs_test_redis
port="${AMRS_TEST_REDIS_PORT:-6479}"

if [ "${1:-start}" = "stop" ]; then
    docker rm -f "$name" >/dev/null 2>&1 || true
    exit 0
fi
if [ -z "$(docker ps -q -f "name=^$name$")" ]; then
    docker rm -f "$name" >/dev/null 2>&1 || true
    docker run -d --name "$name" --memory 128m -p "127.0.0.1:$port:6379" "$image" redis-server --loglevel warning >/dev/null
fi
echo "$name on port $port"
