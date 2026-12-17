// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * What {@code isValidConnectionString} takes : the connection string to try, and the kind of its
 * database.
 *
 * <p>{@code new IsValidConnectionString("mongodb://localhost:27017", "MONGO_DB")}
 */
public final class IsValidConnectionString extends Params<IsValidConnectionString> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public IsValidConnectionString() {
    }

    /**
     * Made with what it is about : {@code connectionString}, {@code instanceType}. A value which is null
     * is left out.
     */
    public IsValidConnectionString(String connectionString, String instanceType) {
        connectionString(connectionString);
        instanceType(instanceType);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public IsValidConnectionString(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * The connection string to try.
     *
     * <p>Required.
     */
    public IsValidConnectionString connectionString(String connectionString) {
        return put("connectionString", connectionString);
    }

    /**
     * The kind of its database : 'MONGO_DB', 'MYSQL_DB', 'MARIA_DB' or 'POSTGRE_SQL_DB'.
     *
     * <p>Required.
     */
    public IsValidConnectionString instanceType(String instanceType) {
        return put("instanceType", instanceType);
    }
}
