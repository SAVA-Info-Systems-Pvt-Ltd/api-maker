// What a call of g.sys answers, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;
import java.util.Map;

/** The whole answer of a custom API a test runs. */
public final class RunCustomApiResponse extends JsonObject {
    private static final long serialVersionUID = 1L;

    /** Made of the keys of an object of JSON, as they are. */
    public RunCustomApiResponse(Map<String, ?> keys) {
        super(keys);
    }

    /** What the backend answered, as this : without keys when it answered no object. */
    static RunCustomApiResponse of(Object answered) {
        return new RunCustomApiResponse(Read.object(answered));
    }

    /** What the API returned. */
    public Object getData() {
        return get("data");
    }

    /** The status code its code set. */
    public long getStatusCode() {
        return getLong("statusCode");
    }

    /** The headers its code set. */
    public JsonObject getHeaders() {
        return getObject("headers");
    }

    /** The lines its code logged. */
    public List<String> getLogs() {
        return getStrings("logs");
    }

    /** The warnings its code added. */
    public List<Object> getWarnings() {
        return getList("warnings");
    }

    /** What its code left in {@code g.res.shared}. */
    public Object getShared() {
        return get("shared");
    }
}
