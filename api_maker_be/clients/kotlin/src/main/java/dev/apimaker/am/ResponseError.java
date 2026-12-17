// What a call of g.sys answers, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;
import java.util.Map;

/** Error or warning details returned in API responses. */
public final class ResponseError extends JsonObject {
    private static final long serialVersionUID = 1L;

    /** Made of the keys of an object of JSON, as they are. */
    public ResponseError(Map<String, ?> keys) {
        super(keys);
    }

    /** What the backend answered, as this : without keys when it answered no object. */
    static ResponseError of(Object answered) {
        return new ResponseError(Read.object(answered));
    }

    /** Error type classification. */
    public String getType() {
        return getString("type");
    }

    /** Field name where the error occurred. */
    public String getField() {
        return getString("field");
    }

    /** Human-readable error message. */
    public String getMessage() {
        return getString("message");
    }

    /** Suggested action to resolve the error or issue. */
    public String getAction() {
        return getString("action");
    }

    /** The actual value that caused the error. */
    public Object getValue() {
        return get("value");
    }

    /** HTTP status code associated with this error. */
    public long getCode() {
        return getLong("code");
    }

    /** System-generated technical error message. */
    public String getSystemMessage() {
        return getString("systemMessage");
    }

    /** Array index where error occurred (for batch operations). */
    public long getDataIndex() {
        return getLong("dataIndex");
    }

    /** Stack trace information (may be present for debugging). */
    public Object getStack() {
        return get("stack");
    }

    /** Sequence of API calls leading to this error. */
    public List<String> getApiCallSequence() {
        return getStrings("apiCallSequence");
    }
}
