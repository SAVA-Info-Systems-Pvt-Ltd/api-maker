// The calls of a part of g.sys, with their types. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;

/**
 * g.sys.cache : Your own keys in Redis (getKey, setKey, removeKey) and the resets of the cached answers
 * of APIs.
 */
public final class Cache {
    private final Run run;

    /**
     * The same calls, each with its whole answer : {@code success}, {@code statusCode}, {@code data},
     * {@code errors}, {@code totalCount}… The errors of the API are in the answer, they are not thrown.
     */
    public final CacheFull full;

    Cache(Run run) {
        this.run = run;
        this.full = new CacheFull(run);
    }

    /**
     * The value of a key, a string (an object you stored is its text of JSON), {@code null} when it is
     * not there.
     */
    public String getKey(String name) {
        return Read.text(run.call("cache.getKey", name));
    }

    /** The values of several keys, in the same order : nothing for a key which is not there. */
    public List<Object> getKeys(List<String> names) {
        return Read.values(run.call("cache.getKey", names));
    }

    /**
     * Writes a key : the value is a string (an object as its text of JSON), {@code ttlSeconds} the
     * seconds before it expires. Returns the answer of Redis.
     */
    public Object setKey(String name, String value) {
        return run.call("cache.setKey", name, value);
    }

    /**
     * Writes a key : the value is a string (an object as its text of JSON), {@code ttlSeconds} the
     * seconds before it expires. Returns the answer of Redis.
     */
    public Object setKey(String name, String value, long ttlSeconds) {
        return run.call("cache.setKey", name, value, ttlSeconds);
    }

    /**
     * Writes several keys : each with its {@code key}, its {@code value}, its {@code ttl} in seconds, and
     * {@code NX} (only when the key does not exist yet) together with a ttl.
     */
    public Object setKeys(List<SetKey> items) {
        return run.call("cache.setKey", items);
    }

    /** Removes keys. No wildcards. Returns true. */
    public boolean removeKey(String name) {
        return Read.flag(run.call("cache.removeKey", name));
    }

    /** Removes several keys. No wildcards. Gives true. */
    public boolean removeKeys(List<String> names) {
        return Read.flag(run.call("cache.removeKey", names));
    }

    /**
     * Removes the cached answers of the APIs of a table, of a database (no collection) or of an instance
     * (no database). Returns how many were removed, -1 for an unknown instance ; an array gives an array.
     */
    public long resetCacheDB(ResetCacheDB params) {
        return Read.whole(run.call("cache.resetCacheDB", params));
    }

    /** resetCacheDB for several tables : how many answers were removed for each, in the same order. */
    public List<Long> resetCacheDBs(List<ResetCacheDB> params) {
        return Read.list(run.call("cache.resetCacheDB", params), Read::whole);
    }

    /**
     * Removes the cached answers of a custom API, by the name of its settings. Returns how many were
     * removed, -1 for an unknown name.
     */
    public long resetCacheCustomApis(String name) {
        return Read.whole(run.call("cache.resetCacheCustomApis", name));
    }

    /**
     * Removes the cached answers of a system API, by its name. Returns how many were removed, -1 for an
     * unknown name.
     */
    public long resetCacheSystemApis(String name) {
        return Read.whole(run.call("cache.resetCacheSystemApis", name));
    }
}
