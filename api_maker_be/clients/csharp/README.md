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

- For a local URL, the engine of `./api_maker` is attached first (started when it does not run), and its address is
  given to the client. The keys stay yours : the engine takes the same ones.
- `new ApiMakerOptions(Engine: "auto" | "local" | "remote" | "off", Project: "./api_maker")` : only when the defaults
  do not fit. `ApiMakerEngine.EngineUrl(url)` gives the address alone, for any other client.
- `API_MAKER=off` : the URL as it is, plain Supabase, in one variable.
- The engine : `AM_ENGINE_PATH` (an `api_maker_be` program), else `api_maker_be` on the `PATH`, else `npx api-maker`.

The package runs on .NET 8 and later, with `Supabase` 8. The rules are the ones of every adapter of API Maker
(`clients/spec`). Tests : `dotnet test` in this folder (.NET 10 SDK).
