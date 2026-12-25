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
| `explain()`, `geojson()`, the OpenAPI document of `/rest/v1/` | Not served | `explain …` and `st_asgeojson(…)` in SQL, the types of `gen types` |
| A phone as the second factor, codes by WhatsApp, Web3 wallets, sign-in with X | Not there | TOTP, WebAuthn, passkeys, codes by SMS, the other OAuth providers |
| `[auth.captcha]`, `[auth.rate_limit]`, `[auth.sessions]`, `password_requirements` of the settings in `supabase/` | Not read : say it to the person | a limit on `/auth/v1` in the web server in front, a check in a hook of Auth |
| Auth as an OAuth 2.1 server (`[auth.oauth_server]`) | The same : discovery, registration of programs, consent, tokens with PKCE, `supabase.auth.oauth` | none needed ; an Edge Function which is an MCP server needs `SB_JWT_ISSUER` in `supabase/functions/.env` with the project's own address |
| `auth.third_party` (tokens of Firebase, Auth0, Cognito, Clerk, WorkOS, an issuer of one's own) | Taken by `/rest/v1`, `/graphql/v1`, Storage, Realtime, the functions ; not by `/auth/v1`, as on Supabase | none needed ; the engine must reach each issuer's `/.well-known/openid-configuration` |
| `listV2()` of Storage, analytics and vector buckets | Not there | `list()`, `pgvector` in the database |
| SAML single sign-on | Signed responses with the keys of the provider's metadata ; SHA-1 refused | sign with SHA-256 at the provider ; encrypted assertions are not read |

The whole list : [Compatibility](https://docs.apimaker.dev/v4/docs/supabase/compatibility.html#not-yet). A difference
found on the way, and in no list, is said to the person with what was seen : never hidden, never fixed by changing
`supabase/`.
