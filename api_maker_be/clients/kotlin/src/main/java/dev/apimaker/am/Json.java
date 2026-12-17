// The values in Java and Kotlin : plain JSON. An object is a JsonObject (a Map, its keys in the order they
// came), a list a List, a text a String, a number a Long or a Double, then Boolean and null.
//
//     Object value = Json.parse("{\"name\":\"Pen\"}");       // a JsonObject
//     String text = Json.stringify(Map.of("name", "Pen"));   // {"name":"Pen"}
//     Object number = Json.get(row, "address", "phones", 0); // what is at a path, null when a step is not there

package dev.apimaker.am;

import java.lang.reflect.Array;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.lang.reflect.RecordComponent;
import java.math.BigDecimal;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.RandomAccess;

/** JSON as code reads and writes it. */
public final class Json {
    private Json() {
    }

    // ───────────────────────────────────────── making and reading values ─────────────────────────────────────────

    /** An object of the keys and values given in turn : {@code Json.map("name", "x", "count", 2)}. A value can be null. */
    public static JsonObject map(Object... keysAndValues) {
        return JsonObject.of(keysAndValues);
    }

    /** A list of the values given. A value can be null. */
    public static List<Object> list(Object... values) {
        // `Json.list(null)` is a list of one null : Java gives no array for it.
        if (values == null) values = new Object[] { null };
        List<Object> made = new ArrayList<>(values.length);
        for (Object value : values) made.add(value);
        return made;
    }

    /** What is at a path of a value : a key of an object, a position of a list. Null when a step is not there. */
    public static Object get(Object value, Object... path) {
        Object at = value;
        for (Object step : path) {
            if (at instanceof Map<?, ?> object) {
                at = object.get(String.valueOf(step));
            } else if (at instanceof List<?> list && step instanceof Number position) {
                int index = position.intValue();
                at = index >= 0 && index < list.size() ? list.get(index) : null;
            } else {
                return null;
            }
        }
        return at;
    }

    /** The object at a path of a value : an empty one which is not kept when none is there. */
    public static JsonObject object(Object value, Object... path) {
        return JsonObject.from(get(value, path));
    }

    /** The list at a path of a value : an empty one which is not kept when none is there. */
    @SuppressWarnings("unchecked")
    public static List<Object> array(Object value, Object... path) {
        return get(value, path) instanceof List<?> list ? (List<Object>) list : new ArrayList<>();
    }

    /** The text at a path of a value : null when what is there is no text. */
    public static String text(Object value, Object... path) {
        return get(value, path) instanceof String text ? text : null;
    }

    /** The number at a path of a value : 0 when what is there is no number. */
    public static double number(Object value, Object... path) {
        return get(value, path) instanceof Number number ? number.doubleValue() : 0;
    }

    /** The whole number at a path of a value : 0 when what is there is no number. */
    public static long integer(Object value, Object... path) {
        return get(value, path) instanceof Number number ? number.longValue() : 0;
    }

    /** Whether what is at a path of a value is {@code true}. */
    public static boolean truth(Object value, Object... path) {
        return Boolean.TRUE.equals(get(value, path));
    }

    // ───────────────────────────────────────── writing ─────────────────────────────────────────

    /** A value as the text of JSON. */
    public static String stringify(Object value) {
        StringBuilder out = new StringBuilder();
        write(out, value, -1, 0, Integer.MAX_VALUE);
        return out.toString();
    }

    /** A value as the text of JSON, indented by four spaces : as the logs show values. */
    public static String pretty(Object value) {
        StringBuilder out = new StringBuilder();
        write(out, value, 4, 0, Integer.MAX_VALUE);
        return out.toString();
    }

    /** How deep the backend reads lists and objects which are inside each other : it takes no frame which goes deeper. */
    static final int DEEPEST = 512;

    /** A value is nested deeper than its writer was told to go. A value which holds itself always is. */
    static final class Deeper extends RuntimeException {
        private static final long serialVersionUID = 1L;

        /** The one there is : it says nothing but that it was thrown, and keeps no stack. */
        static final Deeper THROWN = new Deeper();

        private Deeper() {
            super("A value is nested too deep to be written as JSON.", null, false, false);
        }
    }

    /**
     * Writes a value as JSON for the backend, and gives how deep it is nested : 0 for what holds no list and no object,
     * 1 for a list of texts. A value which is nested deeper than {@code most} is not written to its end :
     * {@link Deeper} is thrown, so a value which holds itself is found long before the stack ends.
     */
    static int write(StringBuilder out, Object value, int most) {
        return write(out, value, -1, 0, most);
    }

    private static void line(StringBuilder out, int indent, int level) {
        if (indent < 0) return;
        out.append('\n');
        for (int count = indent * level; count > 0; count--) out.append(' ');
    }

    /** Writes a value, which stands inside {@code level} lists and objects, and gives how deep it is nested itself. */
    private static int write(StringBuilder out, Object value, int indent, int level, int most) {
        if (value == null) {
            out.append("null");
        } else if (value instanceof ToJson shaped && !(value instanceof Map<?, ?>)) {
            // What says itself what it is as JSON : what a call takes, what a save answers, a class of the code.
            Object said = shaped.toJson();
            if (said != value) return write(out, said, indent, level, most);
            quote(out, value.toString());
        } else if (value instanceof CharSequence || value instanceof Character) {
            quote(out, value.toString());
        } else if (value instanceof Boolean) {
            out.append(value);
        } else if (value instanceof Double || value instanceof Float) {
            number(out, ((Number) value).doubleValue());
        } else if (value instanceof Long || value instanceof Integer || value instanceof Short || value instanceof Byte) {
            out.append(((Number) value).longValue());
        } else if (value instanceof BigDecimal decimal) {
            out.append(decimal.toPlainString());
        } else if (value instanceof Number number) {
            // A BigInteger, a counter of the JDK : what it says of itself. What says something which is no number of
            // JSON (a sum which is no number, a class of the code) is written as the number it is.
            String said = value.toString();
            if (said != null && isNumber(said)) out.append(said);
            else number(out, number.doubleValue());
        } else if (value instanceof Map<?, ?> object) {
            if (level >= most) throw Deeper.THROWN;
            if (object.isEmpty()) {
                out.append("{}");
                return 1;
            }
            out.append('{');
            boolean first = true;
            int deepest = 0;
            for (Map.Entry<?, ?> entry : object.entrySet()) {
                if (!first) out.append(',');
                first = false;
                line(out, indent, level + 1);
                quote(out, String.valueOf(entry.getKey()));
                out.append(indent < 0 ? ":" : ": ");
                deepest = Math.max(deepest, write(out, entry.getValue(), indent, level + 1, most));
            }
            line(out, indent, level);
            out.append('}');
            return deepest + 1;
        } else if (value instanceof List<?> list && value instanceof RandomAccess) {
            // (A list which is read by position, as every list of a request is : it is written where it is.)
            return items(out, list, indent, level, most);
        } else if (value instanceof Iterable<?> items) {
            List<Object> list = new ArrayList<>();
            for (Object item : items) list.add(item);
            return items(out, list, indent, level, most);
        } else if (value.getClass().isArray()) {
            List<Object> list = new ArrayList<>();
            for (int at = 0; at < Array.getLength(value); at++) list.add(Array.get(value, at));
            return items(out, list, indent, level, most);
        } else if (value instanceof Optional<?> optional) {
            return write(out, optional.orElse(null), indent, level, most);
        } else if (value instanceof Enum<?> named) {
            quote(out, named.name());
        } else if (value instanceof java.util.Date date) {
            quote(out, date.toInstant().toString());
        } else if (value instanceof Record record) {
            // A record is an object of its components.
            Map<String, Object> object = new LinkedHashMap<>();
            for (RecordComponent component : record.getClass().getRecordComponents()) {
                try {
                    component.getAccessor().setAccessible(true);
                    object.put(component.getName(), component.getAccessor().invoke(record));
                } catch (ReflectiveOperationException | RuntimeException unreadable) {
                    object.put(component.getName(), null);
                }
            }
            return write(out, object, indent, level, most);
        } else if (isOwnClass(value.getClass())) {
            // An object of a class of the code (a data class of Kotlin, a class with fields) is an object of its fields.
            Map<String, Object> object = new LinkedHashMap<>();
            for (Class<?> type = value.getClass(); type != null && isOwnClass(type); type = type.getSuperclass()) {
                for (Field field : type.getDeclaredFields()) {
                    if (Modifier.isStatic(field.getModifiers()) || field.isSynthetic() || object.containsKey(field.getName())) continue;
                    try {
                        field.setAccessible(true);
                        object.put(field.getName(), field.get(value));
                    } catch (ReflectiveOperationException | RuntimeException unreadable) {
                        object.put(field.getName(), null);
                    }
                }
            }
            if (!object.isEmpty()) return write(out, object, indent, level, most);
            quote(out, value.toString());
        } else {
            // A moment, an id, anything else : what it says of itself.
            quote(out, value.toString());
        }
        return 0;
    }

    private static void number(StringBuilder out, double number) {
        // A number which is no number is null ; a whole one is written as JavaScript writes it.
        if (Double.isNaN(number) || Double.isInfinite(number)) out.append("null");
        else if (number == Math.rint(number) && Math.abs(number) < 1e15) out.append((long) number);
        else out.append(number);
    }

    /** Whether a text is a number as JSON writes one : {@code -12}, {@code 0.5}, {@code 1.0E21}. */
    private static boolean isNumber(String text) {
        int at = 0;
        int end = text.length();
        if (at < end && text.charAt(at) == '-') at++;
        if (at < end && text.charAt(at) == '0') at++;
        else if (at < end && text.charAt(at) >= '1' && text.charAt(at) <= '9') at = digits(text, at);
        else return false;
        if (at < end && text.charAt(at) == '.') {
            int after = digits(text, at + 1);
            if (after == at + 1) return false;
            at = after;
        }
        if (at < end && (text.charAt(at) == 'e' || text.charAt(at) == 'E')) {
            at++;
            if (at < end && (text.charAt(at) == '+' || text.charAt(at) == '-')) at++;
            int after = digits(text, at);
            if (after == at) return false;
            at = after;
        }
        return at == end;
    }

    /** Where the digits which start at a place of a text end. */
    private static int digits(String text, int at) {
        while (at < text.length() && text.charAt(at) >= '0' && text.charAt(at) <= '9') at++;
        return at;
    }

    /** Whether a class is one the code of an account wrote : not one of Java, of Kotlin, or something made on the way. */
    private static boolean isOwnClass(Class<?> type) {
        String name = type.getName();
        if (type.isSynthetic() || type.isAnonymousClass() || type.isHidden() || type.isInterface() || name.contains("$$")) return false;
        for (String prefix : new String[] { "java.", "javax.", "jdk.", "sun.", "com.sun.", "kotlin.", "kotlinx.", "am." }) {
            if (name.startsWith(prefix)) return false;
        }
        return true;
    }

    private static int items(StringBuilder out, List<?> list, int indent, int level, int most) {
        if (level >= most) throw Deeper.THROWN;
        if (list.isEmpty()) {
            out.append("[]");
            return 1;
        }
        out.append('[');
        int deepest = 0;
        for (int at = 0; at < list.size(); at++) {
            if (at > 0) out.append(',');
            line(out, indent, level + 1);
            deepest = Math.max(deepest, write(out, list.get(at), indent, level + 1, most));
        }
        line(out, indent, level);
        out.append(']');
        return deepest + 1;
    }

    private static final char[] HEX = "0123456789abcdef".toCharArray();

    /** A text between its quotes, as JSON writes it : the backend writes its own texts the same way, letter for letter. */
    static void quote(StringBuilder out, String text) {
        out.append('"');
        int length = text.length();
        // Most texts hold nothing which is written another way : they are written at once, up to the first letter which is.
        int at = 0;
        while (at < length) {
            char letter = text.charAt(at);
            if (letter < 0x20 || letter == '"' || letter == '\\') break;
            at++;
        }
        out.append(text, 0, at);
        for (; at < length; at++) {
            char letter = text.charAt(at);
            switch (letter) {
                case '"' -> out.append("\\\"");
                case '\\' -> out.append("\\\\");
                case '\n' -> out.append("\\n");
                case '\r' -> out.append("\\r");
                case '\t' -> out.append("\\t");
                case '\b' -> out.append("\\b");
                case '\f' -> out.append("\\f");
                default -> {
                    if (letter < 0x20) out.append("\\u00").append(HEX[letter >> 4]).append(HEX[letter & 0xf]);
                    else out.append(letter);
                }
            }
        }
        out.append('"');
    }

    // ───────────────────────────────────────── reading ─────────────────────────────────────────

    /** The value a text of JSON is. */
    public static Object parse(String text) {
        Reader reader = new Reader(text);
        reader.blank();
        Object value = reader.value();
        reader.blank();
        if (reader.at < text.length()) throw reader.wrong("something after the value");
        return value;
    }

    private static final class Reader {
        private final String text;
        private int at;

        Reader(String text) {
            this.text = text;
        }

        IllegalArgumentException wrong(String what) {
            return new IllegalArgumentException("This is no JSON : " + what + " at position " + at + ".");
        }

        void blank() {
            while (at < text.length()) {
                char letter = text.charAt(at);
                if (letter != ' ' && letter != '\t' && letter != '\r' && letter != '\n') return;
                at++;
            }
        }

        Object value() {
            if (at >= text.length()) throw wrong("it ends too soon");
            char first = text.charAt(at);
            switch (first) {
                case '{':
                    return object();
                case '[':
                    return list();
                case '"':
                    return string();
                case 't':
                    return word("true", Boolean.TRUE);
                case 'f':
                    return word("false", Boolean.FALSE);
                case 'n':
                    return word("null", null);
                default:
                    return number();
            }
        }

        Object word(String word, Object value) {
            if (!text.startsWith(word, at)) throw wrong("an unknown word");
            at += word.length();
            return value;
        }

        JsonObject object() {
            JsonObject object = new JsonObject();
            at++;
            blank();
            if (at < text.length() && text.charAt(at) == '}') {
                at++;
                return object;
            }
            while (true) {
                blank();
                if (at >= text.length() || text.charAt(at) != '"') throw wrong("a key is expected");
                String key = string();
                blank();
                if (at >= text.length() || text.charAt(at) != ':') throw wrong("':' is expected");
                at++;
                blank();
                object.put(key, value());
                blank();
                if (at >= text.length()) throw wrong("it ends too soon");
                char next = text.charAt(at++);
                if (next == '}') return object;
                if (next != ',') throw wrong("',' or '}' is expected");
            }
        }

        List<Object> list() {
            List<Object> list = new ArrayList<>();
            at++;
            blank();
            if (at < text.length() && text.charAt(at) == ']') {
                at++;
                return list;
            }
            while (true) {
                blank();
                list.add(value());
                blank();
                if (at >= text.length()) throw wrong("it ends too soon");
                char next = text.charAt(at++);
                if (next == ']') return list;
                if (next != ',') throw wrong("',' or ']' is expected");
            }
        }

        String string() {
            at++;
            // Most texts hold no escape : they are the letters between their quotes, as they stand.
            int start = at;
            while (at < text.length()) {
                char letter = text.charAt(at);
                if (letter == '"') {
                    at++;
                    return text.substring(start, at - 1);
                }
                if (letter == '\\') break;
                at++;
            }
            StringBuilder out = new StringBuilder(at - start + 16).append(text, start, at);
            while (true) {
                if (at >= text.length()) throw wrong("a text which does not end");
                char letter = text.charAt(at++);
                if (letter == '"') return out.toString();
                if (letter != '\\') {
                    out.append(letter);
                    continue;
                }
                if (at >= text.length()) throw wrong("a text which does not end");
                char escaped = text.charAt(at++);
                switch (escaped) {
                    case 'n' -> out.append('\n');
                    case 'r' -> out.append('\r');
                    case 't' -> out.append('\t');
                    case 'b' -> out.append('\b');
                    case 'f' -> out.append('\f');
                    case 'u' -> {
                        if (at + 4 > text.length()) throw wrong("a text which does not end");
                        out.append((char) Integer.parseInt(text.substring(at, at + 4), 16));
                        at += 4;
                    }
                    default -> out.append(escaped);
                }
            }
        }

        Object number() {
            int start = at;
            boolean whole = true;
            while (at < text.length()) {
                char letter = text.charAt(at);
                if (letter == '.' || letter == 'e' || letter == 'E') whole = false;
                else if (!(letter == '-' || letter == '+' || (letter >= '0' && letter <= '9'))) break;
                at++;
            }
            if (at == start) throw wrong("a value is expected");
            try {
                if (whole) {
                    try {
                        return Long.parseLong(text, start, at, 10);
                    } catch (NumberFormatException tooLong) {
                        return Double.parseDouble(text.substring(start, at));
                    }
                }
                return Double.parseDouble(text.substring(start, at));
            } catch (NumberFormatException noNumber) {
                throw wrong("'" + text.substring(start, at) + "' is no number");
            }
        }
    }
}
