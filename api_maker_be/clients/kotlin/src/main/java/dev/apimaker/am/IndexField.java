// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * A column of an index of {@code createIndexes}.
 *
 * <p>{@code new IndexField("email")}
 */
public final class IndexField extends Params<IndexField> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public IndexField() {
    }

    /** Made with what it is about : {@code name}. A value which is null is left out. */
    public IndexField(String name) {
        name(name);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public IndexField(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Column of a table, or field of a collection ("address.city" reaches into a document on MongoDB).
     *
     * <p>Required.
     */
    public IndexField name(String name) {
        return put("name", name);
    }

    /** ASC (when missing) or DESC ; HASHED and TEXT on MongoDB only. */
    public IndexField order(String order) {
        return put("order", order);
    }

    /** PostgreSQL only : NULLS FIRST instead of NULLS LAST. */
    public IndexField nullsFirst(boolean nullsFirst) {
        return put("nullsFirst", nullsFirst);
    }
}
