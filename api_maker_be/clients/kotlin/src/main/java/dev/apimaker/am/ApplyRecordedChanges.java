// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;
import java.util.Map;

/**
 * What {@code applyRecordedChanges} takes : the changes the panel recorded into the migration script.
 *
 * <p>{@code new ApplyRecordedChanges()}
 */
public final class ApplyRecordedChanges extends Params<ApplyRecordedChanges> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public ApplyRecordedChanges() {
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public ApplyRecordedChanges(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * The CHANGES list of the script, in order.
     *
     * <p>Required.
     */
    public ApplyRecordedChanges changes(List<? extends Map<String, ?>> changes) {
        return put("changes", changes);
    }

    /** {@code changes}, given item after item. */
    @SafeVarargs
    @SuppressWarnings("varargs")
    public final ApplyRecordedChanges changes(Map<String, ?>... changes) {
        return put("changes", listed(changes));
    }

    /** True : nothing runs, each change says whether it would (PENDING). */
    public ApplyRecordedChanges dryRun(boolean dryRun) {
        return put("dryRun", dryRun);
    }

    /** The name of the script, kept in the log of this server. */
    public ApplyRecordedChanges script(String script) {
        return put("script", script);
    }
}
