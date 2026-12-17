// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;
import java.util.Map;

/**
 * What {@code dropIndexes} takes : the table, and the names of its indexes to drop.
 *
 * <p>{@code new DropIndexes("mongodb", "shop", "products")}
 */
public final class DropIndexes extends Params<DropIndexes> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public DropIndexes() {
    }

    /**
     * Made with what it is about : {@code instance}, {@code database}, {@code collection}. A value which
     * is null is left out.
     */
    public DropIndexes(String instance, String database, String collection) {
        instance(instance);
        database(database);
        collection(collection);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public DropIndexes(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Instance name.
     *
     * <p>Required.
     */
    public DropIndexes instance(String instance) {
        return put("instance", instance);
    }

    /**
     * Database name.
     *
     * <p>Required.
     */
    public DropIndexes database(String database) {
        return put("database", database);
    }

    /** Table or collection name. On PostgreSQL with its schema : "public.orders". */
    public DropIndexes collection(String collection) {
        return put("collection", collection);
    }

    /** Same as collection. */
    public DropIndexes table(String table) {
        return put("table", table);
    }

    /**
     * Names of the indexes to drop.
     *
     * <p>Required.
     */
    public DropIndexes indexes(List<String> indexes) {
        return put("indexes", indexes);
    }

    /** {@code indexes}, given item after item. */
    public final DropIndexes indexes(String... indexes) {
        return put("indexes", listed(indexes));
    }

    /** Default true : a missing index is reported as NOT_FOUND. */
    public DropIndexes ifExists(boolean ifExists) {
        return put("ifExists", ifExists);
    }

    /** Default true. */
    public DropIndexes continueOnError(boolean continueOnError) {
        return put("continueOnError", continueOnError);
    }
}
