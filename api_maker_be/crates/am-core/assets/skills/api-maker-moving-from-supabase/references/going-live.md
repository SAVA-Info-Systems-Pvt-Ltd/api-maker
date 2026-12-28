# Going live

The same `api_maker/` folder runs on the server : its settings and items are committed, its secrets are not.

## The folder

- `config.toml`, `migrations/`, `edge_functions/`, `src/` : committed, they go with the app.
- `.run/`, `data/`, `.env.secrets`, `edge_functions/.env` : the engine's and the machine's own, never committed
  (`.gitignore` of the folder says so).
- The keys are in `data/keys.json`, made once per machine unless the environment gives them. To keep the keys the
  app was built with, give the engine the same ones on the server (the names `supabase status -o env` prints, with
  `SUPABASE_` in front), never in a committed file.
- Back up what is not committed together with the database : `data/` (with `vault_root.key`, the key of Vault),
  `.env.secrets` and `edge_functions/.env`. Without them nobody can read the secrets of Vault after a restore, the keys of
  the project are others, and no mail goes out.
- The copy of the database is its whole Docker volume, taken while the engine and the database are stopped
  ([the commands](https://docs.apimaker.dev/v4/docs/supabase/production.html#backups)). A server made from a `pg_dump` is
  not the same : the rights which `revoke` took away are back, so a function for the server alone is open to everyone, and
  queues and GraphQL are missing.

## Secrets

Set them on the server, as they were set on Supabase's dashboard :

```bash
npx api-maker supabase secrets set --env-file ./production.env
```

The functions and the code of the account (`g.sys.system.getSecret('NAME')`) read the same values. The page
*Secrets* of the panel shows each name, where it comes from, and a digest of its value ; never the value.

## Mails and SMS

The project's own provider sends the mails and SMS of Auth, as for an app with real users on Supabase (the mail server
built in there is for tests). On a developer's machine nothing has to be set : the mail catcher (Mailpit's API) keeps
every mail and SMS. On the Internet without a provider, a mail or an SMS is refused, and the log says what to set.

```bash
npx api-maker hook new send-email --provider=resend     # or sendgrid, postmark, smtp, http
npx api-maker hook new send-sms --provider=twilio       # or messagebird, vonage, textlocal, http
npx api-maker supabase secrets set RESEND_API_KEY=… MAIL_FROM='My App <hello@example.com>'
npx api-maker hook list                                 # the hooks of Auth, and why one can not be called
```

Each writes an Edge Function (`send-email`, `send-sms`), switches its hook on in `config.toml` (`[auth.hook.send_email]`)
and makes the secret its calls are signed with. A hook written for Supabase works as it is. The function is sent the
mail ready to go (`email_data.mails` : the project's templates, the code, the link) and the text of the SMS (`sms.text`).

The code brings the function to the server, not its secret : on the server the same `hook new` makes the secret of
that machine, then `secrets set` gives it the keys of the provider. `npx api-maker doctor` names the ones which are missing.

| `[mail] sending` | Where mails go |
|---|---|
| `catcher` | kept by the mail catcher only : the default on a developer's machine |
| `hook` | to the project's own provider : the default when the hook is on |

`[sms] sending` is `catcher` or `hook`. Every setting : [Mail and SMS](https://docs.apimaker.dev/v4/docs/supabase/mail.html#settings).
Send a test mail and a test SMS from the page *Mail and SMS* of the panel first.

The other hooks of Auth (`custom_access_token`, `before_user_created`, `after_user_created`,
`password_verification_attempt`, `mfa_verification_attempt`) are called as on Supabase.

## An app which renders on its server

Next.js, SvelteKit and Nuxt have one public URL for their server and the browsers. Where the app imports the engine's
client and runs next to the engine, two variables of its environment keep what its server asks inside its process. The
browsers go on over HTTPS.

```bash
API_MAKER=local
API_MAKER_PROJECT=/srv/my-app/api_maker      # the folder of the project
```

## Before the switch

- Every line of *Needs a look* is fixed or said (part `import-report`).
- Shadow mode showed no difference while the app was used (part `prove-it`).
- The [checklist before going live](https://docs.apimaker.dev/v4/docs/security/go-live.html) for the server itself.
- The keys are the server's own : a project of the Supabase CLI starts with keys which are public. New ones, HTTPS, a
  service which starts at boot, backups : [On your own server](https://docs.apimaker.dev/v4/docs/supabase/production.html).
- The engine does not count the tries of a sign-in : set a limit on `/auth/v1` in the web server in front.
- A trigger or a cron job which calls an Edge Function (`net.http_post`) uses the public address on the server :
  `host.docker.internal` works on a developer's machine, and stops at the firewall of a server.
- The person knows how to go back : `API_MAKER=off`.
