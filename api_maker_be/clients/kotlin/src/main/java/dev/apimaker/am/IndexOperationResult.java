// What a call of g.sys answers, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;
import java.util.Map;

/** What happened to one index of a createIndexes or dropIndexes call. */
public final class IndexOperationResult extends JsonObject {
    private static final long serialVersionUID = 1L;

    /** Made of the keys of an object of JSON, as they are. */
    public IndexOperationResult(Map<String, ?> keys) {
        super(keys);
    }

    /** What the backend answered, as this : without keys when it answered no object. */
    static IndexOperationResult of(Object answered) {
        return new IndexOperationResult(Read.object(answered));
    }

    /** Instance name. */
    public String getInstance() {
        return getString("instance");
    }

    /** Database name. */
    public String getDatabase() {
        return getString("database");
    }

    /** Table or collection name. On PostgreSQL with its schema : "public.orders". */
    public String getCollection() {
        return getString("collection");
    }

    /** Name of the index. */
    public String getName() {
        return getString("name");
    }

    /** The columns of the index. */
    public List<String> getFields() {
        return getStrings("fields");
    }

    /** CREATED, EXISTS, DROPPED, NOT_FOUND, SKIPPED or FAILED. */
    public String getStatus() {
        return getString("status");
    }

    /** The reason of a SKIPPED, the error of a FAILED, the name of the existing index of an EXISTS. */
    public String getMessage() {
        return getString("message");
    }
}
