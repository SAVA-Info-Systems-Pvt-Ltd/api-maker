# API Maker : the backend in Rust

> The guide of the people who work on the engine : how it is laid out, built, tested and released. How to
> install API Maker is in [../README.md](../README.md).

The backend of API Maker, written in Rust. It serves the APIs of API Maker to its admin panel and to every client,
runs the code of the accounts (hooks, custom APIs, listeners of events, schedulers) in sandboxes of its own, and keeps
its own data in an embedded SQLite file, or in MongoDB.

It listens on one port, `port` (48246), for its APIs and for its web sockets. The admin panel built for it is served by
the server itself (`adminPanel.port`, 4626 by default) and talks to it through an encrypted channel of its own.

## What it supports

| | |
|---|---|
| Kinds of database | MongoDB, MySQL, MariaDB and PostgreSQL : one file each in `crates/am-core/src/engine` (`mongo.rs`, `mysql.rs` for MySQL and MariaDB, `postgres.rs`). An instance of another kind is refused when it is saved (`sites/hooks/instances.rs`) and when its connection is tried. |
| Code of the accounts | TypeScript and JavaScript (`am_sandbox::Family`), on Node.js, Bun or Deno : in sandboxes (Docker containers of each account), or in runners on the machine of the server (`runOnNativeProcess`). Code written in another language is refused when it is saved. |
| What code on Deno may do | Deno asks before its code reaches out of itself. The account answers in its Sandbox settings (`permissions`, beside the version of Deno, and of a group of separate sandboxes) : each permission whole, for a list, or not at all (`crates/am-sandbox/src/permissions.rs`, `crates/am-core/src/sandbox_permissions.rs`). Without a word the code may do everything inside its sandbox. What the runner and its agent need is added to the lists, and said nowhere. |
| What a sandbox may take | Its memory, its processors, its runners, the memory of one runner and its shared memory (`resources` : `crates/am-core/src/sandbox_resources.rs`), said for every runtime (`settings.sandbox.resources`), for one beside its version, and for a group of separate sandboxes, each over the one before. Without a word it is held to nothing. Docker holds the container, the runtime is told the heap which fits (`Runtime::needs`, `Runtime::told_heap`, `crates/am-sandbox/src/resources.rs`), and the launcher (`am_agent`) looks at the memory of the container and of its runners : it ends the one which takes too much before the sandbox stands still, and says why (its connection `usage`, `crates/am-sandbox/src/usage.rs`). The run which was on it is answered with the limit it met, the others go on. A change makes every sandbox anew without a run failing. A runtime which gets another runner or base image is measured again : `AM_TEST_SANDBOX_DOCKER=1 cargo test -p am-sandbox --test resources`. |
| Files | Each account has the folder `uploads/<its id>`, which its sandboxes have as their `uploads` and none of another account has. The folder `uploads` itself is the server's : a form arrives there, and code on the machine of the server (`runOnNativeProcess`) finds its files there. Code can put a link where the server is about to read, write or remove, so the server opens such a path one folder after the other and follows no link (`crates/am-core/src/files/beneath.rs`). |
| Edge Functions | In a sandbox of the project which houses programs of the server instead of runners (`crates/am-sandbox/src/house.rs`), each function a process of Deno. The server sends their files and starts them through the launcher of the sandbox (`am-agent`, its connections `start`, `port` and `forward`), reaches what they listen on inside, and gives them ports of its own machine at the same address. `crates/am-core/src/supabase/functions/home.rs` says when they run in one, and `crates/am-core/src/sandbox_functions.rs` what the account says of them (`settings.sandbox.edgeFunctions`). |
| Deep populate, joins, virtual fields | Between the tables of one instance (`instance/deep.rs`, `instance/join.rs`) : a table of another instance is refused in words. |
| Git integration | One repository per account (`crates/am-core/src/git`). |
| API Maker's own data | An embedded SQLite file (`sqlite:data/api_maker.db`, crate `am-internal-db`), or MongoDB (`am__mongo_db_connection`, `am__logs__mongo_db_connection_logs` : a replica set). `dataStore` wins over `mongo_db_connection` when both are set. |
| Servers | One server with the embedded store ; several servers when they keep API Maker's own data in MongoDB and share one Redis. |

## Layout

One Cargo workspace : the server (`api_maker_be`), the program it starts when code is saved or a page of the admin
panel asks for a library (`am_tools`), and what runs in the sandboxes (`am_agent` and the agent libraries).

| Crate | What it holds |
|---|---|
| `api-maker-be` | The binary `api_maker_be` : the server. No crate of `am_tools` is in it, nor in the agent libraries (`tests/the_tools_stay_out.rs`). |
| `am-server` | The HTTP server (hyper) : one listener for the APIs and the web sockets, routing, CORS, the response envelope, compression, the encrypted channel of the admin panel, graceful shutdown. |
| `am-settings` | The `am` settings block and its overrides (`default-settings.json`), and the catalog of the settings the admin panel edits (`catalog.json`). |
| `am-meta` | API Maker's own data : users, instances, schemas, settings and hooks, read from its store and cached. |
| `am-internal-db` | The one door to API Maker's own data : the embedded SQLite file, MongoDB, or the server of an agent, behind the API of the MongoDB driver. |
| `am-docdb` | MongoDB's rules on documents, with no I/O : the order of values, filters, updates, projections, sorts, pipelines and the keys of indexes, which the embedded store answers with. |
| `am-crypto` | Encryption, hashing and tokens, compatible with CryptoJS, Node's `crypto` and `jsonwebtoken` ; the keys and the sealing of the encrypted channel of the admin panel. |
| `am-value` | Values (BSON) and the JavaScript rules the APIs are defined by : numbers, dates, JSON read and written like `JSON.parse` / `JSON.stringify`. |
| `am-ajv` | The validations of requests : Ajv 8 with ajv-errors and ajv-keywords, giving the same errors and messages. |
| `am-core` | The APIs themselves : what a request is about and who sends it, queries, schemas, joins, references, hooks, the answer, and the pages of the admin panel (`sites`). Its `engine` folder holds the kinds of database. |
| `am-models` | API Maker's own collections (instances, schemas, hooks, users…) : what is done with their documents, updates, replacements and filters. No I/O. |
| `am-sql` | SQL text and values from the query objects of API Maker. |
| `am-ddl` | The tables and the databases a person designs in the admin panel, as the statements of each kind of database, and scripts split into their statements. |
| `am-git` | The git of the git integration and of the local client, in memory : smart HTTP with the credentials of the address, a clone of one branch to a depth, the files of a commit, new blobs, trees and commits, and a push of a branch. |
| `am-tsc` | TypeScript to JavaScript with its source map, as the code of an account is compiled when it is saved, the files of the SSR websites, and the declarations of TypeScript. A part of `am_tools` only. |
| `am-parse` | Code read with the parser of swc, never compiled, in `am_tools` only : whether compiled code is lean, what a pre-hook does (the security report), the code of a schema changed to follow its table, what `types.ts` declares. |
| `am-code` | What the server is told of code, as data `am_tools` and the server share (serde only, no parser). |
| `am-tools` | The program `am_tools` : the compiler of TypeScript, quicktype-core, postman-code-generators, the audit of packages and the encoders of images, answering the frames of a server on its input and output. |
| `am-tools-client` | How a server asks `am_tools` : the frames, the program started on the first ask and ended when idle. |
| `am-jslib` | JavaScript run by QuickJS, in the process : the settings of the accounts (the Basic Info of a custom API, the settings of APIs, schemas, texts, secrets), the functions of schemas, lean code. What a run of lean code left is remembered with the parts of its request it looked at, and given to a request which says the same in them (`src/lean/remembered.rs`). |
| `am-ssr` | The SSR websites of the accounts : the router of their pages, the engine which renders them, the UI libraries a page loads, the templates a new website starts from. |
| `am-edge` | What the HTTP server shares with the files it serves : the listening sockets kept across a restart, and how files are sent over HTTP. |
| `am-images` | Images made smaller for the web (JPEG, WebP, PNG). |
| `am-memory` | Memory a process holds and does not use, given back to the system. |
| `am-packed` | Files of the sources which are a part of a program, packed (Brotli) by the build script of their crate (`am_packed::build::pack`) and unpacked when they are asked for (`packed!("assets/…").text()`, in place of `include_str!`) : the runner of the sandboxes, the longest texts of the engine, the models. 1.8 MB of them take 0.3 MB of each program which holds the engine. For what is read now and then : what a request reads stays as it is. A build which is not optimized packs nothing. |
| `am-boxed` | `#[am_boxed::boxed]` in front of an `async fn` : its future is made on the heap, so its body is compiled once, in its own module, not again in each one which awaits it. For the ways into a part of the engine and what many modules call, never for what runs for each row or in each read of an API : it costs one allocation a call. |
| `am-tokio` | tokio, as `am-core` names it : its `spawn` makes a task of a boxed future, for the same reason. |
| `am-shared` | `Shared` : a value every thread may read, which the compiler is told once. `App` of `am-core` keeps its parts in one : what holds `App` is not checked again for a field more in one of them. |
| `am-sandbox` | The code of the accounts : the runners of Node.js, Bun and Deno (on this machine, or in the container of its account), and the pipe to them. |
| `am-agent` | The launcher of a sandbox (`am_agent`) : the program inside the container of an account which hands the backend a runner per connection. Standard library only. |
| `am-embed` | The agent : the core of API Maker inside the runner of a sandbox. It takes the pipe of the runner over when the runner starts, connects to the databases itself, and answers what the code asks of `g.sys` inside the sandbox ([../notes/sandbox_communication.md](../notes/sandbox_communication.md)). |
| `am-ffi` | The core of the agents as one library of functions of C (`libam_agent.so`). |
| `am-agent-c` | The functions of `am-ffi` as a crate of Rust : their tests call them without loading anything. |
| `am-napi` | The door of Node.js, Bun and Deno to the core : a thin addon of Node-API (`am_agent.node`). |
| `am-door` | What the door does : it finds the library of the core, loads it and calls its functions. |
| `am-library` | API Maker as a library of an app : the whole engine of an app's `api_maker/` folder (Supabase's endpoints, `g.sys`, Realtime, its schedulers and code) inside the app's own process, called by functions of C (`include/am_engine.h`) : the requests, the calls of `g.sys` and the sockets of Realtime of the clients of every language, without the network. Its ports and admin panel open only when the app asks (`listen`). |
| `am-engine` | `libam_engine.so` (`.dylib`, `am_engine.dll`) : the functions of `am-library` as one `cdylib`, with the ones the JVM calls (JNI). The clients load it ; the release puts it next to `api_maker_be` in the package of each platform. |
| `am-engine-napi` | `am_engine.node` : the addon of Node-API (NAPI-RS) through which the client of JavaScript reaches `libam_engine`, loaded next to it. |
| `am-build` | The name of the sources a program was built from : a server starts only an agent built from its own sources. |
| `am-version` | The number of API Maker, for the crates which say it (`version()`). It stands in a place of its own among the data of a program, where `scripts/release/number.pl` writes the number of a release once the program is linked : another number compiles none of the engine, only the small crates which hold the name of the build (`am-build`, `am-server`). |

Besides the crates : `local-client/` is the source of the local client (bundled into the server), `tools/` holds what
writes an asset again when what it is made from changes and the trainings of the release builds (`tools/bench`),
`scripts/dev` starts the server for development, `scripts/release` builds a release, `vendor/` holds patched crates.

## Run it for development

```sh
cp .env.example .env               # once : the store, Redis, three secrets
scripts/dev/rust.sh                # builds (profile `fast`) the server and am_tools, starts the server on 48247 ;
                                   # `stop` stops it
```

The server runs in this folder (`api_maker_be/`) : its settings are that `.env`, its data the folder `data`, its uploads
the folder `uploads`. A server run from its sources (`target/<profile>/api_maker_be`, the script above, or `cargo run
--bin api_maker_be`) builds `am_tools` next to itself before it serves, and the core of its sandboxes when the one in
`target/sandbox/` is not of its sources (`scripts/dev/sandbox-core.sh`, inside Docker). A build which fails is said in
its log, and the server starts without it.

The admin panel is in `../api_maker_fe` (`pnpm start` there, port 5627).

The web sockets are served on the port of the APIs : a request with `Upgrade: websocket`, on any path, is one.
`AM_LOG="info,am_server=debug"` logs every request with the API it was for and the status of its answer.

## Build and test

```sh
cargo build --release                    # target/release/api_maker_be
cargo build --release --bin am_tools     # target/release/am_tools : the program the server starts beside itself
CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm cargo test --workspace
cargo fmt --all --check                  # the format of rustfmt.toml ; `cargo fmt --all` writes it
cargo clippy --workspace --all-targets   # no warning
cargo deny check bans                    # no crate in one version more (deny.toml)
```

The toolchain is the nightly of `rust-toolchain.toml` : the profile `dev` compiles with cranelift, which is quick, and
rustls with LLVM (the reason is in `Cargo.toml`). The tests are run with LLVM, as above.

`scripts/test-all/run.sh cargo supabase` runs every test with the servers it needs, then asks the engine what Supabase was
asked ([tools/supabase_compat](../tools/supabase_compat/README.md)). The tests of what Supabase apps ask fail without their
servers : one which does nothing looks like one which passed. `AM_TEST_WITHOUT_SUPABASE=1` leaves them out.

Tests which need a server of their own pass without doing anything when the variable which names it is not set :

| Variable | What it runs |
|---|---|
| `AM_TEST_REDIS=host:port` | the tests of an installation of its own : the settings of the root user, the sign in, the second factors, the web sockets |
| `AM_TEST_MONGODB`, `AM_TEST_MYSQL`, `AM_TEST_MARIADB`, `AM_TEST_POSTGRESQL` | the tests of the instances on a scratch server of each kind (connection strings) |
| `AM_TEST_STORE=mongodb://…` | the tests of `am-core`, `am-meta` and `am-server` with API Maker's own data in MongoDB (a scratch database of each test) instead of the embedded store |
| `AM_TEST_MONGODB_STORE=mongodb://…` | the conformance suite of `am-internal-db` on MongoDB too, beside the embedded store |
| `AM_TEST_SANDBOX_DOCKER=1` | the tests which start sandboxes in Docker |
| `AM_TEST_SUPABASE_DB=postgresql://…` | the tests of what Supabase apps ask, on a database of Supabase's image with the schemas of its services. They fail without it, and without `AM_TEST_POSTGRESQL` and `AM_TEST_REDIS` where they need those |
| `AM_TEST_DOCKER=1` | the tests which start a database of Supabase's image themselves |
| `AM_TEST_WITHOUT_SUPABASE=1` | leaves the tests of what Supabase apps ask out |
| `AM_TEST_NATIVE_CORE=<folder>` | the tests of the agent libraries built for this machine (`cargo build -p am-napi -p am-ffi`) |

## Settings

A setting is the path of a value in the `am` block, read from the environment and the `.env` file with `__` between the
names (`am__logs__enableLogs=false`), over the defaults of `crates/am-settings/src/default-settings.json`. The root user
changes most of them in the admin panel (Settings), which wins where it says so.

## Release

`scripts/release/release.sh --panel=<folder>` builds a release of the engine, with the admin panel built already
(the folder of a build of it, its `index.html` at its top), into `../____publish_rust` : the npm
package `@sava-info-systems/api-maker` with the package of each platform (`-linux-x64`, `-linux-arm64`,
`-darwin-arm64`, `-win32-x64`, each with the engine as a library of an app next to the server : `libam_engine` and
`am_engine.node`, which the clients load into the app's own process) and the sandbox packages of a Mac and of Windows
(`-sandbox-linux-<x64|arm64>`), the
archives of Linux and Windows, the Docker image `savainfosystems/api-maker` (linux/amd64 and linux/arm64), and the
clients of every language (`clients/`, under the names of `clients/names.json` : `api-maker-client`, packed by
`scripts/release/clients.sh` for npm, PyPI, crates.io, NuGet, Maven Central, Go modules and Packagist). It writes
`publish-to-npm.sh`, `publish-to-docker.sh`, `publish-clients.sh`, `publish.sh` and `PUBLISH.md` next to them :
nothing is published by the build. `scripts/release/projects.py bump` puts every client at the number of the release
(`python3 clients/names.py version <number>`), and refuses clients out of step with their names. The repository the
release commits and branches is the one which holds this engine : `api_maker_be/` and `api_maker_fe/` of one
repository, both committed. Python (with build and twine), the JDK, Gradle and the .NET SDK the clients are packed with
are the build assets of `scripts/release/build_assets.sh`, in `../____build_assets` (or `AM_BUILD_ASSETS`) : downloaded
there once at the versions the script names, their checksums checked, whatever the machine has installed.

The machine needs Docker, Node.js and npm, Python 3, and for the packages of macOS a Mac with the Xcode command line
tools and rustup. The servers of Linux are built with the profiles of their runs (profile-guided optimization,
`scripts/release/pgo.sh` : trained by `tools/bench` on the embedded store), and so are their libraries of the engine
(`pgo.sh --for=engine` : Node.js loads the library as the client of JavaScript does, on a project of Supabase,
`tools/bench/pgo_train_engine.mjs`). `release.sh --help` lists every option.

`--no-pgo` builds a release without those profiles in minutes, with the cargo profile `quick` (`Cargo.toml`) : what a
platform needs is one cargo build, each crate compiled by itself, incrementally, and no LTO, which compiles the whole
program again for one changed line. On an M4 with 10 processors the four platforms, the clients and the Docker image
take nine minutes the first time, then two minutes with a few changed functions. The price : a request takes
about 17 % more of the processor than with `--no-pgo --profile=dist`, and the packages are larger. (That one links each
program by a fat LTO, minutes for each : the four platforms take about 45 minutes.) In the copy of the
sources it compiles, the lines which did not change stay where the release before had them
(`scripts/release/lines.py`) : a function holds the numbers of its lines, so one line more would compile every
function below it. A panic of such a build therefore names the line of the copy, a few lines off below a change. The
archives and the npm packages are compressed by several threads (`scripts/release/archives.py`), and the Docker image
is made as soon as the archives of Linux are there. `--balanced=80` keeps every build within 80 % of the processors
and of the memory of the machine, `--resume` goes on with a release which stopped.

What a release compiled stays for the next one in `../____release_cache` (or `AM_RELEASE_CACHE`), a folder outside Docker
and `target/` : the copy of the sources, the target folders of every platform, the packages of crates.io and the image
Linux and Windows are compiled in (`api-maker-release-builder:rust-<version>-<hash of Dockerfile.builder>`). A crate of
crates.io is compiled once, one of this workspace when its sources changed ; for another number only the small ones which
hold the name of the build (`am-build`, `am-server`), never `am-core` (the programs get the number once they are linked,
`scripts/release/number.pl`). Another Rust compiles everything again, so the Rust of the releases is pinned, in
`scripts/release/rust-version`. The folder can be removed : the next release then compiles everything once. The sources are
sent to the container which compiles them, not mounted, and every release writes into a folder of a new name
(`work/run.<date and time>`) : on a Mac a container may see for a while what was in a folder before.

## License

Apache License, Version 2.0 : [../LICENSE](../LICENSE), [../NOTICE](../NOTICE).
