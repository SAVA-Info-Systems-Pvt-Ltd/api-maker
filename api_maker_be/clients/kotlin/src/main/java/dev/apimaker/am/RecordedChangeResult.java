// What a call of g.sys answers, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/** What became of a recorded change on this server. */
public final class RecordedChangeResult extends JsonObject {
    private static final long serialVersionUID = 1L;

    /** Made of the keys of an object of JSON, as they are. */
    public RecordedChangeResult(Map<String, ?> keys) {
        super(keys);
    }

    /** What the backend answered, as this : without keys when it answered no object. */
    static RecordedChangeResult of(Object answered) {
        return new RecordedChangeResult(Read.object(answered));
    }

    /** The id of the change. */
    public String getId() {
        return getString("id");
    }

    /** CREATE_TABLE, ALTER_TABLE... */
    public String getOperation() {
        return getString("operation");
    }

    /** What it does, in words. */
    public String getSummary() {
        return getString("summary");
    }

    /** Instance name. */
    public String getInstance() {
        return getString("instance");
    }

    /** Database name. */
    public String getDatabase() {
        return getString("database");
    }

    /** Same as collection. */
    public String getTable() {
        return getString("table");
    }

    /**
     * APPLIED (made by this run : new here, or made again because what it made was not there),
     * ALREADY_APPLIED (nothing to do : there already), FAILED (see {@code message}), NOT_RUN (one before
     * it failed) or PENDING (a dry run).
     */
    public String getStatus() {
        return getString("status");
    }

    /** How many of its statements ran. */
    public long getStatements() {
        return getLong("statements");
    }

    /** How long it took. */
    public double getExecutionTimeMS() {
        return getDouble("executionTimeMS");
    }

    /** What failed ; what was made again, or found there already. */
    public String getMessage() {
        return getString("message");
    }
}
