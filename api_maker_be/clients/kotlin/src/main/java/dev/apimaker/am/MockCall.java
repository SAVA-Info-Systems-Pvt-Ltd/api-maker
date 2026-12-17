// What a call of g.sys answers, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;
import java.util.Map;

/** One call a mock answered, see {@code g.sys.test.calls()}. */
public final class MockCall extends JsonObject {
    private static final long serialVersionUID = 1L;

    /** Made of the keys of an object of JSON, as they are. */
    public MockCall(Map<String, ?> keys) {
        super(keys);
    }

    /** What the backend answered, as this : without keys when it answered no object. */
    static MockCall of(Object answered) {
        return new MockCall(Read.object(answered));
    }

    /** Id of the API, e.g. {@code SCHEMA_GET_ALL}. */
    public String getMethod() {
        return getString("method");
    }

    /** Its name in code, e.g. {@code g.sys.db.getAll}. */
    public String getName() {
        return getString("name");
    }

    /** The arguments of the call. */
    public List<Object> getArgs() {
        return getList("args");
    }
}
