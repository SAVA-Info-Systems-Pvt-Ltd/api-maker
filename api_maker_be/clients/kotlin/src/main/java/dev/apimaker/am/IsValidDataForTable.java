// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * What {@code isValidDataForTable} takes : the table, and the data its schema checks.
 *
 * <p>{@code new IsValidDataForTable("mongodb", "shop", "products")}
 */
public final class IsValidDataForTable extends Params<IsValidDataForTable> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public IsValidDataForTable() {
    }

    /**
     * Made with what it is about : {@code instance}, {@code database}, {@code collection}. A value which
     * is null is left out.
     */
    public IsValidDataForTable(String instance, String database, String collection) {
        instance(instance);
        database(database);
        collection(collection);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public IsValidDataForTable(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Instance name.
     *
     * <p>Required.
     */
    public IsValidDataForTable instance(String instance) {
        return put("instance", instance);
    }

    /** Database name. */
    public IsValidDataForTable database(String database) {
        return put("database", database);
    }

    /** Table or collection name. On PostgreSQL with its schema : "public.orders". */
    public IsValidDataForTable collection(String collection) {
        return put("collection", collection);
    }

    /** Same as collection. */
    public IsValidDataForTable table(String table) {
        return put("table", table);
    }

    /**
     * If true, it will not throw cycle error.
     *
     * <p>true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
     * themselves.
     *
     * <p>false = Default in Events &amp; pre hooks &amp; post hooks.
     *
     * <p>If utility class is called from default true category like custom API, it is true, otherwise false.
     */
    public IsValidDataForTable noCycle(boolean noCycle) {
        return put("noCycle", noCycle);
    }

    /** Default: true, If true, it will skip pre hook &amp; post hook running. */
    public IsValidDataForTable skipHookRunning(boolean skipHookRunning) {
        return put("skipHookRunning", skipHookRunning);
    }

    /**
     * One object, or an array of objects : then one error list per object.
     *
     * <p>Required.
     */
    public IsValidDataForTable data(Object data) {
        return put("data", data);
    }

    /**
     * 'SAVE' (default) : the required fields must be there. 'UPDATE' : only the fields present are
     * checked.
     */
    public IsValidDataForTable sendingTo(String sendingTo) {
        return put("sendingTo", sendingTo);
    }
}
