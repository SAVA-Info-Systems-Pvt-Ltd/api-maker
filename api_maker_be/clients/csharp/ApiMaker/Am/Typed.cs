// The typed calls of g : what each call of g.Sys takes and answers, the request and the answer, with the types of C#.
// Written from types.ts : do not edit.

#nullable enable

using System.Text.Json.Nodes;

namespace ApiMaker.Am;

// ───────────────────────────────────────── what the calls take ─────────────────────────────────────────

/// <summary>
/// <para>What <c>getAll</c> and <c>getAllByStream</c> take : the table, and which of its rows.</para>
/// <para><c>new GetAll("mongodb", "shop", "products")</c></para>
/// </summary>
public sealed class GetAll : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public GetAll() { }

    /// <summary>Made with what it is about : <c>instance</c>, <c>database</c>, <c>collection</c>.</summary>
    public GetAll(string instance, string? database = null, string? collection = null)
    {
        Instance = instance;
        Database = database;
        Collection = collection;
    }

    /// <summary>
    /// <para>Instance name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Instance { get; set; }

    /// <summary>Database name.</summary>
    public string? Database { get; set; }

    /// <summary>Table or collection name. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection { get; set; }

    /// <summary>Same as collection.</summary>
    public string? Table { get; set; }

    /// <summary>
    /// <para>If true, it will not throw cycle error.</para>
    /// <para>true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.</para>
    /// <para>false = Default in Events &amp; pre hooks &amp; post hooks.</para>
    /// <para>If utility class is called from default true category like custom API, it is true, otherwise
    /// false.</para>
    /// </summary>
    public bool? NoCycle { get; set; }

    /// <summary>Default: true, If true, it will skip pre hook &amp; post hook running.</summary>
    public bool? SkipHookRunning { get; set; }

    /// <summary>Headers of the call : x-am-response-case, x-am-cache-control...</summary>
    public object? Headers { get; set; }

    /// <summary>
    /// The filter : a value per column, MongoDB operators ($gte, $in, $or...), dotted keys for related tables.
    /// </summary>
    public object? Find { get; set; }

    /// <summary>Rows to leave out first.</summary>
    public long? Skip { get; set; }

    /// <summary>At most this many rows.</summary>
    public long? Limit { get; set; }

    /// <summary>"-last_update,first_name" (- for descending), or <c>{ last_update: -1 }</c>.</summary>
    public object? Sort { get; set; }

    /// <summary>"first_name,last_name", "-password" (everything but), or <c>{ first_name: 1 }</c>.</summary>
    public object? Select { get; set; }

    /// <summary>
    /// Replaces the ids of columns by the related rows : <c>[{ s_key: 'customer_id', t_col: 'customers' }]</c>.
    /// </summary>
    public object? Deep { get; set; }

    /// <summary>
    /// true : the full response holds <c>totalCount</c>, the rows <c>find</c> matches before skip and limit.
    /// </summary>
    public bool? GetTotalCount { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "instance", Instance);
        Put(json, "database", Database);
        Put(json, "collection", Collection);
        Put(json, "table", Table);
        Put(json, "noCycle", NoCycle);
        Put(json, "skipHookRunning", SkipHookRunning);
        Put(json, "headers", Headers);
        PutUnder(json, "queryParams", "find", Find);
        PutUnder(json, "queryParams", "skip", Skip);
        PutUnder(json, "queryParams", "limit", Limit);
        PutUnder(json, "queryParams", "sort", Sort);
        PutUnder(json, "queryParams", "select", Select);
        PutUnder(json, "queryParams", "deep", Deep);
        PutUnder(json, "queryParams", "getTotalCount", GetTotalCount);
    }
}

/// <summary>
/// <para>What <c>getById</c> takes : the table, and the id of the row.</para>
/// <para><c>new GetById("mongodb", "shop", "products", 1)</c></para>
/// </summary>
public sealed class GetById : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public GetById() { }

    /// <summary>
    /// Made with what it is about : <c>instance</c>, <c>database</c>, <c>collection</c>, <c>id</c>.
    /// </summary>
    public GetById(string instance, string? database = null, string? collection = null, object? id = null)
    {
        Instance = instance;
        Database = database;
        Collection = collection;
        Id = id;
    }

    /// <summary>
    /// <para>Instance name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Instance { get; set; }

    /// <summary>Database name.</summary>
    public string? Database { get; set; }

    /// <summary>Table or collection name. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection { get; set; }

    /// <summary>Same as collection.</summary>
    public string? Table { get; set; }

    /// <summary>
    /// <para>If true, it will not throw cycle error.</para>
    /// <para>true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.</para>
    /// <para>false = Default in Events &amp; pre hooks &amp; post hooks.</para>
    /// <para>If utility class is called from default true category like custom API, it is true, otherwise
    /// false.</para>
    /// </summary>
    public bool? NoCycle { get; set; }

    /// <summary>Default: true, If true, it will skip pre hook &amp; post hook running.</summary>
    public bool? SkipHookRunning { get; set; }

    /// <summary>Headers of the call : x-am-response-case, x-am-cache-control...</summary>
    public object? Headers { get; set; }

    /// <summary>
    /// <para>Value of the primary key, or of the column <c>primaryKey</c>.</para>
    /// <para>Required.</para>
    /// </summary>
    public object? Id { get; set; }

    /// <summary>Another column to find the row by.</summary>
    public string? PrimaryKey { get; set; }

    /// <summary>"first_name,last_name", "-password" (everything but), or <c>{ first_name: 1 }</c>.</summary>
    public object? Select { get; set; }

    /// <summary>
    /// Replaces the ids of columns by the related rows : <c>[{ s_key: 'customer_id', t_col: 'customers' }]</c>.
    /// </summary>
    public object? Deep { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "instance", Instance);
        Put(json, "database", Database);
        Put(json, "collection", Collection);
        Put(json, "table", Table);
        Put(json, "noCycle", NoCycle);
        Put(json, "skipHookRunning", SkipHookRunning);
        Put(json, "headers", Headers);
        Put(json, "id", Id);
        Put(json, "primaryKey", PrimaryKey);
        Put(json, "select", Select);
        Put(json, "deep", Deep);
    }
}

/// <summary>
/// <para>What <c>saveSingleOrMultiple</c> and <c>masterSave</c> take : the table, and the row or the rows to
/// save.</para>
/// <para><c>new Save("mongodb", "shop", "products", new { name = "Pen" })</c></para>
/// </summary>
public sealed class Save : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public Save() { }

    /// <summary>
    /// Made with what it is about : <c>instance</c>, <c>database</c>, <c>collection</c>, <c>saveData</c>.
    /// </summary>
    public Save(string instance, string? database = null, string? collection = null, object? saveData = null)
    {
        Instance = instance;
        Database = database;
        Collection = collection;
        SaveData = saveData;
    }

    /// <summary>
    /// <para>Instance name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Instance { get; set; }

    /// <summary>Database name.</summary>
    public string? Database { get; set; }

    /// <summary>Table or collection name. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection { get; set; }

    /// <summary>Same as collection.</summary>
    public string? Table { get; set; }

    /// <summary>
    /// <para>If true, it will not throw cycle error.</para>
    /// <para>true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.</para>
    /// <para>false = Default in Events &amp; pre hooks &amp; post hooks.</para>
    /// <para>If utility class is called from default true category like custom API, it is true, otherwise
    /// false.</para>
    /// </summary>
    public bool? NoCycle { get; set; }

    /// <summary>Default: true, If true, it will skip pre hook &amp; post hook running.</summary>
    public bool? SkipHookRunning { get; set; }

    /// <summary>Headers of the call : x-am-response-case, x-am-cache-control...</summary>
    public object? Headers { get; set; }

    /// <summary>The row to save (an object), or the rows (an array).</summary>
    public object? SaveData { get; set; }

    /// <summary>
    /// Default true, if true, it will allow update by id &amp; replace by id &amp; master save without version
    /// field and it will not throw error when version is different.
    /// </summary>
    public bool? SkipConcurrencyControl { get; set; }

    /// <summary>
    /// Default true : the saved rows are returned. false : only <c>{ savedRowsCount }</c>, and the rows are not
    /// read back.
    /// </summary>
    public bool? ReturnData { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "instance", Instance);
        Put(json, "database", Database);
        Put(json, "collection", Collection);
        Put(json, "table", Table);
        Put(json, "noCycle", NoCycle);
        Put(json, "skipHookRunning", SkipHookRunning);
        Put(json, "headers", Headers);
        Put(json, "saveData", SaveData);
        Put(json, "skipConcurrencyControl", SkipConcurrencyControl);
        Put(json, "returnData", ReturnData);
    }
}

/// <summary>
/// <para>What <c>query</c> and <c>queryByStream</c> take : the table, and which of its rows.</para>
/// <para><c>new Query("mongodb", "shop", "products")</c></para>
/// </summary>
public sealed class Query : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public Query() { }

    /// <summary>Made with what it is about : <c>instance</c>, <c>database</c>, <c>collection</c>.</summary>
    public Query(string instance, string? database = null, string? collection = null)
    {
        Instance = instance;
        Database = database;
        Collection = collection;
    }

    /// <summary>
    /// <para>Instance name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Instance { get; set; }

    /// <summary>Database name.</summary>
    public string? Database { get; set; }

    /// <summary>Table or collection name. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection { get; set; }

    /// <summary>Same as collection.</summary>
    public string? Table { get; set; }

    /// <summary>
    /// <para>If true, it will not throw cycle error.</para>
    /// <para>true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.</para>
    /// <para>false = Default in Events &amp; pre hooks &amp; post hooks.</para>
    /// <para>If utility class is called from default true category like custom API, it is true, otherwise
    /// false.</para>
    /// </summary>
    public bool? NoCycle { get; set; }

    /// <summary>Default: true, If true, it will skip pre hook &amp; post hook running.</summary>
    public bool? SkipHookRunning { get; set; }

    /// <summary>Headers of the call : x-am-response-case, x-am-cache-control...</summary>
    public object? Headers { get; set; }

    /// <summary>
    /// The filter : a value per column, MongoDB operators ($gte, $in, $or...), dotted keys for related tables.
    /// </summary>
    public object? Find { get; set; }

    /// <summary>"-last_update,first_name" (- for descending), or <c>{ last_update: -1 }</c>.</summary>
    public object? Sort { get; set; }

    /// <summary>Rows to leave out first.</summary>
    public long? Skip { get; set; }

    /// <summary>At most this many rows.</summary>
    public long? Limit { get; set; }

    /// <summary>"first_name,last_name", "-password" (everything but), or <c>{ first_name: 1 }</c>.</summary>
    public object? Select { get; set; }

    /// <summary>
    /// Replaces the ids of columns by the related rows : <c>[{ s_key: 'customer_id', t_col: 'customers' }]</c>.
    /// </summary>
    public object? Deep { get; set; }

    /// <summary>SQL databases : the columns the rows are grouped by.</summary>
    public object? GroupBy { get; set; }

    /// <summary>
    /// true : the full response holds <c>totalCount</c>, the rows <c>find</c> matches before skip and limit.
    /// </summary>
    public bool? GetTotalCount { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "instance", Instance);
        Put(json, "database", Database);
        Put(json, "collection", Collection);
        Put(json, "table", Table);
        Put(json, "noCycle", NoCycle);
        Put(json, "skipHookRunning", SkipHookRunning);
        Put(json, "headers", Headers);
        Put(json, "find", Find);
        Put(json, "sort", Sort);
        Put(json, "skip", Skip);
        Put(json, "limit", Limit);
        Put(json, "select", Select);
        Put(json, "deep", Deep);
        Put(json, "groupBy", GroupBy);
        Put(json, "getTotalCount", GetTotalCount);
    }
}

/// <summary>
/// <para>What <c>count</c> takes : the table, and which of its rows are counted.</para>
/// <para><c>new Count("mongodb", "shop", "products")</c></para>
/// </summary>
public sealed class Count : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public Count() { }

    /// <summary>Made with what it is about : <c>instance</c>, <c>database</c>, <c>collection</c>.</summary>
    public Count(string instance, string? database = null, string? collection = null)
    {
        Instance = instance;
        Database = database;
        Collection = collection;
    }

    /// <summary>
    /// <para>Instance name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Instance { get; set; }

    /// <summary>Database name.</summary>
    public string? Database { get; set; }

    /// <summary>Table or collection name. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection { get; set; }

    /// <summary>Same as collection.</summary>
    public string? Table { get; set; }

    /// <summary>
    /// <para>If true, it will not throw cycle error.</para>
    /// <para>true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.</para>
    /// <para>false = Default in Events &amp; pre hooks &amp; post hooks.</para>
    /// <para>If utility class is called from default true category like custom API, it is true, otherwise
    /// false.</para>
    /// </summary>
    public bool? NoCycle { get; set; }

    /// <summary>Default: true, If true, it will skip pre hook &amp; post hook running.</summary>
    public bool? SkipHookRunning { get; set; }

    /// <summary>Headers of the call : x-am-response-case, x-am-cache-control...</summary>
    public object? Headers { get; set; }

    /// <summary>The rows to count. Without it, the whole table.</summary>
    public object? Find { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "instance", Instance);
        Put(json, "database", Database);
        Put(json, "collection", Collection);
        Put(json, "table", Table);
        Put(json, "noCycle", NoCycle);
        Put(json, "skipHookRunning", SkipHookRunning);
        Put(json, "headers", Headers);
        Put(json, "find", Find);
    }
}

/// <summary>
/// <para>What <c>updateById</c> and <c>replaceById</c> take : the table, the id of the row and its new
/// values.</para>
/// <para><c>new UpdateById("mongodb", "shop", "products", 1)</c></para>
/// </summary>
public sealed class UpdateById : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public UpdateById() { }

    /// <summary>
    /// Made with what it is about : <c>instance</c>, <c>database</c>, <c>collection</c>, <c>id</c>.
    /// </summary>
    public UpdateById(string instance, string? database = null, string? collection = null, object? id = null)
    {
        Instance = instance;
        Database = database;
        Collection = collection;
        Id = id;
    }

    /// <summary>
    /// <para>Instance name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Instance { get; set; }

    /// <summary>Database name.</summary>
    public string? Database { get; set; }

    /// <summary>Table or collection name. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection { get; set; }

    /// <summary>Same as collection.</summary>
    public string? Table { get; set; }

    /// <summary>
    /// <para>If true, it will not throw cycle error.</para>
    /// <para>true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.</para>
    /// <para>false = Default in Events &amp; pre hooks &amp; post hooks.</para>
    /// <para>If utility class is called from default true category like custom API, it is true, otherwise
    /// false.</para>
    /// </summary>
    public bool? NoCycle { get; set; }

    /// <summary>Default: true, If true, it will skip pre hook &amp; post hook running.</summary>
    public bool? SkipHookRunning { get; set; }

    /// <summary>Headers of the call : x-am-response-case, x-am-cache-control...</summary>
    public object? Headers { get; set; }

    /// <summary>Value of the primary key, or of the column <c>primaryKey</c>.</summary>
    public object? Id { get; set; }

    /// <summary>The columns to change (update by id), or the whole new row (replace by id).</summary>
    public object? UpdateData { get; set; }

    /// <summary>Another column to find the row by.</summary>
    public string? PrimaryKey { get; set; }

    /// <summary>true : inserts the row when there is none with this id.</summary>
    public bool? Upsert { get; set; }

    /// <summary>'before' : answer with the row as it was before the change. 'after' by default.</summary>
    public string? ReturnDocument { get; set; }

    /// <summary>"first_name,last_name", "-password" (everything but), or <c>{ first_name: 1 }</c>.</summary>
    public object? Select { get; set; }

    /// <summary>
    /// Replaces the ids of columns by the related rows : <c>[{ s_key: 'customer_id', t_col: 'customers' }]</c>.
    /// </summary>
    public object? Deep { get; set; }

    /// <summary>System will throw when record not found for the operation</summary>
    public bool? ThrowErrorIfRecordNotFound { get; set; }

    /// <summary>
    /// Default true, if true, it will allow update by id &amp; replace by id &amp; master save without version
    /// field and it will not throw error when version is different.
    /// </summary>
    public bool? SkipConcurrencyControl { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "instance", Instance);
        Put(json, "database", Database);
        Put(json, "collection", Collection);
        Put(json, "table", Table);
        Put(json, "noCycle", NoCycle);
        Put(json, "skipHookRunning", SkipHookRunning);
        Put(json, "headers", Headers);
        Put(json, "id", Id);
        Put(json, "updateData", UpdateData);
        Put(json, "primaryKey", PrimaryKey);
        Put(json, "upsert", Upsert);
        Put(json, "returnDocument", ReturnDocument);
        Put(json, "select", Select);
        Put(json, "deep", Deep);
        Put(json, "throwErrorIfRecordNotFound", ThrowErrorIfRecordNotFound);
        Put(json, "skipConcurrencyControl", SkipConcurrencyControl);
    }
}

/// <summary>
/// <para>What <c>updateMany</c> takes : the table, which of its rows change, and their new values.</para>
/// <para><c>new UpdateMany("mongodb", "shop", "products")</c></para>
/// </summary>
public sealed class UpdateMany : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public UpdateMany() { }

    /// <summary>Made with what it is about : <c>instance</c>, <c>database</c>, <c>collection</c>.</summary>
    public UpdateMany(string instance, string? database = null, string? collection = null)
    {
        Instance = instance;
        Database = database;
        Collection = collection;
    }

    /// <summary>
    /// <para>Instance name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Instance { get; set; }

    /// <summary>Database name.</summary>
    public string? Database { get; set; }

    /// <summary>Table or collection name. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection { get; set; }

    /// <summary>Same as collection.</summary>
    public string? Table { get; set; }

    /// <summary>
    /// <para>If true, it will not throw cycle error.</para>
    /// <para>true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.</para>
    /// <para>false = Default in Events &amp; pre hooks &amp; post hooks.</para>
    /// <para>If utility class is called from default true category like custom API, it is true, otherwise
    /// false.</para>
    /// </summary>
    public bool? NoCycle { get; set; }

    /// <summary>Default: true, If true, it will skip pre hook &amp; post hook running.</summary>
    public bool? SkipHookRunning { get; set; }

    /// <summary>Headers of the call : x-am-response-case, x-am-cache-control...</summary>
    public object? Headers { get; set; }

    /// <summary>
    /// <para>The rows to change. <c>{}</c> : every row.</para>
    /// <para>Required.</para>
    /// </summary>
    public object? Find { get; set; }

    /// <summary>
    /// <para>The columns to change, with their new values.</para>
    /// <para>Required.</para>
    /// </summary>
    public object? UpdateData { get; set; }

    /// <summary>
    /// Default false. true : <c>updatedRows</c> is returned too, the rows <c>find</c> matched as they are after the
    /// update.
    /// </summary>
    public bool? ReturnData { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "instance", Instance);
        Put(json, "database", Database);
        Put(json, "collection", Collection);
        Put(json, "table", Table);
        Put(json, "noCycle", NoCycle);
        Put(json, "skipHookRunning", SkipHookRunning);
        Put(json, "headers", Headers);
        Put(json, "find", Find);
        Put(json, "updateData", UpdateData);
        Put(json, "returnData", ReturnData);
    }
}

/// <summary>
/// <para>What <c>aggregate</c> takes : the collection, and the stages of the pipeline.</para>
/// <para><c>new Aggregate("mongodb", "shop", "products")</c></para>
/// </summary>
public sealed class Aggregate : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public Aggregate() { }

    /// <summary>Made with what it is about : <c>instance</c>, <c>database</c>, <c>collection</c>.</summary>
    public Aggregate(string instance, string? database = null, string? collection = null)
    {
        Instance = instance;
        Database = database;
        Collection = collection;
    }

    /// <summary>
    /// <para>Instance name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Instance { get; set; }

    /// <summary>Database name.</summary>
    public string? Database { get; set; }

    /// <summary>Table or collection name. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection { get; set; }

    /// <summary>Same as collection.</summary>
    public string? Table { get; set; }

    /// <summary>
    /// <para>If true, it will not throw cycle error.</para>
    /// <para>true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.</para>
    /// <para>false = Default in Events &amp; pre hooks &amp; post hooks.</para>
    /// <para>If utility class is called from default true category like custom API, it is true, otherwise
    /// false.</para>
    /// </summary>
    public bool? NoCycle { get; set; }

    /// <summary>Default: true, If true, it will skip pre hook &amp; post hook running.</summary>
    public bool? SkipHookRunning { get; set; }

    /// <summary>Headers of the call : x-am-response-case, x-am-cache-control...</summary>
    public object? Headers { get; set; }

    /// <summary>The pipeline, an array of stages : <c>[{ $match: { ... } }, { $group: { ... } }]</c>.</summary>
    public IEnumerable<object?>? AggregateQuery { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "instance", Instance);
        Put(json, "database", Database);
        Put(json, "collection", Collection);
        Put(json, "table", Table);
        Put(json, "noCycle", NoCycle);
        Put(json, "skipHookRunning", SkipHookRunning);
        Put(json, "headers", Headers);
        Put(json, "aggregateQuery", AggregateQuery);
    }
}

/// <summary>
/// <para>What <c>removeById</c> takes : the table, and the id of the row.</para>
/// <para><c>new RemoveById("mongodb", "shop", "products", 1)</c></para>
/// </summary>
public sealed class RemoveById : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public RemoveById() { }

    /// <summary>
    /// Made with what it is about : <c>instance</c>, <c>database</c>, <c>collection</c>, <c>id</c>.
    /// </summary>
    public RemoveById(string instance, string? database = null, string? collection = null, object? id = null)
    {
        Instance = instance;
        Database = database;
        Collection = collection;
        Id = id;
    }

    /// <summary>
    /// <para>Instance name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Instance { get; set; }

    /// <summary>Database name.</summary>
    public string? Database { get; set; }

    /// <summary>Table or collection name. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection { get; set; }

    /// <summary>Same as collection.</summary>
    public string? Table { get; set; }

    /// <summary>
    /// <para>If true, it will not throw cycle error.</para>
    /// <para>true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.</para>
    /// <para>false = Default in Events &amp; pre hooks &amp; post hooks.</para>
    /// <para>If utility class is called from default true category like custom API, it is true, otherwise
    /// false.</para>
    /// </summary>
    public bool? NoCycle { get; set; }

    /// <summary>Default: true, If true, it will skip pre hook &amp; post hook running.</summary>
    public bool? SkipHookRunning { get; set; }

    /// <summary>Headers of the call : x-am-response-case, x-am-cache-control...</summary>
    public object? Headers { get; set; }

    /// <summary>Value of the primary key, or of the column <c>primaryKey</c>.</summary>
    public object? Id { get; set; }

    /// <summary>Another column to find the row by.</summary>
    public string? PrimaryKey { get; set; }

    /// <summary>"first_name,last_name", "-password" (everything but), or <c>{ first_name: 1 }</c>.</summary>
    public object? Select { get; set; }

    /// <summary>
    /// Replaces the ids of columns by the related rows : <c>[{ s_key: 'customer_id', t_col: 'customers' }]</c>.
    /// </summary>
    public object? Deep { get; set; }

    /// <summary>System will throw when record not found for the operation</summary>
    public bool? ThrowErrorIfRecordNotFound { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "instance", Instance);
        Put(json, "database", Database);
        Put(json, "collection", Collection);
        Put(json, "table", Table);
        Put(json, "noCycle", NoCycle);
        Put(json, "skipHookRunning", SkipHookRunning);
        Put(json, "headers", Headers);
        Put(json, "id", Id);
        Put(json, "primaryKey", PrimaryKey);
        Put(json, "select", Select);
        Put(json, "deep", Deep);
        Put(json, "throwErrorIfRecordNotFound", ThrowErrorIfRecordNotFound);
    }
}

/// <summary>
/// <para>What <c>removeByQuery</c> takes : the table, and which of its rows are removed.</para>
/// <para><c>new RemoveByQuery("mongodb", "shop", "products")</c></para>
/// </summary>
public sealed class RemoveByQuery : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public RemoveByQuery() { }

    /// <summary>Made with what it is about : <c>instance</c>, <c>database</c>, <c>collection</c>.</summary>
    public RemoveByQuery(string instance, string? database = null, string? collection = null)
    {
        Instance = instance;
        Database = database;
        Collection = collection;
    }

    /// <summary>
    /// <para>Instance name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Instance { get; set; }

    /// <summary>Database name.</summary>
    public string? Database { get; set; }

    /// <summary>Table or collection name. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection { get; set; }

    /// <summary>Same as collection.</summary>
    public string? Table { get; set; }

    /// <summary>
    /// <para>If true, it will not throw cycle error.</para>
    /// <para>true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.</para>
    /// <para>false = Default in Events &amp; pre hooks &amp; post hooks.</para>
    /// <para>If utility class is called from default true category like custom API, it is true, otherwise
    /// false.</para>
    /// </summary>
    public bool? NoCycle { get; set; }

    /// <summary>Default: true, If true, it will skip pre hook &amp; post hook running.</summary>
    public bool? SkipHookRunning { get; set; }

    /// <summary>Headers of the call : x-am-response-case, x-am-cache-control...</summary>
    public object? Headers { get; set; }

    /// <summary>The rows to remove. Without it, or with <c>{}</c>, every row of the table.</summary>
    public object? Find { get; set; }

    /// <summary>
    /// Default false : only <c>deletedRowsCount</c> is returned. true : <c>deletedRows</c> and <c>ids</c> too, the
    /// rows read before they go.
    /// </summary>
    public bool? ReturnData { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "instance", Instance);
        Put(json, "database", Database);
        Put(json, "collection", Collection);
        Put(json, "table", Table);
        Put(json, "noCycle", NoCycle);
        Put(json, "skipHookRunning", SkipHookRunning);
        Put(json, "headers", Headers);
        Put(json, "find", Find);
        Put(json, "returnData", ReturnData);
    }
}

/// <summary>
/// <para>What <c>distinct</c> and <c>distinctQuery</c> take : the table, and the column whose values are asked
/// for.</para>
/// <para><c>new Distinct("mongodb", "shop", "products", "category")</c></para>
/// </summary>
public sealed class Distinct : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public Distinct() { }

    /// <summary>
    /// Made with what it is about : <c>instance</c>, <c>database</c>, <c>collection</c>, <c>distinctField</c>.
    /// </summary>
    public Distinct(string instance, string? database = null, string? collection = null, string? distinctField = null)
    {
        Instance = instance;
        Database = database;
        Collection = collection;
        DistinctField = distinctField;
    }

    /// <summary>
    /// <para>Instance name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Instance { get; set; }

    /// <summary>Database name.</summary>
    public string? Database { get; set; }

    /// <summary>Table or collection name. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection { get; set; }

    /// <summary>Same as collection.</summary>
    public string? Table { get; set; }

    /// <summary>
    /// <para>If true, it will not throw cycle error.</para>
    /// <para>true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.</para>
    /// <para>false = Default in Events &amp; pre hooks &amp; post hooks.</para>
    /// <para>If utility class is called from default true category like custom API, it is true, otherwise
    /// false.</para>
    /// </summary>
    public bool? NoCycle { get; set; }

    /// <summary>Default: true, If true, it will skip pre hook &amp; post hook running.</summary>
    public bool? SkipHookRunning { get; set; }

    /// <summary>Headers of the call : x-am-response-case, x-am-cache-control...</summary>
    public object? Headers { get; set; }

    /// <summary>
    /// <para>The column, or the columns of a combination : "first_name,pincode".</para>
    /// <para>Required.</para>
    /// </summary>
    public string? DistinctField { get; set; }

    /// <summary>'asc' (default) or 'desc', one per column : "asc,desc". Also 1 / -1, true / false.</summary>
    public object? Order { get; set; }

    /// <summary>The rows to look at (distinctQuery).</summary>
    public object? Find { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "instance", Instance);
        Put(json, "database", Database);
        Put(json, "collection", Collection);
        Put(json, "table", Table);
        Put(json, "noCycle", NoCycle);
        Put(json, "skipHookRunning", SkipHookRunning);
        Put(json, "headers", Headers);
        Put(json, "distinctField", DistinctField);
        Put(json, "order", Order);
        Put(json, "find", Find);
    }
}

/// <summary>
/// <para>What <c>arrayOperations</c> takes : the collection, which of its rows change, and what is done to their
/// lists.</para>
/// <para><c>new ArrayOperations("mongodb", "shop", "products")</c></para>
/// </summary>
public sealed class ArrayOperations : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public ArrayOperations() { }

    /// <summary>Made with what it is about : <c>instance</c>, <c>database</c>, <c>collection</c>.</summary>
    public ArrayOperations(string instance, string? database = null, string? collection = null)
    {
        Instance = instance;
        Database = database;
        Collection = collection;
    }

    /// <summary>
    /// <para>Instance name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Instance { get; set; }

    /// <summary>Database name.</summary>
    public string? Database { get; set; }

    /// <summary>Table or collection name. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection { get; set; }

    /// <summary>Same as collection.</summary>
    public string? Table { get; set; }

    /// <summary>
    /// <para>If true, it will not throw cycle error.</para>
    /// <para>true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.</para>
    /// <para>false = Default in Events &amp; pre hooks &amp; post hooks.</para>
    /// <para>If utility class is called from default true category like custom API, it is true, otherwise
    /// false.</para>
    /// </summary>
    public bool? NoCycle { get; set; }

    /// <summary>Default: true, If true, it will skip pre hook &amp; post hook running.</summary>
    public bool? SkipHookRunning { get; set; }

    /// <summary>Headers of the call : x-am-response-case, x-am-cache-control...</summary>
    public object? Headers { get; set; }

    /// <summary>
    /// <para>The rows to change.</para>
    /// <para>Required.</para>
    /// </summary>
    public object? Find { get; set; }

    /// <summary>
    /// The fields of the rows to answer with. Not sent by g.sys.db.arrayOperations : its rows hold <c>_id</c> and
    /// the changed field.
    /// </summary>
    public object? Select { get; set; }

    /// <summary>
    /// <para>Run one after the other, each on every row <c>find</c> matches.</para>
    /// <para>Required.</para>
    /// </summary>
    public IEnumerable<ArrayOperation>? Operations { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "instance", Instance);
        Put(json, "database", Database);
        Put(json, "collection", Collection);
        Put(json, "table", Table);
        Put(json, "noCycle", NoCycle);
        Put(json, "skipHookRunning", SkipHookRunning);
        Put(json, "headers", Headers);
        Put(json, "find", Find);
        Put(json, "select", Select);
        Put(json, "operations", Operations);
    }
}

/// <summary>
/// <para>One change of a list of the rows <c>arrayOperations</c> changes.</para>
/// <para><c>new ArrayOperation("push", "tags")</c></para>
/// </summary>
public sealed class ArrayOperation : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public ArrayOperation() { }

    /// <summary>Made with what it is about : <c>operation</c>, <c>path</c>.</summary>
    public ArrayOperation(string operation, string? path = null)
    {
        Operation = operation;
        Path = path;
    }

    /// <summary>Type of array operation to perform.</summary>
    public string? Operation { get; set; }

    /// <summary>Field path to the array being modified.</summary>
    public string? Path { get; set; }

    /// <summary>Data to push into the array ($push operation).</summary>
    public IEnumerable<object?>? DataToPush { get; set; }

    /// <summary>Query to identify items to remove from array ($pull operation).</summary>
    public object? QueryToRemove { get; set; }

    /// <summary>Array of items to remove from array ($pullAll operation).</summary>
    public IEnumerable<object?>? DataToPull { get; set; }

    /// <summary>Direction for pop operation. -1: Remove first element, 1: Remove last element.</summary>
    public long? Direction { get; set; }

    /// <summary>
    /// Position for inserting data in push operation. Used with $each operator when dataToPush is an array.
    /// </summary>
    public long? Position { get; set; }

    /// <summary>
    /// Number of elements to keep in array after push. Must be used with $each operator. Positive: Keep first N
    /// elements, Negative: Keep last N elements.
    /// </summary>
    public long? Slice { get; set; }

    /// <summary>Sort order to apply after push. Must be used with $each operator.</summary>
    public long? Sort { get; set; }

    /// <summary>Object to be used with $set operator for updating array elements.</summary>
    public object? DataToSet { get; set; }

    /// <summary>
    /// Array of filter objects for identifying specific array elements. Used with $set operator to conditionally
    /// update array items.
    /// </summary>
    public IEnumerable<object?>? ArrayFilters { get; set; }

    /// <summary>
    /// <para>When true and value not found in $set operation, inserts new value.</para>
    /// <para>Default : false</para>
    /// </summary>
    public bool? Upsert { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "operation", Operation);
        Put(json, "path", Path);
        Put(json, "dataToPush", DataToPush);
        Put(json, "queryToRemove", QueryToRemove);
        Put(json, "dataToPull", DataToPull);
        Put(json, "direction", Direction);
        Put(json, "position", Position);
        Put(json, "slice", Slice);
        Put(json, "sort", Sort);
        Put(json, "dataToSet", DataToSet);
        Put(json, "arrayFilters", ArrayFilters);
        Put(json, "upsert", Upsert);
    }
}

/// <summary>
/// <para>One item of <c>deep</c> : the column whose id is replaced by the row it names.</para>
/// <para><c>new DeepItem("customer_id")</c></para>
/// </summary>
public sealed class DeepItem : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public DeepItem() { }

    /// <summary>Made with what it is about : <c>s_key</c>.</summary>
    public DeepItem(string sKey)
    {
        SKey = sKey;
    }

    /// <summary>
    /// <para>The column of this table which holds the id of the related row (the source key). Required.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? SKey { get; set; }

    /// <summary>
    /// Source column for virtual field deep population. Specifies which column value is used to compare with
    /// t_keyColumnVirtualLinker in the target collection.
    /// </summary>
    public string? SKeyColumnVirtualLinker { get; set; }

    /// <summary>Instance of the related table. The one of this table when absent.</summary>
    public string? TInstance { get; set; }

    /// <summary>Database of the related table. The one of this table when absent.</summary>
    public string? TDb { get; set; }

    /// <summary>The related table or collection. Not needed when the schema of <c>s_key</c> names it.</summary>
    public string? TCol { get; set; }

    /// <summary>The column of the related table to match. Its primary key when absent.</summary>
    public string? TKey { get; set; }

    /// <summary>Column in target table that holds data linking to the current table.</summary>
    public string? TKeyColumnVirtualLinker { get; set; }

    /// <summary>Nested deep population configuration.</summary>
    public object? Deep { get; set; }

    /// <summary>Fields to select from the populated data.</summary>
    public object? Select { get; set; }

    /// <summary>When true, populates as an array of objects; otherwise as a single object.</summary>
    public bool? IsMultiple { get; set; }

    /// <summary>Filter criteria for the populated data.</summary>
    public object? Find { get; set; }

    /// <summary>Sort order for the populated data.</summary>
    public object? Sort { get; set; }

    /// <summary>
    /// Number of records to skip in the populated data. Note: Cannot be directly supported in queries because all
    /// IDs are fetched at once. Skip and limit are processed while setting multiple data.
    /// </summary>
    public long? Skip { get; set; }

    /// <summary>
    /// Maximum number of records in the populated data. Note: Cannot be directly supported in queries because all
    /// IDs are fetched at once. Skip and limit are processed while setting multiple data.
    /// </summary>
    public long? Limit { get; set; }

    /// <summary>
    /// <para>Data fetching strategy for virtual fields (isVirtualField: true).</para>
    /// <para>- <c>chunk</c>: Fetches data in chunks from database (default method with chunk size = 1000)</para>
    /// <para>- <c>one_by_one</c>: Fetches nested data individually for each object (use when applying limit &amp;
    /// skip with large datasets)</para>
    /// </summary>
    public string? FetchingTechnique { get; set; }

    /// <summary>
    /// Configuration options for the fetching technique. Only applicable when field has isVirtualField: true in
    /// schema.
    /// </summary>
    public object? FetchingTechniqueSettings { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "s_key", SKey);
        Put(json, "s_keyColumnVirtualLinker", SKeyColumnVirtualLinker);
        Put(json, "t_instance", TInstance);
        Put(json, "t_db", TDb);
        Put(json, "t_col", TCol);
        Put(json, "t_key", TKey);
        Put(json, "t_keyColumnVirtualLinker", TKeyColumnVirtualLinker);
        Put(json, "deep", Deep);
        Put(json, "select", Select);
        Put(json, "isMultiple", IsMultiple);
        Put(json, "find", Find);
        Put(json, "sort", Sort);
        Put(json, "skip", Skip);
        Put(json, "limit", Limit);
        Put(json, "fetchingTechnique", FetchingTechnique);
        Put(json, "fetchingTechniqueSettings", FetchingTechniqueSettings);
    }
}

/// <summary>
/// <para>What <c>callExternalApi</c> takes : the request of HTTP to send.</para>
/// <para><c>new CallExternalApi("https://api.example.com/customers/42")</c></para>
/// </summary>
public sealed class CallExternalApi : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public CallExternalApi() { }

    /// <summary>Made with what it is about : <c>url</c>.</summary>
    public CallExternalApi(string url)
    {
        Url = url;
    }

    /// <summary>
    /// <para>Target API endpoint URL.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Url { get; set; }

    /// <summary>
    /// <para>HTTP method for the request.</para>
    /// <para>Default : 'GET'</para>
    /// </summary>
    public string? Method { get; set; }

    /// <summary>Request timeout in milliseconds.</summary>
    public long? Timeout { get; set; }

    /// <summary>
    /// Request body payload : an object or an array is sent as JSON, a text as it is. <c>bodyType</c> sends it as a
    /// form, as a form of several parts with files, as XML or as bytes.
    /// </summary>
    public object? Body { get; set; }

    /// <summary>URL query parameters.</summary>
    public object? QueryParams { get; set; }

    /// <summary>HTTP request headers.</summary>
    public object? Headers { get; set; }

    /// <summary>Unique identifier for this API call (useful for referencing in pre/post processing).</summary>
    public string? Id { get; set; }

    /// <summary>Data transformations to apply before making the request.</summary>
    public IEnumerable<DataProcess>? PreProcess { get; set; }

    /// <summary>Data transformations to apply after receiving the response.</summary>
    public IEnumerable<DataProcess>? PostProcess { get; set; }

    /// <summary>
    /// Values for the placeholders of the URL : <c>{ id: 42 }</c> fills <c>:id</c> and <c>{id}</c> of
    /// 'https://api.example.com/customers/:id'. Each value is written as a part of a path (<c>a/b</c> is
    /// <c>a%2Fb</c>).
    /// </summary>
    public object? PathParams { get; set; }

    /// <summary>
    /// <para>How a list of <c>queryParams</c> is written : 'json' is <c>ids=[1,2]</c>, 'repeat' is
    /// <c>ids=1&amp;ids=2</c>, 'brackets' is <c>ids[]=1&amp;ids[]=2</c>, 'comma' is <c>ids=1,2</c>.</para>
    /// <para>Default : 'json'</para>
    /// </summary>
    public string? QueryArrayFormat { get; set; }

    /// <summary>
    /// The form the body is sent in : 'json', 'form' (application/x-www-form-urlencoded), 'multipart'
    /// (multipart/form-data : every key of the body is a field, and <c>{ file: 'reports/a.pdf' }</c> a file of the
    /// uploads folder), 'text', 'xml', or 'binary' (bytes, their Base64 text, or <c>{ file }</c>). Without it an
    /// object is sent as JSON, or as the form its <c>content-type</c> header names, and a text as it is.
    /// </summary>
    public string? BodyType { get; set; }

    /// <summary>
    /// Who asks : <c>{ type: 'basic', username, password }</c>, <c>{ type: 'bearer', token }</c>, <c>{ type:
    /// 'apiKey', name, value, in: 'header' | 'query' }</c>, or <c>{ type: 'oauth2', tokenUrl, clientId,
    /// clientSecret, scope }</c>, whose token is asked for, kept until it ends and renewed when the API refuses it.
    /// </summary>
    public object? Auth { get; set; }

    /// <summary>
    /// <para>How the body of the answer is given : 'auto' (JSON when it is JSON, else its text, and its bytes when
    /// it is no text), 'json' (anything else is an error), 'text', 'base64' (its bytes as Base64 text) or 'buffer'
    /// (its bytes).</para>
    /// <para>Default : 'auto'</para>
    /// </summary>
    public string? ResponseType { get; set; }

    /// <summary>
    /// Saves the body of the answer as a file of the uploads folder, and answers with <c>file</c> : <c>true</c> for
    /// a place of its own, the place of the file ('reports/a.pdf'), a folder ('reports/'), or <c>{ path, fileName
    /// }</c>. Redirects are followed. An answer whose status is not 200 to 299 is no file : it is given as any
    /// other answer.
    /// </summary>
    public object? Download { get; set; }

    /// <summary>
    /// <para>Follows the redirects of the answer : <c>true</c> for 10 at most, or how many. Another server is not
    /// sent the <c>authorization</c> and <c>cookie</c> headers.</para>
    /// <para>Default : false</para>
    /// </summary>
    public object? FollowRedirects { get; set; }

    /// <summary>
    /// Sends the request again when it failed : how many times, or <c>{ count, delay, factor, maxDelay,
    /// statusCodes, onNetworkError }</c>. The statuses 408, 429, 500, 502, 503 and 504 are tried again, and a
    /// request which got no answer ; a <c>Retry-After</c> header of the answer is waited for.
    /// </summary>
    public object? Retry { get; set; }

    /// <summary>
    /// <para>Throws when the status of the answer is 400 or above : the error has the status as its <c>code</c>,
    /// and the <c>statusCode</c>, the <c>headers</c> and the <c>body</c> of the answer.</para>
    /// <para>Default : false</para>
    /// </summary>
    public bool? ThrowOnError { get; set; }

    /// <summary>
    /// <para>The call may fail : a failure is not thrown, the answer has <c>ok: false</c> and the <c>error</c>, and
    /// the calls after it run.</para>
    /// <para>Default : false</para>
    /// </summary>
    public bool? AllowFailure { get; set; }

    /// <summary>The most bytes of the answer : 64 MB when it is not given, 2 GB for a <c>download</c>.</summary>
    public long? MaxResponseSize { get; set; }

    /// <summary>
    /// <para>The address has to be on the internet : for one somebody typed (a webhook, a domain). The server looks
    /// it up once and refuses it when it leads to the machine itself, to a private network or to the metadata of a
    /// cloud, and so does each redirect which is followed. The error says no more than that.</para>
    /// <para>Default : false</para>
    /// </summary>
    public bool? OnlyPublicAddresses { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "url", Url);
        Put(json, "method", Method);
        Put(json, "timeout", Timeout);
        Put(json, "body", Body);
        Put(json, "queryParams", QueryParams);
        Put(json, "headers", Headers);
        Put(json, "id", Id);
        Put(json, "preProcess", PreProcess);
        Put(json, "postProcess", PostProcess);
        Put(json, "pathParams", PathParams);
        Put(json, "queryArrayFormat", QueryArrayFormat);
        Put(json, "bodyType", BodyType);
        Put(json, "auth", Auth);
        Put(json, "responseType", ResponseType);
        Put(json, "download", Download);
        Put(json, "followRedirects", FollowRedirects);
        Put(json, "retry", Retry);
        Put(json, "throwOnError", ThrowOnError);
        Put(json, "allowFailure", AllowFailure);
        Put(json, "maxResponseSize", MaxResponseSize);
        Put(json, "onlyPublicAddresses", OnlyPublicAddresses);
    }
}

/// <summary>
/// <para>A value copied between the calls of <c>callExternalApi</c>.</para>
/// <para><c>new DataProcess("saveApi.output.body.id", "setApi.body.customerId")</c></para>
/// </summary>
public sealed class DataProcess : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public DataProcess() { }

    /// <summary>Made with what it is about : <c>from</c>, <c>to</c>.</summary>
    public DataProcess(string from, string? to = null)
    {
        From = from;
        To = to;
    }

    /// <summary>
    /// <para>Source path for data extraction.</para>
    /// <para>Example : '1.resp.id' - Get 'id' from response of API call with id='1'</para>
    /// </summary>
    public string? From { get; set; }

    /// <summary>
    /// <para>Destination path for data placement.</para>
    /// <para>Example : 'body.orderId' - Set 'orderId' in request body</para>
    /// </summary>
    public string? To { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "from", From);
        Put(json, "to", To);
    }
}

/// <summary>
/// <para>What <c>getToken</c> takes : who asks for a token.</para>
/// <para><c>new GetToken("api_user", "its_password")</c></para>
/// </summary>
public sealed class GetToken : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public GetToken() { }

    /// <summary>Made with what it is about : <c>u</c>, <c>p</c>.</summary>
    public GetToken(string u, string? p = null)
    {
        U = u;
        P = p;
    }

    /// <summary>Name of token generator</summary>
    public string? Name { get; set; }

    /// <summary>Username.</summary>
    public string? U { get; set; }

    /// <summary>Password.</summary>
    public string? P { get; set; }

    /// <summary>Refresh token for obtaining a new access token without re-authenticating.</summary>
    public string? RefreshToken { get; set; }

    /// <summary>Token expiration time in seconds. Used to get only AM user token.</summary>
    public long? ExpiresInSeconds { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "name", Name);
        Put(json, "u", U);
        Put(json, "p", P);
        Put(json, "refresh_token", RefreshToken);
        Put(json, "expiresInSeconds", ExpiresInSeconds);
    }
}

/// <summary>
/// <para>What <c>executeQuery</c> takes : the instance, and the query of its database.</para>
/// <para><c>new ExecuteQuery("mongodb", "SELECT COUNT(*) AS orders FROM inventory.orders")</c></para>
/// </summary>
public sealed class ExecuteQuery : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public ExecuteQuery() { }

    /// <summary>Made with what it is about : <c>instance</c>, <c>query</c>.</summary>
    public ExecuteQuery(string instance, object? query = null)
    {
        Instance = instance;
        Query = query;
    }

    /// <summary>
    /// <para>Instance name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Instance { get; set; }

    /// <summary>Required on PostgreSQL and MongoDB.</summary>
    public string? Database { get; set; }

    /// <summary>Table or collection name. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection { get; set; }

    /// <summary>
    /// <para>You can give SQL query for SQL based databases.</para>
    /// <para>PostgreSQL = { text: "SELECT * FROM tasks WHERE owner = $1", values: [owner] } keeps the values apart
    /// from the SQL.</para>
    /// <para>MongoDB = You can give object which will be passed in "command" function. ex:
    /// https://www.mongodb.com/docs/drivers/node/current/usage-examples/command/ Supported commands :
    /// https://www.mongodb.com/docs/v6.0/reference/command/</para>
    /// <para>Required.</para>
    /// </summary>
    public object? Query { get; set; }

    /// <summary>Headers of the call : x-am-response-case, x-am-cache-control...</summary>
    public object? Headers { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "instance", Instance);
        Put(json, "database", Database);
        Put(json, "collection", Collection);
        Put(json, "query", Query);
        Put(json, "headers", Headers);
    }
}

/// <summary>
/// <para>What <c>getTableMeta</c> takes : the table whose columns are asked for.</para>
/// <para><c>new GetTableMeta("mongodb", "shop", "products")</c></para>
/// </summary>
public sealed class GetTableMeta : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public GetTableMeta() { }

    /// <summary>Made with what it is about : <c>instance</c>, <c>database</c>, <c>collection</c>.</summary>
    public GetTableMeta(string instance, string? database = null, string? collection = null)
    {
        Instance = instance;
        Database = database;
        Collection = collection;
    }

    /// <summary>
    /// <para>Instance name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Instance { get; set; }

    /// <summary>Database name.</summary>
    public string? Database { get; set; }

    /// <summary>Table or collection name. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection { get; set; }

    /// <summary>Same as collection.</summary>
    public string? Table { get; set; }

    /// <summary>
    /// <para>If true, it will not throw cycle error.</para>
    /// <para>true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.</para>
    /// <para>false = Default in Events &amp; pre hooks &amp; post hooks.</para>
    /// <para>If utility class is called from default true category like custom API, it is true, otherwise
    /// false.</para>
    /// </summary>
    public bool? NoCycle { get; set; }

    /// <summary>Default: true, If true, it will skip pre hook &amp; post hook running.</summary>
    public bool? SkipHookRunning { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "instance", Instance);
        Put(json, "database", Database);
        Put(json, "collection", Collection);
        Put(json, "table", Table);
        Put(json, "noCycle", NoCycle);
        Put(json, "skipHookRunning", SkipHookRunning);
    }
}

/// <summary>
/// <para>What <c>createIndexes</c> takes : the indexes to create.</para>
/// <para><c>new CreateIndexes()</c></para>
/// </summary>
public sealed class CreateIndexes : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public CreateIndexes() { }

    /// <summary>
    /// <para>The indexes to create.</para>
    /// <para>Required.</para>
    /// </summary>
    public IEnumerable<IndexDefinition>? Indexes { get; set; }

    /// <summary>
    /// Default true : an index which exists already (same name, or same fields) is reported as EXISTS, not created
    /// twice.
    /// </summary>
    public bool? IfNotExists { get; set; }

    /// <summary>
    /// Default true : a failed index does not stop the others, its result says FAILED. False : the first failure
    /// throws.
    /// </summary>
    public bool? ContinueOnError { get; set; }

    /// <summary>
    /// Default true : a field the database can not put in a plain index (TEXT, BLOB, JSON...) makes the index
    /// SKIPPED instead of FAILED.
    /// </summary>
    public bool? SkipUnindexable { get; set; }

    /// <summary>
    /// Who asks, for the index log : "MIGRATION_SCRIPT" from a migration script, "SYSTEM_API" when missing.
    /// </summary>
    public string? Source { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "indexes", Indexes);
        Put(json, "ifNotExists", IfNotExists);
        Put(json, "continueOnError", ContinueOnError);
        Put(json, "skipUnindexable", SkipUnindexable);
        Put(json, "source", Source);
    }
}

/// <summary>
/// <para>An index of <c>createIndexes</c>, in the words every database understands.</para>
/// <para><c>new IndexDefinition("mongodb", "shop", "products")</c></para>
/// </summary>
public sealed class IndexDefinition : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public IndexDefinition() { }

    /// <summary>Made with what it is about : <c>instance</c>, <c>database</c>, <c>collection</c>.</summary>
    public IndexDefinition(string instance, string? database = null, string? collection = null)
    {
        Instance = instance;
        Database = database;
        Collection = collection;
    }

    /// <summary>
    /// <para>Instance name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Instance { get; set; }

    /// <summary>
    /// <para>Database name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Database { get; set; }

    /// <summary>Table or collection. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection { get; set; }

    /// <summary>Same as collection, for those who think in tables.</summary>
    public string? Table { get; set; }

    /// <summary>
    /// Given to the index. When missing a deterministic one is built from the table and the fields.
    /// </summary>
    public string? Name { get; set; }

    /// <summary>
    /// <para>The columns of the index, in their order.</para>
    /// <para>Required.</para>
    /// </summary>
    public IEnumerable<IndexField>? Fields { get; set; }

    /// <summary>true : no two rows may hold the same values in the columns of the index.</summary>
    public bool? Unique { get; set; }

    /// <summary>
    /// The rows the index holds, when it does not hold them all : columns with the values they have, joined by and.
    /// "One open operation per environment" is a unique index on the environment with { state: 'OPEN' }. Compared
    /// with $eq, $ne, $gt, $gte, $lt, $lte, $in and $exists ; null is a column without a value. MongoDB and
    /// PostgreSQL keep it for every index, MySQL and MariaDB for a unique one.
    /// </summary>
    public object? Where { get; set; }

    /// <summary>
    /// Kind of index of the database : MySQL and MariaDB FULLTEXT or SPATIAL, PostgreSQL btree, hash, gist, gin,
    /// spgist or brin. A plain index when missing.
    /// </summary>
    public string? Type { get; set; }

    /// <summary>MySQL and MariaDB only : BTREE or HASH.</summary>
    public string? Method { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "instance", Instance);
        Put(json, "database", Database);
        Put(json, "collection", Collection);
        Put(json, "table", Table);
        Put(json, "name", Name);
        Put(json, "fields", Fields);
        Put(json, "unique", Unique);
        Put(json, "where", Where);
        Put(json, "type", Type);
        Put(json, "method", Method);
    }
}

/// <summary>
/// <para>A column of an index of <c>createIndexes</c>.</para>
/// <para><c>new IndexField("email")</c></para>
/// </summary>
public sealed class IndexField : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public IndexField() { }

    /// <summary>Made with what it is about : <c>name</c>.</summary>
    public IndexField(string name)
    {
        Name = name;
    }

    /// <summary>
    /// <para>Column of a table, or field of a collection ("address.city" reaches into a document on
    /// MongoDB).</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Name { get; set; }

    /// <summary>ASC (when missing) or DESC ; HASHED and TEXT on MongoDB only.</summary>
    public string? Order { get; set; }

    /// <summary>PostgreSQL only : NULLS FIRST instead of NULLS LAST.</summary>
    public bool? NullsFirst { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "name", Name);
        Put(json, "order", Order);
        Put(json, "nullsFirst", NullsFirst);
    }
}

/// <summary>
/// <para>What <c>dropIndexes</c> takes : the table, and the names of its indexes to drop.</para>
/// <para><c>new DropIndexes("mongodb", "shop", "products")</c></para>
/// </summary>
public sealed class DropIndexes : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public DropIndexes() { }

    /// <summary>Made with what it is about : <c>instance</c>, <c>database</c>, <c>collection</c>.</summary>
    public DropIndexes(string instance, string? database = null, string? collection = null)
    {
        Instance = instance;
        Database = database;
        Collection = collection;
    }

    /// <summary>
    /// <para>Instance name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Instance { get; set; }

    /// <summary>
    /// <para>Database name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Database { get; set; }

    /// <summary>Table or collection name. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection { get; set; }

    /// <summary>Same as collection.</summary>
    public string? Table { get; set; }

    /// <summary>
    /// <para>Names of the indexes to drop.</para>
    /// <para>Required.</para>
    /// </summary>
    public IEnumerable<string>? Indexes { get; set; }

    /// <summary>Default true : a missing index is reported as NOT_FOUND.</summary>
    public bool? IfExists { get; set; }

    /// <summary>Default true.</summary>
    public bool? ContinueOnError { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "instance", Instance);
        Put(json, "database", Database);
        Put(json, "collection", Collection);
        Put(json, "table", Table);
        Put(json, "indexes", Indexes);
        Put(json, "ifExists", IfExists);
        Put(json, "continueOnError", ContinueOnError);
    }
}

/// <summary>
/// <para>What <c>getIndexes</c> takes : the table whose indexes are asked for.</para>
/// <para><c>new GetIndexes("mongodb", "shop", "products")</c></para>
/// </summary>
public sealed class GetIndexes : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public GetIndexes() { }

    /// <summary>Made with what it is about : <c>instance</c>, <c>database</c>, <c>collection</c>.</summary>
    public GetIndexes(string instance, string? database = null, string? collection = null)
    {
        Instance = instance;
        Database = database;
        Collection = collection;
    }

    /// <summary>
    /// <para>Instance name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Instance { get; set; }

    /// <summary>
    /// <para>Database name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Database { get; set; }

    /// <summary>Table or collection name. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection { get; set; }

    /// <summary>Same as collection.</summary>
    public string? Table { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "instance", Instance);
        Put(json, "database", Database);
        Put(json, "collection", Collection);
        Put(json, "table", Table);
    }
}

/// <summary>
/// <para>What <c>applyRecordedChanges</c> takes : the changes the panel recorded into the migration script.</para>
/// <para><c>new ApplyRecordedChanges()</c></para>
/// </summary>
public sealed class ApplyRecordedChanges : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public ApplyRecordedChanges() { }

    /// <summary>
    /// <para>The CHANGES list of the script, in order.</para>
    /// <para>Required.</para>
    /// </summary>
    public IEnumerable<object?>? Changes { get; set; }

    /// <summary>True : nothing runs, each change says whether it would (PENDING).</summary>
    public bool? DryRun { get; set; }

    /// <summary>The name of the script, kept in the log of this server.</summary>
    public string? Script { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "changes", Changes);
        Put(json, "dryRun", DryRun);
        Put(json, "script", Script);
    }
}

/// <summary>
/// <para>What <c>getLock</c> takes : the name of the lock, and how it is taken.</para>
/// <para><c>new GetLock("…")</c></para>
/// </summary>
public sealed class GetLock : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public GetLock() { }

    /// <summary>Made with what it is about : <c>name</c>.</summary>
    public GetLock(string name)
    {
        Name = name;
    }

    /// <summary>
    /// <para>The name of the lock : any text of up to 256 characters, of your account only. Runs which ask for the
    /// same name share the lock, on every server.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Name { get; set; }

    /// <summary>
    /// The lock frees itself this many seconds after it was taken (or kept longer), even when the code which holds
    /// it never releases it : a crash, a timeout, a server which went away. 60 by default ; fractions allowed, up
    /// to 30 days.
    /// </summary>
    public double? TtlSeconds { get; set; }

    /// <summary>
    /// How long to wait for the lock while others hold it, in seconds : 0 (the default) answers at once. A waiting
    /// call gets the lock as soon as it is released.
    /// </summary>
    public double? WaitSeconds { get; set; }

    /// <summary>
    /// How many times to ask for the lock at most. Without waitSeconds : 1 by default ; with it, as many as the
    /// wait leaves room for.
    /// </summary>
    public long? Tries { get; set; }

    /// <summary>
    /// The pause between two tries, in milliseconds : 100 by default. A release wakes a waiting call at once,
    /// whatever the pause.
    /// </summary>
    public long? RetryDelayMs { get; set; }

    /// <summary>
    /// How many runs may hold the lock at once : 1 by default (one at a time). With 3, three runs work at once and
    /// the fourth waits : a limit of how many call a service together.
    /// </summary>
    public long? MaxHolders { get; set; }

    /// <summary>
    /// The token of a lock you hold : getLock keeps that hold for ttlSeconds more, with the same token, and takes
    /// nothing else. A hold which ended is taken again when the lock is free.
    /// </summary>
    public string? Token { get; set; }

    /// <summary>Throw an error when the lock was not taken, instead of answering acquired false.</summary>
    public bool? ThrowIfNotAcquired { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "name", Name);
        Put(json, "ttlSeconds", TtlSeconds);
        Put(json, "waitSeconds", WaitSeconds);
        Put(json, "tries", Tries);
        Put(json, "retryDelayMs", RetryDelayMs);
        Put(json, "maxHolders", MaxHolders);
        Put(json, "token", Token);
        Put(json, "throwIfNotAcquired", ThrowIfNotAcquired);
    }
}

/// <summary>
/// <para>What <c>verifySignature</c> takes : the secret, what the caller signed, and the signature it sent.</para>
/// <para><c>new VerifySignature("…", "…")</c></para>
/// </summary>
public sealed class VerifySignature : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public VerifySignature() { }

    /// <summary>Made with what it is about : <c>secret</c>, <c>signature</c>.</summary>
    public VerifySignature(string secret, string? signature = null)
    {
        Secret = secret;
        Signature = signature;
    }

    /// <summary>
    /// <para>The secret you share with the caller. An empty one is an error : it would let everybody in.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Secret { get; set; }

    /// <summary>
    /// What the caller signed : the body as it came, often with a time before it. Without it, <c>signature</c> is a
    /// shared key : compared with the secret itself.
    /// </summary>
    public string? Payload { get; set; }

    /// <summary>'utf8' (the default), or 'base64' for a payload like <c>g.req.rawBody</c>.</summary>
    public string? PayloadEncoding { get; set; }

    /// <summary>
    /// <para>The signature as the caller sent it, in hex or in Base64. What stands before it (<c>sha256=</c>) is
    /// left out.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Signature { get; set; }

    /// <summary>The hash of the HMAC : 'sha256' by default.</summary>
    public string? Algorithm { get; set; }

    /// <summary>
    /// When the caller signed it (seconds or milliseconds since 1970, or a date), for a signature which counts for
    /// a while only. Sign it with the payload, else anybody can change it.
    /// </summary>
    public object? Timestamp { get; set; }

    /// <summary>With <c>timestamp</c> : how old a signature may be. 300 by default.</summary>
    public long? ToleranceSeconds { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "secret", Secret);
        Put(json, "payload", Payload);
        Put(json, "payloadEncoding", PayloadEncoding);
        Put(json, "signature", Signature);
        Put(json, "algorithm", Algorithm);
        Put(json, "timestamp", Timestamp);
        Put(json, "toleranceSeconds", ToleranceSeconds);
    }
}

/// <summary>
/// <para>What <c>isValidDataForTable</c> takes : the table, and the data its schema checks.</para>
/// <para><c>new IsValidDataForTable("mongodb", "shop", "products")</c></para>
/// </summary>
public sealed class IsValidDataForTable : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public IsValidDataForTable() { }

    /// <summary>Made with what it is about : <c>instance</c>, <c>database</c>, <c>collection</c>.</summary>
    public IsValidDataForTable(string instance, string? database = null, string? collection = null)
    {
        Instance = instance;
        Database = database;
        Collection = collection;
    }

    /// <summary>
    /// <para>Instance name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Instance { get; set; }

    /// <summary>Database name.</summary>
    public string? Database { get; set; }

    /// <summary>Table or collection name. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection { get; set; }

    /// <summary>Same as collection.</summary>
    public string? Table { get; set; }

    /// <summary>
    /// <para>If true, it will not throw cycle error.</para>
    /// <para>true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.</para>
    /// <para>false = Default in Events &amp; pre hooks &amp; post hooks.</para>
    /// <para>If utility class is called from default true category like custom API, it is true, otherwise
    /// false.</para>
    /// </summary>
    public bool? NoCycle { get; set; }

    /// <summary>Default: true, If true, it will skip pre hook &amp; post hook running.</summary>
    public bool? SkipHookRunning { get; set; }

    /// <summary>
    /// <para>One object, or an array of objects : then one error list per object.</para>
    /// <para>Required.</para>
    /// </summary>
    public object? Data { get; set; }

    /// <summary>
    /// 'SAVE' (default) : the required fields must be there. 'UPDATE' : only the fields present are checked.
    /// </summary>
    public string? SendingTo { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "instance", Instance);
        Put(json, "database", Database);
        Put(json, "collection", Collection);
        Put(json, "table", Table);
        Put(json, "noCycle", NoCycle);
        Put(json, "skipHookRunning", SkipHookRunning);
        Put(json, "data", Data);
        Put(json, "sendingTo", SendingTo);
    }
}

/// <summary>
/// <para>What <c>isValidDataForCustomAPI</c> takes : the custom API, and the data its schema checks.</para>
/// <para><c>new IsValidDataForCustomAPI("orders")</c></para>
/// </summary>
public sealed class IsValidDataForCustomAPI : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public IsValidDataForCustomAPI() { }

    /// <summary>Made with what it is about : <c>name</c>.</summary>
    public IsValidDataForCustomAPI(string name)
    {
        Name = name;
    }

    /// <summary>
    /// <para>Name of the custom API.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Name { get; set; }

    /// <summary>
    /// <para>The data to check.</para>
    /// <para>Required.</para>
    /// </summary>
    public object? Data { get; set; }

    /// <summary>
    /// <para>'BODY' : against the schema of the body of the API. 'QUERY_PARAMS' : against the schema of its query
    /// params.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Type { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "name", Name);
        Put(json, "data", Data);
        Put(json, "type", Type);
    }
}

/// <summary>
/// <para>What <c>isValidConnectionString</c> takes : the connection string to try, and the kind of its
/// database.</para>
/// <para><c>new IsValidConnectionString("mongodb://localhost:27017", "MONGO_DB")</c></para>
/// </summary>
public sealed class IsValidConnectionString : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public IsValidConnectionString() { }

    /// <summary>Made with what it is about : <c>connectionString</c>, <c>instanceType</c>.</summary>
    public IsValidConnectionString(string connectionString, string? instanceType = null)
    {
        ConnectionString = connectionString;
        InstanceType = instanceType;
    }

    /// <summary>
    /// <para>The connection string to try.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? ConnectionString { get; set; }

    /// <summary>
    /// <para>The kind of its database : 'MONGO_DB', 'MYSQL_DB', 'MARIA_DB' or 'POSTGRE_SQL_DB'.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? InstanceType { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "connectionString", ConnectionString);
        Put(json, "instanceType", InstanceType);
    }
}

/// <summary>
/// <para>One key <c>setKeys</c> writes.</para>
/// <para><c>new SetKey("captcha:42", "4821")</c></para>
/// </summary>
public sealed class SetKey : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public SetKey() { }

    /// <summary>Made with what it is about : <c>key</c>, <c>value</c>.</summary>
    public SetKey(string key, string? value = null)
    {
        Key = key;
        Value = value;
    }

    /// <summary>
    /// <para>The key.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Key { get; set; }

    /// <summary>Its value, a text.</summary>
    public string? Value { get; set; }

    /// <summary>The seconds before the key expires.</summary>
    public long? Ttl { get; set; }

    /// <summary>true : the key is written only when it does not exist yet. Together with a ttl.</summary>
    public bool? NX { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "key", Key);
        Put(json, "value", Value);
        Put(json, "ttl", Ttl);
        Put(json, "NX", NX);
    }
}

/// <summary>
/// <para>What <c>resetCacheDB</c> takes : the table, the database or the instance whose cached answers are
/// removed.</para>
/// <para><c>new ResetCacheDB("mongodb", "shop", "products")</c></para>
/// </summary>
public sealed class ResetCacheDB : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public ResetCacheDB() { }

    /// <summary>Made with what it is about : <c>instance</c>, <c>database</c>, <c>collection</c>.</summary>
    public ResetCacheDB(string instance, string? database = null, string? collection = null)
    {
        Instance = instance;
        Database = database;
        Collection = collection;
    }

    /// <summary>
    /// <para>Instance name.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Instance { get; set; }

    /// <summary>Database name.</summary>
    public string? Database { get; set; }

    /// <summary>Table or collection name. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection { get; set; }

    /// <summary>Same as collection.</summary>
    public string? Table { get; set; }

    /// <summary>
    /// <para>If true, it will not throw cycle error.</para>
    /// <para>true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.</para>
    /// <para>false = Default in Events &amp; pre hooks &amp; post hooks.</para>
    /// <para>If utility class is called from default true category like custom API, it is true, otherwise
    /// false.</para>
    /// </summary>
    public bool? NoCycle { get; set; }

    /// <summary>Default: true, If true, it will skip pre hook &amp; post hook running.</summary>
    public bool? SkipHookRunning { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "instance", Instance);
        Put(json, "database", Database);
        Put(json, "collection", Collection);
        Put(json, "table", Table);
        Put(json, "noCycle", NoCycle);
        Put(json, "skipHookRunning", SkipHookRunning);
    }
}

/// <summary>
/// <para>What <c>runCustomApi</c> takes : the custom API, and the request it is run with.</para>
/// <para><c>new RunCustomApi("orders")</c></para>
/// </summary>
public sealed class RunCustomApi : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public RunCustomApi() { }

    /// <summary>Made with what it is about : <c>name</c>.</summary>
    public RunCustomApi(string name)
    {
        Name = name;
    }

    /// <summary>
    /// <para>Name of the custom API.</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Name { get; set; }

    /// <summary>
    /// Version of the API to run (<c>version</c> or <c>name</c> of the version). Default : the code the API serves
    /// now.
    /// </summary>
    public string? Version { get; set; }

    /// <summary>The body of the request the API is run with.</summary>
    public object? Body { get; set; }

    /// <summary>Its query parameters.</summary>
    public object? Query { get; set; }

    /// <summary>Path parameters of the API.</summary>
    public object? Params { get; set; }

    /// <summary>Its headers.</summary>
    public object? Headers { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "name", Name);
        Put(json, "version", Version);
        Put(json, "body", Body);
        Put(json, "query", Query);
        Put(json, "params", Params);
        Put(json, "headers", Headers);
    }
}

/// <summary>
/// <para>A mock written in the code of a test case, next to the small test (<c>mocks: [...]</c>) or added while it
/// runs (<c>g.sys.test.mock(...)</c>). It answers a <c>g.sys</c> call instead of the real API.</para>
/// <para><c>new Mock("db.getAll")</c></para>
/// </summary>
public sealed partial class Mock : Params
{
    /// <summary>Nothing is set yet : each key is a property of its name.</summary>
    public Mock() { }

    /// <summary>Made with what it is about : <c>method</c>.</summary>
    public Mock(string method)
    {
        Method = method;
    }

    /// <summary>
    /// <para>The mocked call : the id of the API (<c>SCHEMA_GET_ALL</c>) or its name in code
    /// (<c>g.sys.db.getAll</c>, <c>db.getAll</c>).</para>
    /// <para>Required.</para>
    /// </summary>
    public string? Method { get; set; }

    /// <summary>
    /// When the mock applies : one entry per argument of the call, in order. An object matches an argument which
    /// has (at least) the same keys with the same values, at any depth, a string, a number or a boolean must be
    /// equal, a function is called with the argument and must return true. No <c>when</c> : the mock answers every
    /// call of the method.
    /// </summary>
    public object? When { get; set; }

    /// <summary>
    /// The answer : a value, or a function called with the arguments of the call : what it returns is the answer,
    /// what it throws the failure of the call.
    /// </summary>
    public object? Return { get; set; }

    /// <summary>
    /// The call fails with these errors instead, as the API would fail : a text (the message), an error <c>{
    /// message, code }</c>, a list of errors, or <c>true</c>. An error without a <c>code</c> has 500.
    /// </summary>
    public object? Error { get; set; }

    /// <summary>
    /// The mock answers this many calls, then the next mock (or the real API) answers. No <c>times</c> : every
    /// call.
    /// </summary>
    public long? Times { get; set; }

    /// <inheritdoc/>
    protected internal override void Write(JsonObject json)
    {
        Put(json, "method", Method);
        Put(json, "when", When);
        Put(json, "return", Return);
        Put(json, "error", Error);
        Put(json, "times", Times);
    }
}

// ───────────────────────────────────────── what the calls answer ─────────────────────────────────────────

/// <summary>The whole answer of a call : whether it succeeded, its data or its errors, its status code.</summary>
public sealed class ApiResponse<T> : JsonView
{
    private readonly Func<JsonNode?, T> data;

    internal ApiResponse(JsonNode? answered, Func<JsonNode?, T> data) : base(Am.Json.Object(answered)) => this.data = data;

    /// <summary>What the API answers.</summary>
    public T Data => data(this["data"]);

    /// <summary>With getTotalCount : the rows the filter matches, before skip and limit.</summary>
    public long TotalCount => Whole("totalCount");

    /// <summary>The answer encrypted, when the request asks for it (<c>x-am-get-encrypted-data</c>).</summary>
    public string? EncryptedData => Text("encryptedData");

    /// <summary>The errors of the call : it failed.</summary>
    public List<ResponseError> Errors => Am.Json.List(this["errors"], ResponseError.Of);

    /// <summary>The lines the code of the API logged.</summary>
    public List<JsonNode?> Logs => Am.Json.Values(this["logs"]);

    /// <summary>How the call ran : the time it took, who ran its code.</summary>
    public JsonObject Meta => Object("meta");

    /// <summary>The stack traces of the errors, where the API gives them.</summary>
    public List<JsonNode?> StackTraceErrors => Am.Json.Values(this["stackTraceErrors"]);

    /// <summary>The HTTP status code of the answer.</summary>
    public long StatusCode => Whole("statusCode");

    /// <summary>Whether the call succeeded.</summary>
    public bool Success => Flag("success");

    /// <summary>The warnings of the call : it succeeded, and has something to say.</summary>
    public List<ResponseError> Warnings => Am.Json.List(this["warnings"], ResponseError.Of);
}

/// <summary>Error or warning details returned in API responses.</summary>
public sealed class ResponseError : JsonView
{
    /// <summary>The object of JSON it reads.</summary>
    public ResponseError(JsonObject json) : base(json) { }

    internal static ResponseError Of(JsonNode? answered) => new(Am.Json.Object(answered));

    /// <summary>Error type classification.</summary>
    public string? Type => Text("type");

    /// <summary>Field name where the error occurred.</summary>
    public string? Field => Text("field");

    /// <summary>Human-readable error message.</summary>
    public string? Message => Text("message");

    /// <summary>Suggested action to resolve the error or issue.</summary>
    public string? Action => Text("action");

    /// <summary>The actual value that caused the error.</summary>
    public JsonNode? Value => this["value"];

    /// <summary>HTTP status code associated with this error.</summary>
    public long Code => Whole("code");

    /// <summary>System-generated technical error message.</summary>
    public string? SystemMessage => Text("systemMessage");

    /// <summary>Array index where error occurred (for batch operations).</summary>
    public long DataIndex => Whole("dataIndex");

    /// <summary>Stack trace information (may be present for debugging).</summary>
    public JsonNode? Stack => this["stack"];

    /// <summary>Sequence of API calls leading to this error.</summary>
    public List<string> ApiCallSequence => Am.Json.Texts(this["apiCallSequence"]);
}

/// <summary>What <c>updateMany</c> answers.</summary>
public sealed class UpdateManyResult : JsonView
{
    /// <summary>The object of JSON it reads.</summary>
    public UpdateManyResult(JsonObject json) : base(json) { }

    internal static UpdateManyResult Of(JsonNode? answered) => new(Am.Json.Object(answered));

    /// <summary>When actual update operation happens, it has value greater than 0</summary>
    public long UpdatedRowsCount => Whole("updatedRowsCount");

    /// <summary>
    /// With <c>returnData: true</c> : the rows <c>find</c> matched, as they are after the update.
    /// </summary>
    public List<JsonObject> UpdatedRows => Am.Json.Rows(this["updatedRows"]);
}

/// <summary>
/// What <c>removeByQuery</c> answers : how many rows were removed, and with <c>returnData</c> the rows themselves.
/// </summary>
public sealed class RemoveByQueryResult : JsonView
{
    /// <summary>The object of JSON it reads.</summary>
    public RemoveByQueryResult(JsonObject json) : base(json) { }

    internal static RemoveByQueryResult Of(JsonNode? answered) => new(Am.Json.Object(answered));

    /// <summary>With <c>returnData: true</c> : the removed rows, as they were.</summary>
    public List<JsonObject> DeletedRows => Am.Json.Rows(this["deletedRows"]);

    /// <summary>How many rows were removed.</summary>
    public long DeletedRowsCount => Whole("deletedRowsCount");

    /// <summary>With <c>returnData: true</c> : their primary keys.</summary>
    public List<JsonNode?> Ids => Am.Json.Values(this["ids"]);
}

/// <summary>What <c>callExternalApi</c> answers : the answer of the API it called.</summary>
public sealed class ExternalApiResponse : JsonView
{
    /// <summary>The object of JSON it reads.</summary>
    public ExternalApiResponse(JsonObject json) : base(json) { }

    internal static ExternalApiResponse Of(JsonNode? answered) => new(Am.Json.Object(answered));

    /// <summary>The HTTP status code the API answered with.</summary>
    public long StatusCode => Whole("statusCode");

    /// <summary>The headers of its answer.</summary>
    public JsonObject Headers => Object("headers");

    /// <summary>
    /// The body of its answer, parsed when it is JSON. With <c>responseType</c> : its text, its Base64, or its
    /// bytes. <c>null</c> for a <c>download</c> which was saved.
    /// </summary>
    public JsonNode? Body => this["body"];

    /// <summary>Whether the status says that the request went well : 200 to 299.</summary>
    public bool Ok => Flag("ok");

    /// <summary>
    /// The URL the answer came from, when redirects are followed (<c>followRedirects</c>, <c>download</c>).
    /// </summary>
    public string? Url => Text("url");

    /// <summary>Whether a redirect was followed on the way to the answer, when redirects are followed.</summary>
    public bool Redirected => Flag("redirected");

    /// <summary>How many times the request was sent, when <c>retry</c> is asked for.</summary>
    public long Attempts => Whole("attempts");

    /// <summary>The file the body of the answer was saved as (<c>download</c>).</summary>
    public JsonObject File => Object("file");

    /// <summary>
    /// Why the call failed, for a call which may fail (<c>allowFailure</c>) : its <c>message</c>, and its
    /// <c>code</c> when it has one.
    /// </summary>
    public ResponseError Error => ResponseError.Of(this["error"]);
}

/// <summary>Response structure for token generation API calls.</summary>
public sealed class TokenResponse : JsonView
{
    /// <summary>The object of JSON it reads.</summary>
    public TokenResponse(JsonObject json) : base(json) { }

    internal static TokenResponse Of(JsonNode? answered) => new(Am.Json.Object(answered));

    /// <summary>JWT authentication token.</summary>
    public string? Token => Text("token");

    /// <summary>Refresh token for obtaining new access tokens.</summary>
    public string? RefreshToken => Text("refresh_token");

    /// <summary>Token expiration time.</summary>
    public long ExpiresIn => Whole("expires_in");
}

/// <summary>A column of getTableMeta.</summary>
public sealed class TableMetaField : JsonView
{
    /// <summary>The object of JSON it reads.</summary>
    public TableMetaField(JsonObject json) : base(json) { }

    internal static TableMetaField Of(JsonNode? answered) => new(Am.Json.Object(answered));

    /// <summary>The column.</summary>
    public string? Name => Text("name");

    /// <summary>Its path : 'address.city' for a nested MongoDB field.</summary>
    public string? Path => Text("path");

    /// <summary>Its type ('Number', 'String'...), or the types seen in the sample on MongoDB.</summary>
    public JsonNode? Type => this["type"];

    /// <summary>MongoDB : in how many of the sampled documents the field is.</summary>
    public long Count => Whole("count");

    /// <summary>Whether a value appears twice in the sample.</summary>
    public bool HasDuplicates => Flag("has_duplicates");
}

/// <summary>What happened to one index of a createIndexes or dropIndexes call.</summary>
public sealed class IndexOperationResult : JsonView
{
    /// <summary>The object of JSON it reads.</summary>
    public IndexOperationResult(JsonObject json) : base(json) { }

    internal static IndexOperationResult Of(JsonNode? answered) => new(Am.Json.Object(answered));

    /// <summary>Instance name.</summary>
    public string? Instance => Text("instance");

    /// <summary>Database name.</summary>
    public string? Database => Text("database");

    /// <summary>Table or collection name. On PostgreSQL with its schema : "public.orders".</summary>
    public string? Collection => Text("collection");

    /// <summary>Name of the index.</summary>
    public string? Name => Text("name");

    /// <summary>The columns of the index.</summary>
    public List<string> Fields => Am.Json.Texts(this["fields"]);

    /// <summary>CREATED, EXISTS, DROPPED, NOT_FOUND, SKIPPED or FAILED.</summary>
    public string? Status => Text("status");

    /// <summary>
    /// The reason of a SKIPPED, the error of a FAILED, the name of the existing index of an EXISTS.
    /// </summary>
    public string? Message => Text("message");
}

/// <summary>An index of a table or collection, the same shape on every database.</summary>
public sealed class IndexInfo : JsonView
{
    /// <summary>The object of JSON it reads.</summary>
    public IndexInfo(JsonObject json) : base(json) { }

    internal static IndexInfo Of(JsonNode? answered) => new(Am.Json.Object(answered));

    /// <summary>Name of the index.</summary>
    public string? Name => Text("name");

    /// <summary>
    /// field -&gt; 1 (ascending), -1 (descending), or the kind of key on MongoDB ("hashed", "text").
    /// </summary>
    public JsonObject Key => Object("key");

    /// <summary>Whether no two rows may hold the same values in its columns.</summary>
    public bool Unique => Flag("unique");

    /// <summary>PostgreSQL : btree, hash, gin...</summary>
    public string? Method => Text("method");
}

/// <summary>What became of a recorded change on this server.</summary>
public sealed class RecordedChangeResult : JsonView
{
    /// <summary>The object of JSON it reads.</summary>
    public RecordedChangeResult(JsonObject json) : base(json) { }

    internal static RecordedChangeResult Of(JsonNode? answered) => new(Am.Json.Object(answered));

    /// <summary>The id of the change.</summary>
    public string? Id => Text("id");

    /// <summary>CREATE_TABLE, ALTER_TABLE...</summary>
    public string? Operation => Text("operation");

    /// <summary>What it does, in words.</summary>
    public string? Summary => Text("summary");

    /// <summary>Instance name.</summary>
    public string? Instance => Text("instance");

    /// <summary>Database name.</summary>
    public string? Database => Text("database");

    /// <summary>Same as collection.</summary>
    public string? Table => Text("table");

    /// <summary>
    /// APPLIED (made by this run : new here, or made again because what it made was not there), ALREADY_APPLIED
    /// (nothing to do : there already), FAILED (see <c>message</c>), NOT_RUN (one before it failed) or PENDING (a
    /// dry run).
    /// </summary>
    public string? Status => Text("status");

    /// <summary>How many of its statements ran.</summary>
    public long Statements => Whole("statements");

    /// <summary>How long it took.</summary>
    public double ExecutionTimeMS => Number("executionTimeMS");

    /// <summary>What failed ; what was made again, or found there already.</summary>
    public string? Message => Text("message");
}

/// <summary>What <c>getLock</c> answers : whether the code holds the lock, and the token which says so.</summary>
public sealed class Lock : JsonView
{
    /// <summary>The object of JSON it reads.</summary>
    public Lock(JsonObject json) : base(json) { }

    internal static Lock Of(JsonNode? answered) => new(Am.Json.Object(answered));

    /// <summary>Whether your code holds the lock now.</summary>
    public bool Acquired => Flag("acquired");

    /// <summary>The name of the lock.</summary>
    public string? Name => Text("name");

    /// <summary>
    /// What says that your code holds the lock : give it to releaseLock, or to getLock to keep the lock longer.
    /// Empty when the lock was not taken.
    /// </summary>
    public string? Token => Text("token");

    /// <summary>
    /// When the hold ends, in milliseconds since 1970. When the lock was not taken : when the first hold of the
    /// others ends.
    /// </summary>
    public long ExpiresAt => Whole("expiresAt");

    /// <summary>How long the lock is held, in seconds.</summary>
    public double TtlSeconds => Number("ttlSeconds");

    /// <summary>How many hold the lock now, your code among them when it took it.</summary>
    public long Holders => Whole("holders");

    /// <summary>How many may hold it at once.</summary>
    public long MaxHolders => Whole("maxHolders");

    /// <summary>How many times it was asked for.</summary>
    public long Tries => Whole("tries");

    /// <summary>How long the call waited for it, in milliseconds.</summary>
    public long WaitedMs => Whole("waitedMs");
}

/// <summary>What <c>emitEvent</c> answers : the event, with what each of its listeners returned.</summary>
public sealed class EmittedEvent : JsonView
{
    /// <summary>The object of JSON it reads.</summary>
    public EmittedEvent(JsonObject json) : base(json) { }

    internal static EmittedEvent Of(JsonNode? answered) => new(Am.Json.Object(answered));

    /// <summary>Name of the event.</summary>
    public string? Name => Text("name");

    /// <summary>What the event carries : the <c>g.req.eventData</c> of its listeners.</summary>
    public JsonNode? EventData => this["eventData"];

    /// <summary>The listeners which were asked for. Every listener of the event ran when it is missing.</summary>
    public List<string> ExecuteListeners => Am.Json.Texts(this["executeListeners"]);

    /// <summary>What each listener returned.</summary>
    public List<JsonObject> OutputArr => Am.Json.Rows(this["outputArr"]);

    /// <summary>The events this one was emitted from : an event does not start itself again.</summary>
    public JsonObject ExecutedEvents => Object("executedEvents");
}

/// <summary>What a check answers : whether it passed, and why it did not.</summary>
public sealed class Checked : JsonView
{
    /// <summary>The object of JSON it reads.</summary>
    public Checked(JsonObject json) : base(json) { }

    internal static Checked Of(JsonNode? answered) => new(Am.Json.Object(answered));

    /// <summary>Whether the check passed.</summary>
    public bool Success => Flag("success");

    /// <summary>The same, as the data of the answer.</summary>
    public bool Data => Flag("data");

    /// <summary>Why it did not pass.</summary>
    public JsonNode? Error => this["error"];
}

/// <summary>The whole answer of a custom API a test runs.</summary>
public sealed class RunCustomApiResponse : JsonView
{
    /// <summary>The object of JSON it reads.</summary>
    public RunCustomApiResponse(JsonObject json) : base(json) { }

    internal static RunCustomApiResponse Of(JsonNode? answered) => new(Am.Json.Object(answered));

    /// <summary>What the API returned.</summary>
    public JsonNode? Data => this["data"];

    /// <summary>The status code its code set.</summary>
    public long StatusCode => Whole("statusCode");

    /// <summary>The headers its code set.</summary>
    public JsonObject Headers => Object("headers");

    /// <summary>The lines its code logged.</summary>
    public List<string> Logs => Am.Json.Texts(this["logs"]);

    /// <summary>The warnings its code added.</summary>
    public List<JsonNode?> Warnings => Am.Json.Values(this["warnings"]);

    /// <summary>What its code left in <c>g.res.shared</c>.</summary>
    public JsonNode? Shared => this["shared"];
}

/// <summary>One call a mock answered, see <c>g.sys.test.calls()</c>.</summary>
public sealed class MockCall : JsonView
{
    /// <summary>The object of JSON it reads.</summary>
    public MockCall(JsonObject json) : base(json) { }

    internal static MockCall Of(JsonNode? answered) => new(Am.Json.Object(answered));

    /// <summary>Id of the API, e.g. <c>SCHEMA_GET_ALL</c>.</summary>
    public string? Method => Text("method");

    /// <summary>Its name in code, e.g. <c>g.sys.db.getAll</c>.</summary>
    public string? Name => Text("name");

    /// <summary>The arguments of the call.</summary>
    public List<JsonNode?> Args => Am.Json.Values(this["args"]);
}

// ───────────────────────────────────────── the request and the answer ─────────────────────────────────────────

/// <summary>Request context object containing all incoming request data.</summary>
public sealed class Request : JsonView
{
    /// <summary>The object of JSON it reads.</summary>
    public Request(JsonObject json) : base(json) { }

    internal static Request Of(JsonNode? answered) => new(Am.Json.Object(answered));

    /// <summary>
    /// The request headers, names in lower case. A pre hook can change them for the rest of the call.
    /// </summary>
    public JsonObject Headers
    {
        get => Object("headers");
        set => Set("headers", value);
    }

    /// <summary>The path parameters : instanceName, database, collection, id, primaryKey...</summary>
    public JsonObject Params
    {
        get => Object("params");
        set => Set("params", value);
    }

    /// <summary>
    /// The query parameters as an object. For the APIs of a table they are parsed already (find, select, sort,
    /// skip, limit, deep...), and a pre hook can change them : that is how row level security is done.
    /// </summary>
    public JsonObject Query
    {
        get => Object("query");
        set => Set("query", value);
    }

    /// <summary>The request body. A pre hook can change it.</summary>
    public JsonObject Body
    {
        get => Object("body");
        set => Set("body", value);
    }

    /// <summary>The data of the event, in an event listener.</summary>
    public JsonNode? EventData
    {
        get => this["eventData"];
        set => Set("eventData", value);
    }

    /// <summary>
    /// The opened tokens of the call : the API user, the person of a DB token generator, Google, AWS, Azure...
    /// </summary>
    public JsonObject Auth
    {
        get => Object("auth");
        set => Set("auth", value);
    }

    /// <summary>Which API runs : its url, category, method, id and name.</summary>
    public JsonObject ReqInfo
    {
        get => Object("reqInfo");
        set => Set("reqInfo", value);
    }

    /// <summary>
    /// In a scheduler : this run among the runs of the same moment. A scheduler which runs on every server (or in
    /// every runner) starts several runs at once : <c>worker</c> and <c>workers</c> give each its share of the
    /// work. Not there in other code.
    /// </summary>
    public JsonObject Scheduler
    {
        get => Object("scheduler");
        set => Set("scheduler", value);
    }

    /// <summary>
    /// Indicates whether the request originates from an actual end user. Will be <c>true</c> for direct user
    /// requests, <c>false</c> for internal code execution (e.g., custom API calls, AM UI operations).
    /// </summary>
    public bool IsApiRequestFromUser
    {
        get => Flag("isApiRequestFromUser");
        set => Set("isApiRequestFromUser", value);
    }

    /// <summary>
    /// The body as it came, in Base64 : only for a custom API whose settings say <c>keepRawBody: true</c>.
    /// </summary>
    public string? RawBody
    {
        get => Text("rawBody");
        set => Set("rawBody", value);
    }
}

/// <summary>Response context object for configuring API response data.</summary>
public sealed class Response : JsonView
{
    /// <summary>The object of JSON it reads.</summary>
    public Response(JsonObject json) : base(json) { }

    internal static Response Of(JsonNode? answered) => new(Am.Json.Object(answered));

    /// <summary>
    /// <para>HTTP status code of the response, <c>201</c> or any other code (409...). Set by your code, it wins
    /// over the one of the API.</para>
    /// <para>Example : 200, 401, 500</para>
    /// </summary>
    public long StatusCode
    {
        get => Whole("statusCode");
        set => Set("statusCode", value);
    }

    /// <summary>
    /// <para>Content-Type of the response : <c>text/html</c>, or any other type ('text/csv'...) for a text
    /// output.</para>
    /// <para>Default : 'application/json'</para>
    /// </summary>
    public string? ContentType
    {
        get => Text("contentType");
        set => Set("contentType", value);
    }

    /// <summary>
    /// Response data that will be sent to the client. This is the main payload of the API response.
    /// </summary>
    public JsonNode? Output
    {
        get => this["output"];
        set => Set("output", value);
    }

    /// <summary>
    /// An object which travels with this request : what a pre hook puts in it, the API and the post hooks read.
    /// </summary>
    public JsonObject Shared
    {
        get => Object("shared");
        set => Set("shared", value);
    }

    /// <summary>
    /// Array of error objects to be returned to the client. Populated when validation or processing errors occur.
    /// </summary>
    public List<ResponseError> Errors => Am.Json.List(this["errors"], ResponseError.Of);

    /// <summary>
    /// Array of warning objects to be returned to the client. Populated for non-critical issues that don't prevent
    /// operation completion.
    /// </summary>
    public List<ResponseError> Warnings => Am.Json.List(this["warnings"], ResponseError.Of);

    /// <summary>Custom HTTP headers to include in the response.</summary>
    public JsonObject Headers
    {
        get => Object("headers");
        set => Set("headers", value);
    }
}

// ───────────────────────────────────────── the calls ─────────────────────────────────────────

/// <summary>
/// g.Sys.Db : The schema APIs of your tables : getAll, getById, query, saveSingleOrMultiple, masterSave,
/// updateById, updateMany, replaceById, removeById, removeByQuery, aggregate, count, distinct... <c>db.gen</c> :
/// the same without schema.
/// </summary>
public sealed class Db
{
    private readonly Run run;

    /// <summary>
    /// The same calls on the generated APIs : getAllGen, queryGen... without schema, <c>find</c> compares the
    /// values as you send them.
    /// </summary>
    public Gen Gen { get; }

    /// <summary>
    /// The same calls, each with its whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>,
    /// <c>TotalCount</c>… The errors of the API are in the answer, they are not thrown.
    /// </summary>
    public DbFull Full { get; }

    internal Db(Run run)
    {
        this.run = run;
        Gen = new Gen(run);
        Full = new DbFull(run);
    }

    /// <summary>
    /// Rows of a table : the get all schema API. With find, sort, skip, limit, select, deep, getTotalCount.
    /// </summary>
    public async Task<List<JsonObject>> GetAll(GetAll query) => Json.Rows(await run.Call("db.getAll", query));

    /// <summary>
    /// <para>Rows of a table : the get all schema API. With find, sort, skip, limit, select, deep,
    /// getTotalCount.</para>
    /// <para>Each row is read as a <c>T</c> : a class or a record of the code, whose properties are the columns
    /// (their names, whatever their capitals).</para>
    /// </summary>
    public async Task<List<T>> GetAll<T>(GetAll query) => Json.RowsAs<T>(await run.Call("db.getAll", query));

    /// <summary>
    /// Rows of a table one by one, without holding them all in memory : <c>each</c> gets each row as it is read.
    /// Ends when every row was given ; the errors of the API are its errors.
    /// </summary>
    public Task GetAllByStream(GetAll query, Func<JsonObject, Task> each) => run.Stream("db.getAllByStream", query, each);

    /// <summary>
    /// Rows of a table one by one, without holding them all in memory : <c>each</c> gets each row as it is read.
    /// Ends when every row was given ; the errors of the API are its errors.
    /// </summary>
    public Task GetAllByStream(GetAll query, Action<JsonObject> each) => run.Stream("db.getAllByStream", query, row => { each(row); return Task.CompletedTask; });

    /// <summary>
    /// One row by its primary key, or by the column named in <c>primaryKey</c>. <c>null</c> when there is none.
    /// </summary>
    public async Task<JsonObject?> GetById(GetById query) => Json.Row(await run.Call("db.getById", query));

    /// <summary>
    /// <para>One row by its primary key, or by the column named in <c>primaryKey</c>. <c>null</c> when there is
    /// none.</para>
    /// <para>Each row is read as a <c>T</c> : a class or a record of the code, whose properties are the columns
    /// (their names, whatever their capitals).</para>
    /// </summary>
    public async Task<T?> GetById<T>(GetById query) => Json.RowAs<T>(await run.Call("db.getById", query));

    /// <summary>
    /// Inserts one row (an object in <c>saveData</c>) or several (an array). The schema checks, converts and
    /// completes the values first (ids, defaults, encryption...) ; an error refuses the whole call. Returns the
    /// saved row, or the saved rows for an array. With <c>returnData: false</c> it returns <c>{ savedRowsCount
    /// }</c> only, and does not read the rows back.
    /// </summary>
    public async Task<Saved> SaveSingleOrMultiple(Save query) => Saved.Of(await run.Call("db.saveSingleOrMultiple", query));

    /// <summary>
    /// Saves a tree of related rows in one call : each object is inserted, or updated when it has its primary key ;
    /// nested objects go to their own tables (the relations of the schema) and arrays fill one-to-many relations. A
    /// failure reverts everything. Returns the saved row, or rows for an array, with the ids of the nested rows.
    /// With <c>returnData: false</c> it returns <c>{ savedRowsCount }</c> only.
    /// </summary>
    public async Task<Saved> MasterSave(Save query) => Saved.Of(await run.Call("db.masterSave", query));

    /// <summary>
    /// MongoDB : changes array fields of every row <c>find</c> matches, one operation after the other : push,
    /// addToSet, pull, pullAll, pop, set. Returns one entry per operation : the rows <c>find</c> matches, with
    /// <c>_id</c> and the changed field.
    /// </summary>
    public async Task<List<List<JsonObject>>> ArrayOperations(ArrayOperations query) => Json.List(await run.Call("db.arrayOperations", query), Json.Rows);

    /// <summary>
    /// Updates the row with this <c>id</c> : only the columns of <c>updateData</c> change. Returns the row after
    /// the change (<c>returnDocument: 'before'</c> : as it was), <c>null</c> when there is no such row
    /// (<c>throwErrorIfRecordNotFound</c> : a 404).
    /// </summary>
    public async Task<JsonObject?> UpdateById(UpdateById query) => Json.Row(await run.Call("db.updateById", query));

    /// <summary>
    /// <para>Updates the row with this <c>id</c> : only the columns of <c>updateData</c> change. Returns the row
    /// after the change (<c>returnDocument: 'before'</c> : as it was), <c>null</c> when there is no such row
    /// (<c>throwErrorIfRecordNotFound</c> : a 404).</para>
    /// <para>Each row is read as a <c>T</c> : a class or a record of the code, whose properties are the columns
    /// (their names, whatever their capitals).</para>
    /// </summary>
    public async Task<T?> UpdateById<T>(UpdateById query) => Json.RowAs<T>(await run.Call("db.updateById", query));

    /// <summary>
    /// Updates the columns of <c>updateData</c> in every row <c>find</c> matches. Returns <c>{ updatedRowsCount
    /// }</c>, the rows the database really changed. With <c>returnData: true</c> it returns <c>updatedRows</c> too
    /// : the rows <c>find</c> matched, as they are after the update.
    /// </summary>
    public async Task<UpdateManyResult> UpdateMany(UpdateMany query) => UpdateManyResult.Of(await run.Call("db.updateMany", query));

    /// <summary>
    /// Replaces the whole row with this <c>id</c> by <c>updateData</c>. Returns the new row, <c>null</c> when there
    /// is no such row.
    /// </summary>
    public async Task<JsonObject?> ReplaceById(UpdateById query) => Json.Row(await run.Call("db.replaceById", query));

    /// <summary>
    /// <para>Replaces the whole row with this <c>id</c> by <c>updateData</c>. Returns the new row, <c>null</c> when
    /// there is no such row.</para>
    /// <para>Each row is read as a <c>T</c> : a class or a record of the code, whose properties are the columns
    /// (their names, whatever their capitals).</para>
    /// </summary>
    public async Task<T?> ReplaceById<T>(UpdateById query) => Json.RowAs<T>(await run.Call("db.replaceById", query));

    /// <summary>
    /// Removes the row with this <c>id</c>. Returns the removed row, <c>null</c> when there was none.
    /// </summary>
    public async Task<JsonObject?> RemoveById(RemoveById query) => Json.Row(await run.Call("db.removeById", query));

    /// <summary>
    /// <para>Removes the row with this <c>id</c>. Returns the removed row, <c>null</c> when there was none.</para>
    /// <para>Each row is read as a <c>T</c> : a class or a record of the code, whose properties are the columns
    /// (their names, whatever their capitals).</para>
    /// </summary>
    public async Task<T?> RemoveById<T>(RemoveById query) => Json.RowAs<T>(await run.Call("db.removeById", query));

    /// <summary>
    /// Removes every row <c>find</c> matches. Without <c>find</c>, or with <c>{}</c>, every row of the table goes.
    /// Returns <c>{ deletedRowsCount }</c>. With <c>returnData: true</c> it returns <c>{ deletedRows,
    /// deletedRowsCount, ids }</c> : the rows are read before they go, as they were.
    /// </summary>
    public async Task<RemoveByQueryResult> RemoveByQuery(RemoveByQuery query) => RemoveByQueryResult.Of(await run.Call("db.removeByQuery", query));

    /// <summary>
    /// Rows matching <c>find</c> : the query schema API, with sort, skip, limit, select, deep, groupBy (SQL),
    /// getTotalCount. <c>find</c> takes the MongoDB operators on every database, and dotted keys reach columns of
    /// related tables.
    /// </summary>
    public async Task<List<JsonObject>> Query(Query query) => Json.Rows(await run.Call("db.query", query));

    /// <summary>
    /// <para>Rows matching <c>find</c> : the query schema API, with sort, skip, limit, select, deep, groupBy (SQL),
    /// getTotalCount. <c>find</c> takes the MongoDB operators on every database, and dotted keys reach columns of
    /// related tables.</para>
    /// <para>Each row is read as a <c>T</c> : a class or a record of the code, whose properties are the columns
    /// (their names, whatever their capitals).</para>
    /// </summary>
    public async Task<List<T>> Query<T>(Query query) => Json.RowsAs<T>(await run.Call("db.query", query));

    /// <summary>
    /// Like query, the rows given one by one to <c>each</c>, without holding them all in memory. Ends when every
    /// row was given ; the errors of the API are its errors.
    /// </summary>
    public Task QueryByStream(Query query, Func<JsonObject, Task> each) => run.Stream("db.queryByStream", query, each);

    /// <summary>
    /// Like query, the rows given one by one to <c>each</c>, without holding them all in memory. Ends when every
    /// row was given ; the errors of the API are its errors.
    /// </summary>
    public Task QueryByStream(Query query, Action<JsonObject> each) => run.Stream("db.queryByStream", query, row => { each(row); return Task.CompletedTask; });

    /// <summary>
    /// MongoDB : runs the aggregation pipeline <c>aggregateQuery</c> (an array of stages). Returns the documents of
    /// the last stage.
    /// </summary>
    public async Task<List<JsonObject>> Aggregate(Aggregate query) => Json.Rows(await run.Call("db.aggregate", query));

    /// <summary>
    /// <para>MongoDB : runs the aggregation pipeline <c>aggregateQuery</c> (an array of stages). Returns the
    /// documents of the last stage.</para>
    /// <para>Each row is read as a <c>T</c> : a class or a record of the code, whose properties are the columns
    /// (their names, whatever their capitals).</para>
    /// </summary>
    public async Task<List<T>> Aggregate<T>(Aggregate query) => Json.RowsAs<T>(await run.Call("db.aggregate", query));

    /// <summary>
    /// Counts the rows <c>find</c> matches. Without <c>find</c>, or with <c>{}</c>, the rows of the whole table.
    /// </summary>
    public async Task<long> Count(Count query) => Json.Whole(await run.Call("db.count", query));

    /// <summary>
    /// The distinct values of a column, or the distinct combinations of several ("first_name,pincode"), sorted : an
    /// array of objects, <c>[{ pincode: 382345 }, { pincode: 382346 }]</c>. With a filter : distinctQuery.
    /// </summary>
    public async Task<List<JsonObject>> Distinct(Distinct query) => Json.Rows(await run.Call("db.distinct", query));

    /// <summary>
    /// <para>The distinct values of a column, or the distinct combinations of several ("first_name,pincode"),
    /// sorted : an array of objects, <c>[{ pincode: 382345 }, { pincode: 382346 }]</c>. With a filter :
    /// distinctQuery.</para>
    /// <para>Each row is read as a <c>T</c> : a class or a record of the code, whose properties are the columns
    /// (their names, whatever their capitals).</para>
    /// </summary>
    public async Task<List<T>> Distinct<T>(Distinct query) => Json.RowsAs<T>(await run.Call("db.distinct", query));

    /// <summary>
    /// distinct with a <c>find</c> : the distinct values of the column(s) among the rows <c>find</c> matches.
    /// </summary>
    public async Task<List<JsonObject>> DistinctQuery(Distinct query) => Json.Rows(await run.Call("db.distinctQuery", query));

    /// <summary>
    /// <para>distinct with a <c>find</c> : the distinct values of the column(s) among the rows <c>find</c>
    /// matches.</para>
    /// <para>Each row is read as a <c>T</c> : a class or a record of the code, whose properties are the columns
    /// (their names, whatever their capitals).</para>
    /// </summary>
    public async Task<List<T>> DistinctQuery<T>(Distinct query) => Json.RowsAs<T>(await run.Call("db.distinctQuery", query));
}

/// <summary>g.Sys.Db.Full : the calls of g.Sys.Db, each with its whole answer.</summary>
public sealed class DbFull
{
    private readonly Run run;

    internal DbFull(Run run)
    {
        this.run = run;
    }

    /// <summary>
    /// <para>Rows of a table : the get all schema API. With find, sort, skip, limit, select, deep,
    /// getTotalCount.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<JsonObject>>> GetAll(GetAll query) => new(await run.Full("db.getAll", query), Json.Rows);

    /// <summary>
    /// <para>One row by its primary key, or by the column named in <c>primaryKey</c>. <c>null</c> when there is
    /// none.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<JsonObject?>> GetById(GetById query) => new(await run.Full("db.getById", query), Json.Row);

    /// <summary>
    /// <para>Inserts one row (an object in <c>saveData</c>) or several (an array). The schema checks, converts and
    /// completes the values first (ids, defaults, encryption...) ; an error refuses the whole call. Returns the
    /// saved row, or the saved rows for an array. With <c>returnData: false</c> it returns <c>{ savedRowsCount
    /// }</c> only, and does not read the rows back.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<Saved>> SaveSingleOrMultiple(Save query) => new(await run.Full("db.saveSingleOrMultiple", query), Saved.Of);

    /// <summary>
    /// <para>Saves a tree of related rows in one call : each object is inserted, or updated when it has its primary
    /// key ; nested objects go to their own tables (the relations of the schema) and arrays fill one-to-many
    /// relations. A failure reverts everything. Returns the saved row, or rows for an array, with the ids of the
    /// nested rows. With <c>returnData: false</c> it returns <c>{ savedRowsCount }</c> only.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<Saved>> MasterSave(Save query) => new(await run.Full("db.masterSave", query), Saved.Of);

    /// <summary>
    /// <para>MongoDB : changes array fields of every row <c>find</c> matches, one operation after the other : push,
    /// addToSet, pull, pullAll, pop, set. Returns one entry per operation : the rows <c>find</c> matches, with
    /// <c>_id</c> and the changed field.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<List<JsonObject>>>> ArrayOperations(ArrayOperations query) => new(await run.Full("db.arrayOperations", query), node => Json.List(node, Json.Rows));

    /// <summary>
    /// <para>Updates the row with this <c>id</c> : only the columns of <c>updateData</c> change. Returns the row
    /// after the change (<c>returnDocument: 'before'</c> : as it was), <c>null</c> when there is no such row
    /// (<c>throwErrorIfRecordNotFound</c> : a 404).</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<JsonObject?>> UpdateById(UpdateById query) => new(await run.Full("db.updateById", query), Json.Row);

    /// <summary>
    /// <para>Updates the columns of <c>updateData</c> in every row <c>find</c> matches. Returns <c>{
    /// updatedRowsCount }</c>, the rows the database really changed. With <c>returnData: true</c> it returns
    /// <c>updatedRows</c> too : the rows <c>find</c> matched, as they are after the update.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<UpdateManyResult>> UpdateMany(UpdateMany query) => new(await run.Full("db.updateMany", query), UpdateManyResult.Of);

    /// <summary>
    /// <para>Replaces the whole row with this <c>id</c> by <c>updateData</c>. Returns the new row, <c>null</c> when
    /// there is no such row.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<JsonObject?>> ReplaceById(UpdateById query) => new(await run.Full("db.replaceById", query), Json.Row);

    /// <summary>
    /// <para>Removes the row with this <c>id</c>. Returns the removed row, <c>null</c> when there was none.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<JsonObject?>> RemoveById(RemoveById query) => new(await run.Full("db.removeById", query), Json.Row);

    /// <summary>
    /// <para>Removes every row <c>find</c> matches. Without <c>find</c>, or with <c>{}</c>, every row of the table
    /// goes. Returns <c>{ deletedRowsCount }</c>. With <c>returnData: true</c> it returns <c>{ deletedRows,
    /// deletedRowsCount, ids }</c> : the rows are read before they go, as they were.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<RemoveByQueryResult>> RemoveByQuery(RemoveByQuery query) => new(await run.Full("db.removeByQuery", query), RemoveByQueryResult.Of);

    /// <summary>
    /// <para>Rows matching <c>find</c> : the query schema API, with sort, skip, limit, select, deep, groupBy (SQL),
    /// getTotalCount. <c>find</c> takes the MongoDB operators on every database, and dotted keys reach columns of
    /// related tables.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<JsonObject>>> Query(Query query) => new(await run.Full("db.query", query), Json.Rows);

    /// <summary>
    /// <para>MongoDB : runs the aggregation pipeline <c>aggregateQuery</c> (an array of stages). Returns the
    /// documents of the last stage.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<JsonObject>>> Aggregate(Aggregate query) => new(await run.Full("db.aggregate", query), Json.Rows);

    /// <summary>
    /// <para>Counts the rows <c>find</c> matches. Without <c>find</c>, or with <c>{}</c>, the rows of the whole
    /// table.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<long>> Count(Count query) => new(await run.Full("db.count", query), Json.Whole);

    /// <summary>
    /// <para>The distinct values of a column, or the distinct combinations of several ("first_name,pincode"),
    /// sorted : an array of objects, <c>[{ pincode: 382345 }, { pincode: 382346 }]</c>. With a filter :
    /// distinctQuery.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<JsonObject>>> Distinct(Distinct query) => new(await run.Full("db.distinct", query), Json.Rows);

    /// <summary>
    /// <para>distinct with a <c>find</c> : the distinct values of the column(s) among the rows <c>find</c>
    /// matches.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<JsonObject>>> DistinctQuery(Distinct query) => new(await run.Full("db.distinctQuery", query), Json.Rows);
}

/// <summary>
/// g.Sys.Db.Gen : The same calls on the generated APIs : getAllGen, queryGen... without schema, <c>find</c>
/// compares the values as you send them.
/// </summary>
public sealed class Gen
{
    private readonly Run run;

    /// <summary>
    /// The same calls, each with its whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>,
    /// <c>TotalCount</c>… The errors of the API are in the answer, they are not thrown.
    /// </summary>
    public GenFull Full { get; }

    internal Gen(Run run)
    {
        this.run = run;
        Full = new GenFull(run);
    }

    /// <summary>
    /// getAll without schema : rows of a table, with find, sort, skip, limit, select, deep, getTotalCount.
    /// </summary>
    public async Task<List<JsonObject>> GetAllGen(GetAll query) => Json.Rows(await run.Call("db.gen.getAllGen", query));

    /// <summary>
    /// <para>getAll without schema : rows of a table, with find, sort, skip, limit, select, deep,
    /// getTotalCount.</para>
    /// <para>Each row is read as a <c>T</c> : a class or a record of the code, whose properties are the columns
    /// (their names, whatever their capitals).</para>
    /// </summary>
    public async Task<List<T>> GetAllGen<T>(GetAll query) => Json.RowsAs<T>(await run.Call("db.gen.getAllGen", query));

    /// <summary>getAllByStream without schema : the rows given one by one to <c>each</c>.</summary>
    public Task GetAllByStreamGen(GetAll query, Func<JsonObject, Task> each) => run.Stream("db.gen.getAllByStreamGen", query, each);

    /// <summary>getAllByStream without schema : the rows given one by one to <c>each</c>.</summary>
    public Task GetAllByStreamGen(GetAll query, Action<JsonObject> each) => run.Stream("db.gen.getAllByStreamGen", query, row => { each(row); return Task.CompletedTask; });

    /// <summary>getById without schema : one row by its primary key, <c>null</c> when there is none.</summary>
    public async Task<JsonObject?> GetByIdGen(GetById query) => Json.Row(await run.Call("db.gen.getByIdGen", query));

    /// <summary>
    /// <para>getById without schema : one row by its primary key, <c>null</c> when there is none.</para>
    /// <para>Each row is read as a <c>T</c> : a class or a record of the code, whose properties are the columns
    /// (their names, whatever their capitals).</para>
    /// </summary>
    public async Task<T?> GetByIdGen<T>(GetById query) => Json.RowAs<T>(await run.Call("db.gen.getByIdGen", query));

    /// <summary>
    /// saveSingleOrMultiple without schema : inserts <c>saveData</c> as it is, one object or an array, and answers
    /// what the database gives for it : on PostgreSQL the saved rows, a list even for one row. With <c>returnData:
    /// false</c> it returns <c>{ savedRowsCount }</c> only.
    /// </summary>
    public async Task<Saved> SaveSingleOrMultipleGen(Save query) => Saved.Of(await run.Call("db.gen.saveSingleOrMultipleGen", query));

    /// <summary>
    /// masterSave without schema : the rows are inserted as saveSingleOrMultipleGen inserts them, with the same
    /// answer. With <c>returnData: false</c> it returns <c>{ savedRowsCount }</c> only.
    /// </summary>
    public async Task<Saved> MasterSaveGen(Save query) => Saved.Of(await run.Call("db.gen.masterSaveGen", query));

    /// <summary>
    /// arrayOperations without schema (MongoDB) : one entry per operation, the matched rows with <c>_id</c> and the
    /// changed field.
    /// </summary>
    public async Task<List<List<JsonObject>>> ArrayOperationsGen(ArrayOperations query) => Json.List(await run.Call("db.gen.arrayOperationsGen", query), Json.Rows);

    /// <summary>
    /// updateById without schema : the columns of <c>updateData</c> of the row with this <c>id</c>. Returns the
    /// row, <c>null</c> when there is none.
    /// </summary>
    public async Task<JsonObject?> UpdateByIdGen(UpdateById query) => Json.Row(await run.Call("db.gen.updateByIdGen", query));

    /// <summary>
    /// <para>updateById without schema : the columns of <c>updateData</c> of the row with this <c>id</c>. Returns
    /// the row, <c>null</c> when there is none.</para>
    /// <para>Each row is read as a <c>T</c> : a class or a record of the code, whose properties are the columns
    /// (their names, whatever their capitals).</para>
    /// </summary>
    public async Task<T?> UpdateByIdGen<T>(UpdateById query) => Json.RowAs<T>(await run.Call("db.gen.updateByIdGen", query));

    /// <summary>
    /// updateMany without schema : the columns of <c>updateData</c> in every row <c>find</c> matches. Returns <c>{
    /// updatedRowsCount }</c>, and <c>updatedRows</c> with <c>returnData: true</c>.
    /// </summary>
    public async Task<UpdateManyResult> UpdateManyGen(UpdateMany query) => UpdateManyResult.Of(await run.Call("db.gen.updateManyGen", query));

    /// <summary>replaceById without schema : the whole row with this <c>id</c> becomes <c>updateData</c>.</summary>
    public async Task<JsonObject?> ReplaceByIdGen(UpdateById query) => Json.Row(await run.Call("db.gen.replaceByIdGen", query));

    /// <summary>
    /// <para>replaceById without schema : the whole row with this <c>id</c> becomes <c>updateData</c>.</para>
    /// <para>Each row is read as a <c>T</c> : a class or a record of the code, whose properties are the columns
    /// (their names, whatever their capitals).</para>
    /// </summary>
    public async Task<T?> ReplaceByIdGen<T>(UpdateById query) => Json.RowAs<T>(await run.Call("db.gen.replaceByIdGen", query));

    /// <summary>removeById without schema : returns the removed row, <c>null</c> when there was none.</summary>
    public async Task<JsonObject?> RemoveByIdGen(RemoveById query) => Json.Row(await run.Call("db.gen.removeByIdGen", query));

    /// <summary>
    /// <para>removeById without schema : returns the removed row, <c>null</c> when there was none.</para>
    /// <para>Each row is read as a <c>T</c> : a class or a record of the code, whose properties are the columns
    /// (their names, whatever their capitals).</para>
    /// </summary>
    public async Task<T?> RemoveByIdGen<T>(RemoveById query) => Json.RowAs<T>(await run.Call("db.gen.removeByIdGen", query));

    /// <summary>
    /// removeByQuery without schema : removes every row <c>find</c> matches (without <c>find</c>, every row).
    /// Returns <c>{ deletedRowsCount }</c>, and <c>{ deletedRows, deletedRowsCount, ids }</c> with <c>returnData:
    /// true</c>.
    /// </summary>
    public async Task<RemoveByQueryResult> RemoveByQueryGen(RemoveByQuery query) => RemoveByQueryResult.Of(await run.Call("db.gen.removeByQueryGen", query));

    /// <summary>
    /// query without schema : rows matching <c>find</c>, with sort, skip, limit, select, deep, groupBy,
    /// getTotalCount.
    /// </summary>
    public async Task<List<JsonObject>> QueryGen(Query query) => Json.Rows(await run.Call("db.gen.queryGen", query));

    /// <summary>
    /// <para>query without schema : rows matching <c>find</c>, with sort, skip, limit, select, deep, groupBy,
    /// getTotalCount.</para>
    /// <para>Each row is read as a <c>T</c> : a class or a record of the code, whose properties are the columns
    /// (their names, whatever their capitals).</para>
    /// </summary>
    public async Task<List<T>> QueryGen<T>(Query query) => Json.RowsAs<T>(await run.Call("db.gen.queryGen", query));

    /// <summary>queryByStream without schema : the rows given one by one to <c>each</c>.</summary>
    public Task QueryByStreamGen(Query query, Func<JsonObject, Task> each) => run.Stream("db.gen.queryByStreamGen", query, each);

    /// <summary>queryByStream without schema : the rows given one by one to <c>each</c>.</summary>
    public Task QueryByStreamGen(Query query, Action<JsonObject> each) => run.Stream("db.gen.queryByStreamGen", query, row => { each(row); return Task.CompletedTask; });

    /// <summary>
    /// aggregate without schema (MongoDB) : the documents of the last stage of <c>aggregateQuery</c>.
    /// </summary>
    public async Task<List<JsonObject>> AggregateGen(Aggregate query) => Json.Rows(await run.Call("db.gen.aggregateGen", query));

    /// <summary>
    /// <para>aggregate without schema (MongoDB) : the documents of the last stage of <c>aggregateQuery</c>.</para>
    /// <para>Each row is read as a <c>T</c> : a class or a record of the code, whose properties are the columns
    /// (their names, whatever their capitals).</para>
    /// </summary>
    public async Task<List<T>> AggregateGen<T>(Aggregate query) => Json.RowsAs<T>(await run.Call("db.gen.aggregateGen", query));

    /// <summary>
    /// count without schema : the rows <c>find</c> matches (without <c>find</c>, the whole table).
    /// </summary>
    public async Task<long> CountGen(Count query) => Json.Whole(await run.Call("db.gen.countGen", query));

    /// <summary>
    /// distinct without schema : the distinct values of a column, or combinations of several, as objects.
    /// </summary>
    public async Task<List<JsonObject>> DistinctGen(Distinct query) => Json.Rows(await run.Call("db.gen.distinctGen", query));

    /// <summary>
    /// <para>distinct without schema : the distinct values of a column, or combinations of several, as
    /// objects.</para>
    /// <para>Each row is read as a <c>T</c> : a class or a record of the code, whose properties are the columns
    /// (their names, whatever their capitals).</para>
    /// </summary>
    public async Task<List<T>> DistinctGen<T>(Distinct query) => Json.RowsAs<T>(await run.Call("db.gen.distinctGen", query));

    /// <summary>distinctQuery without schema : the distinct values among the rows <c>find</c> matches.</summary>
    public async Task<List<JsonObject>> DistinctQueryGen(Distinct query) => Json.Rows(await run.Call("db.gen.distinctQueryGen", query));

    /// <summary>
    /// <para>distinctQuery without schema : the distinct values among the rows <c>find</c> matches.</para>
    /// <para>Each row is read as a <c>T</c> : a class or a record of the code, whose properties are the columns
    /// (their names, whatever their capitals).</para>
    /// </summary>
    public async Task<List<T>> DistinctQueryGen<T>(Distinct query) => Json.RowsAs<T>(await run.Call("db.gen.distinctQueryGen", query));
}

/// <summary>g.Sys.Db.Gen.Full : the calls of g.Sys.Db.Gen, each with its whole answer.</summary>
public sealed class GenFull
{
    private readonly Run run;

    internal GenFull(Run run)
    {
        this.run = run;
    }

    /// <summary>
    /// <para>getAll without schema : rows of a table, with find, sort, skip, limit, select, deep,
    /// getTotalCount.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<JsonObject>>> GetAllGen(GetAll query) => new(await run.Full("db.gen.getAllGen", query), Json.Rows);

    /// <summary>
    /// <para>getById without schema : one row by its primary key, <c>null</c> when there is none.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<JsonObject?>> GetByIdGen(GetById query) => new(await run.Full("db.gen.getByIdGen", query), Json.Row);

    /// <summary>
    /// <para>saveSingleOrMultiple without schema : inserts <c>saveData</c> as it is, one object or an array, and
    /// answers what the database gives for it : on PostgreSQL the saved rows, a list even for one row. With
    /// <c>returnData: false</c> it returns <c>{ savedRowsCount }</c> only.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<Saved>> SaveSingleOrMultipleGen(Save query) => new(await run.Full("db.gen.saveSingleOrMultipleGen", query), Saved.Of);

    /// <summary>
    /// <para>masterSave without schema : the rows are inserted as saveSingleOrMultipleGen inserts them, with the
    /// same answer. With <c>returnData: false</c> it returns <c>{ savedRowsCount }</c> only.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<Saved>> MasterSaveGen(Save query) => new(await run.Full("db.gen.masterSaveGen", query), Saved.Of);

    /// <summary>
    /// <para>arrayOperations without schema (MongoDB) : one entry per operation, the matched rows with <c>_id</c>
    /// and the changed field.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<List<JsonObject>>>> ArrayOperationsGen(ArrayOperations query) => new(await run.Full("db.gen.arrayOperationsGen", query), node => Json.List(node, Json.Rows));

    /// <summary>
    /// <para>updateById without schema : the columns of <c>updateData</c> of the row with this <c>id</c>. Returns
    /// the row, <c>null</c> when there is none.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<JsonObject?>> UpdateByIdGen(UpdateById query) => new(await run.Full("db.gen.updateByIdGen", query), Json.Row);

    /// <summary>
    /// <para>updateMany without schema : the columns of <c>updateData</c> in every row <c>find</c> matches. Returns
    /// <c>{ updatedRowsCount }</c>, and <c>updatedRows</c> with <c>returnData: true</c>.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<UpdateManyResult>> UpdateManyGen(UpdateMany query) => new(await run.Full("db.gen.updateManyGen", query), UpdateManyResult.Of);

    /// <summary>
    /// <para>replaceById without schema : the whole row with this <c>id</c> becomes <c>updateData</c>.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<JsonObject?>> ReplaceByIdGen(UpdateById query) => new(await run.Full("db.gen.replaceByIdGen", query), Json.Row);

    /// <summary>
    /// <para>removeById without schema : returns the removed row, <c>null</c> when there was none.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<JsonObject?>> RemoveByIdGen(RemoveById query) => new(await run.Full("db.gen.removeByIdGen", query), Json.Row);

    /// <summary>
    /// <para>removeByQuery without schema : removes every row <c>find</c> matches (without <c>find</c>, every row).
    /// Returns <c>{ deletedRowsCount }</c>, and <c>{ deletedRows, deletedRowsCount, ids }</c> with <c>returnData:
    /// true</c>.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<RemoveByQueryResult>> RemoveByQueryGen(RemoveByQuery query) => new(await run.Full("db.gen.removeByQueryGen", query), RemoveByQueryResult.Of);

    /// <summary>
    /// <para>query without schema : rows matching <c>find</c>, with sort, skip, limit, select, deep, groupBy,
    /// getTotalCount.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<JsonObject>>> QueryGen(Query query) => new(await run.Full("db.gen.queryGen", query), Json.Rows);

    /// <summary>
    /// <para>aggregate without schema (MongoDB) : the documents of the last stage of <c>aggregateQuery</c>.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<JsonObject>>> AggregateGen(Aggregate query) => new(await run.Full("db.gen.aggregateGen", query), Json.Rows);

    /// <summary>
    /// <para>count without schema : the rows <c>find</c> matches (without <c>find</c>, the whole table).</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<long>> CountGen(Count query) => new(await run.Full("db.gen.countGen", query), Json.Whole);

    /// <summary>
    /// <para>distinct without schema : the distinct values of a column, or combinations of several, as
    /// objects.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<JsonObject>>> DistinctGen(Distinct query) => new(await run.Full("db.gen.distinctGen", query), Json.Rows);

    /// <summary>
    /// <para>distinctQuery without schema : the distinct values among the rows <c>find</c> matches.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<JsonObject>>> DistinctQueryGen(Distinct query) => new(await run.Full("db.gen.distinctQueryGen", query), Json.Rows);
}

/// <summary>
/// g.Sys.System : The system APIs : encrypt, decrypt, hash, getToken, getSecret, callExternalApi, executeQuery,
/// getTableMeta, createIndexes, getIndexes, emitEvent, emitEventWS, data validations...
/// </summary>
public sealed class SystemApis
{
    private readonly Run run;

    /// <summary>
    /// The same calls, each with its whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>,
    /// <c>TotalCount</c>… The errors of the API are in the answer, they are not thrown.
    /// </summary>
    public SystemApisFull Full { get; }

    internal SystemApis(Run run)
    {
        this.run = run;
        Full = new SystemApisFull(run);
    }

    /// <summary>
    /// Encrypts any value (serialized first, so decrypt gives the same type back) with
    /// <c>common.encryptionAlgorithmFETransfer</c> and <c>common.secretFETransfer</c> of your secret (the keys an
    /// app can decrypt with), or with the <c>algorithm</c> and <c>pass</c> given. Returns the encrypted text.
    /// </summary>
    public async Task<string> Encrypt(object? data) => Json.Text(await run.Call("system.encrypt", data));

    /// <summary>
    /// encrypt with the algorithm and the key given, in place of the ones of your secret : <c>AES</c>, <c>RC4</c>
    /// or <c>TRIPLEDES</c>.
    /// </summary>
    public async Task<string> EncryptWith(object? data, string algorithm, string? pass = null) => Json.Text(await run.Call("system.encrypt", data, algorithm, pass));

    /// <summary>
    /// Decrypts a text of encrypt, with the same algorithm and key : the value comes back with its type (an object
    /// for an object). <c>null</c> when the text does not decrypt with the key.
    /// </summary>
    public async Task<JsonNode?> Decrypt(string data) => Json.Any(await run.Call("system.decrypt", data));

    /// <summary>decrypt with the algorithm and the key given, in place of the ones of your secret.</summary>
    public async Task<JsonNode?> DecryptWith(string data, string algorithm, string? pass = null) => Json.Any(await run.Call("system.decrypt", data, algorithm, pass));

    /// <summary>
    /// Hashes any value (SHA256, with <c>common.nonce</c> of your secret, else <c>common.secret</c>) : the same
    /// value always gives the same hex string, the one a field with <c>conversions: { hashing: true }</c> stores.
    /// Compare hashes, not values.
    /// </summary>
    public async Task<string> Hash(object? data) => Json.Text(await run.Call("system.hash", data));

    /// <summary>
    /// Reads your secret : <c>name</c> is a path with dots ('stripe.apiKey', 'common.connectionString.mysql_8'), a
    /// path to an object gives the object, and an array of paths gives an array of values. <c>fromSecretName</c>
    /// reads another secret of your account than the default one. A name your default secret has no value for is
    /// read from the environment : the variables the server lists in <c>am__secretsFromEnvironment</c>, and for a
    /// project moved from Supabase the secrets of its Edge Functions. The page Secrets shows them as read-only
    /// cards.
    /// </summary>
    public async Task<JsonNode?> GetSecret(string name, string? fromSecretName = null) => Json.Any(await run.Call("system.getSecret", name, fromSecretName));

    /// <summary>getSecret for several paths : their values, in the same order.</summary>
    public async Task<List<JsonNode?>> GetSecrets(IEnumerable<string> names, string? fromSecretName = null) => Json.Values(await run.Call("system.getSecret", names, fromSecretName));

    /// <summary>
    /// Calls an HTTP API from the server : <c>{ url, method, headers, queryParams, body, timeout }</c>. Returns its
    /// answer <c>{ statusCode, ok, headers, body }</c>, the body parsed when it is JSON. <c>bodyType</c> sends a
    /// form, files or bytes, <c>auth</c> says who asks, <c>responseType</c> and <c>download</c> say how the answer
    /// is given, <c>followRedirects</c>, <c>retry</c>, <c>throwOnError</c> and <c>allowFailure</c> what happens on
    /// the way.
    /// </summary>
    public async Task<ExternalApiResponse> CallExternalApi(CallExternalApi data) => ExternalApiResponse.Of(await run.Call("system.callExternalApi", data));

    /// <summary>
    /// Several calls : a list runs them one after the other, <c>{ type: 'parallel', data: [...] }</c> at once, and
    /// groups nest. <c>id</c> names a call, <c>preProcess</c> and <c>postProcess</c> copy values between calls.
    /// Gives a list of answers, nested like the calls.
    /// </summary>
    public async Task<List<JsonNode?>> CallExternalApis(object? data) => Json.Values(await run.Call("system.callExternalApi", data));

    /// <summary>
    /// A token : of an API user (<c>{ u, p }</c>, without name), of a person with the <c>name</c> of a DB token
    /// generator (<c>{ name, u, p }</c>), or a new one from a <c>refresh_token</c>. Returns <c>{ token,
    /// refresh_token, expires_in }</c>.
    /// </summary>
    public async Task<TokenResponse> GetToken(GetToken data) => TokenResponse.Of(await run.Call("system.getToken", data));

    /// <summary>Several tokens in one call : the answers in the same order.</summary>
    public async Task<List<TokenResponse>> GetTokens(IEnumerable<GetToken> data) => Json.List(await run.Call("system.getToken", data), TokenResponse.Of);

    /// <summary>
    /// Runs a query of your own on an instance : SQL text on SQL databases, a command object on MongoDB (<c>{
    /// dbStats: 1 }</c>). Returns what the driver returns, the rows for a SELECT. <c>database</c> : required on
    /// MongoDB and PostgreSQL.
    /// </summary>
    public async Task<JsonNode?> ExecuteQuery(ExecuteQuery query) => Json.Any(await run.Call("system.executeQuery", query));

    /// <summary>
    /// The columns of a table as the database sees them : name, path, type... On MongoDB, sampled from the
    /// documents. Handy in a migration which adds a column once.
    /// </summary>
    public async Task<List<TableMetaField>> GetTableMeta(GetTableMeta data) => Json.List(await run.Call("system.getTableMeta", data), TableMetaField.Of);

    /// <summary>getTableMeta for several tables : one list of columns per table, in the same order.</summary>
    public async Task<List<List<TableMetaField>>> GetTableMetas(IEnumerable<GetTableMeta> data) => Json.List(await run.Call("system.getTableMeta", data), node => Json.List(node, TableMetaField.Of));

    /// <summary>
    /// Creates indexes on your tables and collections, on any of your databases, in one call. With ifNotExists (the
    /// default) an index that is there already, by name or by the same fields, is reported as EXISTS and left
    /// alone, so the call can run again and again : a migration script can rely on it.
    /// </summary>
    public async Task<List<IndexOperationResult>> CreateIndexes(CreateIndexes data) => Json.List(await run.Call("system.createIndexes", data), IndexOperationResult.Of);

    /// <summary>
    /// Drops indexes by name. With ifExists (the default) a missing index is reported as NOT_FOUND, not as an
    /// error.
    /// </summary>
    public async Task<List<IndexOperationResult>> DropIndexes(DropIndexes data) => Json.List(await run.Call("system.dropIndexes", data), IndexOperationResult.Of);

    /// <summary>dropIndexes for several tables in one call.</summary>
    public async Task<List<IndexOperationResult>> DropIndexesOfMany(IEnumerable<DropIndexes> data) => Json.List(await run.Call("system.dropIndexes", data), IndexOperationResult.Of);

    /// <summary>The indexes of a table or collection : name, fields with their order, unique.</summary>
    public async Task<List<IndexInfo>> GetIndexes(GetIndexes data) => Json.List(await run.Call("system.getIndexes", data), IndexInfo.Of);

    /// <summary>The indexes of several tables : one list per table, in the same order.</summary>
    public async Task<List<List<IndexInfo>>> GetIndexesOfMany(IEnumerable<GetIndexes> data) => Json.List(await run.Call("system.getIndexes", data), node => Json.List(node, IndexInfo.Of));

    /// <summary>
    /// Makes the changes the panel recorded into a migration script, in order, and is safe to run again and again :
    /// what a change makes and is there already is left as it is (ALREADY_APPLIED), what it made before and is
    /// missing (a table removed by hand) is made again (APPLIED), the rest runs once per server. The first which
    /// fails throws. Any code can call it : a migration script, a custom API, a scheduler, code sent from the API
    /// Testing page.
    /// </summary>
    public async Task<List<RecordedChangeResult>> ApplyRecordedChanges(ApplyRecordedChanges data) => Json.List(await run.Call("system.applyRecordedChanges", data), RecordedChangeResult.Of);

    /// <summary>
    /// Takes a lock shared by every run of your code, on every server and in every runner : one run at a time does
    /// what it guards (or <c>maxHolders</c> runs). Give a name, or <c>{ name, ttlSeconds, waitSeconds, tries,
    /// retryDelayMs, maxHolders }</c>. While others hold it the answer is <c>acquired: false</c> at once, unless
    /// the call waits for it. The lock frees itself after ttlSeconds (60 by default) : a run which crashes never
    /// blocks the others. Code only : no system API answers it over HTTP.
    /// </summary>
    public async Task<Lock> GetLock(GetLock data) => Lock.Of(await run.Call("system.getLock", data));

    /// <summary>
    /// Releases a lock getLock gave you : a run which waits for it gets it at once. <c>true</c> when your code held
    /// it until now, <c>false</c> when its hold had ended (its ttlSeconds were over : others may have held it
    /// meanwhile). Give the lock, or its token ; a lock which was not taken releases nothing (<c>false</c>). Code
    /// only, as getLock.
    /// </summary>
    public async Task<bool> ReleaseLock(string token) => Json.Flag(await run.Call("system.releaseLock", token));

    /// <summary>
    /// Whether what a caller sent was signed with a secret only you two know : the webhooks of Stripe, GitHub,
    /// Shopify. The comparison takes as long for a wrong signature as for a right one, so nobody finds the right
    /// one by its time. <c>true</c> or <c>false</c>, never an error for a wrong signature. Without <c>payload</c>
    /// the <c>signature</c> is compared with the secret itself : a shared key. Code only : no system API answers it
    /// over HTTP.
    /// </summary>
    public async Task<bool> VerifySignature(VerifySignature data) => Json.Flag(await run.Call("system.verifySignature", data));

    /// <summary>
    /// Emits an event of your account : its listeners run with <c>eventData</c> (their <c>g.req.eventData</c>),
    /// every one of them or only the ones named in <c>executeListeners</c>. Returns the event with
    /// <c>outputArr</c>, what each listener returned.
    /// </summary>
    public async Task<EmittedEvent> EmitEvent(string eventName, object? eventData = null, IEnumerable<string>? executeListeners = null) => EmittedEvent.Of(await run.Call("system.emitEvent", eventName, eventData, executeListeners));

    /// <summary>
    /// Sends <c>eventData</c> to the clients subscribed to this WebSocket event of your account. Returns how many
    /// subscriptions it reached.
    /// </summary>
    public async Task<long> EmitEventWS(string eventName, object? eventData = null) => Json.Whole(await run.Call("system.emitEventWS", eventName, eventData));

    /// <summary>
    /// Runs the schema of a table on <c>data</c> without writing anything : the errors a save would give
    /// (<c>sendingTo: 'UPDATE'</c> : an update by id, only the fields present are checked). <c>[]</c> when the data
    /// is fine ; an array of data gives one list per object.
    /// </summary>
    public async Task<List<ResponseError>> IsValidDataForTable(IsValidDataForTable data) => Json.List(await run.Call("system.isValidDataForTable", data), ResponseError.Of);

    /// <summary>Several checks : one list of errors per item, in the same order.</summary>
    public async Task<List<List<ResponseError>>> IsValidDataForTables(IEnumerable<IsValidDataForTable> data) => Json.List(await run.Call("system.isValidDataForTable", data), node => Json.List(node, ResponseError.Of));

    /// <summary>
    /// Checks <c>data</c> against the body (<c>type: 'BODY'</c>) or query params (<c>'QUERY_PARAMS'</c>) schema of
    /// a custom API, without calling it. <c>[]</c> when fine.
    /// </summary>
    public async Task<List<ResponseError>> IsValidDataForCustomAPI(IsValidDataForCustomAPI data) => Json.List(await run.Call("system.isValidDataForCustomAPI", data), ResponseError.Of);

    /// <summary>Several checks : one list of errors per item, in the same order.</summary>
    public async Task<List<List<ResponseError>>> IsValidDataForCustomAPIs(IEnumerable<IsValidDataForCustomAPI> data) => Json.List(await run.Call("system.isValidDataForCustomAPI", data), node => Json.List(node, ResponseError.Of));

    /// <summary>
    /// Opens a connection with this connection string and closes it : <c>{ success: true, data: true }</c> when the
    /// database answers, else <c>{ success: false, data: false, error }</c>. An array gives an array.
    /// </summary>
    public async Task<Checked> IsValidConnectionString(IsValidConnectionString data) => Checked.Of(await run.Call("system.isValidConnectionString", data));

    /// <summary>
    /// isValidConnectionString for several connection strings : one answer per item, in the same order.
    /// </summary>
    public async Task<List<Checked>> IsValidConnectionStrings(IEnumerable<IsValidConnectionString> data) => Json.List(await run.Call("system.isValidConnectionString", data), Checked.Of);
}

/// <summary>g.Sys.System.Full : the calls of g.Sys.System, each with its whole answer.</summary>
public sealed class SystemApisFull
{
    private readonly Run run;

    internal SystemApisFull(Run run)
    {
        this.run = run;
    }

    /// <summary>
    /// <para>Encrypts any value (serialized first, so decrypt gives the same type back) with
    /// <c>common.encryptionAlgorithmFETransfer</c> and <c>common.secretFETransfer</c> of your secret (the keys an
    /// app can decrypt with), or with the <c>algorithm</c> and <c>pass</c> given. Returns the encrypted
    /// text.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<string>> Encrypt(object? data) => new(await run.Full("system.encrypt", data), Json.Text);

    /// <summary>
    /// <para>encrypt with the algorithm and the key given, in place of the ones of your secret : <c>AES</c>,
    /// <c>RC4</c> or <c>TRIPLEDES</c>.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<string>> EncryptWith(object? data, string algorithm, string? pass = null) => new(await run.Full("system.encrypt", data, algorithm, pass), Json.Text);

    /// <summary>
    /// <para>Decrypts a text of encrypt, with the same algorithm and key : the value comes back with its type (an
    /// object for an object). <c>null</c> when the text does not decrypt with the key.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<JsonNode?>> Decrypt(string data) => new(await run.Full("system.decrypt", data), Json.Any);

    /// <summary>
    /// <para>decrypt with the algorithm and the key given, in place of the ones of your secret.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<JsonNode?>> DecryptWith(string data, string algorithm, string? pass = null) => new(await run.Full("system.decrypt", data, algorithm, pass), Json.Any);

    /// <summary>
    /// <para>Hashes any value (SHA256, with <c>common.nonce</c> of your secret, else <c>common.secret</c>) : the
    /// same value always gives the same hex string, the one a field with <c>conversions: { hashing: true }</c>
    /// stores. Compare hashes, not values.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<string>> Hash(object? data) => new(await run.Full("system.hash", data), Json.Text);

    /// <summary>
    /// <para>Reads your secret : <c>name</c> is a path with dots ('stripe.apiKey',
    /// 'common.connectionString.mysql_8'), a path to an object gives the object, and an array of paths gives an
    /// array of values. <c>fromSecretName</c> reads another secret of your account than the default one. A name
    /// your default secret has no value for is read from the environment : the variables the server lists in
    /// <c>am__secretsFromEnvironment</c>, and for a project moved from Supabase the secrets of its Edge Functions.
    /// The page Secrets shows them as read-only cards.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<JsonNode?>> GetSecret(string name, string? fromSecretName = null) => new(await run.Full("system.getSecret", name, fromSecretName), Json.Any);

    /// <summary>
    /// <para>getSecret for several paths : their values, in the same order.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<JsonNode?>>> GetSecrets(IEnumerable<string> names, string? fromSecretName = null) => new(await run.Full("system.getSecret", names, fromSecretName), Json.Values);

    /// <summary>
    /// <para>Calls an HTTP API from the server : <c>{ url, method, headers, queryParams, body, timeout }</c>.
    /// Returns its answer <c>{ statusCode, ok, headers, body }</c>, the body parsed when it is JSON.
    /// <c>bodyType</c> sends a form, files or bytes, <c>auth</c> says who asks, <c>responseType</c> and
    /// <c>download</c> say how the answer is given, <c>followRedirects</c>, <c>retry</c>, <c>throwOnError</c> and
    /// <c>allowFailure</c> what happens on the way.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<ExternalApiResponse>> CallExternalApi(CallExternalApi data) => new(await run.Full("system.callExternalApi", data), ExternalApiResponse.Of);

    /// <summary>
    /// <para>Several calls : a list runs them one after the other, <c>{ type: 'parallel', data: [...] }</c> at
    /// once, and groups nest. <c>id</c> names a call, <c>preProcess</c> and <c>postProcess</c> copy values between
    /// calls. Gives a list of answers, nested like the calls.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<JsonNode?>>> CallExternalApis(object? data) => new(await run.Full("system.callExternalApi", data), Json.Values);

    /// <summary>
    /// <para>A token : of an API user (<c>{ u, p }</c>, without name), of a person with the <c>name</c> of a DB
    /// token generator (<c>{ name, u, p }</c>), or a new one from a <c>refresh_token</c>. Returns <c>{ token,
    /// refresh_token, expires_in }</c>.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<TokenResponse>> GetToken(GetToken data) => new(await run.Full("system.getToken", data), TokenResponse.Of);

    /// <summary>
    /// <para>Several tokens in one call : the answers in the same order.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<TokenResponse>>> GetTokens(IEnumerable<GetToken> data) => new(await run.Full("system.getToken", data), node => Json.List(node, TokenResponse.Of));

    /// <summary>
    /// <para>Runs a query of your own on an instance : SQL text on SQL databases, a command object on MongoDB (<c>{
    /// dbStats: 1 }</c>). Returns what the driver returns, the rows for a SELECT. <c>database</c> : required on
    /// MongoDB and PostgreSQL.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<JsonNode?>> ExecuteQuery(ExecuteQuery query) => new(await run.Full("system.executeQuery", query), Json.Any);

    /// <summary>
    /// <para>The columns of a table as the database sees them : name, path, type... On MongoDB, sampled from the
    /// documents. Handy in a migration which adds a column once.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<TableMetaField>>> GetTableMeta(GetTableMeta data) => new(await run.Full("system.getTableMeta", data), node => Json.List(node, TableMetaField.Of));

    /// <summary>
    /// <para>getTableMeta for several tables : one list of columns per table, in the same order.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<List<TableMetaField>>>> GetTableMetas(IEnumerable<GetTableMeta> data) => new(await run.Full("system.getTableMeta", data), node => Json.List(node, node => Json.List(node, TableMetaField.Of)));

    /// <summary>
    /// <para>Creates indexes on your tables and collections, on any of your databases, in one call. With
    /// ifNotExists (the default) an index that is there already, by name or by the same fields, is reported as
    /// EXISTS and left alone, so the call can run again and again : a migration script can rely on it.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<IndexOperationResult>>> CreateIndexes(CreateIndexes data) => new(await run.Full("system.createIndexes", data), node => Json.List(node, IndexOperationResult.Of));

    /// <summary>
    /// <para>Drops indexes by name. With ifExists (the default) a missing index is reported as NOT_FOUND, not as an
    /// error.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<IndexOperationResult>>> DropIndexes(DropIndexes data) => new(await run.Full("system.dropIndexes", data), node => Json.List(node, IndexOperationResult.Of));

    /// <summary>
    /// <para>dropIndexes for several tables in one call.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<IndexOperationResult>>> DropIndexesOfMany(IEnumerable<DropIndexes> data) => new(await run.Full("system.dropIndexes", data), node => Json.List(node, IndexOperationResult.Of));

    /// <summary>
    /// <para>The indexes of a table or collection : name, fields with their order, unique.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<IndexInfo>>> GetIndexes(GetIndexes data) => new(await run.Full("system.getIndexes", data), node => Json.List(node, IndexInfo.Of));

    /// <summary>
    /// <para>The indexes of several tables : one list per table, in the same order.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<List<IndexInfo>>>> GetIndexesOfMany(IEnumerable<GetIndexes> data) => new(await run.Full("system.getIndexes", data), node => Json.List(node, node => Json.List(node, IndexInfo.Of)));

    /// <summary>
    /// <para>Makes the changes the panel recorded into a migration script, in order, and is safe to run again and
    /// again : what a change makes and is there already is left as it is (ALREADY_APPLIED), what it made before and
    /// is missing (a table removed by hand) is made again (APPLIED), the rest runs once per server. The first which
    /// fails throws. Any code can call it : a migration script, a custom API, a scheduler, code sent from the API
    /// Testing page.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<RecordedChangeResult>>> ApplyRecordedChanges(ApplyRecordedChanges data) => new(await run.Full("system.applyRecordedChanges", data), node => Json.List(node, RecordedChangeResult.Of));

    /// <summary>
    /// <para>Takes a lock shared by every run of your code, on every server and in every runner : one run at a time
    /// does what it guards (or <c>maxHolders</c> runs). Give a name, or <c>{ name, ttlSeconds, waitSeconds, tries,
    /// retryDelayMs, maxHolders }</c>. While others hold it the answer is <c>acquired: false</c> at once, unless
    /// the call waits for it. The lock frees itself after ttlSeconds (60 by default) : a run which crashes never
    /// blocks the others. Code only : no system API answers it over HTTP.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<Lock>> GetLock(GetLock data) => new(await run.Full("system.getLock", data), Lock.Of);

    /// <summary>
    /// <para>Releases a lock getLock gave you : a run which waits for it gets it at once. <c>true</c> when your
    /// code held it until now, <c>false</c> when its hold had ended (its ttlSeconds were over : others may have
    /// held it meanwhile). Give the lock, or its token ; a lock which was not taken releases nothing
    /// (<c>false</c>). Code only, as getLock.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<bool>> ReleaseLock(string token) => new(await run.Full("system.releaseLock", token), Json.Flag);

    /// <summary>
    /// <para>Whether what a caller sent was signed with a secret only you two know : the webhooks of Stripe,
    /// GitHub, Shopify. The comparison takes as long for a wrong signature as for a right one, so nobody finds the
    /// right one by its time. <c>true</c> or <c>false</c>, never an error for a wrong signature. Without
    /// <c>payload</c> the <c>signature</c> is compared with the secret itself : a shared key. Code only : no system
    /// API answers it over HTTP.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<bool>> VerifySignature(VerifySignature data) => new(await run.Full("system.verifySignature", data), Json.Flag);

    /// <summary>
    /// <para>Emits an event of your account : its listeners run with <c>eventData</c> (their
    /// <c>g.req.eventData</c>), every one of them or only the ones named in <c>executeListeners</c>. Returns the
    /// event with <c>outputArr</c>, what each listener returned.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<EmittedEvent>> EmitEvent(string eventName, object? eventData = null, IEnumerable<string>? executeListeners = null) => new(await run.Full("system.emitEvent", eventName, eventData, executeListeners), EmittedEvent.Of);

    /// <summary>
    /// <para>Sends <c>eventData</c> to the clients subscribed to this WebSocket event of your account. Returns how
    /// many subscriptions it reached.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<long>> EmitEventWS(string eventName, object? eventData = null) => new(await run.Full("system.emitEventWS", eventName, eventData), Json.Whole);

    /// <summary>
    /// <para>Runs the schema of a table on <c>data</c> without writing anything : the errors a save would give
    /// (<c>sendingTo: 'UPDATE'</c> : an update by id, only the fields present are checked). <c>[]</c> when the data
    /// is fine ; an array of data gives one list per object.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<ResponseError>>> IsValidDataForTable(IsValidDataForTable data) => new(await run.Full("system.isValidDataForTable", data), node => Json.List(node, ResponseError.Of));

    /// <summary>
    /// <para>Several checks : one list of errors per item, in the same order.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<List<ResponseError>>>> IsValidDataForTables(IEnumerable<IsValidDataForTable> data) => new(await run.Full("system.isValidDataForTable", data), node => Json.List(node, node => Json.List(node, ResponseError.Of)));

    /// <summary>
    /// <para>Checks <c>data</c> against the body (<c>type: 'BODY'</c>) or query params (<c>'QUERY_PARAMS'</c>)
    /// schema of a custom API, without calling it. <c>[]</c> when fine.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<ResponseError>>> IsValidDataForCustomAPI(IsValidDataForCustomAPI data) => new(await run.Full("system.isValidDataForCustomAPI", data), node => Json.List(node, ResponseError.Of));

    /// <summary>
    /// <para>Several checks : one list of errors per item, in the same order.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<List<ResponseError>>>> IsValidDataForCustomAPIs(IEnumerable<IsValidDataForCustomAPI> data) => new(await run.Full("system.isValidDataForCustomAPI", data), node => Json.List(node, node => Json.List(node, ResponseError.Of)));

    /// <summary>
    /// <para>Opens a connection with this connection string and closes it : <c>{ success: true, data: true }</c>
    /// when the database answers, else <c>{ success: false, data: false, error }</c>. An array gives an
    /// array.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<Checked>> IsValidConnectionString(IsValidConnectionString data) => new(await run.Full("system.isValidConnectionString", data), Checked.Of);

    /// <summary>
    /// <para>isValidConnectionString for several connection strings : one answer per item, in the same
    /// order.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<Checked>>> IsValidConnectionStrings(IEnumerable<IsValidConnectionString> data) => new(await run.Full("system.isValidConnectionString", data), node => Json.List(node, Checked.Of));
}

/// <summary>
/// g.Sys.Cache : Your own keys in Redis (getKey, setKey, removeKey) and the resets of the cached answers of APIs.
/// </summary>
public sealed class Cache
{
    private readonly Run run;

    /// <summary>
    /// The same calls, each with its whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>,
    /// <c>TotalCount</c>… The errors of the API are in the answer, they are not thrown.
    /// </summary>
    public CacheFull Full { get; }

    internal Cache(Run run)
    {
        this.run = run;
        Full = new CacheFull(run);
    }

    /// <summary>
    /// The value of a key, a string (an object you stored is its text of JSON), <c>null</c> when it is not there.
    /// </summary>
    public async Task<string?> GetKey(string name) => Json.TextOrNull(await run.Call("cache.getKey", name));

    /// <summary>The values of several keys, in the same order : nothing for a key which is not there.</summary>
    public async Task<List<JsonNode?>> GetKeys(IEnumerable<string> names) => Json.Values(await run.Call("cache.getKey", names));

    /// <summary>
    /// Writes a key : the value is a string (an object as its text of JSON), <c>ttlSeconds</c> the seconds before
    /// it expires. Returns the answer of Redis.
    /// </summary>
    public async Task<JsonNode?> SetKey(string name, string value, long? ttlSeconds = null) => Json.Any(await run.Call("cache.setKey", name, value, ttlSeconds));

    /// <summary>
    /// Writes several keys : each with its <c>key</c>, its <c>value</c>, its <c>ttl</c> in seconds, and <c>NX</c>
    /// (only when the key does not exist yet) together with a ttl.
    /// </summary>
    public async Task<JsonNode?> SetKeys(IEnumerable<SetKey> items) => Json.Any(await run.Call("cache.setKey", items));

    /// <summary>Removes keys. No wildcards. Returns true.</summary>
    public async Task<bool> RemoveKey(string name) => Json.Flag(await run.Call("cache.removeKey", name));

    /// <summary>Removes several keys. No wildcards. Gives true.</summary>
    public async Task<bool> RemoveKeys(IEnumerable<string> names) => Json.Flag(await run.Call("cache.removeKey", names));

    /// <summary>
    /// Removes the cached answers of the APIs of a table, of a database (no collection) or of an instance (no
    /// database). Returns how many were removed, -1 for an unknown instance ; an array gives an array.
    /// </summary>
    public async Task<long> ResetCacheDB(ResetCacheDB @params) => Json.Whole(await run.Call("cache.resetCacheDB", @params));

    /// <summary>
    /// resetCacheDB for several tables : how many answers were removed for each, in the same order.
    /// </summary>
    public async Task<List<long>> ResetCacheDBs(IEnumerable<ResetCacheDB> @params) => Json.List(await run.Call("cache.resetCacheDB", @params), Json.Whole);

    /// <summary>
    /// Removes the cached answers of a custom API, by the name of its settings. Returns how many were removed, -1
    /// for an unknown name.
    /// </summary>
    public async Task<long> ResetCacheCustomApis(string name) => Json.Whole(await run.Call("cache.resetCacheCustomApis", name));

    /// <summary>
    /// Removes the cached answers of a system API, by its name. Returns how many were removed, -1 for an unknown
    /// name.
    /// </summary>
    public async Task<long> ResetCacheSystemApis(string name) => Json.Whole(await run.Call("cache.resetCacheSystemApis", name));
}

/// <summary>g.Sys.Cache.Full : the calls of g.Sys.Cache, each with its whole answer.</summary>
public sealed class CacheFull
{
    private readonly Run run;

    internal CacheFull(Run run)
    {
        this.run = run;
    }

    /// <summary>
    /// <para>The value of a key, a string (an object you stored is its text of JSON), <c>null</c> when it is not
    /// there.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<string?>> GetKey(string name) => new(await run.Full("cache.getKey", name), Json.TextOrNull);

    /// <summary>
    /// <para>The values of several keys, in the same order : nothing for a key which is not there.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<JsonNode?>>> GetKeys(IEnumerable<string> names) => new(await run.Full("cache.getKey", names), Json.Values);

    /// <summary>
    /// <para>Writes a key : the value is a string (an object as its text of JSON), <c>ttlSeconds</c> the seconds
    /// before it expires. Returns the answer of Redis.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<JsonNode?>> SetKey(string name, string value, long? ttlSeconds = null) => new(await run.Full("cache.setKey", name, value, ttlSeconds), Json.Any);

    /// <summary>
    /// <para>Removes keys. No wildcards. Returns true.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<bool>> RemoveKey(string name) => new(await run.Full("cache.removeKey", name), Json.Flag);

    /// <summary>
    /// <para>Removes several keys. No wildcards. Gives true.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<bool>> RemoveKeys(IEnumerable<string> names) => new(await run.Full("cache.removeKey", names), Json.Flag);

    /// <summary>
    /// <para>Removes the cached answers of the APIs of a table, of a database (no collection) or of an instance (no
    /// database). Returns how many were removed, -1 for an unknown instance ; an array gives an array.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<long>> ResetCacheDB(ResetCacheDB @params) => new(await run.Full("cache.resetCacheDB", @params), Json.Whole);

    /// <summary>
    /// <para>resetCacheDB for several tables : how many answers were removed for each, in the same order.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<List<long>>> ResetCacheDBs(IEnumerable<ResetCacheDB> @params) => new(await run.Full("cache.resetCacheDB", @params), node => Json.List(node, Json.Whole));

    /// <summary>
    /// <para>Removes the cached answers of a custom API, by the name of its settings. Returns how many were
    /// removed, -1 for an unknown name.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<long>> ResetCacheCustomApis(string name) => new(await run.Full("cache.resetCacheCustomApis", name), Json.Whole);

    /// <summary>
    /// <para>Removes the cached answers of a system API, by its name. Returns how many were removed, -1 for an
    /// unknown name.</para>
    /// <para>Gives the whole answer : <c>Success</c>, <c>StatusCode</c>, <c>Data</c>, <c>Errors</c>… The errors of
    /// the API are in it, they are not thrown.</para>
    /// </summary>
    public async Task<ApiResponse<long>> ResetCacheSystemApis(string name) => new(await run.Full("cache.resetCacheSystemApis", name), Json.Whole);
}

/// <summary>g.Sys.Test : Helpers of the test cases. Only available while a test case runs.</summary>
public sealed class TestCalls
{
    private readonly Run run;

    internal TestCalls(Run run)
    {
        this.run = run;
    }

    /// <summary>
    /// Runs a custom API of this account here, in the process of the test, with the mocks of the test in effect for
    /// every <c>g.sys</c> call the API makes. Returns what the API returned. The errors it throws are thrown here.
    /// The pre and post hooks of the API are not run : this is the code of the API alone. With
    /// <c>getFullResponse</c> true : <c>{ data, statusCode, headers, logs, warnings, shared }</c>.
    /// </summary>
    public async Task<JsonNode?> RunCustomApi(RunCustomApi options) => Json.Any(await run.Call("test.runCustomApi", options));

    /// <summary>
    /// runCustomApi with the whole answer of the API : its <c>data</c>, <c>statusCode</c>, <c>headers</c>,
    /// <c>logs</c>, <c>warnings</c> and <c>shared</c>.
    /// </summary>
    public async Task<RunCustomApiResponse> RunCustomApiFull(RunCustomApi options) => RunCustomApiResponse.Of(await run.Call("test.runCustomApi", options, true));

    /// <summary>
    /// Adds one or more mocks for the rest of the small test. They win over the mocks of the test case document. A
    /// mock answers with a value, with errors (<c>error</c>), or with a function of the arguments of the call, as
    /// many times as it says (<c>times</c>).
    /// </summary>
    public async Task Mock(Mock mock) => await run.Call("test.mock", mock);

    /// <summary>Adds several mocks for the rest of the small test.</summary>
    public async Task Mocks(IEnumerable<Mock> mocks) => await run.Call("test.mock", mocks);

    /// <summary>
    /// Removes the mocks of <c>method</c> for the rest of the small test, or every mock when no method is given.
    /// </summary>
    public async Task ClearMocks(string? method = null) => await run.Call("test.clearMocks", method);

    /// <summary>
    /// The calls the mocks answered so far in this small test, optionally only those of <c>method</c>.
    /// </summary>
    public async Task<List<MockCall>> Calls(string? method = null) => Json.List(await run.Call("test.calls", method), MockCall.Of);
}
