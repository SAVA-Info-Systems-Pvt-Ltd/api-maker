// What a call of g.sys answers, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;
import java.util.function.Function;

/** The whole answer of a call : whether it succeeded, its data or its errors, its status code. */
public final class ApiResponse<T> extends JsonObject {
    private static final long serialVersionUID = 1L;

    private final transient Function<Object, T> data;

    /** For the calls of g.sys : what the backend answered, and how its {@code data} is read. */
    ApiResponse(Object answered, Function<Object, T> data) {
        super(Read.object(answered));
        this.data = data;
    }

    /** What the API answers. */
    public T getData() {
        return data.apply(get("data"));
    }

    /** With getTotalCount : the rows the filter matches, before skip and limit. */
    public long getTotalCount() {
        return getLong("totalCount");
    }

    /** The answer encrypted, when the request asks for it ({@code x-am-get-encrypted-data}). */
    public String getEncryptedData() {
        return getString("encryptedData");
    }

    /** The errors of the call : it failed. */
    public List<ResponseError> getErrors() {
        return Read.list(get("errors"), ResponseError::of);
    }

    /** The lines the code of the API logged. */
    public List<Object> getLogs() {
        return getList("logs");
    }

    /** How the call ran : the time it took, who ran its code. */
    public JsonObject getMeta() {
        return getObject("meta");
    }

    /** The stack traces of the errors, where the API gives them. */
    public List<Object> getStackTraceErrors() {
        return getList("stackTraceErrors");
    }

    /** The HTTP status code of the answer. */
    public long getStatusCode() {
        return getLong("statusCode");
    }

    /** Whether the call succeeded. */
    public boolean isSuccess() {
        return getBoolean("success");
    }

    /** The warnings of the call : it succeeded, and has something to say. */
    public List<ResponseError> getWarnings() {
        return Read.list(get("warnings"), ResponseError::of);
    }
}
