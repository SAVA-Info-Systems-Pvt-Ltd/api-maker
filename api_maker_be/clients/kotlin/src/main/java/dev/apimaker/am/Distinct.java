// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * What {@code distinct} and {@code distinctQuery} take : the table, and the column whose values are asked
 * for.
 *
 * <p>{@code new Distinct("mongodb", "shop", "products", "category")}
 */
public final class Distinct extends Params<Distinct> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public Distinct() {
    }

    /**
     * Made with what it is about : {@code instance}, {@code database}, {@code collection}. A value which
     * is null is left out.
     */
    public Distinct(String instance, String database, String collection) {
        instance(instance);
        database(database);
        collection(collection);
    }

    /**
     * Made with what it is about : {@code instance}, {@code database}, {@code collection}, {@code
     * distinctField}. A value which is null is left out.
     */
    public Distinct(String instance, String database, String collection, String distinctField) {
        instance(instance);
        database(database);
        collection(collection);
        distinctField(distinctField);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public Distinct(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Instance name.
     *
     * <p>Required.
     */
    public Distinct instance(String instance) {
        return put("instance", instance);
    }

    /** Database name. */
    public Distinct database(String database) {
        return put("database", database);
    }

    /** Table or collection name. On PostgreSQL with its schema : "public.orders". */
    public Distinct collection(String collection) {
        return put("collection", collection);
    }

    /** Same as collection. */
    public Distinct table(String table) {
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
    public Distinct noCycle(boolean noCycle) {
        return put("noCycle", noCycle);
    }

    /** Default: true, If true, it will skip pre hook &amp; post hook running. */
    public Distinct skipHookRunning(boolean skipHookRunning) {
        return put("skipHookRunning", skipHookRunning);
    }

    /** Headers of the call : x-am-response-case, x-am-cache-control... */
    public Distinct headers(Map<String, ?> headers) {
        return put("headers", headers);
    }

    /**
     * The column, or the columns of a combination : "first_name,pincode".
     *
     * <p>Required.
     */
    public Distinct distinctField(String distinctField) {
        return put("distinctField", distinctField);
    }

    /** 'asc' (default) or 'desc', one per column : "asc,desc". Also 1 / -1, true / false. */
    public Distinct order(Object order) {
        return put("order", order);
    }

    /** The rows to look at (distinctQuery). */
    public Distinct find(Map<String, ?> find) {
        return put("find", find);
    }
}
