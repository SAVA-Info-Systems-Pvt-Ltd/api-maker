---
name: api-maker-moving-from-supabase
description: "Moves an app off Supabase onto this server : imports supabase/ into api_maker/, keeps supabase-js and the database, proves each answer, clears the import report. Use when moving from Supabase or fixing its import report."
metadata:
  written-by: server
  note: "Written again on every commit. To change it, copy the folder under another name."
---

# Moving from Supabase

The engine answers Supabase's APIs (`/rest/v1`, `/auth/v1`, `/storage/v1`, `/realtime/v1`, `/functions/v1`,
`/graphql/v1`) on a PostgreSQL with Supabase's schemas, from the project's `api_maker/` folder. The app keeps
supabase-js and its code : the URL and the keys keep Supabase's names. Nothing in `supabase/` changes, so going back
is one variable.

## The steps

1. **Look** at `supabase/` : its settings (`config.jsonc`, or the `config.toml` of an older Supabase CLI),
   `migrations/`, `seed.sql`, `functions/`. Write nothing yet.
   A project hosted on supabase.com is pulled into the folder first :
   [its steps](https://docs.apimaker.dev/v4/docs/supabase/hosted.html).
2. **Report first** : the dry run says what each statement of the migrations becomes, and the score. Show the score
   and the list *Needs a look* to the person.
3. **Import** : the whole move : a restore point, `api_maker/` written from `supabase/`, the engine's own copy of the
   database. A file the person changed stays theirs : the importer's version goes beside it (`<file>.import`).
4. **Run** the engine, and point the app at it (part `commands`). Its keys are the project's keys.
5. **Prove** : the app's own tests against the engine, then shadow mode, where Supabase still answers and each read
   is tried on the engine too (part `prove-it`).
6. **Fix** each line of *Needs a look* (part `import-report`), then import again.
7. **Go live** : the same folder on the server, its secrets and the person's own provider of mails and SMS set there
   (part `going-live`).

Going back : `API_MAKER=off` in the environment makes the client plain supabase-js against Supabase.
`npx api-maker supabase restore` puts the project back as it was before the move.

## What goes where

| On Supabase | Here |
|---|---|
| Tables, views, functions, policies (RLS) | The same database : PostgreSQL applies the policies, each request runs as the caller's role |
| `supabase/migrations` | `api_maker/migrations/`, applied with Supabase's history |
| Auth : email, phone, OAuth, ID tokens, SAML, passkeys, MFA | `/auth/v1`, the same users in `auth.users` |
| Storage : buckets, image transforms, resumable uploads, S3 | `/storage/v1`, the same buckets ; the files in a folder or the person's S3 bucket (`[storage] backend`) : `npx api-maker supabase storage pull` brings them from Supabase |
| GraphQL (pg_graphql) | `/graphql/v1`, as the caller's role ; pg_graphql turned on by a migration, as on Supabase |
| Queues (pgmq) | `supabase.schema('pgmq_public').rpc(…)`, `pgmq_public` in `[api] schemas` ; the panel's page Queues |
| Realtime | WebSocket events of the account, one per table of the publication ; clients of both hear the changes |
| Database webhooks | WebSocket events the engine delivers (`[webhooks] mode = "events"`), or pg_net as before |
| Edge Functions | `api_maker/edge_functions/` : served at `/functions/v1` by Deno in a sandbox of the project, as they are ; never custom APIs. What they may do : the panel's Sandbox Settings, tab *Edge Functions* |
| Secrets of the functions | `api_maker/edge_functions/.env`, the owner's only, never committed ; code reads them with `g.sys.system.getSecret` too |
| pg_cron jobs, Vault secrets | Kept in PostgreSQL : they run there |
| Mails and SMS of Auth, Mailpit | On a developer's machine the engine's mail catcher (Mailpit's API, the same port) ; on the Internet the project's own provider (part `going-live`) |
| Studio | The admin panel : one tile *Supabase* on its dashboard opens the project's pages |

## Rules

- Never change `supabase/` while both run : the move goes back with one variable.
- The project's account is `[project] admin_path` of `config.toml` (`admin` by default). Its items are files of
  `api_maker/src/` : the files are the truth, a save in the panel is written back to them.
- An Edge Function stays an Edge Function : never turn one into a custom API. New logic of the server may be a
  [custom API](https://docs.apimaker.dev/v4/docs/apis-all/custom-apis/user-created-custom-api.html).
- Secrets are named, never written into a committed file : the person sets them on each machine.
- The tables stay on PostgreSQL : the engine serves Supabase's APIs on PostgreSQL only. Never rewrite a policy to
  make a test pass ; say it to the person.
- What does not work the same is said, with the way around it (part `differences`), never hidden.
- Security first : the [checklist before going live](https://docs.apimaker.dev/v4/docs/security/go-live.html) holds for
  what the move adds.
- Where this folder of skills has more of the server's (`am-writing-code`, `am-securing-apis`, `am-editing-items`…),
  open the one of the job too.

## In a repository

```bash
npm install @sava-info-systems/api-maker-client
npx api-maker supabase import --plan
npx api-maker supabase import
npx api-maker dev
npx api-maker supabase status -o env
```

In a file which imports supabase-js, one line may change (`createClient` takes the same arguments) :

```ts
import { createClient } from '@sava-info-systems/api-maker-client'
```

An app with its session in cookies (Next.js, SvelteKit, Nuxt) imports from `@supabase/ssr` : its functions keep their
names too.

```ts
import { createServerClient } from '@sava-info-systems/api-maker-client/ssr'
```

The import may also stay as it is : the engine answers on Supabase's URL. Run the app's tests as before ; read
`api_maker/reports/import.md` ; `npx api-maker supabase doctor` checks the machine, the database and the ports.

## Parts

| Part | What |
|---|---|
| [commands](references/commands.md) | every Supabase command with `npx api-maker` in front, and what `status` prints |
| [import-report](references/import-report.md) | the report, its score, and how each *Needs a look* is fixed |
| [prove-it](references/prove-it.md) | tests, shadow mode, the clients of the other languages |
| [going-live](references/going-live.md) | the server : the folder, its secrets, mails and SMS, the keys |
| [differences](references/differences.md) | what is not done the same, and the way around it |

The docs of the move, page by page : [Move from Supabase](https://docs.apimaker.dev/v4/docs/supabase/index.html).
