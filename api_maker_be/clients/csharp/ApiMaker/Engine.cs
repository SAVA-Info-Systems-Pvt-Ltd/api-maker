// Keep your Supabase client of .NET, and run your project on the API Maker engine of your app's api_maker/ folder.
//
//     var supabase = ApiMakerClient.Create(Environment.GetEnvironmentVariable("SUPABASE_URL")!, Environment.GetEnvironmentVariable("SUPABASE_ANON_KEY")!);
//     await supabase.InitializeAsync();
//
// For a local URL, the engine of ./api_maker is attached first (started when it does not run) and its address is given
// to the client ; API_MAKER=off gives the URL as it is. The rules are the ones of every adapter (clients/spec).
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text.Json;

namespace ApiMaker;

/// <summary>Where the engine comes from, when the defaults do not fit.</summary>
/// <param name="Engine">"auto" (the default), "local", "remote" or "off".</param>
/// <param name="Project">The api_maker folder (default ./api_maker, or API_MAKER_PROJECT).</param>
public sealed record ApiMakerOptions(string Engine = "auto", string? Project = null);

/// <summary>The engine of a project, from .NET : found, attached, described by its .run/engine.json.</summary>
public static class ApiMakerEngine
{
    /// <summary>Whether a URL is one of this machine, where an engine next to the app answers.</summary>
    public static bool IsLocal(string url)
    {
        if (!Uri.TryCreate(url, UriKind.Absolute, out var parsed)) return false;
        var host = parsed.Host.Trim('[', ']');
        return host is "127.0.0.1" or "localhost" or "::1";
    }

    /// <summary>The api_maker folder of the app : the one named, else API_MAKER_PROJECT, else ./api_maker. Null when it holds no config.toml.</summary>
    public static string? ProjectFolder(string? named, string? cwd = null)
    {
        var fromEnvironment = Environment.GetEnvironmentVariable("API_MAKER_PROJECT");
        var name = !string.IsNullOrEmpty(named) ? named : !string.IsNullOrEmpty(fromEnvironment) ? fromEnvironment : "api_maker";
        var folder = Path.GetFullPath(Path.Combine(cwd ?? Directory.GetCurrentDirectory(), name));
        return File.Exists(Path.Combine(folder, "config.toml")) ? folder : null;
    }

    /// <summary>How the engine's commands are run : AM_ENGINE_PATH, else api_maker_be on the PATH (both take `project verb`), else `npx --no-install api-maker verb`.</summary>
    public static string[] EngineCommand()
    {
        var named = Environment.GetEnvironmentVariable("AM_ENGINE_PATH");
        if (!string.IsNullOrEmpty(named)) return new[] { named, "project" };
        var windows = RuntimeInformation.IsOSPlatform(OSPlatform.Windows);
        var program = OnPath(windows ? "api_maker_be.exe" : "api_maker_be");
        if (program != null) return new[] { program, "project" };
        var npx = OnPath(windows ? "npx.cmd" : "npx");
        if (npx != null) return new[] { npx, "--no-install", "api-maker" };
        throw new InvalidOperationException($"The API Maker engine is not found : set AM_ENGINE_PATH to an api_maker_be program, or install the engine package (npm install {Names.EnginePackage}).");
    }

    private static string? OnPath(string name)
    {
        var paths = (Environment.GetEnvironmentVariable("PATH") ?? "").Split(Path.PathSeparator, StringSplitOptions.RemoveEmptyEntries);
        return paths.Select(folder => Path.Combine(folder, name)).FirstOrDefault(File.Exists);
    }

    /// <summary>Reads the description an engine printed : lines may come first, the JSON object starts at the first {.</summary>
    public static JsonElement Describe(string printed)
    {
        var start = printed.IndexOf('{');
        if (start < 0) throw new InvalidOperationException($"The engine did not describe itself : {printed.Trim()}");
        var reader = new Utf8JsonReader(System.Text.Encoding.UTF8.GetBytes(printed[start..]));
        using var document = JsonDocument.ParseValue(ref reader);
        return document.RootElement.Clone();
    }

    /// <summary>The running engine of a folder, else one started : what its .run/engine.json says.</summary>
    public static JsonElement Attach(string folder)
    {
        var command = EngineCommand();
        var start = new ProcessStartInfo(command[0]) { RedirectStandardOutput = true, RedirectStandardError = true, UseShellExecute = false };
        foreach (var argument in command.Skip(1)) start.ArgumentList.Add(argument);
        start.ArgumentList.Add("attach");
        start.ArgumentList.Add("--json");
        start.ArgumentList.Add($"--dir={folder}");
        using var process = Process.Start(start) ?? throw new InvalidOperationException("The engine could not be started.");
        // Both streams are read at once : an engine which says much on one of them never waits for the other.
        var said = process.StandardError.ReadToEndAsync();
        var printed = process.StandardOutput.ReadToEnd();
        process.WaitForExit();
        if (process.ExitCode != 0) throw new InvalidOperationException($"The engine could not be attached : {said.Result.Trim()}");
        return Describe(printed);
    }

    /// <summary>The URL a Supabase client of the app is given : the engine of the folder's address when the mode and the URL say so, the URL as it is otherwise.</summary>
    public static string EngineUrl(string supabaseUrl, ApiMakerOptions? options = null)
    {
        options ??= new ApiMakerOptions();
        var mode = Environment.GetEnvironmentVariable("API_MAKER") == "off" ? "off" : options.Engine;
        if (mode is "off" or "remote") return supabaseUrl;
        var folder = ProjectFolder(options.Project);
        if (folder == null || (mode == "auto" && !IsLocal(supabaseUrl))) return supabaseUrl;
        var engine = Attach(folder);
        return engine.TryGetProperty("api", out var api) && api.ValueKind == JsonValueKind.String ? api.GetString()! : supabaseUrl;
    }
}

/// <summary>Supabase's client of .NET, the engine of the project attached first. The keys stay yours.</summary>
public static class ApiMakerClient
{
    public static Supabase.Client Create(string supabaseUrl, string supabaseKey, Supabase.SupabaseOptions? options = null, ApiMakerOptions? apiMaker = null)
        => new(ApiMakerEngine.EngineUrl(supabaseUrl, apiMaker), supabaseKey, options);
}
