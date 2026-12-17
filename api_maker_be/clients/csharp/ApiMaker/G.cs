// g in the app : g.Sys of the code of API Maker (custom APIs, hooks, schedulers), called from the app's own process.
// The same calls and the same answers as in a custom API, what each call takes a class of C#.
//
//     using ApiMaker;
//     using ApiMaker.Am;
//
//     var g = ApiMakerG.Create();
//     var notes = await g.Sys.Db.Gen.GetAllGen(new GetAll("supabase", "postgres", "public.notes") { Limit = 10 });
//
// Each call is made by the engine for the project's account, as its code makes it, so g belongs to code which runs on a
// server. Nothing is reached until the first call, which finds the engine : with a local URL, or none, the engine of
// ./api_maker runs inside this process (ApiMakerEngine.Open) and each call is a call of its library, never HTTP, with
// no key ; Url and Key (or SUPABASE_URL, and SUPABASE_SECRET_KEY or SUPABASE_SERVICE_ROLE_KEY) name an engine of another
// machine, reached over HTTP (POST <engine>/am/v1/sys/<call>, the arguments as a list of JSON : clients/spec/README.md).
// A call which fails throws AmErrors. ApiMaker.Am holds the calls with their types, written from types.ts
// (clients/g_library.py checks them).
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using ApiMaker.Am;

namespace ApiMaker;

/// <summary>Where g finds its engine, when the defaults do not fit.</summary>
/// <param name="Url">The engine's URL (default SUPABASE_URL). A URL of another machine is reached over HTTP ; a local one, or none, runs the engine of the api_maker folder inside this process (no HTTP, no key).</param>
/// <param name="Key">The project's secret key for an engine reached by its URL, sb_secret_… or the service_role key (default SUPABASE_SECRET_KEY, else SUPABASE_SERVICE_ROLE_KEY).</param>
/// <param name="Engine">"auto" (the default), "local" (always the folder's), "remote" (Url only) or "off" (no g).</param>
/// <param name="Project">The api_maker folder (default ./api_maker, or API_MAKER_PROJECT).</param>
/// <param name="Cwd">The folder Project is read from (default the current folder).</param>
/// <param name="Headers">Headers sent with every call (a proxy's own).</param>
/// <param name="Http">The HttpClient the calls to an engine of another machine go through (default one of g's own).</param>
/// <param name="Listen">The ports of the project open too, when its engine runs in this process (its APIs for browsers, the admin panel) : one process of a machine may.</param>
public sealed record ApiMakerGOptions(
    string? Url = null,
    string? Key = null,
    string Engine = "auto",
    string? Project = null,
    string? Cwd = null,
    IReadOnlyDictionary<string, string>? Headers = null,
    HttpClient? Http = null,
    bool Listen = false);

/// <summary>The engine the calls go to : InProcess when it is the engine of the folder inside this process (Api is empty then).</summary>
public sealed record ApiMakerEngineInfo(string Api, bool Attached, bool InProcess);

/// <summary>g of the app : what the code of API Maker gets, but the request and the answer, which the app has its own of.
/// One for the app : its calls may be made from any thread.</summary>
public sealed class ApiMakerG : IDisposable
{
    private readonly Wire wire;

    /// <summary>The calls of the code of API Maker : g.Sys.Db (and g.Sys.Db.Gen, g.Sys.Db.Full), g.Sys.System, g.Sys.Cache.</summary>
    public Sys Sys { get; }

    /// <summary>Lines on the standard output, under the names of the logger of the code of API Maker.</summary>
    public ApiMakerLogger Logger { get; } = new();

    private ApiMakerG(ApiMakerGOptions options)
    {
        wire = new Wire(options);
        Sys = new Sys(new Run(null, new JsonObject(), new JsonObject(), wire.Call, wire.Stream));
    }

    /// <summary>g for the app : nothing is reached until the first call.</summary>
    public static ApiMakerG Create(ApiMakerGOptions? options = null) => new(options ?? new ApiMakerGOptions());

    /// <summary>The engine the calls go to, found at the first call.</summary>
    public async Task<ApiMakerEngineInfo> Engine()
    {
        var found = await wire.Engine();
        return new ApiMakerEngineInfo(found.Api, found.Attached, found.Here != null);
    }

    /// <summary>Lets go of the HttpClient of g's own.</summary>
    public void Dispose() => wire.Dispose();

    private sealed record Found(string Api, string Key, bool Attached, ApiMakerEngine? Here = null);

    /// <summary>The calls of one g : the engine found at the first call.</summary>
    private sealed class Wire(ApiMakerGOptions options) : IDisposable
    {
        private const string SysPath = "/am/v1/sys/";
        private readonly HttpClient http = options.Http ?? new HttpClient { Timeout = TimeSpan.FromMinutes(10) };
        private readonly SemaphoreSlim finding = new(1, 1);
        private Found? found;

        public void Dispose()
        {
            if (options.Http == null) http.Dispose();
        }

        private static AmErrors Failure(int code, string message) => new(message, code);

        private static string? Variable(string name)
        {
            var value = Environment.GetEnvironmentVariable(name);
            return string.IsNullOrEmpty(value) ? null : value;
        }

        public async Task<Found> Engine()
        {
            if (found is { } known) return known;
            await finding.WaitAsync();
            try
            {
                return found ??= await Task.Run(Find);
            }
            finally
            {
                finding.Release();
            }
        }

        /// <summary>Where the calls go : the decisions of ApiMakerEngine.LocalFolder, and API_MAKER=off, which has no g.</summary>
        private Found Find()
        {
            var mode = options.Engine;
            if (mode is not ("auto" or "local" or "remote" or "off")) throw Failure(500, $"Engine is \"auto\", \"local\", \"remote\" or \"off\" : not \"{mode}\"");
            if (Variable("API_MAKER") == "off" || mode == "off") throw Failure(503, "API_MAKER=off : the app runs on Supabase, which has no g. g calls the API Maker engine.");
            var url = options.Url ?? Variable("SUPABASE_URL");
            var key = options.Key ?? Variable("SUPABASE_SECRET_KEY") ?? Variable("SUPABASE_SERVICE_ROLE_KEY");
            if (mode == "local" || (mode == "auto" && (url == null || ApiMakerEngine.IsLocal(url))))
            {
                var folder = ApiMakerEngine.ProjectFolder(options.Project, options.Cwd);
                if (folder != null)
                {
                    try
                    {
                        return new Found("", "", true, ApiMakerEngine.Open(folder, new ApiMakerEngineOptions(Listen: options.Listen)));
                    }
                    catch (InvalidOperationException error)
                    {
                        throw Failure(503, error.Message);
                    }
                }
                if (mode == "local") throw Failure(500, $"No api_maker folder with a config.toml in {options.Cwd ?? Directory.GetCurrentDirectory()} : `npx api-maker init` makes one.");
            }
            if (url == null) throw Failure(500, "No engine for g : run it next to an api_maker folder, or give Url and Key (or SUPABASE_URL and SUPABASE_SECRET_KEY).");
            if (key == null) throw Failure(401, "No secret key for g : give Key (or SUPABASE_SECRET_KEY, SUPABASE_SERVICE_ROLE_KEY). g makes the calls of the project's code, the secret key opens them.");
            return new Found(url.TrimEnd('/'), key, false);
        }

        /// <summary>Posts a call to an engine of another machine.</summary>
        private async Task<HttpResponseMessage> Send(Found engine, string api, string body, HttpCompletionOption completion, CancellationToken stop = default)
        {
            using var request = new HttpRequestMessage(HttpMethod.Post, engine.Api + SysPath + api) { Content = new StringContent(body, Encoding.UTF8, "application/json") };
            foreach (var (name, value) in options.Headers ?? new Dictionary<string, string>()) request.Headers.TryAddWithoutValidation(name, value);
            request.Headers.TryAddWithoutValidation("apikey", engine.Key);
            try
            {
                return await http.SendAsync(request, completion, stop);
            }
            catch (HttpRequestException error)
            {
                throw Failure(503, $"The engine at {engine.Api} did not answer : {error.Message}");
            }
        }

        /// <summary>What the engine of this process answered a call : `{"ok": …}` as it wrote it, or an answer which says why it is none.</summary>
        private static JsonObject SaidHere(ApiMakerAnswer answer)
        {
            try
            {
                if (JsonNode.Parse(answer.Body) is JsonObject said && said["ok"] is JsonValue ok && ok.TryGetValue<bool>(out _)) return said;
            }
            catch (JsonException)
            {
                // No JSON : said below.
            }
            var text = Encoding.UTF8.GetString(answer.Body);
            return new JsonObject { ["ok"] = false, ["errors"] = new JsonArray(new JsonObject { ["code"] = answer.Status >= 400 ? answer.Status : 502, ["message"] = $"The engine answered {answer.Status} : {(text.Length > 200 ? text[..200] : text)}" }) };
        }

        /// <summary>What a whole answer says : `{"ok": …}` as the engine wrote it, or an answer which says why it is none.</summary>
        private static async Task<JsonObject> Whole(HttpResponseMessage answer, Found engine)
        {
            var text = await answer.Content.ReadAsStringAsync();
            try
            {
                if (JsonNode.Parse(text) is JsonObject said && said["ok"] is JsonValue ok && ok.TryGetValue<bool>(out _)) return said;
            }
            catch (JsonException)
            {
                // No JSON : said below.
            }
            var status = (int)answer.StatusCode;
            var why = status == 404
                ? $"The engine at {engine.Api} does not answer the calls of g (HTTP 404) : it needs API Maker 4.7 or newer, in project mode."
                : $"The engine at {engine.Api} answered HTTP {status} : {(text.Length > 200 ? text[..200] : text)}";
            return new JsonObject { ["ok"] = false, ["errors"] = new JsonArray(new JsonObject { ["code"] = status >= 400 ? status : 502, ["message"] = why }) };
        }

        private static JsonObject Failed(AmErrors refused) => new() { ["ok"] = false, ["errors"] = refused.Json.DeepClone() };

        /// <summary>A call of g's run (Run's call).</summary>
        public async Task<JsonObject> Call(string api, JsonArray args)
        {
            try
            {
                var engine = await Engine();
                if (engine.Here is { } here) return SaidHere(await here.SysAsync(api, args.ToJsonString()));
                using var answer = await Send(engine, api, args.ToJsonString(), HttpCompletionOption.ResponseContentRead);
                return await Whole(answer, engine);
            }
            catch (AmErrors refused)
            {
                return Failed(refused);
            }
        }

        /// <summary>A call of the engine of this process which hands its rows over : its lines taken one at a time.</summary>
        private static async Task<JsonObject> StreamHere(ApiMakerEngine engine, string api, JsonArray args, Func<JsonNode?, Task> each)
        {
            var answer = await engine.SysAsync(api, args.ToJsonString());
            if (answer.Stream is not ulong stream) return SaidHere(answer);
            try
            {
                while (true)
                {
                    var (kind, line) = await engine.NextAsync(stream);
                    if (kind != ApiMakerPieceKind.Data) break;
                    if (JsonNode.Parse(line) is not JsonObject said) continue;
                    if (said["done"] is JsonObject done) return (JsonObject)done.DeepClone();
                    if (said["rows"] is JsonArray rows)
                        foreach (var row in rows.ToArray())
                        {
                            rows.Remove(row);
                            await each(row);
                        }
                }
            }
            finally
            {
                // What the function threw ends the call : the engine stops reading the rows. The last line ended it already.
                engine.Drop(stream);
            }
            return new JsonObject { ["ok"] = false, ["errors"] = new JsonArray(new JsonObject { ["code"] = 502, ["message"] = $"The engine stopped before the end of the rows of {api}." }) };
        }

        /// <summary>A call which hands its rows over as they arrive (Run's stream) : each line of rows goes to `each`, the last says how the call ended.</summary>
        public async Task<JsonObject> Stream(string api, JsonArray args, Func<JsonNode?, Task> each)
        {
            using var stop = new CancellationTokenSource();
            HttpResponseMessage answer;
            Found engine;
            try
            {
                engine = await Engine();
                if (engine.Here is { } here) return await StreamHere(here, api, args, each);
                answer = await Send(engine, api, args.ToJsonString(), HttpCompletionOption.ResponseHeadersRead, stop.Token);
            }
            catch (AmErrors refused)
            {
                return Failed(refused);
            }
            using (answer)
            {
                if (answer.Content.Headers.ContentType?.MediaType != "application/x-ndjson") return await Whole(answer, engine);
                using var lines = new StreamReader(await answer.Content.ReadAsStreamAsync(stop.Token), Encoding.UTF8);
                try
                {
                    while (await lines.ReadLineAsync(stop.Token) is { } line)
                    {
                        if (string.IsNullOrWhiteSpace(line)) continue;
                        if (JsonNode.Parse(line) is not JsonObject said) continue;
                        if (said["done"] is JsonObject done) return (JsonObject)done.DeepClone();
                        if (said["rows"] is JsonArray rows)
                            foreach (var row in rows.ToArray())
                            {
                                rows.Remove(row);
                                await each(row);
                            }
                    }
                }
                catch
                {
                    // What the function threw ends the call : the engine stops sending.
                    stop.Cancel();
                    throw;
                }
                return new JsonObject { ["ok"] = false, ["errors"] = new JsonArray(new JsonObject { ["code"] = 502, ["message"] = $"The engine at {engine.Api} stopped before the end of the rows of {api}." }) };
            }
        }
    }
}

/// <summary>g.Logger of the app : the parts of a line on the standard output, an object as JSON.</summary>
public sealed class ApiMakerLogger
{
    private static void Write(object?[] parts) => Console.WriteLine(string.Join(" ", parts.Select(part => part switch
    {
        string text => text,
        JsonNode node => node.ToJsonString(),
        null => "null",
        _ => part.ToString(),
    })));

    /// <summary>Writes a line.</summary>
    public void Log(params object?[] parts) => Write(parts);

    /// <summary>Writes a line.</summary>
    public void Debug(params object?[] parts) => Write(parts);

    /// <summary>Writes a line.</summary>
    public void Info(params object?[] parts) => Write(parts);

    /// <summary>Writes a line.</summary>
    public void Warn(params object?[] parts) => Write(parts);

    /// <summary>Writes a line.</summary>
    public void Error(params object?[] parts) => Write(parts);
}
