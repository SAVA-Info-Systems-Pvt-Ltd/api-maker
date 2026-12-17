// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * What {@code getIndexes} takes : the table whose indexes are asked for.
 *
 * <p>{@code new GetIndexes("mongodb", "shop", "products")}
 */
public final class GetIndexes extends Params<GetIndexes> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public GetIndexes() {
    }

    /**
     * Made with what it is about : {@code instance}, {@code database}, {@code collection}. A value which
     * is null is left out.
     */
    public GetIndexes(String instance, String database, String collection) {
        instance(instance);
        database(database);
        collection(collection);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public GetIndexes(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Instance name.
     *
     * <p>Required.
     */
    public GetIndexes instance(String instance) {
        return put("instance", instance);
    }

    /**
     * Database name.
     *
     * <p>Required.
     */
    public GetIndexes database(String database) {
        return put("database", database);
    }

    /** Table or collection name. On PostgreSQL with its schema : "public.orders". */
    public GetIndexes collection(String collection) {
        return put("collection", collection);
    }

    /** Same as collection. */
    public GetIndexes table(String table) {
        return put("table", table);
    }
}
