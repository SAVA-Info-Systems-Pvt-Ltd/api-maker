// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * What {@code getById} takes : the table, and the id of the row.
 *
 * <p>{@code new GetById("mongodb", "shop", "products", 1)}
 */
public final class GetById extends Params<GetById> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public GetById() {
    }

    /**
     * Made with what it is about : {@code instance}, {@code database}, {@code collection}. A value which
     * is null is left out.
     */
    public GetById(String instance, String database, String collection) {
        instance(instance);
        database(database);
        collection(collection);
    }

    /**
     * Made with what it is about : {@code instance}, {@code database}, {@code collection}, {@code id}. A
     * value which is null is left out.
     */
    public GetById(String instance, String database, String collection, Object id) {
        instance(instance);
        database(database);
        collection(collection);
        id(id);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public GetById(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Instance name.
     *
     * <p>Required.
     */
    public GetById instance(String instance) {
        return put("instance", instance);
    }

    /** Database name. */
    public GetById database(String database) {
        return put("database", database);
    }

    /** Table or collection name. On PostgreSQL with its schema : "public.orders". */
    public GetById collection(String collection) {
        return put("collection", collection);
    }

    /** Same as collection. */
    public GetById table(String table) {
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
    public GetById noCycle(boolean noCycle) {
        return put("noCycle", noCycle);
    }

    /** Default: true, If true, it will skip pre hook &amp; post hook running. */
    public GetById skipHookRunning(boolean skipHookRunning) {
        return put("skipHookRunning", skipHookRunning);
    }

    /** Headers of the call : x-am-response-case, x-am-cache-control... */
    public GetById headers(Map<String, ?> headers) {
        return put("headers", headers);
    }

    /**
     * Value of the primary key, or of the column {@code primaryKey}.
     *
     * <p>Required.
     */
    public GetById id(Object id) {
        return put("id", id);
    }

    /** Another column to find the row by. */
    public GetById primaryKey(String primaryKey) {
        return put("primaryKey", primaryKey);
    }

    /** "first_name,last_name", "-password" (everything but), or {@code { first_name: 1 }}. */
    public GetById select(Object select) {
        return put("select", select);
    }

    /**
     * Replaces the ids of columns by the related rows : {@code [{ s_key: 'customer_id', t_col:
     * 'customers' }]}.
     */
    public GetById deep(Object deep) {
        return put("deep", deep);
    }
}
