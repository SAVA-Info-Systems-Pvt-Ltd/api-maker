# API Maker project mode

This folder is the API Maker project of the app : the engine answers Supabase's APIs (`/rest/v1`, `/auth/v1`,
`/storage/v1`, `/realtime/v1`, `/functions/v1`) for it, from the files here.

- `config.toml` : the settings of the project. Those of `../supabase/` (`config.jsonc` or `config.toml`) are the defaults.
- `src/` : every item of the project as files (migration scripts, hooks, custom APIs, schedulers, WebSocket events,
  groups). The files are the truth : the engine reads them at start and when they change ; a save in the admin panel
  is written back here.
- `edge_functions/` : the Edge Functions, served at `/functions/v1/<name>`, run by Deno. They are not custom APIs : the
  admin panel shows them in its Supabase section.
- `types/database.types.ts` : the types of the database, as `supabase gen types typescript` writes them.
- `reports/import.md` : what the importer converted from `../supabase/`, kept, or wants a person to look at.
- `.run/` and `data/` are the engine's own (not committed).

Commands (put `npx api-maker` in front of a Supabase command) :

- `npx api-maker supabase import --convert-only` writes this folder again from `../supabase/` (`--dry-run` : the
  report only). `npx api-maker supabase import` is the whole move (a restore point, the database copied ; `--plan`
  first), `npx api-maker supabase restore` goes back.
- `npx api-maker supabase status -o env` prints the URLs and keys with Supabase's names.
- `npx api-maker supabase gen types typescript` prints the `Database` type.
- `npx api-maker dev` runs the engine in the foreground ; `npx api-maker project start` / `stop` in the background.
- `npx api-maker doctor` checks the machine, the ports and this folder.
- `npx api-maker hook new send-email --provider=resend` (or `send-sms --provider=twilio`) : the mails and SMS of sign-in
  go out with your own provider. On a developer's machine the mail catcher keeps them, nothing has to be set.

Code keeps using supabase-js (or API Maker's JavaScript client, the same client) against `SUPABASE_URL`.
