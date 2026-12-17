// What a call of g.sys answers, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;
import java.util.Map;

/**
 * What {@code removeByQuery} answers : how many rows were removed, and with {@code returnData} the rows
 * themselves.
 */
public final class RemoveByQueryResult extends JsonObject {
    private static final long serialVersionUID = 1L;

    /** Made of the keys of an object of JSON, as they are. */
    public RemoveByQueryResult(Map<String, ?> keys) {
        super(keys);
    }

    /** What the backend answered, as this : without keys when it answered no object. */
    static RemoveByQueryResult of(Object answered) {
        return new RemoveByQueryResult(Read.object(answered));
    }

    /** With {@code returnData: true} : the removed rows, as they were. */
    public List<JsonObject> getDeletedRows() {
        return getObjects("deletedRows");
    }

    /** How many rows were removed. */
    public long getDeletedRowsCount() {
        return getLong("deletedRowsCount");
    }

    /** With {@code returnData: true} : their primary keys. */
    public List<Object> getIds() {
        return getList("ids");
    }
}
