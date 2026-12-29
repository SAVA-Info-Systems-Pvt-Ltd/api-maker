#!/usr/bin/env bash
# The scratch services of the tests, each in a container of its own, on ports of their own : they leave the databases of
# development alone, and what they hold goes with them.
#
#   scripts/test-all/services.sh up        starts what is not running and waits until each answers
#   scripts/test-all/services.sh down      stops them
#   scripts/test-all/services.sh status
set -uo pipefail
source "$(dirname "$0")/env.sh"

MONGO=am_test_all_mongo REDIS=am_test_all_redis MYSQL=am_test_all_mysql MARIA=am_test_all_maria PG=am_test_all_pg
SUPABASE=am_test_all_supabase
# (One which asks who signs in : what a login may not do says the database.)
MONGO_LOGINS=am_test_all_mongo_logins
ALL="$MONGO $MONGO_LOGINS $REDIS $MYSQL $MARIA $PG $SUPABASE"

running() { [ "$(docker inspect -f '{{.State.Running}}' "$1" 2>/dev/null)" = "true" ]; }

# Runs a container when it is not running. A container which died leaves its name taken for a while.
start() {
    local name="$1"
    shift
    running "$name" && return 0
    docker rm -f "$name" >/dev/null 2>&1
    docker run -d --rm --name "$name" "$@" >/dev/null && return 0
    echo "$name did not start : a port of its own may be taken"
    docker rm -f "$name" >/dev/null 2>&1
    exit 1
}

# Waits for a command to succeed, up to a number of seconds.
wait_for() {
    local name="$1" seconds="$2"
    shift 2
    for _ in $(seq 1 "$seconds"); do
        "$@" >/dev/null 2>&1 && {
            echo "$name answers"
            return 0
        }
        sleep 1
    done
    echo "$name does not answer after $seconds s"
    return 1
}

# The schemas of Auth, Storage and Realtime as their services make them : what a project of API Maker with a new database starts with.
schemas_of_supabase() {
    local psql=(docker exec -i -e PGOPTIONS=-cclient_min_messages=warning "$SUPABASE" psql -h 127.0.0.1 -U supabase_admin -d postgres -v ON_ERROR_STOP=1 -qAt)
    [ -n "$("${psql[@]}" -c "select to_regclass('storage.s3_multipart_uploads')")" ] && return 0
    "${psql[@]}" <"$BE/crates/am-core/src/supabase/machine/supabase_baseline.sql" >/dev/null && echo 'the schemas of Supabase are there'
}

up() {
    local failed=0
    start "$MONGO" -p 127.0.0.1:27197:27197 mongo:8.0 --replSet rs0 --port 27197 --bind_ip_all
    start "$MONGO_LOGINS" -e MONGO_INITDB_ROOT_USERNAME=root -e MONGO_INITDB_ROOT_PASSWORD=scratch \
        -p 127.0.0.1:27198:27017 mongo:8.0
    start "$REDIS" -p 127.0.0.1:6497:6379 redis:7.0.9-alpine
    start "$MYSQL" -e MYSQL_ROOT_PASSWORD=scratch -p 127.0.0.1:33417:3306 mysql:9.4
    start "$MARIA" -e MARIADB_ROOT_PASSWORD=scratch -p 127.0.0.1:33418:3306 mariadb:12.1
    start "$PG" -e POSTGRES_PASSWORD=scratch -p 127.0.0.1:54417:5432 pgvector/pgvector:pg17
    # The image a project which came from Supabase runs on (am_supabase::config).
    start "$SUPABASE" -e POSTGRES_PASSWORD=postgres -p 127.0.0.1:54419:5432 \
        "$(sed -n 's/^pub const SUPABASE_POSTGRES_IMAGE: &str = "\(.*\)";$/\1/p' "$BE/crates/am-supabase/src/config.rs")"

    wait_for MongoDB 60 docker exec "$MONGO" mongosh --quiet --port 27197 --eval 'db.runCommand({ ping: 1 })' || failed=1
    docker exec "$MONGO" mongosh --quiet --port 27197 --eval \
        "try { rs.status() } catch (e) { rs.initiate({ _id: 'rs0', members: [{ _id: 0, host: '127.0.0.1:27197' }] }) }" >/dev/null
    wait_for 'its replica set' 60 docker exec "$MONGO" mongosh --quiet --port 27197 --eval \
        'if (!db.hello().isWritablePrimary) quit(1)' || failed=1
    wait_for 'MongoDB with logins' 60 docker exec "$MONGO_LOGINS" mongosh --quiet -u root -p scratch \
        --eval 'db.runCommand({ ping: 1 })' || failed=1
    wait_for Redis 30 docker exec "$REDIS" redis-cli ping || failed=1
    wait_for MySQL 120 docker exec "$MYSQL" mysql -uroot -pscratch -e 'select 1' || failed=1
    wait_for MariaDB 120 docker exec "$MARIA" mariadb -uroot -pscratch -e 'select 1' || failed=1
    wait_for PostgreSQL 60 docker exec "$PG" pg_isready -U postgres || failed=1
    # (Its last script makes this trigger : what runs before it is no database yet.)
    wait_for 'the PostgreSQL of Supabase' 120 sh -c \
        "docker exec $SUPABASE psql -h 127.0.0.1 -U supabase_admin -d postgres -Atc \"select 1 from pg_event_trigger where evtname = 'pgrst_drop_watch'\" | grep -q 1" || failed=1
    schemas_of_supabase || failed=1
    return "$failed"
}

case "${1:-status}" in
    up) up ;;
    down) docker rm -f $ALL >/dev/null 2>&1 ;;
    *) docker ps --filter name=am_test_all --format '{{.Names}}\t{{.Status}}' ;;
esac
