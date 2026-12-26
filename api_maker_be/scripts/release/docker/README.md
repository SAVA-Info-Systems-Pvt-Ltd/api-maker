# API Maker

**The open source Supabase alternative, written in Rust : a self-hosted backend, free under the Apache License 2.0.**

API Maker answers the APIs of Supabase (`/rest/v1`, `/auth/v1`, `/storage/v1`, `/realtime/v1`, `/functions/v1` and
`/graphql/v1`) on your own server, so an app keeps `supabase-js` and changes one import.

It is also a backend engine of its own. Connect your database and API Maker makes every API for it. You, or your AI,
write only the business logic, in JavaScript or TypeScript. API Maker builds, guards and runs the rest.

It is one program, written in Rust. The APIs, the web sockets, the schedulers and the admin panel all run in this one
image.

- Every API needs a token unless you make it public, and groups say who may call what, before your code runs.
- Your code runs in sandbox containers, apart from API Maker, with a time and a memory limit.
- Test cases with mocks for the database, and code coverage.
- Every item is a file in Git : custom APIs, hooks, schemas, schedulers, tests and settings.

**Databases** : MySQL, MariaDB, PostgreSQL and MongoDB.

**Languages of your code** : TypeScript and JavaScript (Node.js, Bun, Deno).

- Website : <https://apimaker.dev>
- Docs : <https://docs.apimaker.dev>
- Source code : <https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker>

## Quick start

On a Linux server with Docker :

```sh
mkdir -p /opt/api-maker && cd /opt/api-maker   # with docker-compose.yml of this folder in it
docker compose up -d
```

Open the admin panel : `http://<the address of your server>:4626`.

The same without Compose :

```sh
# Redis : a password of its own, on 127.0.0.1 and on docker0 (where the sandboxes reach it)
mkdir -p /var/lib/api-maker-redis && cd /var/lib/api-maker-redis
(umask 077
 [ -s password ] || LC_ALL=C tr -dc A-Za-z0-9 </dev/urandom | head -c 32 >password
 bridge=$(ip -4 -o addr show docker0 | awk '{ sub(/\/.*/, "", $4); print $4 }')
 printf 'requirepass %s\nbind 127.0.0.1 -%s\n' "$(cat password)" "$bridge" >api-maker.conf)
docker run -d --name api-maker-redis --network host --restart unless-stopped \
  -v /var/lib/api-maker-redis:/data redis:7.4-alpine redis-server /data/api-maker.conf --port 7479

# API Maker : it reads the password of Redis from its file
docker run -d --name api-maker --network host --restart unless-stopped \
  -v /var/lib/api-maker:/var/lib/api-maker \
  -v /var/lib/api-maker-redis:/var/lib/api-maker-redis:ro \
  -e AM_REDIS_PASSWORD_FILE=/var/lib/api-maker-redis/password \
  -v /var/run/docker.sock:/var/run/docker.sock \
  savainfosystems/api-maker:4
```

With ufw on, let the sandboxes reach Redis on docker0 (the Compose file needs it too) :

```sh
ufw allow in on docker0 to any port 7479 proto tcp
```

## Upgrade

```sh
docker compose pull && docker compose up -d
```

Your data stays as it is. Before a new version opens it, the SQLite files are copied into
`/var/lib/api-maker/backups/`. To go back, run the old tag again (`savainfosystems/api-maker:4.8.1`). If that version
cannot read the newer files, copy the files of its backup back into `/var/lib/api-maker/data/`.

The admin panel does not update API Maker in a container : the version is the version of the image.

## Tags

| Tag | Points at |
| --- | --- |
| `4.8.1` | one release, never moved |
| `4.8` | the newest fix of 4.8 |
| `4`, `latest` | the newest release of API Maker v4 |
| `4.9.0-beta.1`, `beta` | prereleases (never `latest`) |

Every tag is built for `linux/amd64` and `linux/arm64`, with an SBOM and a provenance attestation.

## What the container needs

| | Why |
| --- | --- |
| `--network host` | API Maker reaches the containers of its sandboxes (where the code of your custom APIs runs) on 127.0.0.1. |
| `-v /var/run/docker.sock:/var/run/docker.sock` | API Maker starts those sandbox containers. |
| `-v /var/lib/api-maker:/var/lib/api-maker` | Everything that must last. Mount it at the **same path** : API Maker hands the uploads folder to its sandboxes by its path. |
| Redis | API Maker needs a Redis. The Compose file runs one on `127.0.0.1:7479` and on docker0 (for the sandboxes), with a password it makes at its first start, in `/var/lib/api-maker-redis/password`. |

### `/var/lib/api-maker`

| Path | What |
| --- | --- |
| `.env` | The settings. The first start writes it, with new secrets. Keep it with the data : the data is encrypted with one of them. |
| `data/` | API Maker's own data, in SQLite. |
| `uploads/` | The files sent to your APIs, in a folder for each account. |
| `backups/` | The SQLite files, copied before another version opened them (the last 3). |

## Settings

The first start reads these variables. They go into `/var/lib/api-maker/.env` :

| Variable | Default |
| --- | --- |
| `AM_API_PORT` | `38246` : the APIs and the web sockets |
| `AM_PANEL_PORT` | `4626` : the admin panel |
| `AM_BE_HOST_PORT` | where browsers reach the APIs : `http://<the address the panel was opened with>:38246` |
| `AM_REDIS_HOST`, `AM_REDIS_PORT`, `AM_REDIS_PASSWORD` | `127.0.0.1`, `7479`, none |
| `AM_REDIS_PASSWORD_FILE` | read at every start : the password of Redis, from the file its Redis writes (the Compose file sets it). The password in `.env` follows it. Remove it when API Maker uses another Redis. |
| `AM_SERVER_NAME` | the host name |

Every setting of API Maker can also be given as a variable at any start, for example `am__port=8080`. A variable wins
over `.env`. Other variables : `TZ` (the time zone), `AM_KEEP_BACKUPS` (`3`, `0` : no copy).

## Inside the image

- `/opt/api-maker` : `api_maker_be` (the program), its admin panel, `am_tools`, and the agents of the sandboxes.
- Debian 13 (trixie) slim, with the certificates, the time zones, `tini`, `busybox`, `procps`, the `ssh` client and the
  `docker` command.

```sh
docker exec -it api-maker sh                # a shell in the container
docker exec api-maker docker ps             # the sandboxes of API Maker
docker logs -f api-maker                    # what API Maker says
```

## License

API Maker is licensed under the Apache License, Version 2.0. API Maker® is a trademark of SAVA INFO SYSTEMS PRIVATE LIMITED.
