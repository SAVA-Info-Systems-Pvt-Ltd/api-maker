// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * What {@code runCustomApi} takes : the custom API, and the request it is run with.
 *
 * <p>{@code new RunCustomApi("orders")}
 */
public final class RunCustomApi extends Params<RunCustomApi> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public RunCustomApi() {
    }

    /** Made with what it is about : {@code name}. A value which is null is left out. */
    public RunCustomApi(String name) {
        name(name);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public RunCustomApi(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Name of the custom API.
     *
     * <p>Required.
     */
    public RunCustomApi name(String name) {
        return put("name", name);
    }

    /**
     * Version of the API to run ({@code version} or {@code name} of the version). Default : the code the
     * API serves now.
     */
    public RunCustomApi version(String version) {
        return put("version", version);
    }

    /** The body of the request the API is run with. */
    public RunCustomApi body(Object body) {
        return put("body", body);
    }

    /** Its query parameters. */
    public RunCustomApi query(Object query) {
        return put("query", query);
    }

    /** Path parameters of the API. */
    public RunCustomApi params(Object params) {
        return put("params", params);
    }

    /** Its headers. */
    public RunCustomApi headers(Map<String, ?> headers) {
        return put("headers", headers);
    }
}
