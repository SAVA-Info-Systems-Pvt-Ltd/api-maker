// What a call of g.sys answers, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/** What a check answers : whether it passed, and why it did not. */
public final class Checked extends JsonObject {
    private static final long serialVersionUID = 1L;

    /** Made of the keys of an object of JSON, as they are. */
    public Checked(Map<String, ?> keys) {
        super(keys);
    }

    /** What the backend answered, as this : without keys when it answered no object. */
    static Checked of(Object answered) {
        return new Checked(Read.object(answered));
    }

    /** Whether the check passed. */
    public boolean isSuccess() {
        return getBoolean("success");
    }

    /** The same, as the data of the answer. */
    public boolean isData() {
        return getBoolean("data");
    }

    /** Why it did not pass. */
    public Object getError() {
        return get("error");
    }
}
