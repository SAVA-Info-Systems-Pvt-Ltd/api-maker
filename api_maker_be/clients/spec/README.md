# The adapters of the clients

An adapter lets an app keep its Supabase SDK and talk to the API Maker engine of its `api_maker/` folder. Every
language does the same thing, in the same order. What changes for one language changes here, for all of them.

## What an adapter does

1. **The folder.** `api_maker/` of the current folder, or the one the options name (`project`), or
   `API_MAKER_PROJECT`. A folder without `config.toml` is no project : the URL is used as it is.
2. **The mode.** `auto` (the default), `local`, `remote` or `off`.
   - `API_MAKER=off` in the environment is `off` for every client : plain Supabase, in one variable.
   - `API_MAKER=local` (and `remote`) is the mode of a client whose code names none. Only in JavaScript : an app which renders on its
     server has one public URL for the server and the browser, and its server has the engine of the folder with this variable.
   - `off` and `remote` : the URL as it is, reached over HTTP. No engine runs in the process.
   - `auto` : the engine of the folder for a local URL (`127.0.0.1`, `localhost`, `::1`), the URL as it is otherwise.
   - `local` : the engine of the folder, whatever the URL.
3. **The engine runs in the app's process.** The engine of the folder is the library of the engine
   (`crates/am-library`, built as `libam_engine.so`, `libam_engine.dylib`, `am_engine.dll` by `crates/am-engine`),
   loaded once in the process : `AM_ENGINE_LIBRARY`, else next to `AM_ENGINE_PATH`, else next to `api_maker_be` on the
   `PATH`, else in the engine package of the machine (`node_modules/<engine package>-<platform>-<arch>`, in the app's
   folder or a folder above it). Its functions are the ones of `crates/am-library/include/am_engine.h`. The SDK's
   requests, its sockets of Realtime and the calls of `g` are calls of those functions : **never HTTP**. Node.js reaches
   them through `am_engine.node` (`crates/am-engine-napi`), the JVM through the functions of JNI of the library.
4. **One engine for a folder in a process.** Every open of it gives the same engine ; it starts with the first one, and
   its requests wait until it answers. It opens no port : the ports of the project (its API, its admin panel) open only
   with the option `listen`, which one process of a machine may give. It stops when the process ends (each language
   closes it as its process ends ; the library stops what is left open when `exit` comes, on Unix).
5. **The keys stay the app's.** The engine of a project takes the keys of its settings : the same ones.

| Language | What the SDK is given |
| --- | --- |
| JavaScript | `global.fetch` and `realtime.transport` of supabase-js (`src/library.js`) |
| Python | the `httpx` client of supabase-py, sync and async, and the connection of its Realtime (`transport.py`) |
| Go | an `*http.Client` (`HTTPClient`), and `Engine` (needs cgo) |
| Rust | `Engine` : `fetch`, `socket`, `send`, `next` |
| C# | the `HttpClient` and the `WebSocketFactory` of the Supabase client (`Library.cs`) |
| Kotlin, Java | the engine of Ktor of supabase-kt (`ApiMakerKtorEngine`, `Library.kt`) |
| PHP | `\ApiMaker\Engine` : `request`, `sys`, `socket`, `send`, `next` (the extension `ffi`), and a handler of Guzzle |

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

## `g` : the calls of the code of API Maker, from the app

Every client gives the app `g.sys` of the code of API Maker (custom APIs, hooks, schedulers) : `g.sys.db` (and its
generated twins), `g.sys.system`, `g.sys.cache`. The library of each client makes the calls of the runner of
JavaScript (`crates/am-sandbox/assets/javascript/runner.js`), written from `types.ts` with the types of its language,
under the client's own namespace ; [`../g_library.py`](../g_library.py) checks that each makes every call and no other.
A client only carries its calls to the engine. So a call is written the same way in a custom API and in the app.

| Language | `g` | The library |
| --- | --- | --- |
| JavaScript, TypeScript | `createG()` of `<package>/g` | `g.sys` of the runner (`calls.js`), the types of `types.ts` (`<package>/types`) |
| Python | `create_g()`, `await acreate_g()` | `api_maker_client.am` |
| Go | `apimaker.NewG(apimaker.GOptions{})` | `<module>/am` |
| Rust | `G::new(GOptions::default())` | `api_maker_client::am` |
| C# | `ApiMakerG.Create()` | `ApiMaker.Am` |
| Kotlin, Java | `ApiMakerG.create()` | `dev.apimaker.am` |
| PHP | `\ApiMaker\G::create()` | `ApiMaker\Am` |

**The engine of `g`.** Nothing is reached until the first call. Then, in this order :

1. `API_MAKER=off`, or the mode `off` : every call fails (`503`) : the app runs on Supabase, which has no `g`.
2. The URL is the option `url`, else `SUPABASE_URL` ; the key is the option `key`, else `SUPABASE_SECRET_KEY`, else
   `SUPABASE_SERVICE_ROLE_KEY`.
3. Mode `local`, or `auto` with a local URL or none : the engine of the folder, in the process, as above. Each call is
   a call of its library (`am_engine_sys`), with no key : the app owns the process. `local` without a folder fails
   (`500`) ; a library which is not found, `503`.
4. Else the URL is the engine (mode `remote`, or `auto` with a URL of another machine). No URL : `500` ; no key : `401`.

A failure to find the engine is not kept : the next call looks again.

**The wire of the engine of another machine.** `POST <engine>/am/v1/sys/<call>`, `<call>` as the code names it (`db.getAll`, `db.gen.getAllGen`,
`system.emitEventWS`, `cache.setKey`) ; the body is the list of the arguments as JSON ; `apikey: <the secret key>`, no
`authorization`. Only the secret key opens it (`sb_secret_…`, or the legacy `service_role` key) : `401` without a key,
`403` with another (the publishable key, a user's token). The engine makes the call for the project's account
(`[project] admin_path`), as a custom API's code makes it (`crates/am-core/src/supabase/g_sys.rs`).

- **The answer** is what a runner is answered : `{"ok":true,"value":…}`, or `{"ok":false,"errors":[…]}` with the
  status of the first error (its `code` when it is one of HTTP, else `500`). A client gives the value, or throws the
  errors as the language's library throws them (a list in JavaScript, `Errors` in Python, `*am.Errors` in Go…). An
  answer which is none of these (a `404` of an older engine, a proxy's page) is an error which says so.
- **The values** are plain JSON (a date is its text), as the runners of every language but JavaScript read them. The
  JavaScript client sends `x-am-values: tagged` : the values keep their kinds both ways (`{"$am":"d","v":…}` for a
  date, bytes, `undefined`, ids of MongoDB… : `clients/js/src/values.js`, `crates/am-sandbox/src/value.rs`).
- **A whole answer** is asked for as the language's library asks : `true` as an argument in JavaScript, a last argument
  `{"$full":true}` in the typed languages.
- **Streams** (`db.getAllByStream`, `db.queryByStream`, and `…Gen` of `db.gen`) : the body is `[query]`, the function
  stays in the app. The answer is `application/x-ndjson` : a line `{"rows":[…]}` for each bunch of rows (a key `to` may
  come with it), and a last line `{"done":{"ok":…}}`. Each row goes to the function before the next is read ; what the
  function throws ends the call, and the client stops reading. A stream which fails before its first rows is answered
  whole, with its status. Lines which end before `done` : an error (`502`).
- `test.*` is refused (a test case's), so is any path which is not a call of `db.`, `system.`, `cache.`.

## The tests

[`cases.json`](cases.json) lists the decisions every adapter makes. A test suite reads it :

- `localFolder` : for each case, the suite makes a new temporary folder, which is the current folder, with the folder
  of the case in it when the case has one (`folder`). `<root>` in a value is the temporary folder : a folder named by
  its full path. An adapter passes when, for every case, it runs the engine of the folder in the process or not, as
  `inProcess` says (its decision function : `LocalFolder`, `local_folder`, `localFolder`).
- `engineCommand` : the suite makes a folder holding the programs of `onPath`, and makes it the whole `PATH` ; with
  `named`, `AM_ENGINE_PATH` names a program. In `command`, `<named>` is that program and `<path>` the folder. A
  `command` of `null` is an error which names `AM_ENGINE_PATH` and says the engine is not found.
- `local`, `notLocal` and `description` : what the test of a URL and the reading of a description give.

`engineCommand` and `description` are for `attach`, which each adapter keeps for a program which wants the engine of a
folder as a process of its own : each suite also starts an engine which fails after saying more than a pipe holds on
its errors, and the adapter reads both streams at once and says why the engine failed.

The suites of `g` (`g.test.js`, `test_g.py`, `g_test.go`, `tests/g.rs`, `GTests.cs`, `GTest.kt`, `GTest.php`) answer
with a fake engine of another machine : what a call sends, the values, the errors, streams (the order of the rows, a
failure before and after the first rows, a function which throws), the URL and the variables, `API_MAKER=off`, a
library of the engine which is not there, and the library of `g` with the calls of the runner. With `AM_TEST_G_PROJECT`
(an `api_maker` folder) and `AM_ENGINE_LIBRARY`, each also runs its calls on a real engine in its process (a table of
its own, rows written and read, 2,500 rows streamed, errors, the cache). `python3 -m unittest clients/test_g_library.py`
checks the files of the client of JavaScript and the calls of every library.

The suites of the library (`library.test.js`, `test_library.py`, `library_live_test.go`, `tests/library.rs`,
`LibraryTests.cs`, `LibraryTest.kt`, `LibraryTest.php`) check the bytes of the wire, where the library is found, and,
with `AM_TEST_LIBRARY_PROJECT` (a project whose migrations made `public.notes`, as `crates/am-library/tests/live.rs`
says) and `AM_ENGINE_LIBRARY`, the SDK of the language on the engine in the process : REST, Storage, Auth, Realtime,
`g`, many requests at once, and that nothing reaches the network (JavaScript and Python watch every connection, Go
gives HTTP a transport which refuses, C# and Kotlin give the network a proxy which answers nothing, PHP runs a program
without the functions of the network).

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
