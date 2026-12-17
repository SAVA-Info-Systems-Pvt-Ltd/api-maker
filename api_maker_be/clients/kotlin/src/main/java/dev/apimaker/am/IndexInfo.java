// What a call of g.sys answers, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/** An index of a table or collection, the same shape on every database. */
public final class IndexInfo extends JsonObject {
    private static final long serialVersionUID = 1L;

    /** Made of the keys of an object of JSON, as they are. */
    public IndexInfo(Map<String, ?> keys) {
        super(keys);
    }

    /** What the backend answered, as this : without keys when it answered no object. */
    static IndexInfo of(Object answered) {
        return new IndexInfo(Read.object(answered));
    }

    /** Name of the index. */
    public String getName() {
        return getString("name");
    }

    /** field -&gt; 1 (ascending), -1 (descending), or the kind of key on MongoDB ("hashed", "text"). */
    public JsonObject getKey() {
        return getObject("key");
    }

    /** Whether no two rows may hold the same values in its columns. */
    public boolean isUnique() {
        return getBoolean("unique");
    }

    /** PostgreSQL : btree, hash, gin... */
    public String getMethod() {
        return getString("method");
    }
}
