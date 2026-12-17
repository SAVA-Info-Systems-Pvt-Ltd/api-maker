<!-- names:title -->
# api-maker-client : Rust
<!-- /names:title -->

Keep your Supabase client of Rust, and run your project on the API Maker engine of your app's `api_maker/` folder.

<!-- names:install -->
From crates.io :

```sh
cargo add api-maker-client
```
<!-- /names:install -->

```rust
let key = std::env::var("SUPABASE_ANON_KEY")?;
let engine = api_maker_client::engine(&std::env::var("SUPABASE_URL")?, &api_maker_client::Options::default())?
    .expect("a local URL : the engine of ./api_maker");
let answer = engine.fetch("GET", "/rest/v1/tasks?select=id,title", &[("apikey", key.as_str())], b"");
let tasks = answer.json()?;
api_maker_client::close_all(std::time::Duration::from_secs(5)); // as the program ends
```

- For a local URL, the engine of `./api_maker` runs inside the program : each request is a call of the engine's
  library, never HTTP. `engine` gives `None` for a URL of another machine : send its requests with the client of your
  choice (`postgrest`, `supabase-rs`…). The keys stay yours : the engine takes the same ones.
- `Engine` : `fetch` (REST, Storage, Auth, the APIs of the project), `sys` (a call of `g.sys`), and the sockets of
  Realtime (`socket`, `send`, `next`, `drop_stream`). A call blocks its thread : in async code,
  `tokio::task::spawn_blocking`.
- `Options { engine: Some("auto" | "local" | "remote" | "off"), project: Some("./api_maker"), listen: false }` : only
  when the defaults do not fit. `listen` opens the ports of the project too (its API, its admin panel) : one process of
  a machine may.
- `API_MAKER=off` : the URL as it is, plain Supabase, in one variable.
- The library of the engine : `AM_ENGINE_LIBRARY`, else next to `AM_ENGINE_PATH` or to `api_maker_be` on the `PATH`,
  else the engine package of the machine in `node_modules`.

## `g` : the calls of the code of API Maker

`g.sys` of a custom API, in the app : the same calls and answers, what each call takes a type of Rust (the module `am`,
written from `types.ts`).

```rust
use api_maker_client::am::{Count, GetAll};
use api_maker_client::{G, GOptions};

let g = G::new(GOptions::default()); // the engine of ./api_maker, in this program : nothing is reached before the first call
let notes = g.sys.db.get_all_gen(GetAll::new("supabase", "postgres", "public.notes").limit(10))?;
let count = g.sys.db.count_gen(Count::new("supabase", "postgres", "public.notes"))?;
g.sys.db.get_all_by_stream_gen(GetAll::new("supabase", "postgres", "public.notes"), |row| Ok(()))?;
```

- A call blocks its thread until it is answered : in async code, `tokio::task::spawn_blocking`. `G` is `Send + Sync`.
- With a local URL or none, each call is a call of the library of the engine of `./api_maker`, with no key.
  `GOptions { url, key, .. }` (or `SUPABASE_URL` and `SUPABASE_SECRET_KEY`) reaches an engine of another machine over
  HTTP, with the project's secret key. `g` is for a server. A call which fails gives `am::Errors`.
- A table made by a migration has no schema of API Maker : its calls are the `…_gen` ones.

The rules are the ones of every adapter of API Maker (`clients/spec`). Tests : `cargo test` (on a real engine in the
program : `AM_TEST_LIBRARY_PROJECT=<api_maker folder> AM_TEST_G_PROJECT=<api_maker folder>
AM_ENGINE_LIBRARY=<libam_engine> cargo test`).
