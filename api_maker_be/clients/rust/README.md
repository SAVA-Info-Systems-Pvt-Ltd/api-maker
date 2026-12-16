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
let url = api_maker_client::engine_url(&std::env::var("SUPABASE_URL")?, &api_maker_client::Options::default())?;
let rest = postgrest::Postgrest::new(format!("{url}/rest/v1"))
    .insert_header("apikey", std::env::var("SUPABASE_ANON_KEY")?);
let tasks = rest.from("tasks").select("id, title").execute().await?;
```

- For a local URL, the engine of `./api_maker` is attached first (started when it does not run), and its address is
  given back. The keys stay yours : the engine takes the same ones.
- `Options { engine: Some("auto" | "local" | "remote" | "off"), project: Some("./api_maker") }` : only when the
  defaults do not fit.
- `API_MAKER=off` : the URL as it is, plain Supabase, in one variable.
- The engine : `AM_ENGINE_PATH` (an `api_maker_be` program), else `api_maker_be` on the `PATH`, else `npx api-maker`.
- The crate needs only `serde_json` : it goes with `postgrest`, `supabase-rs` or any client.

The rules are the ones of every adapter of API Maker (`clients/spec`). Tests : `cargo test`.
