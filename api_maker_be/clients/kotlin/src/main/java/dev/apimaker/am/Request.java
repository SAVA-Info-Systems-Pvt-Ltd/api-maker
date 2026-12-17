// What g holds of a request, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/** Request context object containing all incoming request data. */
public class Request extends Held {
    private static final long serialVersionUID = 1L;

    /** Made of the keys of an object of JSON, as they are. */
    public Request(Map<String, ?> keys) {
        super(keys);
    }

    /** What the backend answered, as this : without keys when it answered no object. */
    static Request of(Object answered) {
        return new Request(Read.object(answered));
    }

    /** The request headers, names in lower case. A pre hook can change them for the rest of the call. */
    public JsonObject getHeaders() {
        return getObject("headers");
    }

    /** Sets {@code headers}. */
    public void setHeaders(Map<String, ?> headers) {
        set("headers", JsonObject.from(headers));
    }

    /** The path parameters : instanceName, database, collection, id, primaryKey... */
    public JsonObject getParams() {
        return getObject("params");
    }

    /** Sets {@code params}. */
    public void setParams(Map<String, ?> params) {
        set("params", JsonObject.from(params));
    }

    /**
     * The query parameters as an object. For the APIs of a table they are parsed already (find, select,
     * sort, skip, limit, deep...), and a pre hook can change them : that is how row level security is
     * done.
     */
    public JsonObject getQuery() {
        return getObject("query");
    }

    /** Sets {@code query}. */
    public void setQuery(Map<String, ?> query) {
        set("query", JsonObject.from(query));
    }

    /** The request body. A pre hook can change it. */
    public JsonObject getBody() {
        return getObject("body");
    }

    /** Sets {@code body}. */
    public void setBody(Map<String, ?> body) {
        set("body", JsonObject.from(body));
    }

    /** The data of the event, in an event listener. */
    public Object getEventData() {
        return get("eventData");
    }

    /** Sets {@code eventData}. */
    public void setEventData(Object eventData) {
        set("eventData", eventData);
    }

    /**
     * The opened tokens of the call : the API user, the person of a DB token generator, Google, AWS,
     * Azure...
     */
    public JsonObject getAuth() {
        return getObject("auth");
    }

    /** Sets {@code auth}. */
    public void setAuth(Map<String, ?> auth) {
        set("auth", JsonObject.from(auth));
    }

    /** Which API runs : its url, category, method, id and name. */
    public JsonObject getReqInfo() {
        return getObject("reqInfo");
    }

    /** Sets {@code reqInfo}. */
    public void setReqInfo(Map<String, ?> reqInfo) {
        set("reqInfo", JsonObject.from(reqInfo));
    }

    /**
     * In a scheduler : this run among the runs of the same moment. A scheduler which runs on every server
     * (or in every runner) starts several runs at once : {@code worker} and {@code workers} give each its
     * share of the work. Not there in other code.
     */
    public JsonObject getScheduler() {
        return getObject("scheduler");
    }

    /** Sets {@code scheduler}. */
    public void setScheduler(Map<String, ?> scheduler) {
        set("scheduler", JsonObject.from(scheduler));
    }

    /**
     * Indicates whether the request originates from an actual end user. Will be {@code true} for direct
     * user requests, {@code false} for internal code execution (e.g., custom API calls, AM UI
     * operations).
     */
    public boolean isApiRequestFromUser() {
        return getBoolean("isApiRequestFromUser");
    }

    /** Sets {@code isApiRequestFromUser}. */
    public void setApiRequestFromUser(boolean isApiRequestFromUser) {
        set("isApiRequestFromUser", isApiRequestFromUser);
    }

    /**
     * The body as it came, in Base64 : only for a custom API whose settings say {@code keepRawBody:
     * true}.
     */
    public String getRawBody() {
        return getString("rawBody");
    }

    /** Sets {@code rawBody}. */
    public void setRawBody(String rawBody) {
        set("rawBody", rawBody);
    }
}
