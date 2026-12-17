// What a call of g.sys answers, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/** What {@code callExternalApi} answers : the answer of the API it called. */
public final class ExternalApiResponse extends JsonObject {
    private static final long serialVersionUID = 1L;

    /** Made of the keys of an object of JSON, as they are. */
    public ExternalApiResponse(Map<String, ?> keys) {
        super(keys);
    }

    /** What the backend answered, as this : without keys when it answered no object. */
    static ExternalApiResponse of(Object answered) {
        return new ExternalApiResponse(Read.object(answered));
    }

    /** The HTTP status code the API answered with. */
    public long getStatusCode() {
        return getLong("statusCode");
    }

    /** The headers of its answer. */
    public JsonObject getHeaders() {
        return getObject("headers");
    }

    /**
     * The body of its answer, parsed when it is JSON. With {@code responseType} : its text, its Base64,
     * or its bytes. {@code null} for a {@code download} which was saved.
     */
    public Object getBody() {
        return get("body");
    }

    /** Whether the status says that the request went well : 200 to 299. */
    public boolean isOk() {
        return getBoolean("ok");
    }

    /**
     * The URL the answer came from, when redirects are followed ({@code followRedirects}, {@code
     * download}).
     */
    public String getUrl() {
        return getString("url");
    }

    /** Whether a redirect was followed on the way to the answer, when redirects are followed. */
    public boolean isRedirected() {
        return getBoolean("redirected");
    }

    /** How many times the request was sent, when {@code retry} is asked for. */
    public long getAttempts() {
        return getLong("attempts");
    }

    /** The file the body of the answer was saved as ({@code download}). */
    public JsonObject getFile() {
        return getObject("file");
    }

    /**
     * Why the call failed, for a call which may fail ({@code allowFailure}) : its {@code message}, and
     * its {@code code} when it has one.
     */
    public ResponseError getError() {
        return ResponseError.of(get("error"));
    }
}
