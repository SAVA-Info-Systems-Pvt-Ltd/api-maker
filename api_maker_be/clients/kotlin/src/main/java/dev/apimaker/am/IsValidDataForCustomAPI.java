// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * What {@code isValidDataForCustomAPI} takes : the custom API, and the data its schema checks.
 *
 * <p>{@code new IsValidDataForCustomAPI("orders")}
 */
public final class IsValidDataForCustomAPI extends Params<IsValidDataForCustomAPI> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public IsValidDataForCustomAPI() {
    }

    /** Made with what it is about : {@code name}. A value which is null is left out. */
    public IsValidDataForCustomAPI(String name) {
        name(name);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public IsValidDataForCustomAPI(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Name of the custom API.
     *
     * <p>Required.
     */
    public IsValidDataForCustomAPI name(String name) {
        return put("name", name);
    }

    /**
     * The data to check.
     *
     * <p>Required.
     */
    public IsValidDataForCustomAPI data(Object data) {
        return put("data", data);
    }

    /**
     * 'BODY' : against the schema of the body of the API. 'QUERY_PARAMS' : against the schema of its
     * query params.
     *
     * <p>Required.
     */
    public IsValidDataForCustomAPI type(String type) {
        return put("type", type);
    }
}
