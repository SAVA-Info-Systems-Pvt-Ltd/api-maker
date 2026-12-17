// The engine of a real project inside the process of the tests, as an app runs it : Supabase's client of .NET (its
// models, Auth, Storage, Realtime), g, many requests at once, and nothing of it on the network (every HttpClient of the
// network goes through a proxy which answers nothing while the test runs).
//
//     AM_TEST_LIBRARY_PROJECT=/path/to/api_maker AM_ENGINE_LIBRARY=/path/to/libam_engine.dylib dotnet test
//
// The project's migrations made public.notes (id, text, created_at ; readable by anyone ; in the publication of
// Realtime), as crates/am-library/tests/live.rs says.
using System.Net;
using System.Text;
using System.Text.Json.Nodes;
using ApiMaker;
using ApiMaker.Am;
using Supabase.Gotrue;
using Supabase.Postgrest.Attributes;
using Supabase.Postgrest.Models;
using Supabase.Realtime.PostgresChanges;
using Xunit;

[Table("notes")]
public sealed class Note : BaseModel
{
    [PrimaryKey("id", false)]
    public long Id { get; set; }

    [Column("text")]
    public string Text { get; set; } = "";
}

[Collection("environment")]
public sealed class LibraryTests
{
    private static string? Project => Environment.GetEnvironmentVariable("AM_TEST_LIBRARY_PROJECT");
    private static bool Live => !string.IsNullOrEmpty(Project) && !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("AM_ENGINE_LIBRARY"));

    [Fact]
    public void AnAnswerIsReadAsTheLibraryWritesIt()
    {
        var head = EngineLibraryProbe.Head("POST", "/rest/v1/notes?select=*", [("apikey", "k")]);
        Assert.Equal(4u, BitConverter.ToUInt32(head, 0));
        Assert.Equal("POST", Encoding.UTF8.GetString(head, 4, 4));
        Assert.Equal(23u, BitConverter.ToUInt32(head, 8));
        Assert.Equal(1u, BitConverter.ToUInt32(head, 35));
    }

    [Fact]
    public async Task TheEngineOfAProjectInThisProcess()
    {
        Assert.SkipUnless(Live, "AM_TEST_LIBRARY_PROJECT and AM_ENGINE_LIBRARY name no project and library");
        var folder = Path.GetFullPath(Project!);
        var stop = TestContext.Current.CancellationToken;
        var network = HttpClient.DefaultProxy;
        HttpClient.DefaultProxy = new WebProxy("http://127.0.0.1:9") { BypassProxyOnLocal = false };
        try
        {
            using var engine = ApiMakerEngine.Open(folder);
            Assert.Same(engine, ApiMakerEngine.Open(folder));
            Assert.Throws<InvalidOperationException>(() => ApiMakerEngine.Open(folder, new ApiMakerEngineOptions(Listen: true)));
            Assert.True(await engine.WaitAsync(TimeSpan.FromMinutes(5)));
            var keys = (await engine.DescribeAsync())["keys"]!;
            var service = keys["service_role"]!.GetValue<string>();
            var anon = keys["anon"]!.GetValue<string>();

            // Supabase's client of .NET, its requests and its socket of Realtime in the engine of this process.
            var supabase = ApiMakerClient.Create("http://127.0.0.1:54321", service, new Supabase.SupabaseOptions { AutoConnectRealtime = false }, new ApiMakerOptions(Project: folder));
            await supabase.InitializeAsync();
            var text = $"from dotnet {Environment.ProcessId} {DateTime.UtcNow.Ticks}";
            var inserted = await supabase.From<Note>().Insert(new Note { Text = text }, cancellationToken: stop);
            var id = inserted.Models[0].Id;
            Assert.Equal(text, inserted.Models[0].Text);
            var read = await supabase.From<Note>().Where(note => note.Id == id).Get(stop);
            Assert.Equal(text, read.Models.Single().Text);

            var email = $"dotnet-library-{Environment.ProcessId}-{DateTime.UtcNow.Ticks}@example.com";
            var admin = supabase.AdminAuth(service);
            var user = await admin.CreateUserAsync(new AdminUserAttributes { Email = email, Password = "a strong password 1", EmailConfirm = true }, stop);
            Assert.Equal(email, user!.Email);
            var signing = ApiMakerClient.Create("http://127.0.0.1:54321", anon, new Supabase.SupabaseOptions { AutoConnectRealtime = false }, new ApiMakerOptions(Project: folder));
            var session = await signing.Auth.SignInWithPassword(email, "a strong password 1");
            Assert.Equal(email, session!.User!.Email);
            await admin.DeleteUserAsync(user.Id!, false, stop);

            var bucket = $"dotnet-library-{Environment.ProcessId}";
            await supabase.Storage.CreateBucketAsync(bucket, null, stop);
            await supabase.Storage.From(bucket).Upload(Encoding.UTF8.GetBytes("hello, engine"), "a.txt", null, null, true, stop);
            Assert.Equal("hello, engine", Encoding.UTF8.GetString(await supabase.Storage.From(bucket).DownloadAsync("a.txt", null, stop)));
            await supabase.Storage.From(bucket).RemoveAsync(["a.txt"], stop);
            await supabase.Storage.DeleteBucketAsync(bucket, stop);

            // Realtime : a change of the table reaches the channel, through the socket of the engine.
            await supabase.Realtime.ConnectAsync();
            var heard = new TaskCompletionSource<string>(TaskCreationOptions.RunContinuationsAsynchronously);
            var channel = supabase.Realtime.Channel("realtime", "public", "notes");
            channel.OnPostgresChange((_, change) => heard.TrySetResult(change.Model<Note>()?.Text ?? ""), PostgresChangesOptions.ListenType.Inserts, null!);
            await channel.Subscribe();
            string? changed = null;
            // The feed of the database may still be held by a process of an earlier run which ended without closing its engine.
            for (var tries = 0; tries < 140 && changed == null; tries++)
            {
                await supabase.From<Note>().Insert(new Note { Text = $"dotnet realtime {tries}" }, cancellationToken: stop);
                if (await Task.WhenAny(heard.Task, Task.Delay(500, stop)) == heard.Task) changed = await heard.Task;
            }
            Assert.StartsWith("dotnet realtime", changed);
            channel.Unsubscribe();
            supabase.Realtime.Disconnect();

            // Many requests at once.
            var answers = await Task.WhenAll(Enumerable.Range(0, 200).Select(_ => engine.FetchAsync("GET", "/rest/v1/notes?select=id&limit=1", [("apikey", service)], null, stop)));
            Assert.All(answers, answer => Assert.Equal(200, answer.Status));

            // g : the same engine, its calls made by the library.
            using var g = ApiMakerG.Create(new ApiMakerGOptions(Project: folder, Engine: "local"));
            var rows = await g.Sys.Db.Gen.GetAllGen(new GetAll("supabase", "postgres", "public.notes"));
            Assert.NotEmpty(rows);
            var streamed = 0;
            await g.Sys.Db.Gen.GetAllByStreamGen(new GetAll("supabase", "postgres", "public.notes"), _ => { streamed++; return Task.CompletedTask; });
            Assert.Equal(rows.Count, streamed);
            await Assert.ThrowsAsync<AmErrors>(() => g.Sys.Db.Gen.GetAllGen(new GetAll("supabase", "postgres", "public.no_such_table")));
            Assert.True((await g.Engine()).InProcess);
            await supabase.From<Note>().Where(note => note.Id == id).Delete(cancellationToken: stop);
        }
        finally
        {
            HttpClient.DefaultProxy = network;
        }
    }
}

/// <summary>What the library reads, written as the client writes it.</summary>
internal static class EngineLibraryProbe
{
    public static byte[] Head(string method, string target, (string, string)[] headers)
    {
        var type = typeof(ApiMakerEngine).Assembly.GetType("ApiMaker.EngineLibrary")!;
        var write = type.GetMethod("WriteHead")!;
        return (byte[])write.Invoke(null, [method, target, headers.AsEnumerable()])!;
    }
}
