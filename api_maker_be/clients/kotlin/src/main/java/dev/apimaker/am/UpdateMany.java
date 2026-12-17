// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * What {@code updateMany} takes : the table, which of its rows change, and their new values.
 *
 * <p>{@code new UpdateMany("mongodb", "shop", "products")}
 */
public final class UpdateMany extends Params<UpdateMany> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public UpdateMany() {
    }

    /**
     * Made with what it is about : {@code instance}, {@code database}, {@code collection}. A value which
     * is null is left out.
     */
    public UpdateMany(String instance, String database, String collection) {
        instance(instance);
        database(database);
        collection(collection);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public UpdateMany(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Instance name.
     *
     * <p>Required.
     */
    public UpdateMany instance(String instance) {
        return put("instance", instance);
    }

    /** Database name. */
    public UpdateMany database(String database) {
        return put("database", database);
    }

    /** Table or collection name. On PostgreSQL with its schema : "public.orders". */
    public UpdateMany collection(String collection) {
        return put("collection", collection);
    }

    /** Same as collection. */
    public UpdateMany table(String table) {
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
    public UpdateMany noCycle(boolean noCycle) {
        return put("noCycle", noCycle);
    }

    /** Default: true, If true, it will skip pre hook &amp; post hook running. */
    public UpdateMany skipHookRunning(boolean skipHookRunning) {
        return put("skipHookRunning", skipHookRunning);
    }

    /** Headers of the call : x-am-response-case, x-am-cache-control... */
    public UpdateMany headers(Map<String, ?> headers) {
        return put("headers", headers);
    }

    /**
     * The rows to change. {@code {}} : every row.
     *
     * <p>Required.
     */
    public UpdateMany find(Map<String, ?> find) {
        return put("find", find);
    }

    /**
     * The columns to change, with their new values.
     *
     * <p>Required.
     */
    public UpdateMany updateData(Object updateData) {
        return put("updateData", updateData);
    }

    /**
     * Default false. true : {@code updatedRows} is returned too, the rows {@code find} matched as they
     * are after the update.
     */
    public UpdateMany returnData(boolean returnData) {
        return put("returnData", returnData);
    }
}
