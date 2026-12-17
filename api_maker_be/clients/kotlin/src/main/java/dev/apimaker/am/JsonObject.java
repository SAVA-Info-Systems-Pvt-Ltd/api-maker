// An object of JSON in Java and Kotlin : a map of the JDK which also reads a key as what it holds.
//
//     JsonObject row = g.sys.db.getById(new GetById("mysql8", "inventory", "customers", 1));
//     String name = row.getString("first_name");
//     long pincode = row.getLong("pincode");
//     String city = row.getObject("address").getString("city");
//
// A row of a table, the body of a request, what a call answers : each is one. It is a Map<String, Object> wherever the
// JDK or a library takes one ; Kotlin reads its keys with an index (row["first_name"]).

package dev.apimaker.am;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** An object of JSON : its keys in the order they came, and what reads a key as the type it holds. */
public class JsonObject extends LinkedHashMap<String, Object> {
    private static final long serialVersionUID = 1L;

    /** An object without keys. */
    public JsonObject() {
    }

    /** An object with the keys of a map : the values are the map's own, they are not copied. */
    public JsonObject(Map<String, ?> keys) {
        if (keys != null) putAll(keys);
    }

    /** An object of the keys and values given in turn : {@code JsonObject.of("name", "Pen", "price", 2)}. A value can be null. */
    public static JsonObject of(Object... keysAndValues) {
        JsonObject made = new JsonObject();
        for (int at = 0; at + 1 < keysAndValues.length; at += 2) made.put(String.valueOf(keysAndValues[at]), keysAndValues[at + 1]);
        return made;
    }

    /** A value as an object : the object it is, the keys of the map it is, else an empty object which is not kept. */
    @SuppressWarnings("unchecked")
    public static JsonObject from(Object value) {
        if (value instanceof JsonObject object) return object;
        if (value instanceof Map<?, ?> map) return new JsonObject((Map<String, ?>) map);
        return new JsonObject();
    }

    /** Sets a key, and gives the object : {@code new JsonObject().with("name", "Pen").with("price", 2)}. */
    public JsonObject with(String key, Object value) {
        put(key, value);
        return this;
    }

    /** Whether a key is there with a value : a key which holds null is not. */
    public boolean has(String key) {
        return get(key) != null;
    }

    /** The text at a key : null when what is there is no text. */
    public String getString(String key) {
        return get(key) instanceof String text ? text : null;
    }

    /** The text at a key, or the text given when what is there is no text. */
    public String getString(String key, String otherwise) {
        return get(key) instanceof String text ? text : otherwise;
    }

    /** The whole number at a key : 0 when what is there is no number. */
    public long getLong(String key) {
        return getLong(key, 0);
    }

    /** The whole number at a key, or the number given when what is there is no number. */
    public long getLong(String key, long otherwise) {
        return get(key) instanceof Number number ? number.longValue() : otherwise;
    }

    /** The whole number at a key, as an int : 0 when what is there is no number. */
    public int getInt(String key) {
        return getInt(key, 0);
    }

    /** The whole number at a key, as an int, or the number given when what is there is no number. */
    public int getInt(String key, int otherwise) {
        return get(key) instanceof Number number ? number.intValue() : otherwise;
    }

    /** The number at a key : 0 when what is there is no number. */
    public double getDouble(String key) {
        return getDouble(key, 0);
    }

    /** The number at a key, or the number given when what is there is no number. */
    public double getDouble(String key, double otherwise) {
        return get(key) instanceof Number number ? number.doubleValue() : otherwise;
    }

    /** Whether what is at a key is {@code true}. */
    public boolean getBoolean(String key) {
        return Boolean.TRUE.equals(get(key));
    }

    /** What is at a key when it is true or false, or the value given when it is neither. */
    public boolean getBoolean(String key, boolean otherwise) {
        return get(key) instanceof Boolean flag ? flag : otherwise;
    }

    /**
     * The object at a key, to read. When none is there : an empty one, which is not kept in this object (reading a key
     * of it gives nothing, and what is put into it is lost). To change what is there, or to start it : {@link #objectAt(String)}.
     */
    public JsonObject getObject(String key) {
        return from(get(key));
    }

    /** The object at a key, to change : made and kept there when none is. {@code row.objectAt("address").put("city", "Pune")}. */
    public JsonObject objectAt(String key) {
        if (!(get(key) instanceof JsonObject)) put(key, from(get(key)));
        return (JsonObject) get(key);
    }

    /** The list at a key : an empty one which is not kept when none is there. */
    @SuppressWarnings("unchecked")
    public List<Object> getList(String key) {
        return get(key) instanceof List<?> list ? (List<Object>) list : new ArrayList<>();
    }

    /** The objects of the list at a key : what is no object in it is left out. */
    public List<JsonObject> getObjects(String key) {
        List<JsonObject> objects = new ArrayList<>();
        for (Object item : getList(key)) {
            if (item instanceof Map<?, ?>) objects.add(from(item));
        }
        return objects;
    }

    /** The texts of the list at a key : what is no text in it is left out. */
    public List<String> getStrings(String key) {
        List<String> texts = new ArrayList<>();
        for (Object item : getList(key)) {
            if (item instanceof String text) texts.add(text);
        }
        return texts;
    }

    /**
     * What is at a path : a key of an object, a position of a list. Null when a step is not there.
     * {@code row.at("address", "phones", 0, "number")}.
     */
    public Object at(Object... path) {
        return Json.get(this, path);
    }

    /** The object as the text of JSON. */
    @Override
    public String toString() {
        return Json.stringify(this);
    }
}
