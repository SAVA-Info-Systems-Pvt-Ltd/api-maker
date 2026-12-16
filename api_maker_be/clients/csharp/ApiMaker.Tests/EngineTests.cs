// The decisions of every adapter (clients/spec/cases.json), against a fake engine program which says how it was called
// and describes an engine. The cases change the environment and the current folder : they run one by one, and each
// test gives both back as it found them.
using System.Text.Json;
using ApiMaker;
using Xunit;

[CollectionDefinition("environment", DisableParallelization = true)]
public sealed class EnvironmentCollection { }

[Collection("environment")]
public sealed class EngineTests : IDisposable
{
    private static readonly string[] Variables = ["AM_ENGINE_PATH", "API_MAKER", "API_MAKER_PROJECT", "PATH"];

    private readonly Dictionary<string, string?> _found = Variables.ToDictionary(name => name, Environment.GetEnvironmentVariable);
    private readonly string _folder = Directory.GetCurrentDirectory();
    private readonly List<string> _made = [];

    public void Dispose()
    {
        foreach (var (name, value) in _found) Environment.SetEnvironmentVariable(name, value);
        Directory.SetCurrentDirectory(_folder);
        foreach (var made in _made) Directory.Delete(made, recursive: true);
    }

    private static JsonElement Cases()
    {
        var folder = AppContext.BaseDirectory;
        while (!File.Exists(Path.Combine(folder, "spec", "cases.json"))) folder = Path.GetDirectoryName(folder)!;
        return JsonDocument.Parse(File.ReadAllText(Path.Combine(folder, "spec", "cases.json"))).RootElement.Clone();
    }

    private string Root()
    {
        var root = Directory.CreateTempSubdirectory("am-csharp-").FullName;
        _made.Add(root);
        return root;
    }

    private static void Executable(string path, string text)
    {
        File.WriteAllText(path, text);
        if (!OperatingSystem.IsWindows()) File.SetUnixFileMode(path, UnixFileMode.UserRead | UnixFileMode.UserWrite | UnixFileMode.UserExecute);
    }

    /// <summary>A fake engine in root : it writes how it was called in root/called, and prints what an engine prints.</summary>
    private static string FakeEngine(string root, string printed)
    {
        var program = Path.Combine(root, "api_maker_be");
        Executable(program, $"#!/bin/sh\necho \"$*\" > \"{root}/called\"\nprintf '%s' '{printed.Replace("'", "'\\''")}'\n");
        return program;
    }

    private static string Called(string root)
    {
        var file = Path.Combine(root, "called");
        return File.Exists(file) ? File.ReadAllText(file).Trim() : "";
    }

    [Fact]
    public void LocalUrlsAreTheOnesOfThisMachine()
    {
        var cases = Cases();
        foreach (var url in cases.GetProperty("local").EnumerateArray()) Assert.True(ApiMakerEngine.IsLocal(url.GetString()!), url.GetString());
        foreach (var url in cases.GetProperty("notLocal").EnumerateArray()) Assert.False(ApiMakerEngine.IsLocal(url.GetString()!), url.GetString());
    }

    [Fact]
    public void ADescriptionIsReadAfterWhatCameFirst()
    {
        var description = Cases().GetProperty("description");
        var engine = ApiMakerEngine.Describe(description.GetProperty("printed").GetString()!);
        Assert.Equal(description.GetProperty("api").GetString(), engine.GetProperty("api").GetString());
        Assert.Equal(7, engine.GetProperty("pid").GetInt32());
        Assert.Equal("sb_publishable_x", engine.GetProperty("keys").GetProperty("publishable").GetString());
        var nothing = Assert.Throws<InvalidOperationException>(() => ApiMakerEngine.Describe("nothing"));
        Assert.Contains("nothing", nothing.Message);
    }

    [Fact]
    public void EveryDecisionOfTheSpec()
    {
        Assert.SkipWhen(OperatingSystem.IsWindows(), "the fake engine is a shell script");
        var cases = Cases();
        var printed = cases.GetProperty("description").GetProperty("printed").GetString()!;
        var api = cases.GetProperty("description").GetProperty("api").GetString()!;
        foreach (var one in cases.GetProperty("engineUrl").EnumerateArray())
        {
            var name = one.GetProperty("name").GetString();
            var root = Root();
            string? folder = one.GetProperty("folder").ValueKind switch
            {
                JsonValueKind.True => Path.Combine(root, "api_maker"),
                JsonValueKind.String => Path.Combine(root, one.GetProperty("folder").GetString()!),
                _ => null,
            };
            if (folder != null)
            {
                Directory.CreateDirectory(folder);
                File.WriteAllText(Path.Combine(folder, "config.toml"), "[project]\nname = \"demo\"\n");
            }
            string Rooted(string value) => value.Replace("<root>", root);
            Environment.SetEnvironmentVariable("AM_ENGINE_PATH", FakeEngine(root, printed));
            Environment.SetEnvironmentVariable("API_MAKER", null);
            Environment.SetEnvironmentVariable("API_MAKER_PROJECT", null);
            foreach (var variable in one.GetProperty("env").EnumerateObject()) Environment.SetEnvironmentVariable(variable.Name, Rooted(variable.Value.GetString()!));
            Directory.SetCurrentDirectory(root);
            var options = one.GetProperty("options");
            string? Text(string key) => options.TryGetProperty(key, out var value) ? Rooted(value.GetString()!) : null;
            var got = ApiMakerEngine.EngineUrl(one.GetProperty("url").GetString()!, new ApiMakerOptions(Text("engine") ?? "auto", Text("project")));
            var called = Called(root);
            if (one.GetProperty("attaches").GetBoolean())
            {
                Assert.True(api == got, $"{name} : the engine's address, not {got}");
                // The temporary folder may be reached through a link (/var is /private/var on macOS) : its own part is compared.
                Assert.StartsWith("project attach --json --dir=", called);
                var own = folder!;
                Assert.True(called.EndsWith(own[own.IndexOf("am-csharp-", StringComparison.Ordinal)..], StringComparison.Ordinal), $"{name} : called with {called}");
            }
            else
            {
                Assert.True(one.GetProperty("url").GetString() == got, $"{name} : the URL as it is, not {got}");
                Assert.True(called.Length == 0, $"{name} : nothing is started, it was called with {called}");
            }
        }
    }

    [Fact]
    public void TheEngineIsFoundInItsOrder()
    {
        Assert.SkipWhen(OperatingSystem.IsWindows(), "the names of the programs differ on Windows");
        foreach (var one in Cases().GetProperty("engineCommand").EnumerateArray())
        {
            var name = one.GetProperty("name").GetString();
            var root = Root();
            var path = Directory.CreateDirectory(Path.Combine(root, "bin")).FullName;
            foreach (var program in one.GetProperty("onPath").EnumerateArray()) Executable(Path.Combine(path, program.GetString()!), "#!/bin/sh\nexit 0\n");
            var named = Path.Combine(root, "named", "api_maker_be");
            Environment.SetEnvironmentVariable("AM_ENGINE_PATH", one.GetProperty("named").GetBoolean() ? named : null);
            Environment.SetEnvironmentVariable("PATH", path);
            var command = one.GetProperty("command");
            if (command.ValueKind == JsonValueKind.Null)
            {
                var none = Assert.Throws<InvalidOperationException>(ApiMakerEngine.EngineCommand);
                Assert.Contains("engine is not found", none.Message);
                Assert.Contains("AM_ENGINE_PATH", none.Message);
                // The engine package of names.json (clients/names.py writes Names.cs) : how the person adds it.
                Assert.Contains($"npm install {Names.EnginePackage}", none.Message);
                continue;
            }
            var expected = command.EnumerateArray().Select(part => part.GetString()!.Replace("<named>", named).Replace("<path>", path)).ToArray();
            Assert.True(expected.SequenceEqual(ApiMakerEngine.EngineCommand()), $"{name} : {string.Join(' ', ApiMakerEngine.EngineCommand())}");
        }
    }

    [Fact]
    public void AnEngineWhichFailsSaysWhy()
    {
        Assert.SkipWhen(OperatingSystem.IsWindows(), "the fake engine is a shell script");
        var root = Root();
        var program = Path.Combine(root, "api_maker_be");
        // More than a pipe holds goes to the errors first : the engine is never left waiting for its reader.
        Executable(program, "#!/bin/sh\nhead -c 200000 /dev/zero | tr '\\0' 'x' >&2\necho >&2\necho 'the port is taken' >&2\nexit 3\n");
        Environment.SetEnvironmentVariable("AM_ENGINE_PATH", program);
        var failed = Assert.Throws<InvalidOperationException>(() => ApiMakerEngine.Attach(root));
        Assert.StartsWith("The engine could not be attached", failed.Message);
        Assert.EndsWith("the port is taken", failed.Message);
    }

    [Fact]
    public void TheClientOfSupabaseIsGivenTheEnginesAddress()
    {
        Assert.SkipWhen(OperatingSystem.IsWindows(), "the fake engine is a shell script");
        var root = Root();
        var description = Cases().GetProperty("description");
        Directory.CreateDirectory(Path.Combine(root, "api_maker"));
        File.WriteAllText(Path.Combine(root, "api_maker", "config.toml"), "[project]\nname = \"demo\"\n");
        Environment.SetEnvironmentVariable("AM_ENGINE_PATH", FakeEngine(root, description.GetProperty("printed").GetString()!));
        Environment.SetEnvironmentVariable("API_MAKER", null);
        Environment.SetEnvironmentVariable("API_MAKER_PROJECT", null);
        Directory.SetCurrentDirectory(root);

        var client = ApiMakerClient.Create("http://127.0.0.1:54321", "sb_publishable_x");
        Assert.Equal($"{description.GetProperty("api").GetString()}/rest/v1", client.Postgrest.BaseUrl);

        Environment.SetEnvironmentVariable("API_MAKER", "off");
        File.Delete(Path.Combine(root, "called"));
        var plain = ApiMakerClient.Create("http://127.0.0.1:54321", "sb_publishable_x");
        Assert.Equal("http://127.0.0.1:54321/rest/v1", plain.Postgrest.BaseUrl);
        Assert.Equal("", Called(root));
    }
}
