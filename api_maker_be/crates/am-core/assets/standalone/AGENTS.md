# Guide for AI agents

This repository is one account of a backend. Every table of the connected databases already has
secure APIs : `/api/schema/<user path>/<instance>/<database>/<table>` (get all, get by id, query, count, aggregate,
distinct, save, master save, update, replace, delete ; `/api/gen/…` without the schema). Never write a custom API for
plain CRUD : shape these with schemas, settings, groups and hooks. Custom APIs : `/api/custom-api/<user path><path>`.
Secrets and the settings of the installation are not in git : ask the person.

## Rules that always hold

- Never edit what the server writes : this block, its skill (`.agents/skills/api-maker-moving-from-supabase/`,
  `.claude/skills/api-maker-moving-from-supabase/`), `am-types/types.ts`, `src/types/db-interfaces.d.ts`,
  `localClient.js`, `package.json`, `tsconfig.json`, `src/api_security_report/`, `src/auto_increments/`.
- Two gates guard every API. The application token (`x-am-authorization`, an API user) and its groups decide which
  APIs it calls. The person token and the settings of a table (`rowAccess: 'owner'`), or a pre hook, decide which rows.
- Never skip a finding of the security report : skipping is the team's decision, on the report page.
- Code is TypeScript or JavaScript. An API and all its hooks run on one runtime (Node.js, Bun or Deno).
- After every change : save it, read what the server answers, run the test cases.

## Make a change live

- `npm run start` runs `localClient.js` (settings : `local-client.config.js`, made from
  `local-client-sample.config.js` with a sync token of the user profile) : `src/` and `tsconfig.json` sync both ways.
  A saved file sends its item's folder, compiled and validated as in the admin panel ; a refusal prints
  `✗ Not applied on server : <errors>`. Deleting an item's folder deletes the item.
- Without it : commit, push, Pull on the Git page of the admin panel. A pull then runs the migration scripts the
  environment has not run.
- `npm run test` runs the test cases on the server with this folder's code (`-- <name>`, `--no-sync`, `--push`,
  `--bail`, `--json out.json`) : exit 0 passed, 1 failed, 2 incomplete ; coverage in `coverage/lcov.info`.
- `npm run security` scans the account now and lists what is open.

## Skills : open the one that fits before you start

A skill is a folder : `SKILL.md` (its steps), and parts in `references/`. Read `SKILL.md`, then only the part a step
needs. Tools which know skills list them by themselves.

| Job | Skill |
|---|---|
| Move an app from Supabase : import, prove, fix its report | `.agents/skills/api-maker-moving-from-supabase/SKILL.md` |

`.claude/skills/` holds the same files. A folder of skills without `written-by: server` in its head is the team's own :
the server never writes, moves or deletes it.

## Docs

`https://docs.apimaker.dev/ai/typescript/llms.txt` lists every page, with the code in TypeScript. Each page is
Markdown at its address with `.md` for `.html`, and with `.typescript.md` when it shows code. Start with
`/v4/docs/cheat-sheet.typescript.md` (URLs, headers, query params, schema options, `g`), `/v4/docs/schema/schema.md`,
`/v4/docs/Git/git.md`, `/v4/docs/test-cases/test-cases.typescript.md`.
