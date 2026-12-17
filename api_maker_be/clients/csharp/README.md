<!-- names:title -->
# api-maker-client : C# and .NET
<!-- /names:title -->

Keep your Supabase client of .NET (`Supabase` on NuGet), and run your project on the API Maker engine of your app's
`api_maker/` folder.

<!-- names:install -->
From NuGet :

```sh
dotnet add package api-maker-client
```
<!-- /names:install -->

```csharp
using ApiMaker;

var supabase = ApiMakerClient.Create(
    Environment.GetEnvironmentVariable("SUPABASE_URL")!,
    Environment.GetEnvironmentVariable("SUPABASE_ANON_KEY")!,
    new Supabase.SupabaseOptions { AutoConnectRealtime = true });
await supabase.InitializeAsync();
var tasks = await supabase.From<TaskRow>().Get();
```

- For a local URL, the engine of `./api_maker` runs inside the app's process : the client's `HttpClient` and its web
  sockets of Realtime reach it by calls of the engine's library, never over HTTP. The keys stay yours : the engine
  takes the same ones.
- `new ApiMakerOptions(Engine: "auto" | "local" | "remote" | "off", Project: "./api_maker", Listen: false)` : only
  when the defaults do not fit. `Listen` opens the ports of the project too (its API, its admin panel) : one process of
  a machine may.
- `ApiMakerEngine.Open(folder)` gives the engine itself, for any other client : `HttpClient()`, `WebSocketFactory()`,
  `FetchAsync`, `SysAsync`. The engines stop as the process ends.
- `API_MAKER=off` : the URL as it is, plain Supabase, in one variable. A URL of another machine is reached over HTTP.
- The library of the engine : `AM_ENGINE_LIBRARY`, else next to `AM_ENGINE_PATH` or to `api_maker_be` on the `PATH`,
  else the engine package of the machine in `node_modules`.

## `g` : the calls of the code of API Maker

`g.Sys` of a custom API, in the app : the same calls and answers, what each call takes a class of C# (`ApiMaker.Am`,
written from `types.ts`).

```csharp
using ApiMaker;
using ApiMaker.Am;

var g = ApiMakerG.Create();   // the engine of ./api_maker, in this process : nothing is reached before the first call
var notes = await g.Sys.Db.Gen.GetAllGen(new GetAll("supabase", "postgres", "public.notes") { Limit = 10 });
await g.Sys.Db.Gen.QueryByStreamGen(new Query("supabase", "postgres", "public.notes"), async row => { });
await g.Sys.Cache.SetKey("greeting", "hello", 60);
```

- With a local URL or none, each call is a call of the library of the engine of `./api_maker`, with no key.
  `ApiMakerG.Create(new ApiMakerGOptions(Url: …, Key: …))` (or `SUPABASE_URL` and `SUPABASE_SECRET_KEY`) reaches an
  engine of another machine over HTTP, with the project's secret key. `g` is for a server. A call which fails throws
  `AmErrors`.
- A table made by a migration has no schema of API Maker : its calls are the ones of `g.Sys.Db.Gen`.

The package runs on .NET 8 and later, with `Supabase` 8. The rules are the ones of every adapter of API Maker
(`clients/spec`). Tests : `dotnet test` in this folder (.NET 10 SDK) ; on a real engine in the process with
`AM_TEST_LIBRARY_PROJECT` and `AM_TEST_G_PROJECT` (an api_maker folder) and `AM_ENGINE_LIBRARY=<libam_engine>`.
