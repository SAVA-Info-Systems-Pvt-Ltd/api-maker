package dev.apimaker.am;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.function.Function;

/** Reads what the backend answers a call as what the call gives : rows, a row, a text, a count. */
final class Read {
    private Read() {
    }

    /** What was answered, as it is. */
    static Object any(Object answered) {
        return answered;
    }

    /** A row : null when what was answered is no object. */
    static JsonObject row(Object answered) {
        return answered instanceof Map<?, ?> ? JsonObject.from(answered) : null;
    }

    /** Rows : what is no object among them is left out. */
    static List<JsonObject> rows(Object answered) {
        return list(answered, Read::row, true);
    }

    /** An object, whatever was answered : an empty one for what is none. */
    static JsonObject object(Object answered) {
        return JsonObject.from(answered);
    }

    /** A list of what `one` reads of each item. */
    static <T> List<T> list(Object answered, Function<Object, T> one) {
        return list(answered, one, false);
    }

    private static <T> List<T> list(Object answered, Function<Object, T> one, boolean withoutNulls) {
        List<T> items = new ArrayList<>();
        if (answered instanceof List<?> list) {
            for (Object item : list) {
                T read = one.apply(item);
                if (read != null || !withoutNulls) items.add(read);
            }
        }
        return items;
    }

    /** A list as it was answered : an empty one for what is none. */
    @SuppressWarnings("unchecked")
    static List<Object> values(Object answered) {
        return answered instanceof List<?> list ? (List<Object>) list : new ArrayList<>();
    }

    /** A text : null when what was answered is none. */
    static String text(Object answered) {
        return answered instanceof String text ? text : null;
    }

    /** A whole number : 0 when what was answered is no number. */
    static long whole(Object answered) {
        return answered instanceof Number number ? number.longValue() : 0;
    }

    /** A number : 0 when what was answered is none. */
    static double number(Object answered) {
        return answered instanceof Number number ? number.doubleValue() : 0;
    }

    /** Whether what was answered is true. */
    static boolean flag(Object answered) {
        return Boolean.TRUE.equals(answered);
    }
}
