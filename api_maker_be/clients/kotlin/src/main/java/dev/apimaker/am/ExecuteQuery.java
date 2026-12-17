// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * What {@code executeQuery} takes : the instance, and the query of its database.
 *
 * <p>{@code new ExecuteQuery("mongodb", "SELECT COUNT(*) AS orders FROM inventory.orders")}
 */
public final class ExecuteQuery extends Params<ExecuteQuery> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public ExecuteQuery() {
    }

    /** Made with what it is about : {@code instance}, {@code query}. A value which is null is left out. */
    public ExecuteQuery(String instance, Object query) {
        instance(instance);
        query(query);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public ExecuteQuery(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * Instance name.
     *
     * <p>Required.
     */
    public ExecuteQuery instance(String instance) {
        return put("instance", instance);
    }

    /** Required on PostgreSQL and MongoDB. */
    public ExecuteQuery database(String database) {
        return put("database", database);
    }

    /** Table or collection name. On PostgreSQL with its schema : "public.orders". */
    public ExecuteQuery collection(String collection) {
        return put("collection", collection);
    }

    /**
     * You can give SQL query for SQL based databases.
     *
     * <p>PostgreSQL = { text: "SELECT * FROM tasks WHERE owner = $1", values: [owner] } keeps the values
     * apart from the SQL.
     *
     * <p>MongoDB = You can give object which will be passed in "command" function. ex:
     * https://www.mongodb.com/docs/drivers/node/current/usage-examples/command/ Supported commands :
     * https://www.mongodb.com/docs/v6.0/reference/command/
     *
     * <p>Required.
     */
    public ExecuteQuery query(Object query) {
        return put("query", query);
    }

    /** Headers of the call : x-am-response-case, x-am-cache-control... */
    public ExecuteQuery headers(Map<String, ?> headers) {
        return put("headers", headers);
    }
}
