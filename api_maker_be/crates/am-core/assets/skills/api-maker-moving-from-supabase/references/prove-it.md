# Prove that the app works the same

Three checks, in this order. Report each to the person, with what differed.

## 1. The app's own tests

Run them as before, against the engine : the URL and the keys keep their names, so the tests do not change. A test
which fails on the engine and passes on Supabase is a difference : look in part `differences`, then say it.

## 2. Shadow mode

While Supabase still answers, each read is tried on the engine too, and every difference is kept. The client of
JavaScript does it ; the others do not yet.

```bash
API_MAKER_SHADOW=1 npm run dev
```

Supabase's answer goes to the app, as before. The same read goes to the engine, and a difference (its status, or the
first value which differs, as a path like `$[0].title`) is kept in `api_maker/.run/shadow.log`. The page
*Shadow mode* of the panel lists them. Writes are never sent twice.

When the list stays empty while the app is used, the reads are the same.

## 3. The panel

One tile *Supabase* on the dashboard of the project's account opens its pages :

| Page | What it shows |
|---|---|
| Overview | the addresses and the keys (the secret ones in part) |
| Auth | how people sign in, the users |
| Storage | buckets, files, the S3 protocol |
| Edge Functions | each function, its file, `verify_jwt`, whether it runs and where (their sandbox, or why there is none), the last lines it wrote |
| Realtime | the tables which send their changes, the channels |
| Secrets | the secrets of the functions : names and digests, read only |
| Mail and SMS | how the mails and SMS of Auth go out, a test of each, the messages the catcher keeps |
| Import report | the report of the last import |
| Policies | row level security of each table |
| Webhooks | the database webhooks and their deliveries |
| Shadow mode | the differences seen |
| GraphQL, Queues | turned on there, a query, the messages of a queue |

The page *Secret Management* of the account shows the same secrets as a read-only card.

## Clients of the other languages

Each is the language's Supabase client, with the engine found or started next to the app ; `API_MAKER=off` sends
each back to Supabase.

| Language | Package | Start |
|---|---|---|
| JavaScript, TypeScript | `@sava-info-systems/api-maker-client` (npm) | `createClient(url, key)`, supabase-js's own ; `/ssr` : `createServerClient`, `createBrowserClient` of `@supabase/ssr` |
| Python | `api-maker-client` (PyPI) | `from api_maker_client import create_client` : `create_client(url, key)`, supabase-py's own |
| Go | `github.com/sava-info-systems/api-maker-client/v4` (Go modules) | `apimaker.EngineURL(url, apimaker.Options{})`, then supabase-go |
| Rust | `api-maker-client` (crates.io) | `api_maker_client::engine_url(&url, &Options::default())`, then any client |
| C# | `api-maker-client` (NuGet) | `ApiMakerClient.Create(url, key, options)` |
| Kotlin, Java | `dev.apimaker:api-maker-client` (Maven Central) | `createApiMakerClient(url, key) { … }` ; Java : `ApiMakerEngine.engineUrl(url)` |
| PHP | `sava-info-systems/api-maker-client` (Packagist) | `\ApiMaker\Engine::engineUrl($url)`, then any client |

The program of the engine : `AM_ENGINE_PATH=<program>`, else the one on the `PATH`, else `npx api-maker`.
