package dev.apimaker.am;

import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicLongArray;

/**
 * The counters of code compiled for a test run : the runner writes a call of {@link #hit} at each of its lines. Each
 * compilation has its own.
 */
public final class Coverage {
    private static final ConcurrentHashMap<Integer, AtomicLongArray> COUNTS = new ConcurrentHashMap<>();

    private Coverage() {
    }

    /** The counters of a compilation, for lines up to {@code lines}. */
    public static void start(int code, int lines) {
        COUNTS.put(code, new AtomicLongArray(lines + 1));
    }

    /** A line of covered code ran. */
    public static void hit(int code, int line) {
        AtomicLongArray counts = COUNTS.get(code);
        if (counts != null && line >= 0 && line < counts.length()) counts.incrementAndGet(line);
    }

    /** What was counted since the last time, by line, and the counters back at 0. */
    public static long[] take(int code) {
        AtomicLongArray counts = COUNTS.get(code);
        if (counts == null) return new long[0];
        long[] taken = new long[counts.length()];
        for (int line = 0; line < taken.length; line++) taken[line] = counts.getAndSet(line, 0);
        return taken;
    }
}
