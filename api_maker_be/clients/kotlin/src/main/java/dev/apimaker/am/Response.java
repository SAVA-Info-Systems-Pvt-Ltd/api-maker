// What g holds of a request, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;
import java.util.Map;

/** Response context object for configuring API response data. */
public class Response extends Held {
    private static final long serialVersionUID = 1L;

    /** Made of the keys of an object of JSON, as they are. */
    public Response(Map<String, ?> keys) {
        super(keys);
    }

    /** What the backend answered, as this : without keys when it answered no object. */
    static Response of(Object answered) {
        return new Response(Read.object(answered));
    }

    /**
     * HTTP status code of the response, {@code 201} or any other code (409...). Set by your code, it wins
     * over the one of the API.
     *
     * <p>Example : 200, 401, 500
     */
    public long getStatusCode() {
        return getLong("statusCode");
    }

    /** Sets {@code statusCode}. */
    public void setStatusCode(long statusCode) {
        set("statusCode", statusCode);
    }

    /**
     * Content-Type of the response : {@code text/html}, or any other type ('text/csv'...) for a text
     * output.
     *
     * <p>Default : 'application/json'
     */
    public String getContentType() {
        return getString("contentType");
    }

    /** Sets {@code contentType}. */
    public void setContentType(String contentType) {
        set("contentType", contentType);
    }

    /** Response data that will be sent to the client. This is the main payload of the API response. */
    public Object getOutput() {
        return get("output");
    }

    /** Sets {@code output}. */
    public void setOutput(Object output) {
        set("output", output);
    }

    /**
     * An object which travels with this request : what a pre hook puts in it, the API and the post hooks
     * read.
     */
    public JsonObject getShared() {
        return getObject("shared");
    }

    /** Sets {@code shared}. */
    public void setShared(Map<String, ?> shared) {
        set("shared", JsonObject.from(shared));
    }

    /**
     * Array of error objects to be returned to the client. Populated when validation or processing errors
     * occur.
     */
    public List<ResponseError> getErrors() {
        return Read.list(get("errors"), ResponseError::of);
    }

    /** Sets {@code errors}. */
    public void setErrors(List<ResponseError> errors) {
        set("errors", errors);
    }

    /**
     * Array of warning objects to be returned to the client. Populated for non-critical issues that don't
     * prevent operation completion.
     */
    public List<ResponseError> getWarnings() {
        return Read.list(get("warnings"), ResponseError::of);
    }

    /** Sets {@code warnings}. */
    public void setWarnings(List<ResponseError> warnings) {
        set("warnings", warnings);
    }

    /** Custom HTTP headers to include in the response. */
    public JsonObject getHeaders() {
        return getObject("headers");
    }

    /** Sets {@code headers}. */
    public void setHeaders(Map<String, ?> headers) {
        set("headers", JsonObject.from(headers));
    }
}
