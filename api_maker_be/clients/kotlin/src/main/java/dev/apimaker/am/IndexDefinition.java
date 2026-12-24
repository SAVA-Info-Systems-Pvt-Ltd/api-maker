// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;
import java.util.Map;

/**
 * An index of {@code createIndexes}, in the words every database understands.
 *
 * <p>{@code new IndexDefinition("mongodb", "shop", "products")}
 */
public final class IndexDefinition extends Params<IndexDefinition> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public IndexDefinition() {
    }

    /**
     * Made with what it is about : {@code instance}, {@code database}, {@code collection}. A value which
     * is null is left out.
     */
    public IndexDefinition(String instance, String database, String collection) {
        instance(instance);
        database(database);
        collection(collection);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public IndexDefinition(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Instance name.
     *
     * <p>Required.
     */
    public IndexDefinition instance(String instance) {
        return put("instance", instance);
    }

    /**
     * Database name.
     *
     * <p>Required.
     */
    public IndexDefinition database(String database) {
        return put("database", database);
    }

    /** Table or collection. On PostgreSQL with its schema : "public.orders". */
    public IndexDefinition collection(String collection) {
        return put("collection", collection);
    }

    /** Same as collection, for those who think in tables. */
    public IndexDefinition table(String table) {
        return put("table", table);
    }

    /** Given to the index. When missing a deterministic one is built from the table and the fields. */
    public IndexDefinition name(String name) {
        return put("name", name);
    }

    /**
     * The columns of the index, in their order.
     *
     * <p>Required.
     */
    public IndexDefinition fields(List<IndexField> fields) {
        return put("fields", fields);
    }

    /** {@code fields}, given item after item. */
    public final IndexDefinition fields(IndexField... fields) {
        return put("fields", listed(fields));
    }

    /** true : no two rows may hold the same values in the columns of the index. */
    public IndexDefinition unique(boolean unique) {
        return put("unique", unique);
    }

    /**
     * The rows the index holds, when it does not hold them all : columns with the values they have,
     * joined by and. "One open operation per environment" is a unique index on the environment with {
     * state: 'OPEN' }. Compared with $eq, $ne, $gt, $gte, $lt, $lte, $in and $exists ; null is a column
     * without a value. MongoDB and PostgreSQL keep it for every index, MySQL and MariaDB for a unique
     * one.
     */
    public IndexDefinition where(Map<String, ?> where) {
        return put("where", where);
    }

    /**
     * Kind of index of the database : MySQL and MariaDB FULLTEXT or SPATIAL, PostgreSQL btree, hash,
     * gist, gin, spgist or brin. A plain index when missing.
     */
    public IndexDefinition type(String type) {
        return put("type", type);
    }

    /** MySQL and MariaDB only : BTREE or HASH. */
    public IndexDefinition method(String method) {
        return put("method", method);
    }
}
