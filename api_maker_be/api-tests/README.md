# API Maker test sheets

The API test sheets of API Maker. They call a running server over HTTP : nothing of the server is in this project, and
nothing of this project is in the server.

```bash
npm install
npm run test-single
```

One sheet : `npm run test-single -- --grep '^COUNT '` (the key of the sheet in `SettingsTest.sheetsTs`, with a space
after it).

`scripts/test-all/run.sh services sheets` of the repository starts the databases of the variables below, builds the
server and runs the sheets against it (`scripts/test-all/README.md`). That server reads the `.env` of the repository :
copy `.env.example` first.

## The rows

A row of a sheet is a request and what its answer has to be. Every row which runs carries a number of its own, which
names it in reports and notes (`row 42`) :

```ts
No: 42,
Id: '2',
TestName: 'With select fields',
```

mocha does not read it : a row runs with or without one. A new row gets the next free number.

## What a run needs

- The server on `am.port` of package.json, started with the access token of `SettingsTest.accessToken`
  (`ACCESS_TOKEN=abcd_6666666666`) : `scripts/dev/rust.sh` of the repository starts it that way, in its own folder with
  its own `.env`. The server has the `passCommunication` and `passDBEncryptDecrypt` of package.json here. Environment
  variables override package.json : `am__port=48247 npm run test-single` runs the sheets against a server on 48247.
- MongoDB, MySQL, MariaDB and PostgreSQL : the instances of `test/data/json/test_instances.json5`, reached with the
  connection strings of `test/Utils/Databases.ts`. They are the variables `AM_TEST_MONGODB`, `AM_TEST_MYSQL`,
  `AM_TEST_MARIADB` and `AM_TEST_POSTGRESQL` (the ones `scripts/test-all/env.sh` sets), else the servers of this machine
  on their usual ports. MongoDB runs as a replica set.
- Redis at `am.redisInternal` (`am__redisInternal` overrides it) : the one of the server under test. When the run
  connects, it removes the `AM:temp:internal` keys and publishes `FLUSH_ALL` on `NODE_CACHE_EVENTS`, so the server under
  test starts without cached data.
- Docker : TIME_TAKING_DB_RESTART starts a server of each kind of database, which it stops and starts again
  (`test/Utils/DbRestartTestUtils.ts`). It pulls their images the first time.
- `git` on the PATH : GIT_TESTS pushes to and pulls from a repository of its own, served by `git http-backend` from the
  process of the run (`test/Utils/GitServerTestUtils.ts`). No token, no network.

## Layout

- `test/` : the harness (`hooks.ts`, `RunSingle.ts`, `Utils/`, `services/`) and the sheets (`test/data/ts/sheets`,
  enabled in `SettingsTest.ts`), with the bodies of their requests (`test/data/ts/Body*.ts`).
- `ModuleLoader.ts`, `Settings.ts`, `src/`, `algorithms/` : what the harness needs to prepare a run (Redis, Docker,
  database setup, encryption), reached as `S.ML.m.<name>`.
- `src/app/enums/shared`, `src/app/interfaces/shared`, `src/assets/schema-types` : copies of the files of the admin
  panel the tests import (`types.ts` is the one of the admin panel, kept the same as there).
