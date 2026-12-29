<div align="center">
  <a href="https://apimaker.dev">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="../api_maker_fe/src/assets/brand/logo-dark.svg"/>
      <img width="220" src="../api_maker_fe/src/assets/brand/logo-light.svg" alt="API Maker logo"/>
    </picture>
  </a>

  <h1>API Maker® Engine: the open source Supabase alternative, written in Rust</h1>

  <p>
    <strong>The backend engine for the AI era: free, open source and self-hosted.</strong><br/>
    REST APIs for every table of your databases, your own APIs in TypeScript or JavaScript, and the Supabase APIs, in one self-contained program written in Rust.
  </p>

  <p>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-0C53A4?style=flat-square" alt="License: Apache 2.0"/></a>
    <img src="https://img.shields.io/badge/Rust-nightly-DEA584?style=flat-square&logo=rust&logoColor=black" alt="Rust nightly"/>
    <img src="https://img.shields.io/badge/databases-PostgreSQL%20%7C%20MySQL%20%7C%20MariaDB%20%7C%20MongoDB-2FB36A?style=flat-square" alt="PostgreSQL, MySQL, MariaDB and MongoDB"/>
    <img src="https://img.shields.io/badge/code-Node.js%20%7C%20Bun%20%7C%20Deno-3178C6?style=flat-square&logo=typescript&logoColor=white" alt="Code on Node.js, Bun or Deno"/>
    <img src="https://img.shields.io/badge/Supabase-drop--in%20replacement-3ECF8E?style=flat-square&logo=supabase&logoColor=white" alt="Drop-in replacement for Supabase"/>
    <img src="https://img.shields.io/badge/Docker-amd64%20%7C%20arm64-2496ED?style=flat-square&logo=docker&logoColor=white" alt="Docker image for amd64 and arm64"/>
  </p>

  <p>
    <a href="https://apimaker.dev"><strong>Website</strong></a> ·
    <a href="https://docs.apimaker.dev">Documentation</a> ·
    <a href="https://apimaker.dev/videos">Videos</a> ·
    <a href="../api_maker_fe">Admin panel</a> ·
    <a href="internal/README.md">Engine internals</a> ·
    <a href="https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker">GitHub</a> ·
    <a href="../CONTRIBUTING.md">Contributing</a>
  </p>
</div>

---

This folder is the **engine of [API Maker®](https://apimaker.dev)**, an open source backend written in Rust and a drop-in
replacement for Supabase: the server that answers every API, runs your code and serves the admin panel. Point it at a database and every table gets secure REST APIs at once: find, insert,
update, delete, bulk writes, streams and deep populate. Write the logic the generated APIs do not cover as custom APIs,
hooks, events and schedulers, in TypeScript or JavaScript.

The engine and the admin panel ([`../api_maker_fe`](../api_maker_fe)) are released together, as one version.

## Highlights

<table>
  <tr>
    <td width="33%" valign="top">
      <h3>Instant REST APIs</h3>
      Every table of PostgreSQL, MySQL, MariaDB and MongoDB answers secure REST APIs: filters, sorting, paging,
      aggregates, joins and deep populate, with validation and caching built in.
    </td>
    <td width="33%" valign="top">
      <h3>Your code, in sandboxes</h3>
      Custom APIs, hooks, events and schedulers in TypeScript or JavaScript, on Node.js, Bun or Deno. Each runs apart
      from the engine, with the npm packages you choose.
    </td>
    <td width="33%" valign="top">
      <h3>Supabase APIs</h3>
      <code>/rest/v1</code>, <code>/auth/v1</code>, <code>/storage/v1</code>, <code>/realtime/v1</code>,
      <code>/functions/v1</code> and <code>/graphql/v1</code>. Your app keeps <code>supabase-js</code>.
    </td>
  </tr>
  <tr>
    <td width="33%" valign="top">
      <h3>Security first</h3>
      Tokens, API users, groups and field rules, sign-in providers, two-step sign-in, and a security report that finds
      code where a person can read rows that are not theirs.
    </td>
    <td width="33%" valign="top">
      <h3>Built-in testing</h3>
      API Testing for every API, and test cases with mocks for the database and code coverage.
    </td>
    <td width="33%" valign="top">
      <h3>One server, or many</h3>
      One program, with an embedded SQLite file for its own data. Add servers with MongoDB and one Redis, behind any
      load balancer.
    </td>
  </tr>
</table>

## Contents

- [What is in the box](#what-is-in-the-box)
- [Architecture](#architecture)
- [Install](#install)
- [Configuration](#configuration)
- [Develop the engine](#develop-the-engine)
- [Workspace map](#workspace-map)
- [Client libraries](#client-libraries)
- [Tests](#tests)
- [Releases and the Docker image](#releases-and-the-docker-image)
- [Contributing, security and license](#contributing-security-and-license)

## What is in the box

| Area | Features |
|---|---|
| **Supabase** | REST, Auth, Storage, Realtime, Edge Functions and GraphQL APIs; `supabase import`, `restore` and shadow mode |
| **Development** | Instance APIs (REST APIs for every table), Custom APIs, Utility Classes, Schedulers, System APIs, Initializers, Events, WebSockets, SSR Websites (TSX), ER Diagram, Database Migration, Auto Increments, Redis Dashboard, Generated Interfaces |
| **Testing** | API Testing, Test Cases (with mocks and coverage), Dev Accounts |
| **Deployment** | Git Integration, CI/CD Integration (deployment hooks), Servers, Database Installer, Sandbox Settings, Upgrade Engine |
| **Security** | APIs Security Report & Actions, API Group Permissions, API User Permissions, Secret Management, Auth Providers, two-step sign-in (authenticator app), Active Sessions |
| **Maintenance** | Log Profile, Log Explorer, Native Process Logs |

| Supports | |
|---|---|
| **Databases** | PostgreSQL, MySQL, MariaDB and MongoDB. TiDB and Percona XtraDB connect as MySQL. The Supabase APIs run on PostgreSQL. |
| **Your code** | TypeScript and JavaScript, on Node.js, Bun or Deno, in sandboxes (Docker containers) or in runners on the server itself. Edge Functions in a Deno sandbox. |
| **Joins and deep populate** | Between the tables of one instance, its databases included. |
| **Git** | One repository, the one of your project. Deployment hooks pull it into the server when your Git host or your CI calls them. |
| **API Maker's own data** | An embedded SQLite file (`data/api_maker.db`) on one server, or MongoDB when several servers share it. |

## Architecture

```mermaid
flowchart LR
    clients["Your apps<br/>client libraries · supabase-js · HTTP"]
    panel["Admin panel<br/>(served by the engine)"]

    subgraph engine["api_maker_be : one program"]
        server["HTTP server<br/>APIs + WebSockets"]
        core["Core<br/>permissions · validation · queries"]
        supa["Supabase APIs"]
        sandbox["Sandboxes<br/>Node.js · Bun · Deno"]
    end

    tools["am_tools<br/>TypeScript compiler, code tools"]
    dbs[("Your databases<br/>PostgreSQL · MySQL · MariaDB · MongoDB")]
    store[("Own data<br/>SQLite or MongoDB")]
    redis[("Redis")]

    clients --> server
    panel --> server
    server --> core
    server --> supa
    core --> sandbox
    core --> dbs
    supa --> dbs
    sandbox --> dbs
    core --- store
    core --- redis
    core -.-> tools
```

- **One listener** answers the APIs and the WebSockets.
- **Code runs in sandboxes**, apart from the engine. The runners load the core of API Maker as a library, so what your
  code asks of `g.sys` is answered inside the sandbox.
- **`am_tools`** is a second program the server starts beside itself, on first need. It compiles TypeScript and reads
  code when it is saved, and stops when it is idle.

## Install

Packages are published from version 4.8.0.

<table>
<tr>
<th>npm: Linux, macOS, Windows</th>
<th>Docker Compose: any Linux server</th>
</tr>
<tr>
<td valign="top">

```sh
npm install -g @sava-info-systems/api-maker
api-maker init --docker
api-maker
```

`init --docker` writes a `.env` with new secrets and starts a Redis in Docker.

</td>
<td valign="top">

```sh
cd scripts/release/docker
docker compose up -d
```

The image is `savainfosystems/api-maker`, for `linux/amd64` and `linux/arm64`. It starts API Maker and its Redis.
Upgrade with `docker compose pull && docker compose up -d`.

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
> Change both passwords right after the first sign-in: the root user in **Root Settings**, the admin user in its
> profile. The root user adds more administrators in **Admin Users**; each one has its own instances, APIs, code and
> settings.

Step-by-step guides with screenshots: [docs.apimaker.dev](https://docs.apimaker.dev).

## Configuration

The engine reads a `.env` file in its folder. A setting is addressed by its path in the `am` block, with `__` between
the names: `am__logs__enableLogs=false`. The defaults are in `crates/am-settings/src/default-settings.json`, and
[`.env.example`](.env.example) explains each line.

| Setting | What it is |
|---|---|
| `BE_HOST_PORT` | Where the admin panel reaches the engine: the APIs, and the WebSockets on the same address |
| `am__port` | The port of the HTTP server and the WebSockets |
| `am__serverName` | The name of this server |
| `am__dataStore`, `am__logs__dataStore` | API Maker's own data and its logs: `sqlite:data/api_maker.db` on one server, or `mongodb://…` (a replica set) when several servers share them |
| `am__passJWT`, `am__passCommunication`, `am__passDBEncryptDecrypt` | Three secrets of your own. `passDBEncryptDecrypt` (32 random characters) encrypts what API Maker keeps of databases and repositories |
| `am__redisInternal` | The Redis of the engine itself |
| `am__redisExternal` | The Redis of cached answers and of the keys your code sets |

> [!CAUTION]
> `.env` holds connection strings and secrets. It is ignored by Git: never commit it.

<details>
<summary><strong>Several servers behind a load balancer</strong></summary>

<br/>

Give every server the same settings, one MongoDB for API Maker's own data and one Redis. A change saved on one server is
live on all of them, and schedulers run once for all servers, with failover.

```sh
# The .env of every server
am__dataStore=mongodb://user:password@10.0.0.5:27017/api_maker?replicaSet=rs0
am__logs__dataStore=mongodb://user:password@10.0.0.5:27017/api_maker_logs?replicaSet=rs0
am__redisInternal='{"nodes": [{"host": "10.0.0.6", "port": 6379, "pass": "…"}]}'
# and the same secrets: am__passJWT, am__passDBEncryptDecrypt, am__passCommunication
```

</details>

## Develop the engine

**Requirements**

| Tool | Why |
|---|---|
| [Rust](https://rustup.rs) | `rustup` reads the nightly toolchain from `rust-toolchain.toml` |
| Docker | Redis, and the sandbox containers |
| Node.js 22 and pnpm | The admin panel, the JavaScript client and the API test sheets |

**Build**

```sh
cargo build --release                  # target/release/api_maker_be, the server
cargo build --release --bin am_tools   # target/release/am_tools, which the server starts beside itself
```

**Run for development**

```sh
cp .env.example .env       # then fill in its secrets
scripts/dev/rust.sh        # builds and starts the engine on port 48247; logs in $AMRS_RUN_DIR/rust.log
scripts/dev/rust.sh stop   # stops it
```

Then start the admin panel from [`../api_maker_fe`](../api_maker_fe) with `pnpm start` (port 5627). It talks to the
engine on port 48247.

> [!NOTE]
> Development builds use the Cranelift code generator, for fast compiles. The tests are built with LLVM
> (`CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm`), as in [Tests](#tests).

How the repository is laid out, configured, built and tested, in depth: **[internal/README.md](internal/README.md)**.

## Workspace map

The engine is one Cargo workspace. The main crates, by job:

| Job | Crates |
|---|---|
| **Server** | `api-maker-be` (the binary), `am-server` (HTTP, routing, CORS, compression), `am-edge`, `am-settings` |
| **APIs** | `am-core` (requests, permissions, queries, schemas, joins, hooks), `am-supabase`, `am-sql`, `am-ddl`, `am-ajv`, `am-value` |
| **Own data** | `am-internal-db` (SQLite or MongoDB), `am-docdb`, `am-meta`, `am-models` |
| **Your code** | `am-sandbox`, `am-agent`, `am-embed`, `am-ffi`, `am-agent-c`, `am-napi`, `am-door`, `am-jslib` (QuickJS) |
| **Code tools** | `am-tools` (the `am_tools` program), `am-tools-client`, `am-tsc`, `am-parse`, `am-code` |
| **And more** | `am-ssr` (SSR websites), `am-git`, `am-crypto`, `am-images`, `am-memory`, `am-build` |

The role of every crate: [internal/README.md](internal/README.md).

```text
api_maker_be/
├── crates/        The Cargo workspace
├── clients/       Client libraries for seven languages
├── api-tests/     The API test sheets (TypeScript)
├── local-client/  The local client, bundled into the server
├── scripts/       Development scripts (dev/), release scripts and the Docker image (release/)
├── tools/         Asset generators and benchmarks
└── internal/      The guide for people who work on the engine
```

## Client libraries

Call API Maker from your app in your language. Each library has its own README and tests.

| Language | Package | Folder |
|---|---|---|
| JavaScript and TypeScript | `@sava-info-systems/api-maker-client` | [clients/js](clients/js) |
| Python | `api-maker-client` | [clients/python](clients/python) |
| Go | `github.com/sava-info-systems/api-maker-client/v4` | [clients/go](clients/go) |
| Rust | `api-maker-client` | [clients/rust](clients/rust) |
| C# and .NET | `api-maker-client` | [clients/csharp](clients/csharp) |
| Kotlin and Java | `dev.apimaker:api-maker-client` | [clients/kotlin](clients/kotlin) |
| PHP | `sava-info-systems/api-maker-client` | [clients/php](clients/php) |

Apps that use Supabase keep their Supabase SDK: [clients/spec](clients/spec) describes the adapters that connect it to
the engine.

## Tests

```sh
CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm AM_TEST_WITHOUT_SUPABASE=1 cargo test --workspace
scripts/test-all/run.sh supabase      # what Supabase answers, asked of this engine (Docker)
```

> [!TIP]
> Some tests need running databases (MySQL, MariaDB, PostgreSQL, MongoDB) or Redis, and are skipped without them.
> The variables that turn them on are in [internal/README.md](internal/README.md).

## Releases and the Docker image

Release and image scripts live in [`scripts/release`](scripts/release). The Docker image, its Compose file and how to
run it are in [`scripts/release/docker`](scripts/release/docker/README.md). A release takes the built admin panel and
puts it into every package, so one download serves both.

## Source on GitHub

<!-- github:repositories -->
<table>
  <tr>
    <td width="33%" valign="top">
      <a href="https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker"><b>⚙️ api-maker</b></a><br/>
      <sub>The engine (Rust) and the admin panel (Angular), open source.</sub><br/><br/>
      <a href="https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker"><img src="https://img.shields.io/github/stars/SAVA-Info-Systems-Pvt-Ltd/api-maker?style=flat-square&logo=github&label=stars&color=0C53A4" alt="GitHub stars of api-maker"/></a>
    </td>
    <td width="33%" valign="top">
      <a href="https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker-docs"><b>📚 api-maker-docs</b></a><br/>
      <sub>The documentation at docs.apimaker.dev: fix a page, add an example.</sub><br/><br/>
      <a href="https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker-docs"><img src="https://img.shields.io/github/stars/SAVA-Info-Systems-Pvt-Ltd/api-maker-docs?style=flat-square&logo=github&label=stars&color=0C53A4" alt="GitHub stars of api-maker-docs"/></a>
    </td>
    <td width="33%" valign="top">
      <a href="https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker-website"><b>🌐 api-maker-website</b></a><br/>
      <sub>The website at apimaker.dev.</sub><br/><br/>
      <a href="https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker-website"><img src="https://img.shields.io/github/stars/SAVA-Info-Systems-Pvt-Ltd/api-maker-website?style=flat-square&logo=github&label=stars&color=0C53A4" alt="GitHub stars of api-maker-website"/></a>
    </td>
  </tr>
</table>

<p>⭐ A star helps other developers find API Maker. Found a bug or have an idea? <a href="https://github.com/SAVA-Info-Systems-Pvt-Ltd/api-maker/issues/new/choose">Open an issue</a>.</p>
<!-- /github:repositories -->

## Contributing, security and license

- **Contributing**: read [CONTRIBUTING.md](../CONTRIBUTING.md) before you open a pull request.
- **Security**: report a vulnerability in private, as [SECURITY.md](../SECURITY.md) says. Do not open a public issue.
- **Code of Conduct**: everyone who takes part follows the [Code of Conduct](../CODE_OF_CONDUCT.md).
- **Help**: the [documentation](https://docs.apimaker.dev), the [videos](https://apimaker.dev/videos) and the
  [contact page](https://apimaker.dev/contact).

Licensed under the [Apache License, Version 2.0](LICENSE). See [NOTICE](NOTICE).

<sub>API Maker® is a trademark of SAVA Info Systems Private Limited. The license does not grant permission to use the
name or the logo. Supabase is a trademark of Supabase, Inc.; API Maker is not affiliated with or endorsed by
Supabase.</sub>

<p align="right"><a href="#readme">Back to top</a></p>
