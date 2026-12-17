// What a call of g.sys answers, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;
import java.util.Map;

/** What {@code updateMany} answers. */
public final class UpdateManyResult extends JsonObject {
    private static final long serialVersionUID = 1L;

    /** Made of the keys of an object of JSON, as they are. */
    public UpdateManyResult(Map<String, ?> keys) {
        super(keys);
    }

    /** What the backend answered, as this : without keys when it answered no object. */
    static UpdateManyResult of(Object answered) {
        return new UpdateManyResult(Read.object(answered));
    }

    /** When actual update operation happens, it has value greater than 0 */
    public long getUpdatedRowsCount() {
        return getLong("updatedRowsCount");
    }

    /** With {@code returnData: true} : the rows {@code find} matched, as they are after the update. */
    public List<JsonObject> getUpdatedRows() {
        return getObjects("updatedRows");
    }
}
