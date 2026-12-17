// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * What {@code updateById} and {@code replaceById} take : the table, the id of the row and its new values.
 *
 * <p>{@code new UpdateById("mongodb", "shop", "products", 1)}
 */
public final class UpdateById extends Params<UpdateById> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public UpdateById() {
    }

    /**
     * Made with what it is about : {@code instance}, {@code database}, {@code collection}. A value which
     * is null is left out.
     */
    public UpdateById(String instance, String database, String collection) {
        instance(instance);
        database(database);
        collection(collection);
    }

    /**
     * Made with what it is about : {@code instance}, {@code database}, {@code collection}, {@code id}. A
     * value which is null is left out.
     */
    public UpdateById(String instance, String database, String collection, Object id) {
        instance(instance);
        database(database);
        collection(collection);
        id(id);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public UpdateById(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Instance name.
     *
     * <p>Required.
     */
    public UpdateById instance(String instance) {
        return put("instance", instance);
    }

    /** Database name. */
    public UpdateById database(String database) {
        return put("database", database);
    }

    /** Table or collection name. On PostgreSQL with its schema : "public.orders". */
    public UpdateById collection(String collection) {
        return put("collection", collection);
    }

    /** Same as collection. */
    public UpdateById table(String table) {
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
    public UpdateById noCycle(boolean noCycle) {
        return put("noCycle", noCycle);
    }

    /** Default: true, If true, it will skip pre hook &amp; post hook running. */
    public UpdateById skipHookRunning(boolean skipHookRunning) {
        return put("skipHookRunning", skipHookRunning);
    }

    /** Headers of the call : x-am-response-case, x-am-cache-control... */
    public UpdateById headers(Map<String, ?> headers) {
        return put("headers", headers);
    }

    /** Value of the primary key, or of the column {@code primaryKey}. */
    public UpdateById id(Object id) {
        return put("id", id);
    }

    /** The columns to change (update by id), or the whole new row (replace by id). */
    public UpdateById updateData(Map<String, ?> updateData) {
        return put("updateData", updateData);
    }

    /** Another column to find the row by. */
    public UpdateById primaryKey(String primaryKey) {
        return put("primaryKey", primaryKey);
    }

    /** true : inserts the row when there is none with this id. */
    public UpdateById upsert(boolean upsert) {
        return put("upsert", upsert);
    }

    /** 'before' : answer with the row as it was before the change. 'after' by default. */
    public UpdateById returnDocument(String returnDocument) {
        return put("returnDocument", returnDocument);
    }

    /** "first_name,last_name", "-password" (everything but), or {@code { first_name: 1 }}. */
    public UpdateById select(Object select) {
        return put("select", select);
    }

    /**
     * Replaces the ids of columns by the related rows : {@code [{ s_key: 'customer_id', t_col:
     * 'customers' }]}.
     */
    public UpdateById deep(Object deep) {
        return put("deep", deep);
    }

    /** System will throw when record not found for the operation */
    public UpdateById throwErrorIfRecordNotFound(boolean throwErrorIfRecordNotFound) {
        return put("throwErrorIfRecordNotFound", throwErrorIfRecordNotFound);
    }

    /**
     * Default true, if true, it will allow update by id &amp; replace by id &amp; master save without
     * version field and it will not throw error when version is different.
     */
    public UpdateById skipConcurrencyControl(boolean skipConcurrencyControl) {
        return put("skipConcurrencyControl", skipConcurrencyControl);
    }
}
