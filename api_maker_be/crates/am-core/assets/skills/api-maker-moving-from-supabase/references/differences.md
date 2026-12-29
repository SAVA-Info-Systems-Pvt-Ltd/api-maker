# What is not done the same

Say each one that touches the app, with its way around.

| Supabase | Here | Way around |
|---|---|---|
| Edge Functions | The same Deno, a process for each in a sandbox of the project (Docker ; without it, processes of the server), with the permissions a function has on Supabase : streams, WebSockets, background tasks, `npm:`, `jsr:`, `https:` imports, private packages (`.npmrc`), `Supabase.ai` | `Deno.openKv` and `Deno.cron` are not there : part `import-report` |
| The mail server of supabase.com, for tests | Not there : the project's own provider sends the mails and SMS ; a developer's machine keeps them in the mail catcher | `npx api-maker hook new send-email --provider=resend`, `hook new send-sms --provider=twilio` : part `going-live` |
| `/rest/v1` on PostgreSQL | The same grammar, PostgreSQL applies the policies ; `sum()`, `avg()`… in `select` with `[api] aggregates = true` (or the setting of the database Supabase's docs say) | for SQL the grammar can not say : a function called with `rpc`, or the plain query of the server's own APIs |
| Tables on another database (MySQL, MongoDB…) | Not served : Supabase's APIs run on PostgreSQL only | keep the project's tables on PostgreSQL ; the generated APIs of the account serve the other databases |
| Realtime | The same protocol of channels ; the changes come from the database's feed | `wal_level = logical` on the database (`doctor` checks it) |
| Database webhooks | Delivered by the engine from the changes of the table | `[webhooks] mode = "database"` keeps pg_net, as before |
| Studio | The admin panel and its Supabase section | none needed |
| Hosted extras (branching, the Management API, logs explorer, the edge network) | Not served | the server's own logs, its deploy |
| `explain()` | Off until it is turned on, as on Supabase | `alter role authenticator set pgrst.db_plan_enabled = 'true'; notify pgrst, 'reload config';` where people build, not on the Internet |
| Codes by WhatsApp, Web3 wallets | Not there | codes by SMS, passkeys |
| `[auth.rate_limit]` of the settings in `supabase/` | Counted once people reach the project from the Internet, with `[auth.rate_limit] enabled = true` in `api_maker/config.toml` (an import writes it) ; `email_sent`, `sms_sent` are not counted | the web server in front must say who asks (`X-Forwarded-For`) ; the provider counts what goes out |
| Names of files | Any letters are kept ; Supabase refuses other letters than a to z | none needed |
| Auth as an OAuth 2.1 server (`[auth.oauth_server]`) | The same : discovery, registration of programs, consent, tokens with PKCE, `supabase.auth.oauth` | none needed ; an Edge Function which is an MCP server needs `SB_JWT_ISSUER` in `supabase/functions/.env` with the project's own address |
| `auth.third_party` (tokens of Firebase, Auth0, Cognito, Clerk, WorkOS, an issuer of one's own) | Taken by `/rest/v1`, `/graphql/v1`, Storage, Realtime, the functions ; not by `/auth/v1`, as on Supabase | none needed ; the engine must reach each issuer's `/.well-known/openid-configuration` |
| Analytics and vector buckets, older versions of a file, files which go by themselves | Not there | `pgvector` in the database, a cron job which removes files |
| SAML single sign-on | Signed responses with the keys of the provider's metadata ; SHA-1 refused ; requests are signed with SHA-256 | sign with SHA-256 at the provider ; `[auth.saml] allow_encrypted_assertions = true` for encrypted ones |

A setting of `supabase/` which does nothing here is named by the import report and by `npx api-maker doctor`, with what to do
instead : read them out to the person.

The whole list : [Compatibility](https://docs.apimaker.dev/v4/docs/supabase/compatibility.html#not-yet). A difference
found on the way, and in no list, is said to the person with what was seen : never hidden, never fixed by changing
`supabase/`.
