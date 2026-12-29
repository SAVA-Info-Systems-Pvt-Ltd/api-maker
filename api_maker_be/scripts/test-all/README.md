# Every test, one command

`run.sh` runs every test of this repository on this machine : the Rust workspace with every gate on, the lint, the local
client and the launcher of npm, the API sheets of `api-tests/`, and what only runs on purpose.

```bash
scripts/test-all/run.sh all
```

```bash
scripts/test-all/run.sh summary
```

Nothing is committed, pushed or published by it, and `release.sh` is not run.

## Quick runs

A second run is quick : what is built and downloaded stays in `target/test-all/`, and each stage says what it finds to do.

| Asked for | Command | Takes |
| --- | --- | --- |
| No Docker, no server | `run.sh quick` | 10 min |
| One sheet | `run.sh sheets -- GIT_TESTS` | 1 min and the build |
| A few sheets | `run.sh sheets -- COUNT TICKET_726` | |
| One Rust test, or a crate | `run.sh cargo -- -p am-core --lib git::` | |
| Steps of `live` | `run.sh live -- postgres-tls writers` | |
| The Rust workspace | `run.sh cargo` | 25 min |
| What Supabase answers, a story or two | `run.sh supabase -- auth storage` | 1 min and the build |

Each stage starts what it needs : the scratch services, the build of the tree as it is now, the server.

## The stages

| Stage | What runs | Takes | Needs |
| --- | --- | --- | --- |
| `services` | MongoDB (a replica set, and one with logins), Redis, MySQL, MariaDB, PostgreSQL and a PostgreSQL of Supabase's image, each in a container of its own (`am_test_all_*`) on ports of their own | 1 min | Docker |
| `build` | The agents of the sandboxes (Linux, in Docker) and of native runners (this machine), the server, `am_tools` | 15 s with nothing changed, 15 min the first time | |
| `cargo` | `cargo test --workspace --no-fail-fast` with every gate of `env.sh` | 25 min | `services`, `build` |
| `supabase` | What Supabase answered at some 8,700 steps (`tools/supabase_compat/recorded`), asked of the engine of this tree : any other answer fails. Then an app made for Supabase, moved by the engine's own import, with its 191 tests (`tools/supabase_to_api_maker_project`). Passed, it is noted for `release.sh`, which releases no other sources | 12 min | `build`, Docker, internet the first time |
| `lint` | `cargo fmt --check`, `clippy -D warnings`, `cargo deny check bans`, `scripts/dev/vendored-drivers.sh` | 5 min | |
| `other` | Local client (jest, tsc), launcher, type check of the API sheets | 2 min | |
| `sheets` | `npm run test-single` of `api-tests/` against the server of `server.sh` | 15 min | The databases of development, see below |
| `live` | See below | 15 min | Internet |
| `down` | Stops the server and the services | | |
| `summary` | What the last run of each step said | | |

`all` runs `cargo supabase lint other sheets live down`, on a machine with little else to do : under load, tests with timeouts fail
which pass alone. Stages run one after the other, in the order given.

`supabase` runs at the same time as the one of another checkout : `AM_COMPAT_PORTS` (`env.sh`, 22 here) is the first two
digits of its ports, and its containers and images are named after it. The other stages with Docker or a server share their
ports : one checkout at a time.

### What `live` runs

| Step | What it proves |
| --- | --- |
| `native-languages` | Node.js, Bun and Deno list their releases and install here, and code runs on them (`~/.cache/am-test-all/native-languages`) |
| `postgres-tls` | A PostgreSQL which takes TLS, with a self-signed certificate : `require` refuses it, `no-verify` goes over TLS, `disable` does not, a wrong password is said so |
| `measures` | The measurements kept as ignored tests, for the numbers in their logs |
| `writers` | `tools/js/compile_types.sh`, `copy_editor_types.sh`, `bundle_local_client.sh` write the same bytes : fails, and leaves them written, when a generated file was stale |
| `supabase-clients` | Supabase's own tests of `supabase-js`, of the Edge Functions and of Realtime, unchanged, against the engine of this tree (`tools/supabase_compat/clients.mjs`) |
| `supabase-watch` | Is there a newer Supabase than the one of the comparison ? Fails when there is : `tools/supabase_compat/README.md` says what to do then |
| `packages` | The newest package of a release (`../____publish_rust/tar`) unpacks whole, and its launcher and libraries are what they should be. Nothing is built or published |

## What a run needs

- Docker, with about 15 GB free : its disk is the free space of this disk, and `target/test-all/` takes 30 GB of it.
- For `sheets`, the databases of development, because the server of this stage runs with the `.env` of this repository
  and `scripts/dev/settings.json5` : the databases the sheets name (`api-tests/`).
- Port 48246 free : stop the server of development first (`scripts/dev/rust.sh stop`).
- For `live`, `GITHUB_TOKEN` when a step runs twice within an hour : without it GitHub answers 60 requests an hour from one
  address.
- Deno, for the Edge Functions which run as processes : the one of the `PATH`, else one an engine of API Maker downloaded on
  this machine.

A test of the Supabase parts which misses its database, its Redis or Deno fails, and says what it misses : one which does nothing
looks like one which passed. `AM_TEST_WITHOUT_SUPABASE=1 cargo test …` leaves these tests out, for work on something else.

`AM_TEST_ALL_FOLDER` names another folder of a run.

## Where things are

```
target/test-all/
    logs/<step>.log   the whole output of each step ; sheets-<name>.log
    results.tsv       the last result of each step, which `summary` prints
    t/                what cargo built (the default target/ belongs to the server of development)
    sandbox/          the agents of the sandboxes
    tools/            cargo-deny
```

## Not run

- `AM_TEST_SANDBOX_UNIX` : a socket shared with the containers works only with an engine on Linux.
- A build of a release : `release.sh` is run by hand.
