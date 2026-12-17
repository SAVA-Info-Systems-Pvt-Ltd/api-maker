// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;
import java.util.Map;

/**
 * What {@code createIndexes} takes : the indexes to create.
 *
 * <p>{@code new CreateIndexes()}
 */
public final class CreateIndexes extends Params<CreateIndexes> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public CreateIndexes() {
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public CreateIndexes(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * The indexes to create.
     *
     * <p>Required.
     */
    public CreateIndexes indexes(List<IndexDefinition> indexes) {
        return put("indexes", indexes);
    }

    /** {@code indexes}, given item after item. */
    public final CreateIndexes indexes(IndexDefinition... indexes) {
        return put("indexes", listed(indexes));
    }

    /**
     * Default true : an index which exists already (same name, or same fields) is reported as EXISTS, not
     * created twice.
     */
    public CreateIndexes ifNotExists(boolean ifNotExists) {
        return put("ifNotExists", ifNotExists);
    }

    /**
     * Default true : a failed index does not stop the others, its result says FAILED. False : the first
     * failure throws.
     */
    public CreateIndexes continueOnError(boolean continueOnError) {
        return put("continueOnError", continueOnError);
    }

    /**
     * Default true : a field the database can not put in a plain index (TEXT, BLOB, JSON...) makes the
     * index SKIPPED instead of FAILED.
     */
    public CreateIndexes skipUnindexable(boolean skipUnindexable) {
        return put("skipUnindexable", skipUnindexable);
    }

    /**
     * Who asks, for the index log : "MIGRATION_SCRIPT" from a migration script, "SYSTEM_API" when
     * missing.
     */
    public CreateIndexes source(String source) {
        return put("source", source);
    }
}
