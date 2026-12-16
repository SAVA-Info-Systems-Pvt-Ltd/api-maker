# The adapters of the clients

An adapter lets an app keep its Supabase SDK and talk to the API Maker engine of its `api_maker/` folder. Every
language does the same thing, in the same order. What changes for one language changes here, for all of them.

## What an adapter does

1. **The folder.** `api_maker/` of the current folder, or the one the options name (`project`), or
   `API_MAKER_PROJECT`. A folder without `config.toml` is no project : the URL is used as it is.
2. **The mode.** `auto` (the default), `local`, `remote` or `off`.
   - `API_MAKER=off` in the environment is `off` for every client : plain Supabase, in one variable.
   - `off` and `remote` : the URL as it is. Nothing is started.
   - `auto` : the engine of the folder for a local URL (`127.0.0.1`, `localhost`, `::1`), the URL as it is otherwise.
   - `local` : the engine of the folder, whatever the URL.
3. **The engine.** `AM_ENGINE_PATH` (an `api_maker_be` program), else `api_maker_be` on the `PATH` : the command is
   `<program> project attach --json --dir=<folder>`. Else `npx --no-install api-maker attach --json --dir=<folder>`.
4. **Attach.** The command finds the engine running for the folder, or starts one, and prints what it is : lines may
   come first, the description is the JSON object from the first `{`. Its `api` is the URL the SDK is given.
5. **The keys stay the app's.** The engine of a project takes the keys of its settings : the same ones.

## The description of an engine (`.run/engine.json`)

```json
{
  "pid": 4242, "version": "4.7.0", "project": "teamboard", "folder": "/app/api_maker",
  "api": "http://127.0.0.1:54321", "panel": "http://127.0.0.1:54323", "mail": "http://127.0.0.1:54324",
  "keys": { "anon": "…", "service_role": "…", "publishable": "sb_publishable_…", "secret": "sb_secret_…" }
}
```

## Shadow mode

`API_MAKER_SHADOW=1` : the SDK stays on Supabase ; each read (`GET`, `HEAD` of `/rest/v1/`) is sent to the engine too,
after Supabase answered, with the engine's key of the same role. What differs (status, `content-range`, the first
different value as `$[0].title`) is posted to `<api>/am/v1/shadow`. Shadow mode never changes or delays what the app
gets. The reference is `clients/js/src/shadow.js`.

## The tests

[`cases.json`](cases.json) lists the decisions every adapter makes. A test suite reads it :

- `engineUrl` : for each case, the suite makes a new temporary folder, which is the current folder, the folder of the
  case in it when the case has one (`folder`), and a fake engine program (`AM_ENGINE_PATH`) which writes how it was
  called and prints a description. `<root>` in a value is the temporary folder : a folder named by its full path. An
  adapter passes when, for every case, it attaches or not as the case says, and gives the engine's `api` (or the URL
  as it is).
- `engineCommand` : the suite makes a folder holding the programs of `onPath`, and makes it the whole `PATH` ; with
  `named`, `AM_ENGINE_PATH` names a program. In `command`, `<named>` is that program and `<path>` the folder. A
  `command` of `null` is an error which names `AM_ENGINE_PATH` and says the engine is not found.
- `local`, `notLocal` and `description` : what the test of a URL and the reading of a description give.

Each suite also starts an engine which fails after saying more than a pipe holds on its errors : the adapter reads
both streams at once, and says why the engine failed.

| Adapter | Folder | Tests |
| --- | --- | --- |
| Go | [`go`](../go) | `go test ./...` |
| Rust | [`rust`](../rust) | `cargo test` |
| C# | [`csharp`](../csharp) | `dotnet test` (.NET 10 SDK) |
| Kotlin and Java | [`kotlin`](../kotlin) | `./gradlew test` (JDK 17 or later) |
| PHP | [`php`](../php) | `composer install && composer test` |

The clients of JavaScript ([`js`](../js), the reference, `node --test test/`) and Python ([`python`](../python),
`python -m unittest discover -s tests`) test the same decisions in their own suites. The JavaScript client finds its
engine through its npm package rather than the `PATH`.
