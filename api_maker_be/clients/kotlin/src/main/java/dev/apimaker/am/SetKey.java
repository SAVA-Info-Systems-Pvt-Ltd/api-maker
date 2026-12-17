// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * One key {@code setKeys} writes.
 *
 * <p>{@code new SetKey("captcha:42", "4821")}
 */
public final class SetKey extends Params<SetKey> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public SetKey() {
    }

    /** Made with what it is about : {@code key}, {@code value}. A value which is null is left out. */
    public SetKey(String key, String value) {
        key(key);
        value(value);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public SetKey(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * The key.
     *
     * <p>Required.
     */
    public SetKey key(String key) {
        return put("key", key);
    }

    /** Its value, a text. */
    public SetKey value(String value) {
        return put("value", value);
    }

    /** The seconds before the key expires. */
    public SetKey ttl(long ttl) {
        return put("ttl", ttl);
    }

    /** true : the key is written only when it does not exist yet. Together with a ttl. */
    public SetKey nx(boolean nx) {
        return put("NX", nx);
    }
}
