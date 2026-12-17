package dev.apimaker.am;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * What a call of g.sys takes : an object of JSON, made key after key. Each call has its own ({@link GetAll} for
 * {@code getAll}, {@link Query} for {@code query}…), whose methods are the keys the call knows.
 *
 * <pre>g.sys.db.getAll(new GetAll("mongodb", "shop", "products").limit(10));</pre>
 */
public abstract class Params<T extends Params<T>> implements ToJson {
    private final JsonObject json = new JsonObject();

    /** Nothing set yet. */
    protected Params() {
    }

    /** The keys of an object of JSON : what a request brought, or a map of the code. */
    protected Params(Map<String, ?> keys) {
        if (keys != null) json.putAll(keys);
    }

    @SuppressWarnings("unchecked")
    private T self() {
        return (T) this;
    }

    /** Sets a key. Null takes the key away : what is not said is left to the API. */
    protected final T put(String key, Object value) {
        if (value == null) json.remove(key);
        else json.put(key, value);
        return self();
    }

    /** Sets a key of the object at another key : {@code find} of {@code queryParams}. */
    protected final T putUnder(String under, String key, Object value) {
        if (value == null) {
            if (json.get(under) instanceof JsonObject inner) inner.remove(key);
        } else {
            json.objectAt(under).put(key, value);
        }
        return self();
    }

    /** The items a method was given one after the other, as the list which is sent. */
    protected static <E> List<E> listed(E[] items) {
        List<E> list = new ArrayList<>();
        if (items != null) {
            for (E item : items) list.add(item);
        }
        return list;
    }

    /** Sets any key, as it is : a key the API takes and this class has no method for. */
    public final T with(String key, Object value) {
        json.put(key, value);
        return self();
    }

    /** The object of JSON which is sent. */
    @Override
    public final JsonObject toJson() {
        return json;
    }

    /** What is sent, as the text of JSON. */
    @Override
    public String toString() {
        return Json.stringify(json);
    }
}
