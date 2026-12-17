// g : what a call sends and gives (plain JSON, the typed answers of ApiMaker.Am, AmErrors), streams, how the engine is
// found, and that ApiMaker.Am is the runner's library. A fake engine answers here (a small server of HTTP/1.1) ; the
// last test runs calls on a real one, inside this process (AM_TEST_G_PROJECT, AM_ENGINE_LIBRARY). The tests which change the environment run
// one by one (the collection "environment" of EngineTests).
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json.Nodes;
using ApiMaker;
using ApiMaker.Am;
using Xunit;

/// <summary>A fake engine on a port of this machine : `answer` gives JSON (an object), the lines of a stream (a list of
/// texts) or a status and a text.</summary>
internal sealed class FakeEngine : IDisposable
{
    public sealed record Asked(string Call, JsonArray Args, Dictionary<string, string> Headers);

    private readonly TcpListener listener = new(IPAddress.Loopback, 0);
    private readonly List<Asked> asked = [];

    public string Url { get; }

    public FakeEngine(Func<string, JsonArray, object> answer)
    {
        listener.Start();
        Url = $"http://127.0.0.1:{((IPEndPoint)listener.LocalEndpoint).Port}";
        _ = Task.Run(async () =>
        {
            while (true)
            {
                TcpClient client;
                try
                {
                    client = await listener.AcceptTcpClientAsync();
                }
                catch
                {
                    return;
                }
                _ = Task.Run(() => Serve(client, answer));
            }
        });
    }

    public List<Asked> Calls
    {
        get
        {
            lock (asked) return [.. asked];
        }
    }

    private async Task Serve(TcpClient client, Func<string, JsonArray, object> answer)
    {
        using (client)
        {
            var stream = client.GetStream();
            var reader = new StreamReader(stream, Encoding.UTF8, false, 1024, leaveOpen: true);
            var first = await reader.ReadLineAsync();
            if (first == null) return;
            var headers = new Dictionary<string, string>();
            string? line;
            while (!string.IsNullOrEmpty(line = await reader.ReadLineAsync()))
            {
                var at = line.IndexOf(':');
                headers[line[..at].Trim().ToLowerInvariant()] = line[(at + 1)..].Trim();
            }
            var length = headers.TryGetValue("content-length", out var said) ? int.Parse(said) : 0;
            var body = new char[length];
            var read = 0;
            while (read < length) read += await reader.ReadAsync(body, read, length - read);
            var call = first.Split(' ')[1].Replace("/am/v1/sys/", "");
            var args = JsonNode.Parse(new string(body)) as JsonArray ?? [];
            lock (asked) asked.Add(new Asked(call, args, headers));
            var (status, kind, text) = answer(call, args) switch
            {
                string[] lines => (200, "application/x-ndjson; charset=utf-8", string.Concat(lines.Select(one => one + "\n"))),
                (int code, string html) => (code, "text/html", html),
                var json => (200, "application/json", JsonSerializerOf(json)),
            };
            var bytes = Encoding.UTF8.GetBytes(text);
            var head = Encoding.UTF8.GetBytes($"HTTP/1.1 {status} X\r\ncontent-type: {kind}\r\ncontent-length: {bytes.Length}\r\nconnection: close\r\n\r\n");
            await stream.WriteAsync(head);
            await stream.WriteAsync(bytes);
        }
    }

    private static string JsonSerializerOf(object json) => json is JsonNode node ? node.ToJsonString() : System.Text.Json.JsonSerializer.Serialize(json);

    public void Dispose() => listener.Stop();
}

[Collection("environment")]
public sealed class GTests : IDisposable
{
    private static readonly string[] Variables = ["SUPABASE_URL", "SUPABASE_SECRET_KEY", "SUPABASE_SERVICE_ROLE_KEY", "API_MAKER", "API_MAKER_PROJECT", "AM_ENGINE_PATH", "AM_ENGINE_LIBRARY"];
    private readonly Dictionary<string, string?> found = Variables.ToDictionary(name => name, Environment.GetEnvironmentVariable);
    private readonly List<IDisposable> made = [];
    private readonly List<string> folders = [];

    public GTests()
    {
        foreach (var name in Variables) Environment.SetEnvironmentVariable(name, null);
    }

    public void Dispose()
    {
        foreach (var (name, value) in found) Environment.SetEnvironmentVariable(name, value);
        foreach (var one in made) one.Dispose();
        foreach (var folder in folders) Directory.Delete(folder, recursive: true);
    }

    private FakeEngine Fake(Func<string, JsonArray, object> answer)
    {
        var fake = new FakeEngine(answer);
        made.Add(fake);
        return fake;
    }

    private static JsonObject Ok(JsonNode? value) => new() { ["ok"] = true, ["value"] = value };

    private ApiMakerG Remote(FakeEngine fake)
    {
        var g = ApiMakerG.Create(new ApiMakerGOptions(Url: fake.Url, Key: "sb_secret_test"));
        made.Add(g);
        return g;
    }

    [Fact]
    public async Task NothingIsReachedBeforeTheFirstCallWhichPostsItsArguments()
    {
        var fake = Fake((_, _) => Ok(new JsonArray(new JsonObject { ["id"] = 1, ["name"] = "pen" })));
        var g = Remote(fake);
        Assert.Empty(fake.Calls);
        var rows = await g.Sys.Db.Gen.GetAllGen(new GetAll("supabase", "postgres", "public.products") { Limit = 2, Sort = "-id" });
        Assert.Equal("pen", rows[0].GetString("name"));
        var call = fake.Calls[0];
        Assert.Equal("db.gen.getAllGen", call.Call);
        Assert.Equal("""[{"instance":"supabase","database":"postgres","collection":"public.products","queryParams":{"limit":2,"sort":"-id"}}]""", call.Args.ToJsonString());
        Assert.Equal("sb_secret_test", call.Headers["apikey"]);
        Assert.False(call.Headers.ContainsKey("x-am-values"), "plain JSON, the values of C#");
        Assert.False(call.Headers.ContainsKey("authorization"));
        await g.Sys.Db.Gen.Full.CountGen(new Count("i", "d", "c"));
        Assert.Equal("""{"$full":true}""", fake.Calls[1].Args[^1]!.ToJsonString());
        Assert.Equal(new ApiMakerEngineInfo(fake.Url, false, false), await g.Engine());
    }

    [Fact]
    public async Task ACallWhichFailsThrowsItsErrors()
    {
        var fake = Fake((call, _) => call == "db.getAll"
            ? new JsonObject { ["ok"] = false, ["errors"] = new JsonArray(new JsonObject { ["code"] = 400, ["message"] = "Schema is not defined for this collection 'x'." }) }
            : (404, "<html>Not Found</html>"));
        var g = Remote(fake);
        var refused = await Assert.ThrowsAsync<AmErrors>(() => g.Sys.Db.GetAll(new GetAll("supabase", "postgres", "x")));
        Assert.Equal(400, refused.Code);
        Assert.Contains("Schema is not defined", refused.Message);
        refused = await Assert.ThrowsAsync<AmErrors>(() => g.Sys.Cache.GetKey("k"));
        Assert.Equal(404, refused.Code);
        Assert.Contains("it needs API Maker 4.7 or newer", refused.Message);
        var gone = ApiMakerG.Create(new ApiMakerGOptions(Url: "http://127.0.0.1:9", Key: "k"));
        refused = await Assert.ThrowsAsync<AmErrors>(() => gone.Sys.Cache.GetKey("k"));
        Assert.Equal(503, refused.Code);
        Assert.Contains("did not answer", refused.Message);
    }

    private FakeEngine StreamFake() => Fake((_, args) => args[0]?["case"]?.GetValue<string>() switch
    {
        "rows" => new[] { """{"rows":[{"id":1},{"id":2}]}""", """{"to":3,"rows":[{"id":3}]}""", """{"done":{"ok":true,"value":null}}""" },
        "refused" => new JsonObject { ["ok"] = false, ["errors"] = new JsonArray(new JsonObject { ["code"] = 404, ["message"] = "No table" }) },
        "broke" => new[] { """{"rows":[{"id":1}]}""", """{"done":{"ok":false,"errors":[{"code":500,"message":"The connection broke"}]}}""" },
        "many" => Enumerable.Range(0, 100).Select(index => $$"""{"rows":[{"id":{{index}}}]}""").Append("""{"done":{"ok":true}}""").ToArray(),
        _ => (object)new[] { """{"rows":[{"id":1}]}""" },
    });

    [Fact]
    public async Task TheRowsOfAStreamReachTheFunctionOneByOne()
    {
        var fake = StreamFake();
        var g = Remote(fake);
        var seen = new List<long>();
        await g.Sys.Db.Gen.QueryByStreamGen(new Query("i", "d", "c") { ["case"] = "rows" }, async row =>
        {
            await Task.Delay(1);
            seen.Add(row.GetInt64("id"));
        });
        Assert.Equal([1L, 2L, 3L], seen);
        Assert.Equal("db.gen.queryByStreamGen", fake.Calls[0].Call);
        Assert.Single(fake.Calls[0].Args);
    }

    [Fact]
    public async Task AStreamWhichFailsThrowsItsErrorsAndWhatTheFunctionThrowsEndsIt()
    {
        var g = Remote(StreamFake());
        var refused = await Assert.ThrowsAsync<AmErrors>(() => g.Sys.Db.GetAllByStream(new GetAll("i", "d", "c") { ["case"] = "refused" }, _ => Task.CompletedTask));
        Assert.Equal("No table", refused.Message);
        var seen = 0;
        refused = await Assert.ThrowsAsync<AmErrors>(() => g.Sys.Db.QueryByStream(new Query("i", "d", "c") { ["case"] = "broke" }, _ => { seen++; return Task.CompletedTask; }));
        Assert.Equal(("The connection broke", 1), (refused.Message, seen));
        refused = await Assert.ThrowsAsync<AmErrors>(() => g.Sys.Db.GetAllByStream(new GetAll("i", "d", "c") { ["case"] = "cut" }, _ => Task.CompletedTask));
        Assert.Contains("stopped before the end of the rows", refused.Message);
        var taken = 0;
        await Assert.ThrowsAsync<InvalidOperationException>(() => g.Sys.Db.Gen.GetAllByStreamGen(new GetAll("i", "d", "c") { ["case"] = "many" }, row =>
        {
            taken++;
            return row.GetInt64("id") == 2 ? throw new InvalidOperationException("enough") : Task.CompletedTask;
        }));
        Assert.Equal(3, taken);
    }

    private string App()
    {
        var root = Directory.CreateTempSubdirectory("am-g-csharp-").FullName;
        folders.Add(root);
        Directory.CreateDirectory(Path.Combine(root, "api_maker"));
        File.WriteAllText(Path.Combine(root, "api_maker", "config.toml"), "[project]\nname = \"demo\"\n");
        return root;
    }

    [Fact]
    public async Task TheEngineOfTheFolderRunsInThisProcessWithoutItsLibraryTheCallSaysWhereItLooks()
    {
        Assert.SkipWhen(ApiMakerEngine.LibraryLoaded, "the library of the engine is loaded in this process already : it is loaded once");
        var root = App();
        Environment.SetEnvironmentVariable("AM_ENGINE_LIBRARY", Path.Combine(root, "nowhere", ApiMakerEngine.LibraryFile));
        var refused = await Assert.ThrowsAsync<AmErrors>(() => ApiMakerG.Create(new ApiMakerGOptions(Cwd: root)).Sys.Cache.GetKey("k"));
        Assert.Equal(503, refused.Code);
        Assert.Contains("nowhere", refused.Message);
        Environment.SetEnvironmentVariable("SUPABASE_URL", "http://localhost:54321");
        Environment.SetEnvironmentVariable("SUPABASE_SECRET_KEY", "sb_secret_env");
        refused = await Assert.ThrowsAsync<AmErrors>(() => ApiMakerG.Create(new ApiMakerGOptions(Cwd: root)).Sys.Cache.GetKey("k"));
        Assert.Contains("AM_ENGINE_LIBRARY", refused.Message);
    }

    [Fact]
    public async Task AUrlOfAnotherMachineAndRemoteModeGoOverHttpWithTheSecretKey()
    {
        var fake = Fake((_, _) => Ok("2"));
        var root = App();
        Environment.SetEnvironmentVariable("AM_ENGINE_LIBRARY", Path.Combine(root, "nowhere", ApiMakerEngine.LibraryFile));
        Environment.SetEnvironmentVariable("SUPABASE_URL", "http://localhost:54321");
        Environment.SetEnvironmentVariable("SUPABASE_SECRET_KEY", "sb_secret_env");
        var remote = ApiMakerG.Create(new ApiMakerGOptions(Url: fake.Url, Cwd: root, Engine: "remote"));
        Assert.Equal("2", await remote.Sys.Cache.GetKey("k"));
        Assert.Equal("sb_secret_env", fake.Calls[^1].Headers["apikey"]);
        Assert.Equal(new ApiMakerEngineInfo(fake.Url, false, false), await remote.Engine());
        Environment.SetEnvironmentVariable("SUPABASE_URL", fake.Url);
        Environment.SetEnvironmentVariable("SUPABASE_SECRET_KEY", null);
        Environment.SetEnvironmentVariable("SUPABASE_SERVICE_ROLE_KEY", "eyJ.role");
        var empty = Directory.CreateTempSubdirectory("am-g-csharp-").FullName;
        folders.Add(empty);
        await ApiMakerG.Create(new ApiMakerGOptions(Cwd: empty)).Sys.Cache.GetKey("k");
        Assert.Equal("eyJ.role", fake.Calls[^1].Headers["apikey"]);
    }

    [Fact]
    public async Task NoEngineNoKeyOrApiMakerOffSayWhatToDo()
    {
        var empty = Directory.CreateTempSubdirectory("am-g-csharp-").FullName;
        folders.Add(empty);
        foreach (var (options, said) in new[]
        {
            (new ApiMakerGOptions(Cwd: empty), "No engine for g"),
            (new ApiMakerGOptions(Cwd: empty, Engine: "local"), "No api_maker folder"),
            (new ApiMakerGOptions(Url: "https://api.example.com"), "No secret key"),
            (new ApiMakerGOptions(Engine: "cloud"), "not \"cloud\""),
        })
        {
            var refused = await Assert.ThrowsAsync<AmErrors>(() => ApiMakerG.Create(options).Sys.Cache.GetKey("k"));
            Assert.Contains(said, refused.Message);
        }
        Environment.SetEnvironmentVariable("API_MAKER", "off");
        var off = await Assert.ThrowsAsync<AmErrors>(() => ApiMakerG.Create(new ApiMakerGOptions(Url: "http://127.0.0.1:9", Key: "k")).Sys.Cache.GetKey("k"));
        Assert.Contains("API_MAKER=off", off.Message);
    }

    [Fact]
    public void TheLibraryOfGMakesTheCallsOfTheRunner()
    {
        var folder = AppContext.BaseDirectory;
        while (!File.Exists(Path.Combine(folder, "g_library.py"))) folder = Path.GetDirectoryName(folder)!;
        // Every call of g.Sys of the runner of JavaScript, and no other (clients/g_library.py).
        var check = System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo("python3", "g_library.py check")
        {
            WorkingDirectory = folder,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
        })!;
        var said = check.StandardOutput.ReadToEnd() + check.StandardError.ReadToEnd();
        check.WaitForExit();
        Assert.True(check.ExitCode == 0, said);
        foreach (var name in new[] { "Am.cs", "Typed.cs" })
        {
            var copied = File.ReadAllText(Path.Combine(folder, "csharp", "ApiMaker", "Am", name));
            Assert.Contains("\nnamespace ApiMaker.Am;\n", copied);
        }
    }

    [Fact]
    public async Task LiveCallsOfARealEngine()
    {
        var project = Environment.GetEnvironmentVariable("AM_TEST_G_PROJECT");
        if (string.IsNullOrEmpty(project)) return;
        Environment.SetEnvironmentVariable("AM_ENGINE_LIBRARY", found["AM_ENGINE_LIBRARY"]);
        using var g = ApiMakerG.Create(new ApiMakerGOptions(Project: project, Engine: "local"));
        const string table = "public.am_g_live_csharp";
        Task<JsonNode?> Sql(string text) => g.Sys.System.ExecuteQuery(new ExecuteQuery("supabase", new JsonObject { ["text"] = text, ["values"] = new JsonArray() }) { Database = "postgres" });
        await Sql($"drop table if exists {table}");
        await Sql($"create table {table} (id bigint generated always as identity primary key, name text not null, qty integer not null default 0)");
        try
        {
            var saved = await g.Sys.Db.Gen.SaveSingleOrMultipleGen(new Save("supabase", "postgres", table, new JsonArray(new JsonObject { ["name"] = "pen", ["qty"] = 2 }, new JsonObject { ["name"] = "ink", ["qty"] = 5 })));
            Assert.Equal(2, saved.Rows.Count);
            var rows = await g.Sys.Db.Gen.GetAllGen(new GetAll("supabase", "postgres", table) { Find = new JsonObject { ["qty"] = new JsonObject { ["$gte"] = 2 } }, Sort = "name" });
            Assert.Equal(["ink", "pen"], rows.Select(row => row.GetString("name")));
            var refused = await Assert.ThrowsAsync<AmErrors>(() => g.Sys.Db.GetAll(new GetAll("supabase", "postgres", table)));
            Assert.Equal(400, refused.Code);
            await Sql($"insert into {table} (name, qty) select 'row ' || n, n from generate_series(1, 2500) n");
            var seen = 0;
            await g.Sys.Db.Gen.GetAllByStreamGen(new GetAll("supabase", "postgres", table), _ => { seen++; return Task.CompletedTask; });
            Assert.Equal(2502, seen);
            var counts = await Task.WhenAll(Enumerable.Range(0, 10).Select(_ => g.Sys.Db.Gen.CountGen(new Count("supabase", "postgres", table))));
            Assert.All(counts, count => Assert.Equal(2502, count));
            await g.Sys.Cache.SetKey("am-g-live-csharp", "kept", 60);
            Assert.Equal("kept", await g.Sys.Cache.GetKey("am-g-live-csharp"));
        }
        finally
        {
            await Sql($"drop table if exists {table}");
        }
    }
}
