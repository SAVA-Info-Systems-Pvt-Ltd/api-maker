// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * What {@code getTableMeta} takes : the table whose columns are asked for.
 *
 * <p>{@code new GetTableMeta("mongodb", "shop", "products")}
 */
public final class GetTableMeta extends Params<GetTableMeta> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public GetTableMeta() {
    }

    /**
     * Made with what it is about : {@code instance}, {@code database}, {@code collection}. A value which
     * is null is left out.
     */
    public GetTableMeta(String instance, String database, String collection) {
        instance(instance);
        database(database);
        collection(collection);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public GetTableMeta(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Instance name.
     *
     * <p>Required.
     */
    public GetTableMeta instance(String instance) {
        return put("instance", instance);
    }

    /** Database name. */
    public GetTableMeta database(String database) {
        return put("database", database);
    }

    /** Table or collection name. On PostgreSQL with its schema : "public.orders". */
    public GetTableMeta collection(String collection) {
        return put("collection", collection);
    }

    /** Same as collection. */
    public GetTableMeta table(String table) {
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
    public GetTableMeta noCycle(boolean noCycle) {
        return put("noCycle", noCycle);
    }

    /** Default: true, If true, it will skip pre hook &amp; post hook running. */
    public GetTableMeta skipHookRunning(boolean skipHookRunning) {
        return put("skipHookRunning", skipHookRunning);
    }
}
