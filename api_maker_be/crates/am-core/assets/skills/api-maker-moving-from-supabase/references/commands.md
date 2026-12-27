# Commands

Put `npx api-maker` in front of a Supabase command : `supabase status -o env` becomes
`npx api-maker supabase status -o env`. `--dir=<folder>` names the `api_maker` folder ; by default `./api_maker`.

| Supabase CLI | Here |
|---|---|
| none | `npx api-maker supabase import` : the whole move : a restore point (the commit, an archive of the database), `api_maker/` written from `supabase/`, the engine's own copy of the database, started ; `--plan` says what it would do and what to answer first ; `supabase migrate` is the same command |
| none | `npx api-maker supabase import --convert-only` : only `api_maker/` written from `supabase/` (after a change of `supabase/`) ; `--dry-run` prints the report and writes nothing |
| `supabase init` | `npx api-maker supabase init` : the folder, then `api_maker/` written (`import --convert-only`) |
| none | `npx api-maker supabase restore` : back to the restore point : the code at its commit, `api_maker/` moved away, `--database` puts the archive back ; `--list` |
| `supabase start`, `stop` | `npx api-maker supabase start`, `stop` : the engine, in the background |
| `supabase status` | `npx api-maker supabase status` (`-o env`, `-o json`) : Supabase's names |
| `supabase gen types typescript` | `npx api-maker supabase gen types typescript` (`--schema public,other`) : the same file |
| `supabase migration new`, `list`, `up` | The same verbs : `supabase/migrations/`, written in Supabase's history |
| `supabase db reset` | The same verb (`--no-seed`) : the database made again from the migrations and the seed, what it held is gone. Only the one the engine runs in Docker for this folder, never the one of a server |
| `supabase test db`, `test new` | The same verbs : the pgTAP tests of `supabase/tests`, run by pg_prove in Docker (`--db-url` names another database) |
| `supabase functions new`, `list`, `serve` | The same verbs : `serve` runs the engine, which serves every function |
| `supabase secrets set`, `list`, `unset` | The same verbs : `api_maker/edge_functions/.env` ; `list` shows a digest of each value, never the value |
| none | `npx api-maker supabase doctor` : the folder, the database, Redis, the ports, what the functions run in (Docker or Deno), how mails and SMS go out |
| none | `npx api-maker hook new send-email --provider=resend`, `hook new send-sms --provider=twilio` : the mails and SMS of Auth with the project's own provider ; `hook list` |

The engine's own verbs : `npx api-maker dev` (in the foreground), `npx api-maker project start` (in the background,
its log in `.run/engine.log`), `npx api-maker stop`, `npx api-maker status`, `npx api-maker logs`,
`npx api-maker doctor`. A Supabase verb the engine does not have says so, and names the nearest one.

Exit codes : `0` done, `1` a check found problems, `2` the command could not be done.

## What status prints

`-o env` prints what `supabase status -o env` prints, so `.env` keeps its names :

| Name | What |
|---|---|
| `API_URL`, `REST_URL`, `FUNCTIONS_URL` | the addresses of the engine |
| `DB_URL` | the database |
| `ANON_KEY`, `SERVICE_ROLE_KEY` | the legacy keys (JWTs) |
| `PUBLISHABLE_KEY`, `SECRET_KEY` | the new keys |
| `JWT_SECRET` | what the legacy keys and tokens are signed with |
| `STORAGE_S3_URL`, `S3_PROTOCOL_REGION` | the S3 protocol of Storage, with its two keys |
| `MAILPIT_URL` | the mail catcher |

The keys are the project's own : the import keeps the ones of a local Supabase project, else the engine makes them
once (`api_maker/data/keys.json`, never committed).

## The secrets of the functions

```bash
npx api-maker supabase secrets set STRIPE_KEY=sk_test_123 WEBHOOK_SECRET=abc
npx api-maker supabase secrets set --env-file ./supabase/.env.production
npx api-maker supabase secrets list
npx api-maker supabase secrets unset WEBHOOK_SECRET
```

Names which start with `SUPABASE_` are the engine's : they are skipped, as Supabase skips them. The functions read a
new value within seconds, with no restart.

The docs : [The command line](https://docs.apimaker.dev/v4/docs/supabase/cli.html).
