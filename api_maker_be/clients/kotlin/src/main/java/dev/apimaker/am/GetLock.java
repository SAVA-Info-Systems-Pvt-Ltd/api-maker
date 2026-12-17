// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * What {@code getLock} takes : the name of the lock, and how it is taken.
 *
 * <p>{@code new GetLock("…")}
 */
public final class GetLock extends Params<GetLock> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public GetLock() {
    }

    /** Made with what it is about : {@code name}. A value which is null is left out. */
    public GetLock(String name) {
        name(name);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public GetLock(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * The name of the lock : any text of up to 256 characters, of your account only. Runs which ask for
     * the same name share the lock, on every server.
     *
     * <p>Required.
     */
    public GetLock name(String name) {
        return put("name", name);
    }

    /**
     * The lock frees itself this many seconds after it was taken (or kept longer), even when the code
     * which holds it never releases it : a crash, a timeout, a server which went away. 60 by default ;
     * fractions allowed, up to 30 days.
     */
    public GetLock ttlSeconds(double ttlSeconds) {
        return put("ttlSeconds", ttlSeconds);
    }

    /**
     * How long to wait for the lock while others hold it, in seconds : 0 (the default) answers at once. A
     * waiting call gets the lock as soon as it is released.
     */
    public GetLock waitSeconds(double waitSeconds) {
        return put("waitSeconds", waitSeconds);
    }

    /**
     * How many times to ask for the lock at most. Without waitSeconds : 1 by default ; with it, as many
     * as the wait leaves room for.
     */
    public GetLock tries(long tries) {
        return put("tries", tries);
    }

    /**
     * The pause between two tries, in milliseconds : 100 by default. A release wakes a waiting call at
     * once, whatever the pause.
     */
    public GetLock retryDelayMs(long retryDelayMs) {
        return put("retryDelayMs", retryDelayMs);
    }

    /**
     * How many runs may hold the lock at once : 1 by default (one at a time). With 3, three runs work at
     * once and the fourth waits : a limit of how many call a service together.
     */
    public GetLock maxHolders(long maxHolders) {
        return put("maxHolders", maxHolders);
    }

    /**
     * The token of a lock you hold : getLock keeps that hold for ttlSeconds more, with the same token,
     * and takes nothing else. A hold which ended is taken again when the lock is free.
     */
    public GetLock token(String token) {
        return put("token", token);
    }

    /** Throw an error when the lock was not taken, instead of answering acquired false. */
    public GetLock throwIfNotAcquired(boolean throwIfNotAcquired) {
        return put("throwIfNotAcquired", throwIfNotAcquired);
    }
}
