# TeamBoard: a Supabase app, and API Maker's conformance suite

TeamBoard (teams, projects, tasks, comments, labels, files, live updates) is a Supabase project that uses most of
Supabase the way real projects do. Its test suite records what a real Supabase answers, then checks that API Maker
answers the same, with the same code.

## The one line that changes

```ts
// src/client.ts
import { createClient } from '@supabase/supabase-js'             // on Supabase
import { createClient } from '@sava-info-systems/api-maker-client'   // on API Maker
```

Nothing else in `src/`, `tests/` or `supabase/` changes when the project moves to API Maker.

## What it uses

| Part | Where |
|---|---|
| Enums, identity and UUID keys, foreign keys, a many-to-many table, `text[]`, `jsonb`, `int4range`, `date`, a generated `tsvector` with a GIN index | `supabase/migrations/20260101000000_types_and_tables.sql` |
| The settings of the project : `config.jsonc`, the file `supabase init` writes today (JSON with comments ; older versions wrote `config.toml`) | `supabase/config.jsonc`, `tests/settings.test.ts` : what the file says is what the target serves |
| Secrets of Vault written from the settings before the migrations (`[db.vault]`, their values in `supabase/.env`), a role made before the migrations, seed files of a pattern run in the order of their names (`[db.seed] sql_paths`) | `config.jsonc`, `supabase/.env.example`, `supabase/roles.sql`, `supabase/seeds/`, `20260101001000_settings_of_the_project.sql` |
| A bucket of the settings, with the files of a folder and their metadata (`[storage.buckets]`) | `supabase/brand/`, `supabase/brand.metadata.json` |
| The tokens of another sign-in service (`[auth.third_party]`) : an OpenID Connect issuer of the suite, a table its people write under row level security (`auth.jwt() ->> 'sub'`) | `scripts/issuer.mjs`, `tests/support/issuer.ts`, `20260101001000_settings_of_the_project.sql` |
| Tokens which REST, Auth, Storage and the functions must refuse, and the words of each | `tests/tokens.test.ts` |
| A view with `security_invoker`, a second exposed schema (`reporting`) | same file, `api.schemas` of `config.jsonc` |
| Triggers (new user to profile, `updated_at`, activity log), RPC functions (scalar with a default, JSON, set-returning search, security definer, an error with a hint) | `20260101000100_functions_and_triggers.sql` |
| Row Level Security: own rows, membership through security definer helpers, a JWT claim, a restrictive policy, anon reads, INSERT WITH CHECK, UPDATE USING + WITH CHECK, a subquery on a table that has policies | `20260101000200_policies.sql` |
| Storage: a public bucket with size and type limits, a private bucket with per-folder policies | `20260101000300_storage.sql` |
| Realtime: publication, `replica identity full`, private channels authorised by `realtime.messages` policies, `realtime.send` | `20260101000400_realtime.sql` |
| pg_cron jobs, a database webhook through pg_net, Vault | `20260101000500_cron_webhooks_vault.sql`, `[db.vault]` of `config.jsonc` |
| A custom access token hook (claim `user_role`) | `20260101000600_auth_hook.sql`, `auth.hook.custom_access_token` of `config.jsonc` |
| The app's own way to send SMS : the hook `send_sms`, here a function which keeps the codes | `20260101000900_aggregates_and_own_sms.sql`, `auth.hook.send_sms` of `config.jsonc` |
| Aggregate functions in `select` (`count()`, `sum()`, `avg()`…), turned on as Supabase's docs say | `20260101000900_aggregates_and_own_sms.sql` |
| Auth: email confirmation by code, password, refresh, sign out, magic link, recovery, a change of email which both addresses confirm, anonymous, SMS codes, MFA with TOTP, the admin API, invites, OAuth (GitHub, fake keys), custom email templates | `config.jsonc`, `supabase/templates/` |
| Edge Functions: `Deno.serve` and `export default { fetch }`, `verify_jwt` on and off, CORS, `jsr:` and `npm:` imports, the caller's token passed on, `@supabase/server` with the secret key, a signed webhook (raw body), a database webhook target, function secrets ; `live` : an answer which comes in pieces, a WebSocket, a file beside the code, a task after the answer | `supabase/functions/` |
| Generated types | `src/database.types.ts` (`npm run gen:types`) |
| GraphQL (pg_graphql) : queries as each caller, variables, a mutation, errors | `20260101000800_graphql_and_queues.sql`, `src/services/graphql.ts` |
| Queues (pgmq) : a queue of jobs, the functions of `pgmq_public`, grants and row level security | `20260101000800_graphql_and_queues.sql`, `api.schemas` of `config.jsonc`, `src/services/jobs.ts` |

## Layout

```
supabase/            config.jsonc, migrations/, seed.sql, seeds/, roles.sql, templates/, functions/, brand/ (a bucket of
                     the settings) and brand.metadata.json, .env.example (the values of the env(…) of config.jsonc)
src/client.ts        the one import that changes
src/services/        the app's own code : what the tests call
src/database.types.ts
tests/*.test.ts      the groups : settings, rest, rpc, graphql, queues, auth, rls, storage, realtime, functions, types, cron,
                     tokens
tests/support/       env, settings (config.jsonc as the suite reads it), clients, fixtures (made again before each file),
                     golden answers, normalizer, mail, TOTP, PNG, issuer (tokens of the company directory)
tests/golden/        what Supabase answered (written by npm run test:record)
scripts/             write-env.mjs (.env.test.local from the target's status), run-tests.mjs, issuer.mjs (the company
                     directory : an OpenID Connect issuer, its key kept in .issuer/)
api_maker/           written by `api-maker supabase import` : config.toml, src/ (migrations, functions), types/,
                     reports/import.md, import.lock.json ; .run/ and data/ are the engine's (not committed)
```

## Run it on Supabase (record the answers)

Needs Node.js 22 or newer and Docker. The first `supabase start` pulls Supabase's images (a few GB).

```sh
npm install
npm run supabase:start          # supabase/.env and supabase/functions/.env from their examples, the directory, then Supabase
npm run env:supabase            # .env.test.local
npm run db:reset                # migrations + seed.sql
npm run gen:types               # src/database.types.ts from the database
npm run typecheck
npm run test:record             # TARGET=supabase RECORD=1 : writes tests/golden/
npm run test:supabase           # compares with what was just recorded : must be green, twice
npm run supabase:stop           # removes this project's containers and volumes (images stay)
```

Studio and analytics are off in `config.jsonc`. `supabase:start` makes the two `.env` files first : `supabase/.env` holds the values of
`[db.vault]`, written into Vault when the database is made, and `supabase/functions/.env` the secrets of the functions. It then starts
the company directory of the suite (`scripts/issuer.mjs`), an issuer of OpenID Connect at `http://127.0.0.1:54330/directory` : Supabase
reads its keys when it starts. `supabase:stop` stops the directory too.

Auth reads the mail templates when it starts, from the gateway : when it was faster than the gateway, the mails have
Supabase's own texts and the suite finds no code in them. `docker restart supabase_auth_teamboard` reads them again.

A database kept by `npx supabase stop` has not run a migration added since : PostgREST can not read its schemas then
(`schema "pgmq_public" does not exist`) and `supabase start` stops again. Start once without PostgREST, reset, and start
again : `npx supabase start -x postgrest`, `npm run db:reset`, `npx supabase stop`, `npm run supabase:start`.

## Run it on API Maker

`api_maker/` is what `npx api-maker supabase import --convert-only` wrote from `supabase/` (100 % : `api_maker/reports/import.md`).
Supabase's stack stays stopped (`npm run supabase:stop` keeps nothing ; `npx supabase stop` keeps its data). The engine
takes Supabase's ports, so `.env` does not change.

```sh
export REDIS_URL=redis://127.0.0.1:6379      # a Redis of this machine ([redis] url of api_maker/config.toml)
npm run env:files                             # supabase/.env and supabase/functions/.env from their examples
npm run issuer:start                          # the company directory : API Maker reads its keys when it starts
# [db] of api_maker/config.toml : `docker = true` lets the engine start its own PostgreSQL (the image supabase/postgres),
# with Supabase's schemas, the migrations and seed.sql ; `url = …` uses an existing database.
npx api-maker project start                   # the engine of api_maker/, in the background (log : api_maker/.run/engine.log)
npm run env:api-maker                         # .env.test.local from `api-maker supabase status -o env` (the same names)
npx api-maker supabase gen types typescript --schema public,reporting > /tmp/types.ts
TYPES_FILE=/tmp/types.ts SLOW=1 npm run test:api-maker    # every group ; or one : npm run test:api-maker -- rest
npx api-maker stop
npm run issuer:stop
```

One command does all of it for a build of the engine, in a copy with ports of its own, and leaves nothing behind. It is a step of
`scripts/test-all/run.sh supabase` :

```sh
scripts/on-api-maker.sh <api_maker_be>/target/<profile>/api_maker_be        # or some groups : … rest auth
```

Before the engine's npm package carries the `project` verbs, a build of API Maker's sources runs the same commands :
`AM_ENGINE_PATH=<api_maker_be>/target/<profile>/api_maker_be npm run env:api-maker`, and
`$AM_ENGINE_PATH project start` (each verb is `api_maker_be project <verb>`).

Every group is green on API Maker (29 Dec 2026) : 13 files, 191 tests, with Supabase's stack stopped and the
engine on its own PostgreSQL (`[db] docker`).

## How the comparison works

- Each test file starts from the same data: `tests/support/fixtures.ts` empties the tables and buckets (through the
  service role and the RPC `reset_sample_data`), deletes every user, and makes alice, bob, carol, dave and erin,
  two teams, three projects, six tasks, labels and comments again, through the APIs.
- Each case records the parts a client relies on: status, count, rows, the error's code and message.
- `tests/support/normalize.ts` replaces what changes at every run: known ids by name (`<alice>`, `<team:rocket>`),
  other UUIDs by number, times, JWTs, signed-URL tokens, the API's address, and keys random by nature.
- The group `settings` reads `supabase/config.jsonc` and the files beside it (`roles.sql`, `seeds/`, `brand/`, `.env`),
  and checks that the target serves what they say. The answers a client reads of them (a bucket, its files, the answers to
  the directory's tokens) are recorded too.
- The group `tokens` sends 35 tokens to REST, Auth, Storage and a function with `verify_jwt` : malformed, signed with
  another key, of another algorithm, expired… Each service refuses them in its own words, which are recorded. Left out on
  purpose : a token which names another `iss` but is signed by the directory's key. Supabase's PostgREST, Storage and Edge
  Runtime take it ; API Maker refuses it, the key of an issuer signing the tokens of that issuer alone.
- Not in the sample : `[api] enabled = false` and `auto_expose_new_tables = false` (every answer would change), and the
  variables of one function in `supabase/functions/<name>/.env` (`supabase functions serve` reads them, `supabase start`
  does not). The engine's own tests hold them.
- `SLOW=1` adds the cron group (waits up to a minute for pg_cron).

All secrets here are fake and local (`sample-…-not-real`).

## Versions

The answers in `tests/golden/` were recorded on 14 Dec 2026 (step P0), green on three runs in a row (the record and two
comparisons, `SLOW=1`, 9 files, 120 tests each). Those of `graphql` and `queues` were recorded on 15 Dec 2026, then the
whole suite was green twice (`SLOW=1`, 11 files, 130 tests). The aggregates, the app's own SMS, the change of email and the
function `live` (13 tests) were recorded on 16 Dec 2026, then the whole suite was green twice (`SLOW=1`, 143 tests). The
group `settings` (6 tests) came the same day, with `config.toml` turned into `config.jsonc` by `supabase config convert` :
no recorded answer changed, 149 of 149 on Supabase. The settings of the project (`[db.vault]`, `roles.sql`, seed files, a
bucket of the settings, the tokens of another sign-in service : 7 tests) and the group `tokens` (35 tests) were recorded
the same day, in the evening : 191 of 191 on Supabase, no earlier recorded answer changed but the list of buckets and the
types (the new bucket, the new tables). On 29 Dec 2026 all of it was recorded anew with the versions below, 191 of 191 : two
answers and one type of a view were other ones (`move` of Storage says `Id` and `Key` too, the settings of Auth a field more,
a view which counts gives numbers which are never empty).

| What | Version |
|---|---|
| Supabase CLI (`supabase` on npm) | 3.8.0 |
| `@supabase/supabase-js` (and postgrest-js, auth-js, storage-js, realtime-js, functions-js) | 2.121.0 |
| Images `supabase start` used | `supabase/postgres:17.12.0.012`, `gotrue:v2.200.0`, `postgrest:v16.8`, `realtime:v2.194.4`, `storage-api:v1.112.34`, `edge-runtime:v1.77.8` |
| Node.js, vitest, TypeScript | 24.22.3, 5.1.2, 6.0.3 |

What the recording taught the sample (each fixed in the sample, never in a golden file):

- Auth turns phone sign-in off without an SMS provider : `config.jsonc` has a fake `auth.sms.twilio`, and the test
  number of `auth.sms.test_otp` sends nothing.
- `[db.vault]` writes its secrets before the migrations : `seed.sql` does not write them any more (a second secret of the
  same name fails).
- Supabase reads the keys of the issuers of `[auth.third_party]` when it starts : the directory answers before.
- Auth names the key id of a token it does not know in its refusal : the directory's key id is the same on every machine
  (`directory-1`).
- storage-js gives the metadata of a file in camelCase (`used_in` becomes `usedIn`), and the CLI types a text file it
  uploads `text/plain; charset=utf-8`.
- The fixtures leave the buckets of the settings as they are : the stack makes them, with their files, when it starts.
- Auth gives the first token after it starts an `aud` which is a list, every later one a text : the setup signs in once
  (`tests/support/fixtures.ts`).
- Realtime says a channel gets the changes of a table in a `system` message ("Subscribed to PostgreSQL") after the
  channel is subscribed : `watchTasks` waits for it, and each test keeps the changes of the row it changed (the
  setup's own inserts can still be on their way).
- vitest 4 makes npm 11 fail while it resolves peer dependencies (`Cannot read properties of null (reading
  'edgesOut')`) : the sample uses vitest 5.
- The gateway of the CLI checks no key : a request without a key, or with a wrong one, is served as a visitor (200).
  Supabase's hosted gateway answers 401 « No API key found in request », as API Maker does : no test sends a request
  without a key.
