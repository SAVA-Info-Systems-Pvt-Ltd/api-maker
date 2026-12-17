// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * What {@code query} and {@code queryByStream} take : the table, and which of its rows.
 *
 * <p>{@code new Query("mongodb", "shop", "products")}
 */
public final class Query extends Params<Query> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public Query() {
    }

    /**
     * Made with what it is about : {@code instance}, {@code database}, {@code collection}. A value which
     * is null is left out.
     */
    public Query(String instance, String database, String collection) {
        instance(instance);
        database(database);
        collection(collection);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public Query(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Instance name.
     *
     * <p>Required.
     */
    public Query instance(String instance) {
        return put("instance", instance);
    }

    /** Database name. */
    public Query database(String database) {
        return put("database", database);
    }

    /** Table or collection name. On PostgreSQL with its schema : "public.orders". */
    public Query collection(String collection) {
        return put("collection", collection);
    }

    /** Same as collection. */
    public Query table(String table) {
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
    public Query noCycle(boolean noCycle) {
        return put("noCycle", noCycle);
    }

    /** Default: true, If true, it will skip pre hook &amp; post hook running. */
    public Query skipHookRunning(boolean skipHookRunning) {
        return put("skipHookRunning", skipHookRunning);
    }

    /** Headers of the call : x-am-response-case, x-am-cache-control... */
    public Query headers(Map<String, ?> headers) {
        return put("headers", headers);
    }

    /**
     * The filter : a value per column, MongoDB operators ($gte, $in, $or...), dotted keys for related
     * tables.
     */
    public Query find(Map<String, ?> find) {
        return put("find", find);
    }

    /** "-last_update,first_name" (- for descending), or {@code { last_update: -1 }}. */
    public Query sort(Object sort) {
        return put("sort", sort);
    }

    /** Rows to leave out first. */
    public Query skip(long skip) {
        return put("skip", skip);
    }

    /** At most this many rows. */
    public Query limit(long limit) {
        return put("limit", limit);
    }

    /** "first_name,last_name", "-password" (everything but), or {@code { first_name: 1 }}. */
    public Query select(Object select) {
        return put("select", select);
    }

    /**
     * Replaces the ids of columns by the related rows : {@code [{ s_key: 'customer_id', t_col:
     * 'customers' }]}.
     */
    public Query deep(Object deep) {
        return put("deep", deep);
    }

    /** SQL databases : the columns the rows are grouped by. */
    public Query groupBy(Object groupBy) {
        return put("groupBy", groupBy);
    }

    /**
     * true : the full response holds {@code totalCount}, the rows {@code find} matches before skip and
     * limit.
     */
    public Query getTotalCount(boolean getTotalCount) {
        return put("getTotalCount", getTotalCount);
    }
}
