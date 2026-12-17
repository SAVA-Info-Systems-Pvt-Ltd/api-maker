package dev.apimaker.am;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * What a save answers : the row which was saved when one row was given, the rows when a list was. A save made with
 * {@code returnData(false)} answers how many rows it saved, and no row.
 *
 * <pre>JsonObject product = g.sys.db.saveSingleOrMultiple(new Save("mongodb", "shop", "products", Map.of("name", "Pen"))).row();</pre>
 */
public final class Saved implements ToJson {
    private final Object answered;

    Saved(Object answered) {
        this.answered = answered;
    }

    /** Whether several rows were saved : a list was given. */
    public boolean isList() {
        return answered instanceof List<?>;
    }

    /** Whether the save answered how many rows it saved, and no row ({@code returnData(false)}). */
    public boolean isCount() {
        return answered instanceof Map<?, ?> answer && answer.size() == 1 && answer.get("savedRowsCount") instanceof Number;
    }

    /** How many rows were saved : what a save with {@code returnData(false)} answers, the rows answered otherwise. */
    public long savedRowsCount() {
        if (isCount()) return ((Number) ((Map<?, ?>) answered).get("savedRowsCount")).longValue();
        return rows().size();
    }

    /** The saved row : the first one when several were saved, null when none was or the save answered how many it saved. */
    public JsonObject row() {
        if (isCount()) return null;
        if (answered instanceof List<?> rows) return rows.isEmpty() || !(rows.get(0) instanceof Map<?, ?>) ? null : JsonObject.from(rows.get(0));
        return answered instanceof Map<?, ?> ? JsonObject.from(answered) : null;
    }

    /** The saved rows : a list of one when one row was saved, none when the save answered how many it saved. */
    public List<JsonObject> rows() {
        List<JsonObject> rows = new ArrayList<>();
        if (isCount()) return rows;
        if (answered instanceof List<?> list) {
            for (Object row : list) {
                if (row instanceof Map<?, ?>) rows.add(JsonObject.from(row));
            }
        } else if (answered instanceof Map<?, ?>) {
            rows.add(JsonObject.from(answered));
        }
        return rows;
    }

    /** What the API answered, as it is. */
    @Override
    public Object toJson() {
        return answered;
    }

    /** What the API answered, as the text of JSON. */
    @Override
    public String toString() {
        return Json.stringify(answered);
    }
}
