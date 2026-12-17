// The library of g in C# : the calls of g.Sys with their types (Typed.cs, written from types.ts), the values of JSON
// and the errors. The app gets g from ApiMakerG.Create : what a call takes is a class of its own (GetAll, GetById,
// Query…), what it answers has a type : rows are objects of JSON (JsonObject of System.Text.Json), or a class of the
// app (GetAll<Product>).

#nullable enable

using System.Collections.Concurrent;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;
using System.Threading;

namespace ApiMaker.Am;

/// <summary>Errors : what a call of g.Sys throws when it fails, and what code throws to answer with
/// errors.</summary>
public class AmErrors : Exception
{
    /// <summary>The errors as JSON : objects with a code and a message.</summary>
    public JsonArray Json { get; }

    /// <summary>The errors, each with what it says : its code, its message, its field, its type.</summary>
    public List<ResponseError> Errors => Am.Json.List(Json, ResponseError.Of);

    /// <summary>The code of the first error.</summary>
    public int Code { get; }

    /// <summary>One error : <c>throw new AmErrors("The order is closed.", 409);</c></summary>
    public AmErrors(string message, int code = 500) : base(message)
    {
        Code = code;
        Json = new JsonArray(new JsonObject { ["code"] = code, ["message"] = message });
    }

    /// <summary>Errors as the backend gives them.</summary>
    public AmErrors(JsonArray errors) : base(MessageOf(errors))
    {
        Json = errors;
        Code = errors.Count > 0 && errors[0]?["code"] is JsonValue code && code.TryGetValue(out int number) ? number : 500;
    }

    private static string MessageOf(JsonArray errors) =>
        errors.Count > 0 && errors[0]?["message"] is JsonNode message
            ? (message.GetValueKind() == JsonValueKind.String ? message.GetValue<string>() : message.ToJsonString())
            : "Error in code.";
}

/// <summary>What says itself what it is as JSON : the answer of an API, the logs and the calls of g.Sys write what
/// <see cref="ToJson"/> gives in its place. A class of the code can be one too.</summary>
public interface IToJson
{
    /// <summary>The value of JSON this is.</summary>
    JsonNode? ToJson();
}

/// <summary>How values are written as JSON.</summary>
public static class Json
{
    private sealed class FiniteDouble : JsonConverter<double>
    {
        public override double Read(ref Utf8JsonReader reader, Type type, JsonSerializerOptions options) => reader.GetDouble();

        public override void Write(Utf8JsonWriter writer, double value, JsonSerializerOptions options)
        {
            if (double.IsFinite(value)) writer.WriteNumberValue(value);
            else writer.WriteNullValue();
        }
    }

    private sealed class FiniteFloat : JsonConverter<float>
    {
        public override float Read(ref Utf8JsonReader reader, Type type, JsonSerializerOptions options) => reader.GetSingle();

        public override void Write(Utf8JsonWriter writer, float value, JsonSerializerOptions options)
        {
            if (float.IsFinite(value)) writer.WriteNumberValue(value);
            else writer.WriteNullValue();
        }
    }

    /// <summary>What says itself what it is as JSON (<see cref="IToJson"/>) is written as it says, wherever it is :
    /// what a call takes inside a list, what a call answered inside what Main returns.</summary>
    private sealed class Shaped : JsonConverterFactory
    {
        public override bool CanConvert(Type type) => typeof(IToJson).IsAssignableFrom(type);

        public override JsonConverter CreateConverter(Type type, JsonSerializerOptions options) =>
            (JsonConverter)Activator.CreateInstance(typeof(Writer<>).MakeGenericType(type))!;

        private sealed class Writer<T> : JsonConverter<T> where T : IToJson
        {
            public override T Read(ref Utf8JsonReader reader, Type type, JsonSerializerOptions options) =>
                throw new NotSupportedException($"A {type.Name} is made by the code, or answered by a call : it is not read from JSON.");

            public override void Write(Utf8JsonWriter writer, T value, JsonSerializerOptions options)
            {
                if (value.ToJson() is JsonNode node) node.WriteTo(writer, options);
                else writer.WriteNullValue();
            }
        }
    }

    /// <summary>As deep as the server itself reads JSON : what is nested deeper is refused there. (System.Text.Json
    /// stops at 64 unless it is told : a request nested deeper than that was not read, and its run never answered.)</summary>
    internal const int Deepest = 512;

    /// <summary>A number which is no number is null, the texts are written as they are.</summary>
    public static readonly JsonSerializerOptions Options = new()
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        Converters = { new FiniteDouble(), new FiniteFloat(), new Shaped() },
        IncludeFields = true,
        MaxDepth = Deepest,
    };

    /// <summary>How a text of JSON is read : as deep as <see cref="Deepest"/>.</summary>
    internal static readonly JsonDocumentOptions Deep = new() { MaxDepth = Deepest };

    /// <summary>How a row is read as a class of the code : a property is the column of its name, whatever their
    /// capitals.</summary>
    public static readonly JsonSerializerOptions Reading = new(Options) { PropertyNameCaseInsensitive = true, NumberHandling = JsonNumberHandling.AllowReadingFromString };

    /// <summary>As the logs show values : indented by four spaces (<see cref="Shown"/> has the last word).</summary>
#if NET9_0_OR_GREATER
    public static readonly JsonSerializerOptions Indented = new(Options) { WriteIndented = true, IndentSize = 4 };

    /// <summary>JSON written with <see cref="Indented"/>, as the logs show it.</summary>
    public static string Shown(string indented) => indented;
#else
    // .NET 8 indents by two spaces, and has no word for another count.
    public static readonly JsonSerializerOptions Indented = new(Options) { WriteIndented = true };

    /// <summary>JSON written with <see cref="Indented"/>, as the logs show it : every line gets its spaces twice. A
    /// line of JSON starts with nothing but its indentation (a text never holds a line break as it is).</summary>
    public static string Shown(string indented)
    {
        if (!indented.Contains('\n')) return indented;
        var shown = new System.Text.StringBuilder(indented.Length + indented.Length / 4);
        var first = true;
        foreach (var line in indented.Split('\n'))
        {
            if (!first) shown.Append('\n');
            first = false;
            shown.Append(' ', line.Length - line.TrimStart(' ').Length).Append(line);
        }
        return shown.ToString();
    }
#endif

    /// <summary>A value as JSON.</summary>
    public static JsonNode? Of(object? value) => value switch
    {
        null => null,
        JsonNode node => node.Parent is null ? node : node.DeepClone(),
        IToJson shaped => shaped.ToJson() is JsonNode said ? (said.Parent is null ? said : said.DeepClone()) : null,
        _ => JsonSerializer.SerializeToNode(value, value.GetType(), Options),
    };

    /// <summary>A value as the text of JSON.</summary>
    public static string Stringify(object? value) => Of(value)?.ToJsonString(Options) ?? "null";

    /// <summary>Bytes which are the answer of the API as they are (a picture a proxy of files sends) : what Main
    /// returns, or what <c>g.Res.Output</c> is given, under the kind of content the code names. JSON has nothing which
    /// stands for bytes : this is the form the runner hands them over in. (Main may return the bytes themselves too : a
    /// <c>byte[]</c>, a <c>Memory&lt;byte&gt;</c>.)</summary>
    public static JsonObject Bytes(ReadOnlySpan<byte> bytes) => new() { ["$am"] = "b", ["v"] = Convert.ToBase64String(bytes) };

    /// <summary>The value a text of JSON is.</summary>
    public static JsonNode? Parse(string text) => JsonNode.Parse(text, null, Deep);

    // ───────────────────────────────────────── reading what the backend answers ─────────────────────────────────────────

    /// <summary>What was answered, as it is.</summary>
    public static JsonNode? Any(JsonNode? answered) => answered;

    /// <summary>A row : null when what was answered is no object.</summary>
    public static JsonObject? Row(JsonNode? answered) => answered as JsonObject;

    /// <summary>An object, whatever was answered : an empty one for what is none.</summary>
    public static JsonObject Object(JsonNode? answered) => answered as JsonObject ?? new JsonObject();

    /// <summary>Rows : what is no object among them is left out.</summary>
    public static List<JsonObject> Rows(JsonNode? answered)
    {
        var rows = new List<JsonObject>();
        if (answered is JsonArray list)
            foreach (var item in list)
                if (item is JsonObject row) rows.Add(row);
        return rows;
    }

    /// <summary>A list as it was answered : an empty one for what is none.</summary>
    public static List<JsonNode?> Values(JsonNode? answered) => answered is JsonArray list ? list.ToList() : new List<JsonNode?>();

    /// <summary>The texts of a list : what is no text among them is left out.</summary>
    public static List<string> Texts(JsonNode? answered)
    {
        var texts = new List<string>();
        if (answered is JsonArray list)
            foreach (var item in list)
                if (TextOrNull(item) is string text) texts.Add(text);
        return texts;
    }

    /// <summary>A list of what <paramref name="one"/> reads of each item.</summary>
    public static List<T> List<T>(JsonNode? answered, Func<JsonNode?, T> one)
    {
        var items = new List<T>();
        if (answered is JsonArray list)
            foreach (var item in list) items.Add(one(item));
        return items;
    }

    /// <summary>A text : null when what was answered is none.</summary>
    public static string? TextOrNull(JsonNode? answered) => answered is JsonValue value && value.TryGetValue(out string? text) ? text : null;

    /// <summary>A text : an empty one when what was answered is none.</summary>
    public static string Text(JsonNode? answered) => TextOrNull(answered) ?? "";

    /// <summary>A number : 0 when what was answered is none.</summary>
    public static double Number(JsonNode? answered)
    {
        if (answered is not JsonValue value) return 0;
        if (value.TryGetValue(out double number)) return number;
        if (value.TryGetValue(out long whole)) return whole;
        if (value.TryGetValue(out int small)) return small;
        return value.TryGetValue(out decimal exact) ? (double)exact : 0;
    }

    /// <summary>A whole number : 0 when what was answered is no number.</summary>
    public static long Whole(JsonNode? answered)
    {
        if (answered is not JsonValue value) return 0;
        if (value.TryGetValue(out long whole)) return whole;
        if (value.TryGetValue(out int small)) return small;
        return (long)Number(answered);
    }

    /// <summary>Whether what was answered is true.</summary>
    public static bool Flag(JsonNode? answered) => answered is JsonValue value && value.GetValueKind() == JsonValueKind.True;

    /// <summary>A value as a class of the code : a row as a record whose properties are its columns.</summary>
    public static T? To<T>(JsonNode? value) => value is null ? default : value.Deserialize<T>(Reading);

    /// <summary>A row as a class of the code : nothing when what was answered is no object.</summary>
    public static T? RowAs<T>(JsonNode? answered) => answered is JsonObject row ? row.Deserialize<T>(Reading) : default;

    /// <summary>Rows, each as a class of the code.</summary>
    public static List<T> RowsAs<T>(JsonNode? answered)
    {
        var rows = new List<T>();
        foreach (var row in Rows(answered))
            if (row.Deserialize<T>(Reading) is T read) rows.Add(read);
        return rows;
    }
}

/// <summary>What reads a key of an object of JSON as what it holds : <c>row.GetString("name")</c>,
/// <c>row.GetInt64("id")</c>, <c>row.GetObject("address").GetString("city")</c>. Any value of JSON is read so : what
/// is no object has no keys.</summary>
public static class JsonReads
{
    /// <summary>The text at a key : null when what is there is no text.</summary>
    public static string? GetString(this JsonNode? of, string key) => Json.TextOrNull(At(of, key));

    /// <summary>The text at a key, or the text given when what is there is no text.</summary>
    public static string GetString(this JsonNode? of, string key, string otherwise) => Json.TextOrNull(At(of, key)) ?? otherwise;

    /// <summary>The whole number at a key, or the number given (0) when what is there is no number.</summary>
    public static long GetInt64(this JsonNode? of, string key, long otherwise = 0) => IsNumber(At(of, key)) ? Json.Whole(At(of, key)) : otherwise;

    /// <summary>The whole number at a key as an int, or the number given (0) when what is there is no number.</summary>
    public static int GetInt32(this JsonNode? of, string key, int otherwise = 0) => IsNumber(At(of, key)) ? (int)Json.Whole(At(of, key)) : otherwise;

    /// <summary>The number at a key, or the number given (0) when what is there is no number.</summary>
    public static double GetDouble(this JsonNode? of, string key, double otherwise = 0) => IsNumber(At(of, key)) ? Json.Number(At(of, key)) : otherwise;

    /// <summary>Whether what is at a key is true ; the value given when it is neither true nor false.</summary>
    public static bool GetBoolean(this JsonNode? of, string key, bool otherwise = false) =>
        At(of, key) is JsonValue value && value.GetValueKind() is JsonValueKind.True or JsonValueKind.False ? value.GetValueKind() == JsonValueKind.True : otherwise;

    /// <summary>The object at a key : an empty one which is not kept when none is there.</summary>
    public static JsonObject GetObject(this JsonNode? of, string key) => Json.Object(At(of, key));

    /// <summary>The list at a key : an empty one which is not kept when none is there.</summary>
    public static JsonArray GetArray(this JsonNode? of, string key) => At(of, key) as JsonArray ?? new JsonArray();

    /// <summary>The objects of the list at a key : what is no object in it is left out.</summary>
    public static List<JsonObject> GetObjects(this JsonNode? of, string key) => Json.Rows(At(of, key));

    /// <summary>The texts of the list at a key : what is no text in it is left out.</summary>
    public static List<string> GetStrings(this JsonNode? of, string key) => Json.Texts(At(of, key));

    /// <summary>A value of JSON as a class of the code : <c>row.To&lt;Product&gt;()</c>.</summary>
    public static T? To<T>(this JsonNode? value) => Json.To<T>(value);

    /// <summary>What an object has at a key : nothing when the value is no object (a list, a text, nothing).</summary>
    private static JsonNode? At(JsonNode? of, string key) => of is JsonObject known ? known[key] : null;

    private static bool IsNumber(JsonNode? value) => value is JsonValue number && number.GetValueKind() == JsonValueKind.Number;
}

/// <summary>What a call of g.Sys takes : an object of JSON whose keys are properties. Each call has its own
/// (<see cref="GetAll"/> for <c>GetAll</c>, <see cref="Query"/> for <c>Query</c>…).</summary>
public abstract class Params : IToJson
{
    private Dictionary<string, object?>? more;

    /// <summary>Any other key the API takes, which the class has no property for :
    /// <c>new GetAll("mongodb") { ["cursor"] = "abc" }</c>.</summary>
    public object? this[string key]
    {
        get => more is not null && more.TryGetValue(key, out var value) ? value : null;
        set => (more ??= new Dictionary<string, object?>())[key] = value;
    }

    /// <summary>Writes the keys which are set.</summary>
    protected internal abstract void Write(JsonObject json);

    /// <summary>Sets a key. What is null is left out : what is not said is left to the API.</summary>
    protected static void Put(JsonObject json, string key, object? value)
    {
        if (value is not null) json[key] = Json.Of(value);
    }

    /// <summary>Sets a key of the object at another key : <c>find</c> of <c>queryParams</c>.</summary>
    protected static void PutUnder(JsonObject json, string under, string key, object? value)
    {
        if (value is null) return;
        if (json[under] is not JsonObject inner) json[under] = inner = new JsonObject();
        inner[key] = Json.Of(value);
    }

    /// <summary>The object of JSON which is sent.</summary>
    public JsonNode? ToJson()
    {
        var json = new JsonObject();
        Write(json);
        if (more is not null)
            foreach (var (key, value) in more) json[key] = Json.Of(value);
        return json;
    }

    /// <summary>What is sent, as the text of JSON.</summary>
    public override string ToString() => Json.Stringify(this);
}

/// <summary>For the runner : keys of an object of JSON which wait to be read (the parts of a request which came in
/// parts, what an API made for the hooks after it). Each is read when the code reads it. Who calls holds the lock
/// of this.</summary>
internal abstract class Waiting
{
    /// <summary>Reads what waits at a key into the object : nothing for a key which does not wait.</summary>
    internal abstract void Read(JsonObject json, string key);

    /// <summary>Reads everything which waits into the object.</summary>
    internal abstract void ReadAll(JsonObject json);

    /// <summary>The code puts a value at a key : what waited there is read no more.</summary>
    internal abstract void Put(string key);
}

/// <summary>An object of JSON with a property for each key it is known to have : what a call answers, the request,
/// the answer.</summary>
public abstract class JsonView : IToJson
{
    private readonly JsonObject json;

    /// <summary>The keys which wait to be read (a request which came in parts) : nothing for any other object.</summary>
    private Waiting? waiting;

    /// <summary>The object of JSON it reads : a key it has no property for is read there. Who asks for the object
    /// itself gets all of it : every key which waited is read first.</summary>
    public JsonObject Json
    {
        get
        {
            if (waiting is { } parts)
                lock (parts) parts.ReadAll(json);
            return json;
        }
    }

    /// <summary>The object of JSON it reads.</summary>
    protected JsonView(JsonObject json) => this.json = json;

    /// <summary>For the runner : the keys of the object which are read when the code reads them.</summary>
    internal void Wait(Waiting? parts) => waiting = parts;

    /// <summary>A key, as JSON.</summary>
    public JsonNode? this[string key]
    {
        get => At(key);
        set => Put(key, value);
    }

    /// <summary>What is at a key : a key which waited is read now, and only that one.</summary>
    private JsonNode? At(string key)
    {
        if (waiting is not { } parts) return json[key];
        lock (parts)
        {
            parts.Read(json, key);
            return json[key];
        }
    }

    /// <summary>Puts a value at a key : a key which waited is not read for it.</summary>
    private void Put(string key, JsonNode? value)
    {
        if (waiting is not { } parts)
        {
            json[key] = value;
            return;
        }
        lock (parts)
        {
            parts.Put(key);
            json[key] = value;
        }
    }

    /// <summary>The text at a key : null when there is none.</summary>
    protected string? Text(string key) => Am.Json.TextOrNull(At(key));

    /// <summary>The whole number at a key : 0 when there is none.</summary>
    protected long Whole(string key) => Am.Json.Whole(At(key));

    /// <summary>The number at a key : 0 when there is none.</summary>
    protected double Number(string key) => Am.Json.Number(At(key));

    /// <summary>Whether what is at a key is true.</summary>
    protected bool Flag(string key) => Am.Json.Flag(At(key));

    /// <summary>The object at a key : made and kept there when none is, so what is put into it is kept.</summary>
    protected JsonObject Object(string key)
    {
        var there = At(key);
        if (there is JsonObject inner) return inner;
        // A value which is no object stays where it is (the rows of a save of several are the body) : an object of its
        // own is answered, which is not kept.
        if (there is not null) return new JsonObject();
        var made = new JsonObject();
        Put(key, made);
        return made;
    }

    /// <summary>Sets a key to a value, as JSON.</summary>
    protected void Set(string key, object? value) => Put(key, Am.Json.Of(value));

    /// <inheritdoc/>
    public JsonNode? ToJson() => Json;

    /// <summary>The object as the text of JSON.</summary>
    public override string ToString() => Json.ToJsonString(Am.Json.Options);
}

/// <summary>What a save answers : the row which was saved when one row was given, the rows when a list was. A save made
/// with <c>ReturnData = false</c> answers how many rows it saved, and no row.</summary>
public sealed class Saved : IToJson
{
    private readonly JsonNode? answered;

    private Saved(JsonNode? answered) => this.answered = answered;

    internal static Saved Of(JsonNode? answered) => new(answered);

    /// <summary>Whether several rows were saved : a list was given.</summary>
    public bool IsList => answered is JsonArray;

    /// <summary>Whether the save answered how many rows it saved, and no row (<c>ReturnData = false</c>).</summary>
    public bool IsCount => answered is JsonObject answer && answer.Count == 1 && answer["savedRowsCount"] is JsonValue;

    /// <summary>How many rows were saved : what a save with <c>ReturnData = false</c> answers, the rows answered otherwise.</summary>
    public long SavedRowsCount => IsCount ? (long)answered!["savedRowsCount"]!.GetValue<double>() : Rows.Count;

    /// <summary>The saved row : the first one when several were saved, null when none was or the save answered how many it saved.</summary>
    public JsonObject? Row => IsCount ? null : answered is JsonArray rows ? (rows.Count > 0 ? rows[0] as JsonObject : null) : answered as JsonObject;

    /// <summary>The saved rows : a list of one when one row was saved, none when the save answered how many it saved.</summary>
    public List<JsonObject> Rows => IsCount ? new List<JsonObject>() : answered is JsonObject row ? new List<JsonObject> { row } : Json.Rows(answered);

    /// <summary>The saved row as a class of the code.</summary>
    public T? RowAs<T>() => Json.RowAs<T>(Row);

    /// <summary>The saved rows, each as a class of the code.</summary>
    public List<T> RowsAs<T>() => Rows.Select(row => Json.RowAs<T>(row)).Where(row => row is not null).Select(row => row!).ToList();

    /// <summary>What the API answered, as it is.</summary>
    public JsonNode? ToJson() => answered;

    /// <summary>What the API answered, as the text of JSON.</summary>
    public override string ToString() => Json.Stringify(answered);
}

/// <summary>For the runner : one run of code, and what its calls go through.</summary>
public sealed class Run
{
    /// <summary>The id of the run.</summary>
    public JsonNode? Id { get; }

    /// <summary>The request.</summary>
    public JsonObject Req { get; }

    /// <summary>The answer.</summary>
    public JsonObject Res { get; }

    /// <summary>For the runner : the parts of the request which wait to be read (a run which came in parts).</summary>
    internal Waiting? ReqWaiting { get; init; }

    /// <summary>For the runner : what waits to be read of the answer (what an API made, for the hooks after it).</summary>
    internal Waiting? ResWaiting { get; init; }

    private readonly Func<string, JsonArray, Task<JsonObject>> call;
    private readonly Func<string, JsonArray, Func<JsonNode?, Task>, Task<JsonObject>> stream;

    /// <summary>For the runner.</summary>
    public Run(JsonNode? id, JsonObject req, JsonObject res, Func<string, JsonArray, Task<JsonObject>> call, Func<string, JsonArray, Func<JsonNode?, Task>, Task<JsonObject>> stream)
    {
        Id = id;
        Req = req;
        Res = res;
        this.call = call;
        this.stream = stream;
    }

    internal void Log(string text)
    {
        lock (this)
        {
            if (Res["logs"] is not JsonArray logs) Res["logs"] = logs = new JsonArray();
            logs.Add(text);
        }
    }

    private JsonNode? Answer(JsonObject answer)
    {
        if (answer["logs"] is JsonArray logs)
            foreach (var log in logs) Log(log?.ToString() ?? "");
        if (answer["ok"]?.GetValue<bool>() == true)
        {
            // The value is the code's as it was read : taken out of the answer, not copied.
            var value = answer["value"];
            answer.Remove("value");
            return value;
        }
        throw new AmErrors(answer["errors"] is JsonArray errors ? (JsonArray)errors.DeepClone() : new JsonArray(new JsonObject { ["code"] = 500, ["message"] = "The backend did not say what went wrong." }));
    }

    /// <summary>The arguments of a call : what was left out after the last one which was given is not sent.</summary>
    private static JsonArray Args(object?[] args)
    {
        var given = args.Length;
        while (given > 0 && args[given - 1] is null) given--;
        var list = new JsonArray();
        for (var at = 0; at < given; at++) list.Add(Json.Of(args[at]));
        return list;
    }

    /// <summary>A call of the backend : what it answers, its errors thrown. The functions of the mocks
    /// <c>test.mock</c> is given stay here : the backend is given a number for each.</summary>
    internal async Task<JsonNode?> Call(string api, params object?[] args) =>
        Answer(await call(api, api == "test.mock" ? MockFunctions.HandedOver(Id, () => Args(args)) : Args(args)));

    /// <summary>A call of the backend which is asked for its whole answer : the errors of the API are in it.</summary>
    internal async Task<JsonNode?> Full(string api, params object?[] args)
    {
        var given = Args(args);
        given.Add(new JsonObject { ["$full"] = true });
        return Answer(await call(api, given));
    }

    /// <summary>A call of the backend which hands its rows over as they arrive.</summary>
    internal async Task Stream(string api, object? query, Func<JsonObject, Task> each) =>
        Answer(await stream(api, new JsonArray(Json.Of(query)), row => each(Json.Object(row))));
}

/// <summary>g.Sys : the calls of the backend.</summary>
public sealed class Sys
{
    private readonly Run run;

    /// <summary>g.Sys.Db</summary>
    public Db Db { get; }

    /// <summary>g.Sys.System</summary>
    public SystemApis System { get; }

    /// <summary>g.Sys.Cache</summary>
    public Cache Cache { get; }

    /// <summary>g.Sys.Test : inside a test case.</summary>
    public TestCalls Test { get; }

    internal Sys(Run run)
    {
        this.run = run;
        Db = new Db(run);
        System = new SystemApis(run);
        Cache = new Cache(run);
        Test = new TestCalls(run);
    }

    /// <summary>Calls an API of the backend by its name in JavaScript (<c>db.getAll</c>).</summary>
    public Task<JsonNode?> Call(string api, params object?[] args) => run.Call(api, args);

    /// <summary>The id of the run of this g.</summary>
    internal JsonNode? RunId => run.Id;
}

/// <summary>The helpers of <see cref="Mock"/> which make functions of it : an answer computed from the arguments of
/// the call, and a condition which looks at an argument.</summary>
public sealed partial class Mock
{
    /// <summary>An answer computed from the arguments of the call : <c>Return = Mock.Answer(args =&gt; new { id =
    /// args[0]?["id"] })</c>. What the function returns is the answer, what it throws the failure of the call.</summary>
    public static MockFunction Answer(Func<JsonArray, object?> answer) => new(args => Task.FromResult(answer(args)));

    /// <summary>An answer computed from the arguments of the call, asynchronously.</summary>
    public static MockFunction AnswerAsync(Func<JsonArray, Task<object?>> answer) => new(answer);

    /// <summary>A condition on the argument of the call at its place in <c>When</c> : <c>When = Mock.Match(query =&gt;
    /// query?["collection"]?.ToString() == "orders")</c>. The mock answers when the function returns true.</summary>
    public static MockFunction Match(Func<JsonNode?, bool> condition) =>
        new(args => Task.FromResult<object?>(condition(args.Count > 0 ? args[0] : null)));
}

/// <summary>A function of a mock (<see cref="Mock.Answer(Func{JsonArray, object?})"/>,
/// <see cref="Mock.Match"/>) : it stays in this process, and the backend asks for it by its number when the mock
/// answers a call.</summary>
public sealed class MockFunction : IToJson
{
    internal readonly Func<JsonArray, Task<object?>> Function;

    internal MockFunction(Func<JsonArray, Task<object?>> function) => Function = function;

    /// <summary>What the backend is given for it : <c>{ "$fn": n }</c>.</summary>
    public JsonNode? ToJson() => new JsonObject { ["$fn"] = MockFunctions.Keep(this) };
}

/// <summary>The functions of the mocks of the tests, by the numbers the backend is given for them : the backend asks
/// for them when a mock answers a call (<c>mockFunction</c>). Each is kept with the id of the run which handed it over,
/// until its test is over.</summary>
internal static class MockFunctions
{
    private static readonly ConcurrentDictionary<long, (string Run, MockFunction Function)> Kept = new();
    private static long numbers;

    /// <summary>The run whose call of <c>test.mock</c> is being written, on this thread.</summary>
    [ThreadStatic]
    private static string? owner;

    internal static long Keep(MockFunction function)
    {
        var number = Interlocked.Increment(ref numbers);
        Kept[number] = (owner ?? "", function);
        return number;
    }

    /// <summary>What <c>test.mock</c> is given, written while the functions it has are kept for the run.</summary>
    internal static JsonArray HandedOver(JsonNode? run, Func<JsonArray> write)
    {
        var before = owner;
        owner = run?.ToJsonString() ?? "";
        try
        {
            return write();
        }
        finally
        {
            owner = before;
        }
    }

    /// <summary>The test of a run is over : the functions of its mocks are of no use any more.</summary>
    internal static void Forget(JsonNode? run)
    {
        var of = run?.ToJsonString() ?? "";
        foreach (var kept in Kept)
            if (kept.Value.Run == of) Kept.TryRemove(kept.Key, out _);
    }

    /// <summary>The function of a mock, called with the arguments of the call (or the argument a condition is about).
    /// What it gives is the answer, what it throws the failure of the call.</summary>
    internal static async Task<JsonNode?> Call(long number, JsonArray args)
    {
        if (!Kept.TryGetValue(number, out var kept))
            throw new InvalidOperationException("The function of this mock is gone : the test which gave it is over.");
        return Json.Of(await kept.Function.Function(args));
    }
}

/// <summary>g.Logger : what it is given goes to the logs of the answer.</summary>
public sealed class Logger
{
    private readonly Run run;

    internal Logger(Run run) => this.run = run;

    private void Write(object?[] parts)
    {
        var written = new List<string>();
        foreach (var part in parts)
        {
            written.Add(part switch
            {
                null => "null",
                string text => text,
                Exception error => Json.Shown(JsonSerializer.Serialize(new { code = 500, message = $"{error.GetType().Name}: {error.Message}" }, Json.Indented)),
                JsonNode node => Json.Shown(node.ToJsonString(Json.Indented)),
                IToJson shaped => Json.Shown(shaped.ToJson()?.ToJsonString(Json.Indented) ?? "null"),
                bool value => value ? "true" : "false",
                IFormattable value when part.GetType().IsPrimitive || part is decimal => value.ToString(null, System.Globalization.CultureInfo.InvariantCulture),
                _ => Json.Shown(JsonSerializer.Serialize(part, part.GetType(), Json.Indented)),
            });
        }
        run.Log(string.Join(" ", written));
    }

    /// <summary>Writes to the logs of the answer.</summary>
    public void Log(params object?[] parts) => Write(parts);

    /// <summary>Writes to the logs of the answer.</summary>
    public void Debug(params object?[] parts) => Write(parts);

    /// <summary>Writes to the logs of the answer.</summary>
    public void Info(params object?[] parts) => Write(parts);

    /// <summary>Writes to the logs of the answer.</summary>
    public void Warn(params object?[] parts) => Write(parts);

    /// <summary>Writes to the logs of the answer.</summary>
    public void Error(params object?[] parts) => Write(parts);
}

/// <summary>What the code of an account gets : the request, the answer, the calls of the backend, the logger and what
/// all the code of the sandbox shares.</summary>
public sealed class G
{
    /// <summary>What all the code of the sandbox shares.</summary>
    public static readonly ConcurrentDictionary<string, object?> SharedValues = new();

    /// <summary>The request : <c>g.Req.Body.GetString("name")</c>. What code puts into it is the request of what runs
    /// after it.</summary>
    public Request Req { get; }

    /// <summary>The answer : <c>g.Res.StatusCode = 201</c>.</summary>
    public Response Res { get; }

    /// <summary>The calls of the backend.</summary>
    public Sys Sys { get; }

    /// <summary>The logs of the answer.</summary>
    public Logger Logger { get; }

    /// <summary>What all the code of the sandbox shares, whatever piece of code wrote it.</summary>
    public ConcurrentDictionary<string, object?> Shared => SharedValues;

    /// <summary>For the runner.</summary>
    public G(Run run)
    {
        Req = new Request(run.Req);
        Req.Wait(run.ReqWaiting);
        Res = new Response(run.Res);
        Res.Wait(run.ResWaiting);
        Sys = new Sys(run);
        Logger = new Logger(run);
    }
}

/// <summary>The counters of code compiled for a test run : the runner writes a call of <see cref="Hit"/> before each
/// of its statements. Each compilation has its own.</summary>
public static class Coverage
{
    private static readonly ConcurrentDictionary<int, long[]> Counts = new();

    /// <summary>The counters of a compilation, for lines up to <paramref name="lines"/>.</summary>
    public static void Start(int code, int lines) => Counts[code] = new long[lines + 1];

    /// <summary>A line of covered code ran.</summary>
    [System.ComponentModel.EditorBrowsable(System.ComponentModel.EditorBrowsableState.Never)]
    public static void Hit(int code, int line)
    {
        if (Counts.TryGetValue(code, out var counts) && line < counts.Length) Interlocked.Increment(ref counts[line]);
    }

    /// <summary>What was counted since the last time, by line, and the counters back at 0.</summary>
    public static long[] Take(int code)
    {
        if (!Counts.TryGetValue(code, out var counts)) return Array.Empty<long>();
        var taken = new long[counts.Length];
        for (var line = 0; line < counts.Length; line++) taken[line] = Interlocked.Exchange(ref counts[line], 0);
        return taken;
    }
}
