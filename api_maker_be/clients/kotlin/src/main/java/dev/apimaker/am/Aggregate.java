// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;
import java.util.Map;

/**
 * What {@code aggregate} takes : the collection, and the stages of the pipeline.
 *
 * <p>{@code new Aggregate("mongodb", "shop", "products")}
 */
public final class Aggregate extends Params<Aggregate> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public Aggregate() {
    }

    /**
     * Made with what it is about : {@code instance}, {@code database}, {@code collection}. A value which
     * is null is left out.
     */
    public Aggregate(String instance, String database, String collection) {
        instance(instance);
        database(database);
        collection(collection);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public Aggregate(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Instance name.
     *
     * <p>Required.
     */
    public Aggregate instance(String instance) {
        return put("instance", instance);
    }

    /** Database name. */
    public Aggregate database(String database) {
        return put("database", database);
    }

    /** Table or collection name. On PostgreSQL with its schema : "public.orders". */
    public Aggregate collection(String collection) {
        return put("collection", collection);
    }

    /** Same as collection. */
    public Aggregate table(String table) {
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
    public Aggregate noCycle(boolean noCycle) {
        return put("noCycle", noCycle);
    }

    /** Default: true, If true, it will skip pre hook &amp; post hook running. */
    public Aggregate skipHookRunning(boolean skipHookRunning) {
        return put("skipHookRunning", skipHookRunning);
    }

    /** Headers of the call : x-am-response-case, x-am-cache-control... */
    public Aggregate headers(Map<String, ?> headers) {
        return put("headers", headers);
    }

    /** The pipeline, an array of stages : {@code [{ $match: { ... } }, { $group: { ... } }]}. */
    public Aggregate aggregateQuery(List<? extends Map<String, ?>> aggregateQuery) {
        return put("aggregateQuery", aggregateQuery);
    }

    /** {@code aggregateQuery}, given item after item. */
    @SafeVarargs
    @SuppressWarnings("varargs")
    public final Aggregate aggregateQuery(Map<String, ?>... aggregateQuery) {
        return put("aggregateQuery", listed(aggregateQuery));
    }
}
