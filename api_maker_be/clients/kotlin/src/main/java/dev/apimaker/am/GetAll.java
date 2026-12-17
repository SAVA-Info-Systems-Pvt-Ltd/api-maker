// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * What {@code getAll} and {@code getAllByStream} take : the table, and which of its rows.
 *
 * <p>{@code new GetAll("mongodb", "shop", "products")}
 */
public final class GetAll extends Params<GetAll> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public GetAll() {
    }

    /**
     * Made with what it is about : {@code instance}, {@code database}, {@code collection}. A value which
     * is null is left out.
     */
    public GetAll(String instance, String database, String collection) {
        instance(instance);
        database(database);
        collection(collection);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public GetAll(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Instance name.
     *
     * <p>Required.
     */
    public GetAll instance(String instance) {
        return put("instance", instance);
    }

    /** Database name. */
    public GetAll database(String database) {
        return put("database", database);
    }

    /** Table or collection name. On PostgreSQL with its schema : "public.orders". */
    public GetAll collection(String collection) {
        return put("collection", collection);
    }

    /** Same as collection. */
    public GetAll table(String table) {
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
    public GetAll noCycle(boolean noCycle) {
        return put("noCycle", noCycle);
    }

    /** Default: true, If true, it will skip pre hook &amp; post hook running. */
    public GetAll skipHookRunning(boolean skipHookRunning) {
        return put("skipHookRunning", skipHookRunning);
    }

    /** Headers of the call : x-am-response-case, x-am-cache-control... */
    public GetAll headers(Map<String, ?> headers) {
        return put("headers", headers);
    }

    /**
     * The filter : a value per column, MongoDB operators ($gte, $in, $or...), dotted keys for related
     * tables.
     */
    public GetAll find(Map<String, ?> find) {
        return putUnder("queryParams", "find", find);
    }

    /** Rows to leave out first. */
    public GetAll skip(long skip) {
        return putUnder("queryParams", "skip", skip);
    }

    /** At most this many rows. */
    public GetAll limit(long limit) {
        return putUnder("queryParams", "limit", limit);
    }

    /** "-last_update,first_name" (- for descending), or {@code { last_update: -1 }}. */
    public GetAll sort(Object sort) {
        return putUnder("queryParams", "sort", sort);
    }

    /** "first_name,last_name", "-password" (everything but), or {@code { first_name: 1 }}. */
    public GetAll select(Object select) {
        return putUnder("queryParams", "select", select);
    }

    /**
     * Replaces the ids of columns by the related rows : {@code [{ s_key: 'customer_id', t_col:
     * 'customers' }]}.
     */
    public GetAll deep(Object deep) {
        return putUnder("queryParams", "deep", deep);
    }

    /**
     * true : the full response holds {@code totalCount}, the rows {@code find} matches before skip and
     * limit.
     */
    public GetAll getTotalCount(boolean getTotalCount) {
        return putUnder("queryParams", "getTotalCount", getTotalCount);
    }
}
