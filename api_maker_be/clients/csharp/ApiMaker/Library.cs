// The engine of the app's project folder, inside this process : the library of the engine (libam_engine), loaded with
// NativeLibrary and called through function pointers, without the network. Every request of Supabase's client of .NET
// (its HttpClient : ApiMakerEngine.HttpClient), every socket of Realtime (ApiMakerEngine.WebSocketFactory) and every
// call of g of the local engine goes through here : no HTTP between the app and its engine.
//
//     using var engine = ApiMakerEngine.Open("api_maker");
//     var answer = await engine.FetchAsync("GET", "/rest/v1/notes?select=*", new[] { ("apikey", key) });
//
// An answer comes on a thread of the engine, which completes its task and goes back at once : what awaits the task
// goes on on the thread pool of .NET, never on the engine's threads.
using System.Buffers.Binary;
using System.Collections.Concurrent;
using System.Net;
using System.Net.WebSockets;
using System.Reactive.Subjects;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Websocket.Client;

namespace ApiMaker;

/// <summary>How the engine of a folder runs in this process.</summary>
/// <param name="Listen">The ports of the project open too (its APIs for browsers, the admin panel) : one process of a machine may.</param>
/// <param name="Log">Where the engine writes what it says : "file" (api_maker/.run/app.log, the default), "stderr" or "off".</param>
public sealed record ApiMakerEngineOptions(bool Listen = false, string Log = "file");

/// <summary>An answer of the engine : its status, its headers, the stream its body comes from when it comes in pieces, its body.</summary>
public sealed record ApiMakerAnswer(int Status, IReadOnlyList<(string Name, string Value)> Headers, ulong? Stream, byte[] Body)
{
    /// <summary>The value of a header : the first of that name, case aside.</summary>
    public string? Header(string name) => Headers.Where(header => string.Equals(header.Name, name, StringComparison.OrdinalIgnoreCase)).Select(header => header.Value).FirstOrDefault();

    /// <summary>The body as JSON.</summary>
    public JsonNode? Json() => JsonNode.Parse(Body);
}

/// <summary>The kinds of the pieces of a stream or of a socket.</summary>
public enum ApiMakerPieceKind
{
    /// <summary>No more pieces : the stream ended, the socket closed.</summary>
    End = 0,
    /// <summary>Bytes of a body, a line of a call of g, a message of text of a socket.</summary>
    Data = 1,
    /// <summary>A message of bytes of a socket.</summary>
    Binary = 2,
    /// <summary>The stream failed : its bytes say why.</summary>
    Failed = 3,
}

/// <summary>The library of the engine : its functions, loaded once.</summary>
internal static unsafe class EngineLibrary
{
    /// <summary>The version of the functions this client calls (am_engine_abi).</summary>
    public const uint Abi = 1;

    [StructLayout(LayoutKind.Sequential)]
    public struct AmBytes
    {
        public byte* Ptr;
        public nuint Len;
        public nuint Cap;
    }

    public static delegate* unmanaged[Cdecl]<AmBytes, void> Free;
    public static delegate* unmanaged[Cdecl]<byte*, nuint, AmBytes*, ulong> Open;
    public static delegate* unmanaged[Cdecl]<ulong, uint, AmBytes*, int> Wait;
    public static delegate* unmanaged[Cdecl]<ulong, uint, void> Close;
    public static delegate* unmanaged[Cdecl]<ulong, AmBytes*, int> Describe;
    public static delegate* unmanaged[Cdecl]<ulong, byte*, nuint, byte*, nuint, ulong, delegate* unmanaged[Cdecl]<void*, ulong, byte*, nuint, void>, void*, ulong, int> Fetch;
    public static delegate* unmanaged[Cdecl]<ulong, byte*, nuint, byte*, nuint, uint, ulong, delegate* unmanaged[Cdecl]<void*, ulong, byte*, nuint, void>, void*, ulong, int> Sys;
    public static delegate* unmanaged[Cdecl]<ulong, byte*, nuint, ulong, delegate* unmanaged[Cdecl]<void*, ulong, byte*, nuint, void>, void*, ulong, int> Socket;
    public static delegate* unmanaged[Cdecl]<ulong, uint, byte*, nuint, int> Send;
    public static delegate* unmanaged[Cdecl]<ulong, ulong, delegate* unmanaged[Cdecl]<void*, ulong, byte*, nuint, void>, void*, ulong, int> Next;
    public static delegate* unmanaged[Cdecl]<ulong, void> Drop;

    private static readonly object Loading = new();
    private static string? loaded;

    /// <summary>Loads the library the first time, from where the folder finds it.</summary>
    public static void Load(string cwd)
    {
        lock (Loading)
        {
            if (loaded != null) return;
            var path = ApiMakerEngine.LibraryPath(cwd);
            nint handle;
            try
            {
                handle = NativeLibrary.Load(path);
            }
            catch (Exception error) when (error is DllNotFoundException or BadImageFormatException)
            {
                throw new InvalidOperationException($"The API Maker engine library at {path} could not be loaded : {error.Message}");
            }
            nint Export(string name) => NativeLibrary.TryGetExport(handle, name, out var found) ? found : throw new InvalidOperationException($"The API Maker engine library has no {name}.");
            var abi = ((delegate* unmanaged[Cdecl]<uint>)Export("am_engine_abi"))();
            if (abi != Abi) throw new InvalidOperationException($"The API Maker engine library at {path} speaks version {abi} of its functions, this client {Abi} : update both.");
            Free = (delegate* unmanaged[Cdecl]<AmBytes, void>)Export("am_engine_free");
            Open = (delegate* unmanaged[Cdecl]<byte*, nuint, AmBytes*, ulong>)Export("am_engine_open");
            Wait = (delegate* unmanaged[Cdecl]<ulong, uint, AmBytes*, int>)Export("am_engine_wait");
            Close = (delegate* unmanaged[Cdecl]<ulong, uint, void>)Export("am_engine_close");
            Describe = (delegate* unmanaged[Cdecl]<ulong, AmBytes*, int>)Export("am_engine_describe");
            Fetch = (delegate* unmanaged[Cdecl]<ulong, byte*, nuint, byte*, nuint, ulong, delegate* unmanaged[Cdecl]<void*, ulong, byte*, nuint, void>, void*, ulong, int>)Export("am_engine_fetch");
            Sys = (delegate* unmanaged[Cdecl]<ulong, byte*, nuint, byte*, nuint, uint, ulong, delegate* unmanaged[Cdecl]<void*, ulong, byte*, nuint, void>, void*, ulong, int>)Export("am_engine_sys");
            Socket = (delegate* unmanaged[Cdecl]<ulong, byte*, nuint, ulong, delegate* unmanaged[Cdecl]<void*, ulong, byte*, nuint, void>, void*, ulong, int>)Export("am_engine_socket");
            Send = (delegate* unmanaged[Cdecl]<ulong, uint, byte*, nuint, int>)Export("am_engine_send");
            Next = (delegate* unmanaged[Cdecl]<ulong, ulong, delegate* unmanaged[Cdecl]<void*, ulong, byte*, nuint, void>, void*, ulong, int>)Export("am_engine_next");
            Drop = (delegate* unmanaged[Cdecl]<ulong, void>)Export("am_engine_drop");
            loaded = path;
            // The engines finish what their requests left behind as the app ends : the locks of their schedulers and of
            // Realtime go at once, their sandboxes are removed. (.NET raises it on SIGTERM too.)
            AppDomain.CurrentDomain.ProcessExit += (_, _) => ApiMakerEngine.CloseAll(TimeSpan.FromSeconds(5));
        }
    }

    /// <summary>Whether this process loaded the library : it is loaded once.</summary>
    public static bool IsLoaded => loaded != null;

    /// <summary>The bytes the library gave, copied and given back.</summary>
    public static byte[] Taken(AmBytes given)
    {
        if (given.Ptr == null) return Array.Empty<byte>();
        var copy = new ReadOnlySpan<byte>(given.Ptr, checked((int)given.Len)).ToArray();
        Free(given);
        return copy;
    }

    /// <summary>The calls which wait for their answer, by their numbers.</summary>
    private static readonly ConcurrentDictionary<ulong, TaskCompletionSource<byte[]>> Pending = new();
    private static long next;

    /// <summary>Sends something whose answer comes to Done : the task of its answer.</summary>
    public static Task<byte[]> Ask(Func<ulong, int> send)
    {
        var id = (ulong)Interlocked.Increment(ref next);
        // Its continuations run on the thread pool : never on the thread of the engine which hands the answer.
        var answered = new TaskCompletionSource<byte[]>(TaskCreationOptions.RunContinuationsAsynchronously);
        Pending[id] = answered;
        if (send(id) != 1)
        {
            Pending.TryRemove(id, out _);
            answered.SetException(new InvalidOperationException("The API Maker engine of this process could not be asked."));
        }
        return answered.Task;
    }

    /// <summary>The function the library hands every answer to, on a thread of the engine : it completes the task which waits.</summary>
    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    public static void Done(void* context, ulong id, byte* answer, nuint length)
    {
        try
        {
            var copy = answer == null ? Array.Empty<byte>() : new ReadOnlySpan<byte>(answer, checked((int)length)).ToArray();
            if (Pending.TryRemove(id, out var waiting)) waiting.TrySetResult(copy);
        }
        catch
        {
            // Nothing may leave a function the engine calls.
        }
    }

    public static delegate* unmanaged[Cdecl]<void*, ulong, byte*, nuint, void> DoneFunction => &Done;

    /// <summary>The head of a request, as the library reads it : the method, the target, the headers, lengths little-endian.</summary>
    public static byte[] WriteHead(string method, string target, IEnumerable<(string Name, string Value)> headers)
    {
        var list = headers as IReadOnlyCollection<(string Name, string Value)> ?? headers.ToList();
        var buffer = new ArrayBufferWriter(64 + Encoding.UTF8.GetByteCount(target) + list.Sum(header => 8 + Encoding.UTF8.GetByteCount(header.Name) + Encoding.UTF8.GetByteCount(header.Value)));
        buffer.Text(method);
        buffer.Text(target);
        buffer.Number((uint)list.Count);
        foreach (var (name, value) in list)
        {
            buffer.Text(name);
            buffer.Text(value);
        }
        return buffer.ToArray();
    }

    private sealed class ArrayBufferWriter(int size)
    {
        private readonly MemoryStream bytes = new(size);

        public void Number(uint number)
        {
            Span<byte> four = stackalloc byte[4];
            BinaryPrimitives.WriteUInt32LittleEndian(four, number);
            bytes.Write(four);
        }

        public void Text(string text)
        {
            var encoded = Encoding.UTF8.GetBytes(text);
            Number((uint)encoded.Length);
            bytes.Write(encoded);
        }

        public byte[] ToArray() => bytes.ToArray();
    }

    /// <summary>An answer, as the library writes it.</summary>
    public static ApiMakerAnswer ReadAnswer(byte[] data)
    {
        var status = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan());
        var flags = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(2));
        var count = BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(4));
        var at = 8;
        var headers = new List<(string, string)>((int)Math.Min(count, 1024));
        for (var index = 0; index < count; index++)
        {
            var name = Text(data, ref at);
            headers.Add((name, Text(data, ref at)));
        }
        ulong? stream = null;
        if ((flags & 1) != 0)
        {
            stream = BinaryPrimitives.ReadUInt64LittleEndian(data.AsSpan(at));
            at += 8;
        }
        return new ApiMakerAnswer(status, headers, stream, data.AsSpan(at).ToArray());
    }

    private static string Text(byte[] data, ref int at)
    {
        var length = checked((int)BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(at)));
        var text = Encoding.UTF8.GetString(data, at + 4, length);
        at += 4 + length;
        return text;
    }
}

/// <summary>The engine of a project folder in this process (ApiMakerEngine.Open), and how the app's Supabase client finds it.</summary>
public sealed partial class ApiMakerEngine : IDisposable
{
    private static readonly object EnginesLock = new();
    private static readonly Dictionary<string, ApiMakerEngine> Engines = new();

    private readonly ulong id;

    /// <summary>The project folder of the engine.</summary>
    public string Folder { get; }

    /// <summary>The ports of the project are open too.</summary>
    public bool Listen { get; }

    private ApiMakerEngine(ulong id, string folder, bool listen)
    {
        this.id = id;
        Folder = folder;
        Listen = listen;
    }

    /// <summary>The file of the library of the engine on this system.</summary>
    public static string LibraryFile =>
        RuntimeInformation.IsOSPlatform(OSPlatform.Windows) ? "am_engine.dll" : RuntimeInformation.IsOSPlatform(OSPlatform.OSX) ? "libam_engine.dylib" : "libam_engine.so";

    private static string NpmPlatform()
    {
        var system = RuntimeInformation.IsOSPlatform(OSPlatform.Windows) ? "win32" : RuntimeInformation.IsOSPlatform(OSPlatform.OSX) ? "darwin" : "linux";
        var arch = RuntimeInformation.ProcessArchitecture switch { Architecture.X64 => "x64", Architecture.Arm64 => "arm64", var other => other.ToString().ToLowerInvariant() };
        return $"{system}-{arch}";
    }

    /// <summary>The library of the engine : AM_ENGINE_LIBRARY, else next to AM_ENGINE_PATH, next to api_maker_be on the PATH, or in the npm package of the engine for this machine (node_modules/&lt;engine package&gt;-&lt;platform&gt;-&lt;arch&gt;, looked for from `cwd` up).</summary>
    public static string LibraryPath(string? cwd = null)
    {
        var named = Environment.GetEnvironmentVariable("AM_ENGINE_LIBRARY");
        if (!string.IsNullOrEmpty(named))
        {
            var path = Path.GetFullPath(named);
            if (!File.Exists(path)) throw new InvalidOperationException($"AM_ENGINE_LIBRARY names {path}, which is not there : the file of the API Maker engine library ({LibraryFile}).");
            return path;
        }
        var places = new List<string>();
        var program = Environment.GetEnvironmentVariable("AM_ENGINE_PATH");
        if (!string.IsNullOrEmpty(program)) places.Add(Path.Combine(Path.GetDirectoryName(Path.GetFullPath(program)) ?? "", LibraryFile));
        var onPath = OnPath(RuntimeInformation.IsOSPlatform(OSPlatform.Windows) ? "api_maker_be.exe" : "api_maker_be");
        if (onPath != null) places.Add(Path.Combine(Path.GetDirectoryName(onPath) ?? "", LibraryFile));
        var packaged = Path.Combine(($"{Names.EnginePackage}-{NpmPlatform()}").Split('/'));
        for (var folder = new DirectoryInfo(Path.GetFullPath(cwd ?? Directory.GetCurrentDirectory())); folder != null; folder = folder.Parent)
            places.Add(Path.Combine(folder.FullName, "node_modules", packaged, LibraryFile));
        return places.FirstOrDefault(File.Exists) ?? throw new InvalidOperationException(
            $"The API Maker engine library ({LibraryFile}) is not found : npm install {Names.EnginePackage} in the app's folder (or set AM_ENGINE_LIBRARY to the file of the library).");
    }

    /// <summary>Whether this process loaded the library of the engine : it is loaded once.</summary>
    public static bool LibraryLoaded => EngineLibrary.IsLoaded;

    /// <summary>The engine of a project folder in this process : opened the first time, the same one after. It starts beside the app : the requests wait until it answers (WaitAsync waits for it).</summary>
    public static unsafe ApiMakerEngine Open(string folder, ApiMakerEngineOptions? options = null)
    {
        options ??= new ApiMakerEngineOptions();
        var full = Path.GetFullPath(folder);
        lock (EnginesLock)
        {
            if (Engines.TryGetValue(full, out var known))
            {
                if (known.Listen != options.Listen) throw new InvalidOperationException($"The API Maker engine of {full} runs in this process with Listen {known.Listen} : open it the same way.");
                return known;
            }
            EngineLibrary.Load(full);
            var said = Encoding.UTF8.GetBytes(JsonSerializer.Serialize(new Dictionary<string, object> { ["project"] = full, ["listen"] = options.Listen, ["log"] = options.Log }));
            EngineLibrary.AmBytes why;
            ulong opened;
            fixed (byte* bytes = said) opened = EngineLibrary.Open(bytes, (nuint)said.Length, &why);
            if (opened == 0) throw new InvalidOperationException(Encoding.UTF8.GetString(EngineLibrary.Taken(why)));
            var engine = new ApiMakerEngine(opened, full, options.Listen);
            Engines[full] = engine;
            return engine;
        }
    }

    /// <summary>Waits at most `patience` until the engine answers : true once it does, false while it still starts ; throws why it could not start.</summary>
    public unsafe Task<bool> WaitAsync(TimeSpan patience) => Task.Run(() =>
    {
        EngineLibrary.AmBytes why;
        var waited = EngineLibrary.Wait(id, (uint)Math.Min(patience.TotalMilliseconds, uint.MaxValue), &why);
        if (waited < 0) throw new InvalidOperationException(Encoding.UTF8.GetString(EngineLibrary.Taken(why)));
        return waited == 1;
    });

    /// <summary>What the engine says of itself : its project, its keys, `api` (where it answers). It waits until the engine answers.</summary>
    public unsafe Task<JsonObject> DescribeAsync() => Task.Run(() =>
    {
        EngineLibrary.AmBytes given;
        var said = EngineLibrary.Describe(id, &given);
        var text = Encoding.UTF8.GetString(EngineLibrary.Taken(given));
        if (said != 1) throw new InvalidOperationException(text);
        return JsonNode.Parse(text) as JsonObject ?? new JsonObject();
    });

    /// <summary>A request : its answer, as the port of the engine answers it.</summary>
    public async Task<ApiMakerAnswer> FetchAsync(string method, string target, IEnumerable<(string Name, string Value)>? headers = null, byte[]? body = null, CancellationToken stop = default)
    {
        var head = EngineLibrary.WriteHead(method, target, headers ?? Array.Empty<(string, string)>());
        body ??= Array.Empty<byte>();
        var answering = EngineLibrary.Ask(number => Fetch(head, body, number));
        return EngineLibrary.ReadAnswer(await Awaited(answering, stop));
    }

    private unsafe int Fetch(byte[] head, byte[] body, ulong number)
    {
        fixed (byte* headBytes = head)
        fixed (byte* bodyBytes = body)
            return EngineLibrary.Fetch(id, headBytes, (nuint)head.Length, bodyBytes, (nuint)body.Length, 0, EngineLibrary.DoneFunction, null, number);
    }

    /// <summary>A call of g.sys : `args` the list of its arguments as JSON. A call which hands its rows over has a stream.</summary>
    public async Task<ApiMakerAnswer> SysAsync(string call, string args, CancellationToken stop = default)
    {
        var name = Encoding.UTF8.GetBytes(call);
        var arguments = Encoding.UTF8.GetBytes(args);
        return EngineLibrary.ReadAnswer(await Awaited(EngineLibrary.Ask(number => Sys(name, arguments, number)), stop));
    }

    private unsafe int Sys(byte[] name, byte[] arguments, ulong number)
    {
        fixed (byte* nameBytes = name)
        fixed (byte* argumentBytes = arguments)
            return EngineLibrary.Sys(id, nameBytes, (nuint)name.Length, argumentBytes, (nuint)arguments.Length, 0, 0, EngineLibrary.DoneFunction, null, number);
    }

    /// <summary>Opens a socket of Realtime (/realtime/v1/websocket?apikey=…&amp;vsn=…) : 101 and its stream, or why it was refused.</summary>
    public async Task<ApiMakerAnswer> SocketAsync(string target, IEnumerable<(string Name, string Value)>? headers = null, CancellationToken stop = default)
    {
        var head = EngineLibrary.WriteHead("GET", target, headers ?? Array.Empty<(string, string)>());
        return EngineLibrary.ReadAnswer(await Awaited(EngineLibrary.Ask(number => Socket(head, number)), stop));
    }

    private unsafe int Socket(byte[] head, ulong number)
    {
        fixed (byte* headBytes = head)
            return EngineLibrary.Socket(id, headBytes, (nuint)head.Length, 0, EngineLibrary.DoneFunction, null, number);
    }

    /// <summary>Says a message on a socket : false once it is closed.</summary>
    public unsafe bool Send(ulong socket, byte[] data, bool binary)
    {
        fixed (byte* bytes = data)
            return EngineLibrary.Send(socket, binary ? 1u : 0u, bytes, (nuint)data.Length) == 1;
    }

    /// <summary>The next piece of a stream or of a socket.</summary>
    public async Task<(ApiMakerPieceKind Kind, byte[] Data)> NextAsync(ulong stream, CancellationToken stop = default)
    {
        var piece = await Awaited(EngineLibrary.Ask(number => Next(stream, number)), stop);
        return piece.Length == 0 ? (ApiMakerPieceKind.End, Array.Empty<byte>()) : ((ApiMakerPieceKind)piece[0], piece[1..]);
    }

    private static unsafe int Next(ulong stream, ulong number) => EngineLibrary.Next(stream, 0, EngineLibrary.DoneFunction, null, number);

    /// <summary>Lets a stream go before its end, or closes a socket : a piece which is awaited comes at once, as End.</summary>
    public unsafe void Drop(ulong stream) => EngineLibrary.Drop(stream);

    /// <summary>An answer awaited until `stop` : one which comes later lets its stream go.</summary>
    private async Task<byte[]> Awaited(Task<byte[]> answering, CancellationToken stop)
    {
        if (!stop.CanBeCanceled) return await answering;
        try
        {
            return await answering.WaitAsync(stop);
        }
        catch (OperationCanceledException)
        {
            _ = answering.ContinueWith(late =>
            {
                if (late.IsCompletedSuccessfully && late.Result.Length >= 4 && (BinaryPrimitives.ReadUInt16LittleEndian(late.Result.AsSpan(2)) & 1) != 0)
                {
                    var answer = EngineLibrary.ReadAnswer(late.Result);
                    if (answer.Stream is ulong stream) Drop(stream);
                }
            }, TaskScheduler.Default);
            throw;
        }
    }

    /// <summary>An HttpClient whose requests go to this engine, whatever their address : Supabase's client of .NET takes it (SupabaseOptions.HttpClient).</summary>
    public HttpClient HttpClient() => new(new ApiMakerEngineHandler(this), disposeHandler: true) { Timeout = Timeout.InfiniteTimeSpan };

    /// <summary>The factory of the sockets of Realtime of this engine : Supabase's client of .NET takes it (SupabaseOptions.WebSocketFactory).</summary>
    public Supabase.Realtime.Sockets.IWebSocketFactory WebSocketFactory() => new ApiMakerSocketFactory(this);

    /// <summary>Closes the engine of this process : it stops, waiting at most `patience` while it finishes what its requests left behind (the locks of its schedulers and of Realtime, its sandboxes).</summary>
    public unsafe void Close(TimeSpan patience)
    {
        lock (EnginesLock)
        {
            if (Engines.TryGetValue(Folder, out var known) && known == this) Engines.Remove(Folder);
        }
        EngineLibrary.Close(id, (uint)Math.Min(patience.TotalMilliseconds, uint.MaxValue));
    }

    /// <summary>Closes the engine, waiting at most five seconds.</summary>
    public void Dispose() => Close(TimeSpan.FromSeconds(5));

    /// <summary>Closes every engine of this process : what an app does as it ends (done for it when the process exits).</summary>
    public static void CloseAll(TimeSpan patience)
    {
        ApiMakerEngine[] open;
        lock (EnginesLock) open = Engines.Values.ToArray();
        foreach (var engine in open) engine.Close(patience);
    }
}

/// <summary>The handler of an HttpClient which sends every request to the engine of this process : the address of the URL is not looked at, its path and query are the engine's.</summary>
public sealed class ApiMakerEngineHandler(ApiMakerEngine engine) : HttpMessageHandler
{
    /// <summary>What a request asks of a network, which the engine of this process has not : it compresses nothing for it.</summary>
    private static readonly HashSet<string> LeftOut = new(StringComparer.OrdinalIgnoreCase) { "Accept-Encoding", "Connection", "Keep-Alive", "Transfer-Encoding", "Upgrade", "Host" };

    /// <summary>The headers of a response which belong to its content.</summary>
    private static readonly HashSet<string> OfContent = new(StringComparer.OrdinalIgnoreCase) { "Allow", "Content-Disposition", "Content-Encoding", "Content-Language", "Content-Location", "Content-MD5", "Content-Range", "Content-Type", "Expires", "Last-Modified" };

    protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken stop)
    {
        var body = request.Content == null ? Array.Empty<byte>() : await request.Content.ReadAsByteArrayAsync(stop);
        var headers = new List<(string, string)>();
        foreach (var (name, values) in request.Headers)
            if (!LeftOut.Contains(name))
                foreach (var value in values) headers.Add((name, value));
        if (request.Content != null)
            foreach (var (name, values) in request.Content.Headers)
                foreach (var value in values) headers.Add((name, value));
        var uri = request.RequestUri ?? throw new InvalidOperationException("A request without a URI.");
        var target = uri.IsAbsoluteUri ? uri.PathAndQuery : uri.OriginalString;
        var answer = await engine.FetchAsync(request.Method.Method, target, headers, body, stop);
        var response = new HttpResponseMessage((HttpStatusCode)answer.Status) { RequestMessage = request, Version = HttpVersion.Version11 };
        HttpContent content = answer.Stream is ulong stream ? new StreamContent(new ApiMakerPieces(engine, stream)) : new ByteArrayContent(answer.Body);
        foreach (var (name, value) in answer.Headers)
        {
            if (string.Equals(name, "Content-Length", StringComparison.OrdinalIgnoreCase)) continue;
            if (OfContent.Contains(name)) content.Headers.TryAddWithoutValidation(name, value);
            else response.Headers.TryAddWithoutValidation(name, value);
        }
        response.Content = content;
        return response;
    }
}

/// <summary>A body which comes in pieces : each one asked of the engine when it is read.</summary>
internal sealed class ApiMakerPieces(ApiMakerEngine engine, ulong stream) : Stream
{
    private byte[] kept = Array.Empty<byte>();
    private int at;
    private bool ended;

    public override bool CanRead => true;
    public override bool CanSeek => false;
    public override bool CanWrite => false;
    public override long Length => throw new NotSupportedException();
    public override long Position { get => throw new NotSupportedException(); set => throw new NotSupportedException(); }

    public override async ValueTask<int> ReadAsync(Memory<byte> into, CancellationToken stop = default)
    {
        while (at == kept.Length)
        {
            if (ended) return 0;
            var (kind, data) = await engine.NextAsync(stream, stop);
            switch (kind)
            {
                case ApiMakerPieceKind.Data or ApiMakerPieceKind.Binary:
                    kept = data;
                    at = 0;
                    break;
                case ApiMakerPieceKind.End:
                    ended = true;
                    return 0;
                default:
                    ended = true;
                    throw new IOException(Encoding.UTF8.GetString(data));
            }
        }
        var count = Math.Min(into.Length, kept.Length - at);
        kept.AsMemory(at, count).CopyTo(into);
        at += count;
        return count;
    }

    public override Task<int> ReadAsync(byte[] buffer, int offset, int count, CancellationToken stop) => ReadAsync(buffer.AsMemory(offset, count), stop).AsTask();

    public override int Read(byte[] buffer, int offset, int count) => ReadAsync(buffer.AsMemory(offset, count)).AsTask().GetAwaiter().GetResult();

    public override void Flush() { }
    public override long Seek(long offset, SeekOrigin origin) => throw new NotSupportedException();
    public override void SetLength(long value) => throw new NotSupportedException();
    public override void Write(byte[] buffer, int offset, int count) => throw new NotSupportedException();

    protected override void Dispose(bool disposing)
    {
        if (!ended)
        {
            ended = true;
            engine.Drop(stream);
        }
        base.Dispose(disposing);
    }
}

/// <summary>The sockets of Realtime of an engine of this process, for Supabase's client of .NET.</summary>
internal sealed class ApiMakerSocketFactory(ApiMakerEngine engine) : Supabase.Realtime.Sockets.IWebSocketFactory
{
    public IWebsocketClient Create(Uri uri, Func<Dictionary<string, string>> headers) => new ApiMakerWebsocketClient(engine, uri);
}

/// <summary>A socket of Realtime of the engine of this process, as Supabase's client of .NET uses the clients of Websocket.Client.</summary>
internal sealed class ApiMakerWebsocketClient(ApiMakerEngine engine, Uri url) : IWebsocketClient
{
    private readonly Subject<ResponseMessage> received = new();
    private readonly Subject<ReconnectionInfo> reconnected = new();
    private readonly Subject<DisconnectionInfo> disconnected = new();
    private ulong? stream;

    public Uri Url { get; set; } = url;
    public IObservable<ResponseMessage> MessageReceived => received;
    public IObservable<ReconnectionInfo> ReconnectionHappened => reconnected;
    public IObservable<DisconnectionInfo> DisconnectionHappened => disconnected;
    public TimeSpan ConnectTimeout { get; set; } = TimeSpan.FromSeconds(30);
    public TimeSpan? ReconnectTimeout { get; set; }
    public TimeSpan? ErrorReconnectTimeout { get; set; }
    public TimeSpan? LostReconnectTimeout { get; set; }
    public bool IsReconnectionEnabled { get; set; }
    private string name = "the engine of this process";
    private Encoding encoding = Encoding.UTF8;

    [System.Diagnostics.CodeAnalysis.AllowNull]
    public string Name { get => name; set => name = value ?? ""; }
    public bool IsStarted { get; private set; }
    public bool IsRunning { get; private set; }
    public bool TextSenderRunning => IsRunning;
    public bool BinarySenderRunning => IsRunning;
    public bool IsInsideLock => false;
    public bool IsTextMessageConversionEnabled { get; set; } = true;
    public bool IsStreamDisposedAutomatically { get; set; } = true;
    [System.Diagnostics.CodeAnalysis.AllowNull]
    public Encoding MessageEncoding { get => encoding; set => encoding = value ?? Encoding.UTF8; }
    public ClientWebSocket NativeClient => null!;

    public Task Start() => Open(failing: false);

    public Task StartOrFail() => Open(failing: true);

    private async Task Open(bool failing)
    {
        if (IsStarted) return;
        IsStarted = true;
        var answer = await engine.SocketAsync(Url.PathAndQuery);
        if (answer.Status != 101 || answer.Stream is not ulong opened)
        {
            IsStarted = false;
            var why = new WebSocketException($"The engine refused the socket of Realtime ({answer.Status}) : {Encoding.UTF8.GetString(answer.Body)}");
            disconnected.OnNext(new DisconnectionInfo(DisconnectionType.Error, WebSocketCloseStatus.PolicyViolation, why.Message, null, why));
            if (failing) throw why;
            return;
        }
        stream = opened;
        IsRunning = true;
        reconnected.OnNext(ReconnectionInfo.Create(ReconnectionType.Initial));
        _ = Task.Run(() => Read(opened));
    }

    private async Task Read(ulong opened)
    {
        try
        {
            while (true)
            {
                var (kind, data) = await engine.NextAsync(opened);
                if (kind == ApiMakerPieceKind.Data) received.OnNext(ResponseMessage.TextMessage(MessageEncoding.GetString(data)));
                else if (kind == ApiMakerPieceKind.Binary) received.OnNext(ResponseMessage.BinaryMessage(data));
                else break;
            }
        }
        finally
        {
            var byUser = !IsRunning;
            IsRunning = false;
            IsStarted = false;
            disconnected.OnNext(new DisconnectionInfo(byUser ? DisconnectionType.ByUser : DisconnectionType.ByServer, WebSocketCloseStatus.NormalClosure, "", null, null));
        }
    }

    public bool Send(string message) => stream is ulong opened && engine.Send(opened, MessageEncoding.GetBytes(message), binary: false);
    public bool Send(byte[] message) => stream is ulong opened && engine.Send(opened, message, binary: true);
    public bool Send(ArraySegment<byte> message) => Send(message.ToArray());
    public bool Send(System.Buffers.ReadOnlySequence<byte> message) => Send(System.Buffers.BuffersExtensions.ToArray(message));
    public bool SendAsText(byte[] message) => stream is ulong opened && engine.Send(opened, message, binary: false);
    public bool SendAsText(ArraySegment<byte> message) => SendAsText(message.ToArray());
    public bool SendAsText(System.Buffers.ReadOnlySequence<byte> message) => SendAsText(System.Buffers.BuffersExtensions.ToArray(message));
    public Task SendInstant(string message) => Task.FromResult(Send(message));
    public Task SendInstant(byte[] message) => Task.FromResult(Send(message));
    public void StreamFakeMessage(ResponseMessage message) => received.OnNext(message);

    public Task<bool> Stop(WebSocketCloseStatus status, string description) => Task.FromResult(Close());
    public Task<bool> StopOrFail(WebSocketCloseStatus status, string description) => Task.FromResult(Close());

    private bool Close()
    {
        if (stream is not ulong opened || !IsRunning) return false;
        IsRunning = false;
        engine.Drop(opened);
        return true;
    }

    public async Task Reconnect()
    {
        Close();
        IsStarted = false;
        await Start();
    }

    public async Task ReconnectOrFail()
    {
        Close();
        IsStarted = false;
        await StartOrFail();
    }

    public void Dispose()
    {
        Close();
        received.OnCompleted();
        reconnected.OnCompleted();
        disconnected.OnCompleted();
    }
}
