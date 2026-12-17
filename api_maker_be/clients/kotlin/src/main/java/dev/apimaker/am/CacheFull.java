// The calls of a part of g.sys, with their types. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;

/** g.sys.cache.full : the calls of g.sys.cache, each with its whole answer. */
public final class CacheFull {
    private final Run run;

    CacheFull(Run run) {
        this.run = run;
    }

    /**
     * The value of a key, a string (an object you stored is its text of JSON), {@code null} when it is
     * not there.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<String> getKey(String name) {
        return new ApiResponse<>(run.full("cache.getKey", name), Read::text);
    }

    /**
     * The values of several keys, in the same order : nothing for a key which is not there.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<Object>> getKeys(List<String> names) {
        return new ApiResponse<>(run.full("cache.getKey", names), Read::values);
    }

    /**
     * Writes a key : the value is a string (an object as its text of JSON), {@code ttlSeconds} the
     * seconds before it expires. Returns the answer of Redis.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Object> setKey(String name, String value) {
        return new ApiResponse<>(run.full("cache.setKey", name, value), Read::any);
    }

    /**
     * Writes a key : the value is a string (an object as its text of JSON), {@code ttlSeconds} the
     * seconds before it expires. Returns the answer of Redis.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Object> setKey(String name, String value, long ttlSeconds) {
        return new ApiResponse<>(run.full("cache.setKey", name, value, ttlSeconds), Read::any);
    }

    /**
     * Removes keys. No wildcards. Returns true.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Boolean> removeKey(String name) {
        return new ApiResponse<>(run.full("cache.removeKey", name), Read::flag);
    }

    /**
     * Removes several keys. No wildcards. Gives true.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Boolean> removeKeys(List<String> names) {
        return new ApiResponse<>(run.full("cache.removeKey", names), Read::flag);
    }

    /**
     * Removes the cached answers of the APIs of a table, of a database (no collection) or of an instance
     * (no database). Returns how many were removed, -1 for an unknown instance ; an array gives an array.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Long> resetCacheDB(ResetCacheDB params) {
        return new ApiResponse<>(run.full("cache.resetCacheDB", params), Read::whole);
    }

    /**
     * resetCacheDB for several tables : how many answers were removed for each, in the same order.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<Long>> resetCacheDBs(List<ResetCacheDB> params) {
        return new ApiResponse<>(run.full("cache.resetCacheDB", params), item -> Read.list(item, Read::whole));
    }

    /**
     * Removes the cached answers of a custom API, by the name of its settings. Returns how many were
     * removed, -1 for an unknown name.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Long> resetCacheCustomApis(String name) {
        return new ApiResponse<>(run.full("cache.resetCacheCustomApis", name), Read::whole);
    }

    /**
     * Removes the cached answers of a system API, by its name. Returns how many were removed, -1 for an
     * unknown name.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Long> resetCacheSystemApis(String name) {
        return new ApiResponse<>(run.full("cache.resetCacheSystemApis", name), Read::whole);
    }
}
