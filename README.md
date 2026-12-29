<div align="center">
  <a href="https://apimaker.dev">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="api_maker_fe/src/assets/brand/logo-dark.svg"/>
      <img width="240" src="api_maker_fe/src/assets/brand/logo-light.svg" alt="API Maker logo"/>
    </picture>
  </a>
</div>

<h1 align="center">API Maker® : the open source Supabase alternative, written in Rust</h1>

<p align="center">
  <strong>A drop-in replacement for Supabase. Keep <code>supabase-js</code>, change one import, run your app on your own server.</strong><br/>
  REST, Auth, Storage, Realtime, Edge Functions and GraphQL, answered by one self-hosted program written in Rust.<br/>
  Plus instant REST APIs for PostgreSQL, MySQL, MariaDB and MongoDB.
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-0C53A4?style=flat-square" alt="License: Apache 2.0"/></a>
  <a href="#move-a-supabase-project-in-three-commands"><img src="https://img.shields.io/badge/Supabase-drop--in%20replacement-3ECF8E?style=flat-square&logo=supabase&logoColor=white" alt="Drop-in replacement for Supabase"/></a>
  <img src="https://img.shields.io/badge/self--hosted-your%20server-555555?style=flat-square" alt="Self-hosted"/>
  <a href="#written-in-rust"><img src="https://img.shields.io/badge/written%20in-Rust-DEA584?style=flat-square&logo=rust&logoColor=black" alt="Written in Rust"/></a>
  <a href="https://www.npmjs.com/package/@sava-info-systems/api-maker"><img src="https://img.shields.io/npm/v/@sava-info-systems/api-maker?style=flat-square&label=npm&color=CB3837&logo=npm&logoColor=white" alt="npm version"/></a>
  <a href="https://hub.docker.com/r/savainfosystems/api-maker"><img src="https://img.shields.io/badge/Docker-amd64%20%7C%20arm64-2496ED?style=flat-square&logo=docker&logoColor=white" alt="Docker image for amd64 and arm64"/></a>
  <a href="https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker/stargazers"><img src="https://img.shields.io/github/stars/SAVA-Info-Systems-Pvt-Ltd/api-maker?style=flat-square&logo=github&color=555555" alt="GitHub stars"/></a>
  <img src="https://img.shields.io/badge/admin%20panel-Angular-DD0031?style=flat-square&logo=angular&logoColor=white" alt="Admin panel in Angular"/>
  <img src="https://img.shields.io/badge/code-TypeScript%20%7C%20JavaScript-3178C6?style=flat-square&logo=typescript&logoColor=white" alt="Custom APIs in TypeScript and JavaScript"/>
  <img src="https://img.shields.io/badge/databases-PostgreSQL%20%7C%20MySQL%20%7C%20MariaDB%20%7C%20MongoDB-2FB36A?style=flat-square" alt="PostgreSQL, MySQL, MariaDB and MongoDB"/>
</p>

<p align="center">
  <a href="https://apimaker.dev/supabase-alternative"><strong>Supabase alternative</strong></a> ·
  <a href="https://docs.apimaker.dev/v4/docs/supabase/index.html">Move from Supabase</a> ·
  <a href="https://docs.apimaker.dev/v4/docs/supabase/compatibility.html">Compatibility</a> ·
  <a href="https://docs.apimaker.dev">Documentation</a> ·
  <a href="https://apimaker.dev/videos">Videos</a> ·
  <a href="CONTRIBUTING.md">Contributing</a>
</p>

---

**API Maker** is a free, open source and self-hosted **backend engine written in Rust**, and a **drop-in replacement
for Supabase**. It answers Supabase's APIs on your own computer or server: `/rest/v1`, `/auth/v1`, `/storage/v1`, `/realtime/v1`,
`/functions/v1` and `/graphql/v1`. Your app keeps `supabase-js`. Your data stays in PostgreSQL. Your Row Level Security
policies still decide who reads what. Your users sign in with the passwords they already have.

It is also a backend of its own. Point it at **PostgreSQL, MySQL, MariaDB or MongoDB** and every table gets **secure
REST APIs at once**. Write the rest as **custom APIs, hooks, events and schedulers** in **TypeScript or JavaScript**.
Build, test, secure and deploy it all from the **admin panel**.

> [!TIP]
> **One command moves a Supabase project. One command brings it back.** Nothing is written to Supabase's own data.

<table>
  <tr>
    <td width="33%" valign="top">
      <h3>Keep supabase-js</h3>
      REST, Auth, Storage, Realtime, Edge Functions and GraphQL on the same paths. One import changes, or none.
    </td>
    <td width="33%" valign="top">
      <h3>One program</h3>
      One process in Rust answers every API, beside PostgreSQL and Redis. Deno starts for your Edge Functions.
    </td>
    <td width="33%" valign="top">
      <h3>Proven, not promised</h3>
      A Supabase app with 191 tests gives the same answers on API Maker as on Supabase, on macOS, Linux and Windows.
    </td>
  </tr>
  <tr>
    <td width="33%" valign="top">
      <h3>Instant REST APIs</h3>
      PostgreSQL, MySQL, MariaDB and MongoDB: every table answers secure REST APIs, with no code.
    </td>
    <td width="33%" valign="top">
      <h3>Your logic, your language</h3>
      Custom APIs, hooks, events and schedulers in TypeScript or JavaScript, in sandboxes on Node.js, Bun or Deno.
    </td>
    <td width="33%" valign="top">
      <h3>No plan, no meter</h3>
      Apache-2.0. You host it on your own server, in the country you choose. You pay for your server only.
    </td>
  </tr>
</table>

## Contents

- [Why teams leave hosted and self-hosted Supabase](#why-teams-leave-hosted-and-self-hosted-supabase)
- [Supabase alternatives, compared](#supabase-alternatives-compared)
- [How it works](#how-it-works)
- [Written in Rust](#written-in-rust)
- [Move a Supabase project in three commands](#move-a-supabase-project-in-three-commands)
- [Supabase, part by part](#supabase-part-by-part)
- [How the compatibility is proven](#how-the-compatibility-is-proven)
- [What is not there yet](#what-is-not-there-yet)
- [More than Supabase](#more-than-supabase)
- [Features](#features)
- [Supported databases, languages and clients](#supported-databases-languages-and-clients)
- [Quick start](#quick-start)
- [Your first API call](#your-first-api-call)
- [From one server to many](#from-one-server-to-many)
- [Repository layout](#repository-layout)
- [Build from source](#build-from-source)
- [Tests](#tests)
- [FAQ](#faq)
- [Contributing, security and support](#contributing-security-and-support)
- [License](#license)

## Why teams leave hosted and self-hosted Supabase

| | Supabase | API Maker |
|---|---|---|
| **Your app** | `supabase-js` | `supabase-js`, with one import changed (or none) |
| **License** | Apache-2.0 | Apache-2.0 |
| **Where it runs** | Supabase's cloud, or Docker Compose on your server | One program, with PostgreSQL and Redis, on your computer or server |
| **Self-hosting** | About a dozen containers behind a gateway | One process answers every API; Deno starts for your Edge Functions |
| **Billing** | A plan, then usage above its quotas: active users, egress, storage, Realtime, add-ons | No plan and no meter: you pay for your server |
| **Your domain** | `*.supabase.co`, or a custom domain | Your own domain and server, in the country you choose |
| **Edge Functions** | Deno on Supabase's edge runtime, with its CPU limits | The same files in a Deno sandbox on your server, with no 2-second CPU limit |
| **Emails and SMS of Auth** | Your own provider (the built-in mail server is for tests) | Your own provider, set up by one command; nothing to set up on your computer |
| **Going back** | n/a | `api-maker supabase restore` |

Facts about Supabase come from its own pages. Products change: check
[supabase.com/pricing](https://supabase.com/pricing) and
[its self-hosting guide](https://supabase.com/docs/guides/self-hosting) before you decide.

## Supabase alternatives, compared

Choosing a backend to set beside Supabase? The first question is whether your app must keep its `supabase-js` code.

| | Keeps `supabase-js` code | Database | Self-hosted | License |
|---|---|---|---|---|
| **API Maker** | Yes: one import, or none | PostgreSQL (plus MySQL, MariaDB, MongoDB for its own APIs) | Yes | Apache-2.0 |
| Self-hosted Supabase | Yes | Postgres | Yes | Apache-2.0 |
| Firebase | No | Firestore, Realtime Database, Cloud SQL | No | Google service |
| Appwrite | No | Appwrite's databases | Yes | BSD-3-Clause |
| PocketBase | No | SQLite | Yes | MIT |
| Neon | No | Serverless Postgres | No | Hosted service (storage engine Apache-2.0) |
| Convex | No | Convex's database | Yes | FSL-1.1-Apache-2.0 |
| Nhost | No | PostgreSQL | Yes | MIT |

All products, with the pages each fact was read on: [Supabase alternatives](https://apimaker.dev/compare/supabase-alternatives)
(also as [JSON](https://apimaker.dev/json/supabase_alternatives.json) and [CSV](https://apimaker.dev/json/supabase_alternatives.csv), CC BY 4.0).

[Supabase vs Firebase](https://apimaker.dev/compare/supabase-vs-firebase) · [Supabase vs Appwrite](https://apimaker.dev/compare/supabase-vs-appwrite) · [Supabase vs PocketBase](https://apimaker.dev/compare/supabase-vs-pocketbase) · [Supabase vs Neon](https://apimaker.dev/compare/supabase-vs-neon) · [Supabase vs Convex](https://apimaker.dev/compare/supabase-vs-convex) · [Supabase vs Nhost](https://apimaker.dev/compare/supabase-vs-nhost) · [Supabase vs Hasura](https://apimaker.dev/compare/supabase-vs-hasura) · [Supabase vs PlanetScale](https://apimaker.dev/compare/supabase-vs-planetscale) · [Supabase vs MongoDB](https://apimaker.dev/compare/supabase-vs-mongodb) · [Supabase vs AWS Amplify](https://apimaker.dev/compare/supabase-vs-amplify)

## How it works

```mermaid
flowchart LR
    app["Your app<br/>supabase-js or any Supabase SDK"]
    subgraph am["API Maker : one program"]
        rest["/rest/v1<br/>PostgREST grammar"]
        auth["/auth/v1<br/>GoTrue API"]
        storage["/storage/v1<br/>buckets, S3, TUS"]
        realtime["/realtime/v1<br/>changes, broadcast, presence"]
        gql["/graphql/v1<br/>pg_graphql"]
        fn["/functions/v1"]
    end
    pg[("PostgreSQL<br/>your tables, RLS, auth.users")]
    redis[("Redis")]
    deno["Deno sandbox<br/>your Edge Functions"]
    files[("Folder or your S3 bucket")]

    app --> am
    rest --> pg
    auth --> pg
    gql --> pg
    realtime --> pg
    storage --> files
    fn --> deno
    am --- redis
```

Each request runs in PostgreSQL as the role of its caller, so your Row Level Security policies apply exactly as on
Supabase. The engine answers on the URL, the ports and the keys your `.env` already has.

## Written in Rust

API Maker is a Rust program. The engine in [`api_maker_be/`](api_maker_be) is a Cargo workspace of 36 crates and more
than 410,000 lines of Rust (edition 2024). It runs on Tokio, answers HTTP with hyper and speaks TLS with rustls. One
process serves every API. Rust has no garbage collector, and its compiler checks the memory safety of the code.

| | Supabase, self-hosted | API Maker |
|---|---|---|
| **What runs** | About a dozen containers behind a gateway | One program, beside PostgreSQL and Redis |
| **Languages** | PostgREST in Haskell, Auth in Go, Realtime in Elixir, the Storage API in TypeScript | Rust |

The languages are those GitHub shows for each repository of Supabase, read on 18 December 2026. Products change: check
[github.com/supabase](https://github.com/supabase) before you decide.

What is not Rust, said plainly:

- **Your code.** Custom APIs, hooks, events and schedulers are TypeScript or JavaScript, in sandboxes on Node.js, Bun or
  Deno. Edge Functions run in Deno, in a sandbox of their own.
- **The admin panel** in [`api_maker_fe/`](api_maker_fe) is Angular.
- **The client libraries** in [`api_maker_be/clients`](api_maker_be/clients) are written in the language each one serves.

GitHub's language bar counts the Rust of the engine only. [`.gitattributes`](.gitattributes) says so, and takes nothing
else out of search, blame or diffs.

## Move a Supabase project in three commands

In the folder of your app (the one that holds `supabase/`):

```sh
npm install @sava-info-systems/api-maker-client   # the client, and the engine of this machine
npx api-maker supabase import --plan              # what the move does, what to answer first; nothing changes
npx api-maker supabase import                     # a restore point, api_maker/ beside supabase/, a copy of the database
npx api-maker dev                                 # the engine, on the ports Supabase used
```

Then one line changes in your app:

```ts
// before: import { createClient } from '@supabase/supabase-js'
import { createClient } from '@sava-info-systems/api-maker-client'

const supabase = createClient(process.env.SUPABASE_URL!, process.env.SUPABASE_ANON_KEY!)
const { data, error } = await supabase.from('tasks').select('id, title, project:projects(name)').eq('status', 'todo')
```

`createClient` takes the arguments of `supabase-js` and gives the same client. The import may also stay as it is: the
engine answers on Supabase's URL, so `supabase-js` itself works against it.

Changed your mind?

```sh
npx api-maker supabase restore    # the project back to Supabase, as it was before the move
API_MAKER=off                     # in .env: the client is plain supabase-js again
```

Guides for each case:

| Your app | Read |
|---|---|
| Runs on your computer with the Supabase CLI | [Move a project, and go back](https://docs.apimaker.dev/v4/docs/supabase/migrate.html) |
| Is hosted on supabase.com | [Move a project of supabase.com](https://docs.apimaker.dev/v4/docs/supabase/hosted.html): its schema, its rows, its files |
| Was made with Lovable, Bolt, v0 or Cursor | [Lovable, Bolt, v0 and Cursor apps](https://docs.apimaker.dev/v4/docs/supabase/lovable.html) |
| Is ready for real users | [On your own server](https://docs.apimaker.dev/v4/docs/supabase/production.html): keys, HTTPS, start at boot, backups |

Prefer buttons? The page **Supabase To API Maker** of [API Maker Launchpad](https://apimaker.dev/download), a free
desktop app, does the same.

## Supabase, part by part

| Supabase | On API Maker |
|---|---|
| **Database REST** (PostgREST) | `/rest/v1`: selects, embeds, filters, upserts, RPC, aggregates (`sum()`, `avg()`, groups) |
| **Row Level Security** | Enforced by PostgreSQL for every request, as PostgREST does |
| **Auth** (GoTrue) | `/auth/v1`: email and password, magic links, email codes, phone sign-in, anonymous sign-ins, OAuth providers (PKCE and implicit), ID tokens (Apple, Google, Azure, Facebook, Keycloak, Kakao), SAML SSO, passkeys, MFA with TOTP and WebAuthn, all seven Auth hooks |
| **Storage** | `/storage/v1`: public buckets, signed URLs, signed uploads, image transformations, resumable uploads (TUS), the S3 protocol. Files in a folder or in your own S3 bucket |
| **Realtime** | Database changes, broadcast and presence, on the same channels |
| **Edge Functions** | `/functions/v1`: your files as they are, in a Deno sandbox, with `npm:` and `jsr:` packages, private ones too, streaming, WebSockets, `verify_jwt`, secrets, and `Supabase.ai` with the same `gte-small` embeddings |
| **GraphQL** | `pg_graphql` at `/graphql/v1`, as the role of the caller |
| **Cron, Queues, Vault, pgvector** | They stay in PostgreSQL and work as before. Queues through `rpc()`, with a Queues page in the panel |
| **Settings** | `supabase/config.toml` or `supabase/config.jsonc`, with `env(NAME)` and the `.env` files |
| **Generated types** | `npx api-maker supabase gen types typescript` |
| **Migrations** | Kept as they are. `npx api-maker supabase migration up` runs the new ones |
| **Studio** | The admin panel of API Maker, with a Supabase section |
| **CLI** | Put `npx api-maker` in front of the Supabase command |

The full table, with every state: [Compatibility](https://docs.apimaker.dev/v4/docs/supabase/compatibility.html).

## How the compatibility is proven

**TeamBoard** is a Supabase app made for this test. It uses most of Supabase: 14 tables, 26 SQL functions, 44
policies, 4 triggers, 2 views, a second schema, 6 Edge Functions, 2 cron jobs, a database webhook, Vault secrets and
three buckets.

1. Its **191 tests** ran against Supabase itself, and the answers were kept.
2. Supabase was stopped. The same tests ran on API Maker, with the same code.
3. The answers are the same on a Mac, on a Linux server (Ubuntu 24.04, x64) and on Windows 11.

The import of the same app names **178 of 178 objects** as working as on Supabase. On your own project, **shadow
mode** sends each read to both backends and lists every answer that differs.

A real project, too: **[Midday](https://apimaker.dev/supabase-compatible-projects/midday)**, the open source finance app
built on Supabase, runs on API Maker with one line changed, and its 1,389 tests pass.

## What is not there yet

> [!NOTE]
> Said plainly, so you can decide before you move.

| Part | Not there yet |
|---|---|
| Database REST | `.explain()`, `.geojson()`, the OpenAPI document at `/rest/v1/` |
| Auth | A phone as the second factor, codes by WhatsApp, Web3 wallets, sign-in with X (Twitter), CAPTCHA, Auth as an OAuth server for other apps, encrypted SAML assertions (signed ones are read) |
| Storage | `listV2()`, analytics buckets, vector buckets |
| Realtime | The replay of old broadcasts |
| Edge Functions | `Deno.openKv` and `Deno.cron`. The import report names the functions that use them |
| Platform | Branching, the Management API, the hosted services of supabase.com around the project |

Supabase's APIs run on PostgreSQL only, as on Supabase. The up-to-date list is on the
[Compatibility](https://docs.apimaker.dev/v4/docs/supabase/compatibility.html#not-yet) page. A pull request that
closes one of these gaps is very welcome: see [CONTRIBUTING.md](CONTRIBUTING.md).

## More than Supabase

The same installation is a full backend engine. Everything below works next to your Supabase APIs:

- **REST APIs for every table, with no code.** Connect PostgreSQL, MySQL, MariaDB or MongoDB and its tables answer
  secure REST APIs at once: filters, sorting, paging, counts, aggregates, joins between tables and deep populate of
  references, with validation, access control and caching built in.
- **Your own APIs in TypeScript or JavaScript.** A custom API, a hook, an event or a scheduler is one function, live as
  soon as you save it. It runs in a sandbox on Node.js, Bun or Deno, with the npm packages you choose. On Deno you also
  say what the code may do: which hosts it calls, which files it reads, which programs it starts.
- **Real-time WebSockets.** Live updates for web and mobile apps, on APIs, tables and your own events.
- **SSR websites in TSX**, served by the engine.
- **Security you can check.** Tokens, API users, groups and field rules; sign-in with Google, Azure, AWS Cognito or your
  own provider; two-step sign-in; and a **security report** that finds code where a person can read rows that are not
  theirs.
- **Testing built in.** API Testing for every API, and test cases with mocks and coverage.
- **Git and deployment hooks.** Every item is a file in Git. A deployment hook pulls your repository into the server
  when your Git host or your CI calls it.
- **Self-hosted, no lock-in.** Your data stays in your databases, on your servers. There is no hosted version.

## Features

| Area | What you get |
|---|---|
| **Supabase** | REST, Auth, Storage, Realtime, Edge Functions and GraphQL APIs; `supabase import`, `restore` and shadow mode; a Supabase section in the panel |
| **Development** | Instance APIs (REST APIs for every table), Custom APIs, Utility Classes, Schedulers, System APIs, Initializers, Events, WebSockets, SSR Websites (TSX), ER Diagram, Database Migration, Auto Increments, Redis Dashboard, Generated Interfaces |
| **Testing** | API Testing, Test Cases (with mocks and coverage), Dev Accounts |
| **Deployment** | Git Integration, CI/CD Integration (deployment hooks), Servers, Database Installer, Sandbox Settings, Upgrade Engine |
| **Security** | APIs Security Report & Actions, API Group Permissions, API User Permissions, Secret Management, Auth Providers, two-step sign-in (authenticator app), Active Sessions |
| **Maintenance** | Log Profile, Log Explorer, Native Process Logs |

More on each feature: [apimaker.dev/features](https://apimaker.dev/features).

## Supported databases, languages and clients

| | |
|---|---|
| **Databases** | PostgreSQL, MySQL, MariaDB and MongoDB. TiDB and Percona XtraDB connect as MySQL. Supabase's APIs run on PostgreSQL. |
| **Your code** | TypeScript and JavaScript, on Node.js, Bun or Deno: in sandboxes (Docker containers), or in runners on the server itself. Edge Functions in a Deno sandbox. |
| **Joins and deep populate** | Between the tables of one instance, its databases included. |
| **API Maker's own data** | An embedded SQLite file on one server (no database to run for it), or MongoDB when several servers share it. |
| **Clients** | `supabase-js`, or the Supabase SDK of any language (it talks HTTP); client libraries for JavaScript and TypeScript, Python, Go, Rust, C# and .NET, Kotlin and Java, and PHP ([api_maker_be/clients](api_maker_be/clients)). |

## Quick start

Packages are published from version 4.8.0. Moving a Supabase app? Use the
[three commands](#move-a-supabase-project-in-three-commands) above instead.

> [!TIP]
> Prefer buttons? [Download API Maker Launchpad](https://apimaker.dev/download), a free desktop app that installs API
> Maker on your computer or on your own server.

<table>
<tr>
<th>npm: Linux, macOS and Windows</th>
<th>Docker Compose: any Linux server</th>
</tr>
<tr>
<td valign="top">

```sh
npm install -g @sava-info-systems/api-maker
api-maker init --docker
api-maker
```

`init --docker` writes a `.env` with new secrets, and starts a Redis in Docker.

</td>
<td valign="top">

```sh
cd api_maker_be/scripts/release/docker
docker compose up -d
```

The image is `savainfosystems/api-maker`, for `linux/amd64` and `linux/arm64`. It starts API Maker and its Redis.

</td>
</tr>
</table>

| Port | Serves |
|---|---|
| **48246** | The APIs and the WebSockets |
| **4626** | The admin panel |

### First sign-in

```text
admin@admin.com | Admin_123456789
root@root.com   | R00t_123456789
```

> [!WARNING]
> **Change both passwords right after the first sign-in**: the root user in **Root Settings**, the admin user in its
> profile. The root user adds more administrators in **Admin Users**; each one has its own instances, APIs, code and
> settings.

Step-by-step guides: [Install API Maker](https://docs.apimaker.dev) in the documentation.

## Your first API call

Connect a database in the admin panel (**Instances**). Every table now answers at
`/api/schema/<account>/<instance>/<database>/<table>`. Get a token for an API user, then call the table:

```sh
AM=http://localhost:48246

# A token for the API user "default" of the account "admin"
curl -s -X POST "$AM/api/system-api/admin/token" \
  -H "Content-Type: application/json" \
  -d '{ "u": "default", "p": "<its password>" }'

# Two rows of the table "products", with three columns
curl -s "$AM/api/schema/admin/shop/app_db/public.products?select=sku,name,price_cents&limit=2" \
  -H "x-am-authorization: <the token>"
```

A custom API is one function. This one answers `{ "hello": "world" }`:

```typescript
import * as T from 'types';

async function main(g: T.IAMGlobal) {
    return { hello: 'world' };
};
module.exports = main;
```

The whole path, with screenshots: [Your first API](https://docs.apimaker.dev/v4/docs/getting-started/first-api.html).

## From one server to many

- **One server.** API Maker keeps its own data in an embedded SQLite file. A small server is enough for a first app.
- **Many servers.** Keep that data in MongoDB and give every server the same settings and one Redis, behind any load
  balancer. A change saved on one server is live on all of them. Schedulers run once for all servers, with failover.

```sh
# The .env of every server
am__dataStore=mongodb://user:password@10.0.0.5:27017/api_maker?replicaSet=rs0
am__logs__dataStore=mongodb://user:password@10.0.0.5:27017/api_maker_logs?replicaSet=rs0
am__redisInternal='{"nodes": [{"host": "10.0.0.6", "port": 6379, "pass": "…"}]}'
# and the same secrets : am__passJWT, am__passDBEncryptDecrypt, am__passCommunication
```

## Repository layout

This repository holds the whole of API Maker. Both parts are released together, as one version.

```text
api_maker_be/            The engine, in Rust (a Cargo workspace)
├── crates/              The server, the APIs, the Supabase APIs, the sandboxes, the stores, the SSR engine…
├── clients/             The client libraries of every language
├── api-tests/           The API test sheets (TypeScript)
├── local-client/        The local client, bundled into the server
├── scripts/             Development and release scripts, the Docker image
├── tools/               Asset generators and benchmarks
└── internal/README.md   The guide for people who work on the engine
api_maker_fe/            The admin panel, in Angular
├── src/app/             One module per section of the panel
├── common/              Services, components and interceptors shared across the app
└── tests/               Tests run with the test runner of Node.js
```

Each part has its own guide: [api_maker_be/README.md](api_maker_be/README.md),
[api_maker_be/internal/README.md](api_maker_be/internal/README.md) and [api_maker_fe/README.md](api_maker_fe/README.md).

## Build from source

You need Rust (rustup reads the toolchain from `api_maker_be/rust-toolchain.toml`), Node.js 22 and pnpm, and Docker
for the sandboxes and for Redis.

**The engine**

```sh
cd api_maker_be
cargo build --release                  # target/release/api_maker_be
cargo build --release --bin am_tools   # target/release/am_tools, which the server starts beside itself
```

For development, `cp .env.example .env`, fill in its secrets, then `scripts/dev/rust.sh` builds the engine and starts
it on port 48247.

**The admin panel**

```sh
cd api_maker_fe
pnpm install
pnpm start                  # http://localhost:5627, talks to the engine on port 48247
pnpm run build:prod-fe      # the static build, in dist/
```

## Tests

```sh
cd api_maker_be && CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm AM_TEST_WITHOUT_SUPABASE=1 cargo test --workspace
cd api_maker_fe && npm test
```

Some engine tests need running databases (MySQL, MariaDB, PostgreSQL, MongoDB) or Redis, and are skipped without
them. The variables that turn them on are in [api_maker_be/internal/README.md](api_maker_be/internal/README.md).

What API Maker answers a Supabase app is compared with what Supabase answers: `api_maker_be/scripts/test-all/run.sh
supabase` asks the engine what Supabase was asked, about 8,700 times, and fails at the first different answer that has no
reason written down.

## FAQ

<details>
<summary><strong>Is API Maker an open source alternative to Supabase?</strong></summary>

Yes. API Maker is free and open source under the Apache License 2.0. It answers Supabase's REST, Auth, Storage,
Realtime, Edge Functions and GraphQL APIs on your own computer or server.

</details>

<details>
<summary><strong>Is there a Supabase alternative written in Rust?</strong></summary>

Yes. API Maker is an open source backend in Rust that answers Supabase's REST, Auth, Storage, Realtime, Edge Functions
and GraphQL APIs from one program. Your app keeps `supabase-js`. [Written in Rust](#written-in-rust) says what is Rust and
what is not.

</details>

<details>
<summary><strong>Is it a drop-in replacement for Supabase?</strong></summary>

For an app that uses Supabase's APIs, yes. The app keeps `supabase-js`, changes one import (or none) and keeps its
`.env`. A Supabase app that uses most of Supabase passes its 191 tests on API Maker with the answers Supabase gave.

</details>

<details>
<summary><strong>Do my users have to sign up again?</strong></summary>

No. Users stay in the auth tables of your database and sign in with their old passwords.

</details>

<details>
<summary><strong>Can I go back to Supabase?</strong></summary>

Yes. `npx api-maker supabase restore` puts the project back as it was before the move, and `API_MAKER=off` makes the
client plain `supabase-js` again. The move never writes to Supabase's own data.

</details>

<details>
<summary><strong>Can I move a project hosted on supabase.com?</strong></summary>

Yes: pull its schema and functions, dump its rows, import with `--db=fresh`, load the rows, then bring the files of
Storage with `npx api-maker supabase storage pull`.
[The guide](https://docs.apimaker.dev/v4/docs/supabase/hosted.html) gives each command.

</details>

<details>
<summary><strong>Does it run my Edge Functions?</strong></summary>

Yes, as they are, in Deno: `npm:` and `jsr:` packages, private ones too, streaming answers, WebSockets, `verify_jwt` and
secrets. `Supabase.ai` makes the same `gte-small` embeddings, so the vectors you moved stay valid.

They run in a Docker sandbox of the project, each a process of its own with the permissions a function has on Supabase.
You can allow more, or less, in the admin panel. Without Docker they run on the server itself.

</details>

<details>
<summary><strong>Who sends the confirmation emails and the SMS codes?</strong></summary>

Your own provider, as for an app with real users on Supabase: Resend, SendGrid, Postmark, any SMTP server, Twilio,
MessageBird, Vonage or an API of yours. One command writes the function that does it. On your computer you need no
provider: the admin panel shows every message.

</details>

<details>
<summary><strong>Is self-hosted API Maker lighter than self-hosted Supabase?</strong></summary>

Self-hosted Supabase runs a set of services behind a gateway. API Maker answers the same APIs in one process, beside
PostgreSQL and Redis, and starts Deno for your Edge Functions.
[API Maker vs Supabase](https://apimaker.dev/compare/supabase) has the benchmark and every feature side by side.

</details>

<details>
<summary><strong>Which databases does API Maker support?</strong></summary>

PostgreSQL, MySQL, MariaDB and MongoDB, with TiDB and Percona XtraDB as MySQL. Supabase's APIs run on PostgreSQL;
API Maker's own APIs serve all of them, in the same installation.

</details>

<details>
<summary><strong>Can I use API Maker in commercial products?</strong></summary>

Yes. The Apache License 2.0 lets you use, change and ship it in commercial products, with its notice kept.

</details>

<details>
<summary><strong>How far does it scale?</strong></summary>

As far as you add servers. They share one MongoDB and one Redis, and a load balancer spreads the requests. API Maker
sets no limit on users, requests, APIs or servers.

</details>

<details>
<summary><strong>Is there a hosted version?</strong></summary>

No. API Maker runs on your own computer or servers, in any cloud or your own data centre.

</details>

## Contributing, security and support

- **Star the repository** if API Maker helps you leave lock-in behind: it helps other developers find it.
- **Contributing**: read [CONTRIBUTING.md](CONTRIBUTING.md) before you open a pull request. The
  [gaps listed above](#what-is-not-there-yet) are a good place to start.
- **Security**: report a vulnerability in private, as [SECURITY.md](SECURITY.md) says. Do not open a public issue for it.
- **Code of Conduct**: everyone who takes part follows the [Code of Conduct](CODE_OF_CONDUCT.md).
- **Bugs and ideas**: [open an issue](https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker/issues/new/choose).
- **Help**: the [documentation](https://docs.apimaker.dev), the [videos](https://apimaker.dev/videos) and the
  [contact page](https://apimaker.dev/contact).

## License


API Maker is licensed under the [Apache License, Version 2.0](LICENSE). See [NOTICE](NOTICE).

API Maker® is a trademark of SAVA Info Systems Private Limited. The license does not grant permission to use the name
or the logo (section 6 of the license). Supabase is a trademark of Supabase, Inc. API Maker is not affiliated with or
endorsed by Supabase.

Copyright 2026 SAVA Info Systems Private Limited.

<p align="right"><a href="#readme">Back to top</a></p>
