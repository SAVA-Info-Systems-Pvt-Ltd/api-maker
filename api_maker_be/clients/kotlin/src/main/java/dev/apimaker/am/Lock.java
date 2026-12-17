// What a call of g.sys answers, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/** What {@code getLock} answers : whether the code holds the lock, and the token which says so. */
public final class Lock extends JsonObject {
    private static final long serialVersionUID = 1L;

    /** Made of the keys of an object of JSON, as they are. */
    public Lock(Map<String, ?> keys) {
        super(keys);
    }

    /** What the backend answered, as this : without keys when it answered no object. */
    static Lock of(Object answered) {
        return new Lock(Read.object(answered));
    }

    /** Whether your code holds the lock now. */
    public boolean isAcquired() {
        return getBoolean("acquired");
    }

    /** The name of the lock. */
    public String getName() {
        return getString("name");
    }

    /**
     * What says that your code holds the lock : give it to releaseLock, or to getLock to keep the lock
     * longer. Empty when the lock was not taken.
     */
    public String getToken() {
        return getString("token");
    }

    /**
     * When the hold ends, in milliseconds since 1970. When the lock was not taken : when the first hold
     * of the others ends.
     */
    public long getExpiresAt() {
        return getLong("expiresAt");
    }

    /** How long the lock is held, in seconds. */
    public double getTtlSeconds() {
        return getDouble("ttlSeconds");
    }

    /** How many hold the lock now, your code among them when it took it. */
    public long getHolders() {
        return getLong("holders");
    }

    /** How many may hold it at once. */
    public long getMaxHolders() {
        return getLong("maxHolders");
    }

    /** How many times it was asked for. */
    public long getTries() {
        return getLong("tries");
    }

    /** How long the call waited for it, in milliseconds. */
    public long getWaitedMs() {
        return getLong("waitedMs");
    }
}
