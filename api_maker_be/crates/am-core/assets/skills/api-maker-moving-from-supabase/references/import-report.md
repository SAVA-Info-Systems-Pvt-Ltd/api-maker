# The import report

`npx api-maker supabase import` reads `supabase/` and writes `api_maker/` (`--convert-only` : that alone, without the
rest of the move). `api_maker/reports/import.md` says what each statement of the migrations became ;
`reports/import.json` says the same for programs. The panel shows it on the page *Import report* of its Supabase
section.

## What each statement becomes

| Status | What it means |
|---|---|
| Served | The engine answers it : a table or a view on `/rest/v1`, a function on `/rest/v1/rpc`, a policy PostgreSQL applies, a bucket, a table of the realtime publication. |
| Kept | It stays in PostgreSQL and works there : triggers, cron jobs, Vault secrets, data, database webhooks in `database` mode. |
| Needs a look | A person decides. The line says why. |

The score on top is the share that works as it did on Supabase. The values of Vault secrets are never in the report.

## Each "Needs a look"

| The report says | Fix |
|---|---|
| A role made in this database only (`create role`) | The role exists where the migration ran. On another database, make it there the same way. Requests run as `anon`, `authenticated` or `service_role` : a role of your own needs a group of the account only when the server's own APIs must know it. |
| An Edge Function uses `Deno.openKv` | Keep the data in a table, or in the cache through a custom API. |
| … uses `Deno.cron` | A pg_cron job in a migration, or a [scheduler](https://docs.apimaker.dev/v4/docs/apis-all/schedulers/user-created-schedulers-api.html) of the account. |
| … uses `Deno.Command` (other programs, which Supabase runs none of) | In the panel's Sandbox Settings : tab *Edge Functions*, *Run other programs*, *Only* the program ; then install it in the Dockerfile of Deno (tab *Languages*, JavaScript / TypeScript, Deno). |
| … uses `Supabase.ai` with another model than `gte-small` | As on Supabase : the secret `AI_INFERENCE_API_HOST`, the address of an Ollama or of a server which answers as OpenAI (`mode: 'openaicompatible'`, its key in `AI_INFERENCE_API_KEY`). The embeddings of `gte-small` need nothing : they are the ones Supabase makes, so the vectors of the database stay valid. |
| The functions ran on Deno 1 on Supabase | They run on Deno 2 here : call each one once, and read what the log says of one which does not start (`Deno.run` is `new Deno.Command` now). |
| `types/database.types.ts` was not written | The database did not answer : `npx api-maker supabase gen types typescript` writes it later. |

*Mails, SMS and the hooks of Auth* says who sends the mails and SMS, and what to set before people use the app on the
Internet (part `going-live`).

After a fix, import again : the score goes up, and the line leaves the report.

## Who owns a file

`api_maker/import.lock.json` keeps where each written file came from, and the hash of what was written. The importer
writes a file again only when it is still what it wrote. A file the person changed is theirs : the importer's
version goes beside it (`<file>.import`), and the report says so. Merge the two by hand, then delete `<file>.import`.

## What the import writes

| Path | From |
|---|---|
| `migrations/` | each migration, its SQL as it is |
| `edge_functions/<name>/`, `edge_functions/_shared/` | the Edge Functions and what they share, with their `deno.json`, import maps, `deno.lock` and `.npmrc` ; their `.env` stays where it is |
| `src/instances/`, `src/groups/` | the database of the project, and a group per role |
| `src/web_socket_events/` | a WebSocket event per table of the realtime publication, and per webhook |
| `types/database.types.ts` | the `Database` type, when the database answers |
| `config.toml` | when there is none : the name and the ports of the settings in `supabase/` |
| `.gitignore`, `AGENTS.md` | the folder's own |
