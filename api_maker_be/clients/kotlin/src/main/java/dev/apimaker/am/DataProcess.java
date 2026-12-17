// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * A value copied between the calls of {@code callExternalApi}.
 *
 * <p>{@code new DataProcess("saveApi.output.body.id", "setApi.body.customerId")}
 */
public final class DataProcess extends Params<DataProcess> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public DataProcess() {
    }

    /** Made with what it is about : {@code from}, {@code to}. A value which is null is left out. */
    public DataProcess(String from, String to) {
        from(from);
        to(to);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public DataProcess(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Source path for data extraction.
     *
     * <p>Example : '1.resp.id' - Get 'id' from response of API call with id='1'
     */
    public DataProcess from(String from) {
        return put("from", from);
    }

    /**
     * Destination path for data placement.
     *
     * <p>Example : 'body.orderId' - Set 'orderId' in request body
     */
    public DataProcess to(String to) {
        return put("to", to);
    }
}
