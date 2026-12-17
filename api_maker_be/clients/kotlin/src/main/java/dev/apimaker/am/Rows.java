package dev.apimaker.am;

/** What takes the rows of a call which hands them over as they arrive : {@code g.sys.db.getAllByStream(query, row -> …)}. */
@FunctionalInterface
public interface Rows {
    /** One row. What it throws ends the call. */
    void take(JsonObject row) throws Exception;
}
