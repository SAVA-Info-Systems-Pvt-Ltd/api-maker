// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * What {@code removeByQuery} takes : the table, and which of its rows are removed.
 *
 * <p>{@code new RemoveByQuery("mongodb", "shop", "products")}
 */
public final class RemoveByQuery extends Params<RemoveByQuery> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public RemoveByQuery() {
    }

    /**
     * Made with what it is about : {@code instance}, {@code database}, {@code collection}. A value which
     * is null is left out.
     */
    public RemoveByQuery(String instance, String database, String collection) {
        instance(instance);
        database(database);
        collection(collection);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public RemoveByQuery(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Instance name.
     *
     * <p>Required.
     */
    public RemoveByQuery instance(String instance) {
        return put("instance", instance);
    }

    /** Database name. */
    public RemoveByQuery database(String database) {
        return put("database", database);
    }

    /** Table or collection name. On PostgreSQL with its schema : "public.orders". */
    public RemoveByQuery collection(String collection) {
        return put("collection", collection);
    }

    /** Same as collection. */
    public RemoveByQuery table(String table) {
        return put("table", table);
    }

    /**
     * If true, it will not throw cycle error.
     *
     * <p>true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     * themselves.
     *
     * <p>false = Default in Events &amp; pre hooks &amp; post hooks.
     *
     * <p>If utility class is called from default true category like custom API, it is true, otherwise false.
     */
    public RemoveByQuery noCycle(boolean noCycle) {
        return put("noCycle", noCycle);
    }

    /** Default: true, If true, it will skip pre hook &amp; post hook running. */
    public RemoveByQuery skipHookRunning(boolean skipHookRunning) {
        return put("skipHookRunning", skipHookRunning);
    }

    /** Headers of the call : x-am-response-case, x-am-cache-control... */
    public RemoveByQuery headers(Map<String, ?> headers) {
        return put("headers", headers);
    }

    /** The rows to remove. Without it, or with {@code {}}, every row of the table. */
    public RemoveByQuery find(Map<String, ?> find) {
        return put("find", find);
    }

    /**
     * Default false : only {@code deletedRowsCount} is returned. true : {@code deletedRows} and {@code
     * ids} too, the rows read before they go.
     */
    public RemoveByQuery returnData(boolean returnData) {
        return put("returnData", returnData);
    }
}
