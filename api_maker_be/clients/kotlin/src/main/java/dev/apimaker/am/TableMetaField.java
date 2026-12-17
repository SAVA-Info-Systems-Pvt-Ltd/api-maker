// What a call of g.sys answers, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/** A column of getTableMeta. */
public final class TableMetaField extends JsonObject {
    private static final long serialVersionUID = 1L;

    /** Made of the keys of an object of JSON, as they are. */
    public TableMetaField(Map<String, ?> keys) {
        super(keys);
    }

    /** What the backend answered, as this : without keys when it answered no object. */
    static TableMetaField of(Object answered) {
        return new TableMetaField(Read.object(answered));
    }

    /** The column. */
    public String getName() {
        return getString("name");
    }

    /** Its path : 'address.city' for a nested MongoDB field. */
    public String getPath() {
        return getString("path");
    }

    /** Its type ('Number', 'String'...), or the types seen in the sample on MongoDB. */
    public Object getType() {
        return get("type");
    }

    /** MongoDB : in how many of the sampled documents the field is. */
    public long getCount() {
        return getLong("count");
    }

    /** Whether a value appears twice in the sample. */
    public boolean hasDuplicates() {
        return getBoolean("has_duplicates");
    }
}
