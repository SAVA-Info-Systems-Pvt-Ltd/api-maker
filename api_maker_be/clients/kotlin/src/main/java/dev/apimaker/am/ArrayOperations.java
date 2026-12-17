// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;
import java.util.Map;

/**
 * What {@code arrayOperations} takes : the collection, which of its rows change, and what is done to
 * their lists.
 *
 * <p>{@code new ArrayOperations("mongodb", "shop", "products")}
 */
public final class ArrayOperations extends Params<ArrayOperations> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public ArrayOperations() {
    }

    /**
     * Made with what it is about : {@code instance}, {@code database}, {@code collection}. A value which
     * is null is left out.
     */
    public ArrayOperations(String instance, String database, String collection) {
        instance(instance);
        database(database);
        collection(collection);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public ArrayOperations(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Instance name.
     *
     * <p>Required.
     */
    public ArrayOperations instance(String instance) {
        return put("instance", instance);
    }

    /** Database name. */
    public ArrayOperations database(String database) {
        return put("database", database);
    }

    /** Table or collection name. On PostgreSQL with its schema : "public.orders". */
    public ArrayOperations collection(String collection) {
        return put("collection", collection);
    }

    /** Same as collection. */
    public ArrayOperations table(String table) {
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
    public ArrayOperations noCycle(boolean noCycle) {
        return put("noCycle", noCycle);
    }

    /** Default: true, If true, it will skip pre hook &amp; post hook running. */
    public ArrayOperations skipHookRunning(boolean skipHookRunning) {
        return put("skipHookRunning", skipHookRunning);
    }

    /** Headers of the call : x-am-response-case, x-am-cache-control... */
    public ArrayOperations headers(Map<String, ?> headers) {
        return put("headers", headers);
    }

    /**
     * The rows to change.
     *
     * <p>Required.
     */
    public ArrayOperations find(Map<String, ?> find) {
        return put("find", find);
    }

    /**
     * The fields of the rows to answer with. Not sent by g.sys.db.arrayOperations : its rows hold {@code
     * _id} and the changed field.
     */
    public ArrayOperations select(Object select) {
        return put("select", select);
    }

    /**
     * Run one after the other, each on every row {@code find} matches.
     *
     * <p>Required.
     */
    public ArrayOperations operations(List<ArrayOperation> operations) {
        return put("operations", operations);
    }

    /** {@code operations}, given item after item. */
    public final ArrayOperations operations(ArrayOperation... operations) {
        return put("operations", listed(operations));
    }
}
