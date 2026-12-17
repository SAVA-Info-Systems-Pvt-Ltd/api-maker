// What g.req and g.res are made of : an object of JSON whose parts can wait to be read.
//
// A run in parts brings each part of g.req as a text of its own, and what an API made (g.res.output) too. A part is
// read when the code reads it : until then a mark stands in its place in the map this is. Code never gets a mark :
//
// - what reads or sets one key (get, getOrDefault, put, remove, compute…, and every typed getter and every reader of a
//   JsonObject, which all pass through get) reads the part at that key first, and no other ;
// - what looks at everything at once (entrySet, values, forEach, equals, clone, writing it as JSON…) reads every part
//   which waits first ;
// - the names (keySet, containsKey, size) need no part to be read.
//
// When the code is done, a part nobody read or set is not looked at : it does not go back, and neither does what an
// API made. A part which was read or set is written, and held against the text it came as : it goes back only when it
// is no longer the same value.
//
// A request which came as one object is the same class without marks : every method is the one of the map then.
//
// The JDK 21 and later can read a map from its end (reversed, sequencedValues, lastEntry…) : a class which compiles
// on the JDK 20 can not name what those give, so the runner covers them in classes of its own which are compiled on
// the JDK 21 and later only (amrunner/Sequenced.java). It takes no run in parts on a JDK whose map has a method
// nothing covers.

package dev.apimaker.am;

import java.nio.charset.StandardCharsets;
import java.util.Base64;
import java.util.Collection;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.BiConsumer;
import java.util.function.BiFunction;
import java.util.function.Function;

/** The request and the answer of a run : an object of JSON whose parts can wait to be read. */
public abstract class Held extends JsonObject {
    private static final long serialVersionUID = 1L;

    /** What stands in the map for a part nobody read or set yet. Code never gets one. */
    private static final class Unread {
        /** The marks of the first parts of a run : they say nothing but which part they stand for, so every run has the same. */
        private static final Unread[] KNOWN = new Unread[32];

        static {
            for (int slot = 0; slot < KNOWN.length; slot++) KNOWN[slot] = new Unread(slot);
        }

        /** Which of the parts of its run it stands for. */
        final int slot;

        private Unread(int slot) {
            this.slot = slot;
        }

        static Unread of(int slot) {
            return slot < KNOWN.length ? KNOWN[slot] : new Unread(slot);
        }
    }

    /** What is known of the parts a run brought : the frame they came in, and where the text of each stands in it. */
    private static final class Parts {
        /** The frame of the run : the texts of the parts stand in it one after the other, as they came. */
        final byte[] frame;
        final String[] names;
        /** Where the text of each part starts : it ends where the next one starts. */
        final int[] starts;
        /** The text of a part as letters, once it was needed : to read the part, or to hold against it what the code left. */
        final String[] texts;
        /**
         * How many parts wait at most : none does once it is 0. It is written under the lock of this, after the map was :
         * who reads 0 here sees every part in the map, without the lock.
         */
        volatile int unread;

        Parts(byte[] frame, int count) {
            this.frame = frame;
            names = new String[count];
            starts = new int[count + 1];
            texts = new String[count];
        }

        String text(int slot) {
            String text = texts[slot];
            if (text == null) texts[slot] = text = new String(frame, starts[slot], starts[slot + 1] - starts[slot], StandardCharsets.UTF_8);
            return text;
        }

        Object read(int slot) {
            return Json.parse(text(slot));
        }

        /** What the text of a part starts with, which says what the part is : '{' an object, '[' a list, 'n' null… */
        char kind(int slot) {
            for (int at = starts[slot]; at < starts[slot + 1]; at++) {
                byte letter = frame[at];
                if (letter != ' ' && letter != '\t' && letter != '\r' && letter != '\n') return (char) (letter & 0xff);
            }
            return ' ';
        }

        /** Which part a name is : most are where they were among the names of the request. -1 for a name the code added. */
        int slotOf(String name, int near) {
            if (near < names.length && names[near].equals(name)) return near;
            for (int slot = 0; slot < names.length; slot++) {
                if (names[slot].equals(name)) return slot;
            }
            return -1;
        }

        /**
         * Whether what the code left of a part ({@code now}, as this runner writes it) is the value the part came as :
         * the very text the backend wrote, or the same value, which this runner writes another way (a number the
         * backend writes as 1e+21 is 1.0E21 here). The text it came as is read and written by this runner for that,
         * only when the two texts differ.
         */
        boolean same(int slot, StringBuilder now) {
            String was = text(slot);
            if (was.contentEquals(now)) return true;
            // An object which came is no list and no text now, whatever is in it : nothing is read to see that. (A
            // number is read : one which is too large for this runner is written as null.)
            char came = kind(slot);
            boolean number = came == '-' || (came >= '0' && came <= '9');
            if (!number && came != now.charAt(0)) return false;
            StringBuilder again = new StringBuilder(now.length() + 16);
            try {
                Json.write(again, Json.parse(was), Integer.MAX_VALUE);
            } catch (RuntimeException noJson) {
                // A text which can not be read was not read : what the code left there is its own.
                return false;
            }
            return again.compareTo(now) == 0;
        }
    }

    /** What is known of the parts of the run. Nothing for a request which came as one object, and for a copy. */
    private transient Parts parts;

    Held(Map<String, ?> keys) {
        super(keys);
    }

    // ───────────────────────────────────────── for the run ─────────────────────────────────────────

    /**
     * The parts of a run in parts. {@code named} is the name of each and the length of its text in bytes, in turn ; the
     * texts stand one after the other in {@code frame}, from {@code at} on. Every part waits to be read but the one
     * named {@code atOnce}, which the runner reads itself for every run. Gives where the texts end.
     *
     * Every length is held against the frame before it is used : a frame which says more than it holds is refused.
     */
    final int lay(byte[] frame, int at, List<?> named, String atOnce) {
        if ((named.size() & 1) != 0) throw new IllegalArgumentException("A run in parts names a part without the length of its text.");
        int count = named.size() >> 1;
        int there = super.size();
        Parts parts = new Parts(frame, count);
        int unread = 0;
        for (int slot = 0; slot < count; slot++) {
            if (!(named.get(2 * slot) instanceof String name)) throw new IllegalArgumentException("A run in parts names a part by what is no text.");
            int end = endOf(frame, at, named.get(2 * slot + 1));
            parts.names[slot] = name;
            parts.starts[slot] = at;
            parts.starts[slot + 1] = end;
            if (name.equals(atOnce)) {
                super.put(name, parts.read(slot));
            } else {
                super.put(name, Unread.of(slot));
                unread++;
            }
            at = end;
        }
        if (super.size() != there + count) throw new IllegalArgumentException("A run in parts names a part twice.");
        parts.unread = unread;
        this.parts = parts;
        return at;
    }

    /**
     * One part, at a key which keeps its place among the others when it is there already : what an API made, whose
     * text came by itself. It waits to be read. Gives where its text ends.
     */
    final int layOne(String name, byte[] frame, int at, Object length) {
        Parts parts = new Parts(frame, 1);
        parts.names[0] = name;
        parts.starts[0] = at;
        parts.starts[1] = endOf(frame, at, length);
        super.put(name, Unread.of(0));
        parts.unread = 1;
        this.parts = parts;
        return parts.starts[1];
    }

    /** Where a text ends in a frame, which starts at a place and is said to be so many bytes long. */
    private static int endOf(byte[] frame, int at, Object length) {
        if (!(length instanceof Long bytes) || bytes < 1 || bytes > frame.length - at) throw new IllegalArgumentException("A run in parts says a length its frame does not hold.");
        return at + bytes.intValue();
    }

    /** What a part which waits is, by what its text starts with ('{' an object, '[' a list, 'n' null…). 0 for a key no part waits at. */
    private char waitingAs(String name) {
        Parts parts = waiting();
        if (parts == null) return 0;
        synchronized (parts) {
            return super.get(name) instanceof Unread unread ? parts.kind(unread.slot) : 0;
        }
    }

    /** Whether a key holds something which is not null. A part which waits is not read to see it. */
    final boolean holds(String name) {
        char waiting = waitingAs(name);
        return waiting == 0 ? get(name) != null : waiting != 'n';
    }

    /** Whether a key holds an object. A part which waits is not read to see it. */
    final boolean holdsObject(String name) {
        char waiting = waitingAs(name);
        return waiting == 0 ? get(name) instanceof Map<?, ?> : waiting == '{';
    }

    /** Sets a key without giving what was there : a part which waits is not read to be replaced. */
    final void set(String key, Object value) {
        Parts parts = waiting();
        if (parts == null) {
            super.put(key, value);
            return;
        }
        synchronized (parts) {
            if (super.put(key, value) instanceof Unread) parts.unread = parts.unread - 1;
        }
    }

    /** The names of this and what the map holds at each, as they are at one moment : a part which waits is its mark. */
    private Object[] taken() {
        Parts parts = waiting();
        if (parts == null) return takenNow();
        synchronized (parts) {
            return takenNow();
        }
    }

    /**
     * (The names are asked, then the map itself for what it holds at each : never `entrySet()` or `values()`, which
     * this class reads every part for, and which the JDK 21 and later make of what a class of the runner covers.)
     */
    private Object[] takenNow() {
        Object[] taken = new Object[2 * super.size()];
        int at = 0;
        for (String name : super.keySet()) {
            if (at == taken.length) break;
            taken[at++] = name;
            taken[at++] = super.get(name);
        }
        return at == taken.length ? taken : java.util.Arrays.copyOf(taken, at);
    }

    /**
     * Writes what the code changed of a request which came in parts, as an object of JSON ({@code {}} when it changed
     * nothing). A part nobody read or set is what it was : it is not looked at. Any other is written, and held
     * against the text it came as ; a name the code added has no such text. A name the code took away is not said :
     * the backend keeps the part.
     *
     * The values are written outside the lock of the parts : writing one can run code of the account.
     */
    final void changedInto(StringBuilder out) {
        Parts parts = this.parts;
        Object[] taken = taken();
        StringBuilder now = null;
        boolean any = false;
        for (int at = 0; at < taken.length; at += 2) {
            Object value = taken[at + 1];
            if (value instanceof Unread) continue;
            String name = (String) taken[at];
            if (now == null) now = new StringBuilder(256);
            else now.setLength(0);
            int deep = written(now, value, Json.DEEPEST, "g.req", name);
            int slot = parts.slotOf(name, at >> 1);
            if (slot >= 0 && parts.same(slot, now)) continue;
            // It stands inside the frame and inside the changed parts : two deep already.
            if (deep > Json.DEEPEST - 2) throw tooDeep("g.req", name);
            out.append(any ? ',' : '{');
            any = true;
            Json.quote(out, name);
            out.append(':').append(now);
        }
        out.append(any ? "}" : "{}");
    }

    /**
     * Writes this as JSON for the answer of a run, without the parts nobody read or set : the backend has them. It is
     * how what an API made stays where it is when no code touches it.
     */
    final void leftInto(StringBuilder out) {
        Object[] taken = taken();
        boolean any = false;
        for (int at = 0; at < taken.length; at += 2) {
            Object value = taken[at + 1];
            if (value instanceof Unread) continue;
            String name = (String) taken[at];
            out.append(any ? ',' : '{');
            any = true;
            Json.quote(out, name);
            out.append(':');
            // Bytes which are the output (a picture a proxy of files sends) are written as a run which is not plain
            // writes them : JSON has nothing which stands for bytes, and an array is written as its numbers.
            if (value instanceof byte[] bytes && "output".equals(name)) {
                out.append("{\"$am\":\"b\",\"v\":\"").append(Base64.getEncoder().encodeToString(bytes)).append("\"}");
                continue;
            }
            // It stands inside the frame and inside the answer : two deep already.
            written(out, value, Json.DEEPEST - 2, "g.res", name);
        }
        out.append(any ? "}" : "{}");
    }

    /** Writes what a key holds, and gives how deep it is nested : what is nested deeper than {@code most} is refused in words. */
    static int written(StringBuilder out, Object value, int most, String of, String name) {
        try {
            return Json.write(out, value, most);
        } catch (Json.Deeper deeper) {
            throw tooDeep(of, name);
        }
    }

    static AmErrors tooDeep(String of, String name) {
        return new AmErrors(of + "." + name + " can not go back to the backend : it holds itself, or lists and objects more than " + Json.DEEPEST + " deep.");
    }

    // ───────────────────────────────────────── reading a part ─────────────────────────────────────────

    /** What is known of the parts, while one of them may wait : nothing for what came as one object, and once all were read. */
    private Parts waiting() {
        Parts parts = this.parts;
        return parts != null && parts.unread != 0 ? parts : null;
    }

    /** Reads the part a mark stands for, and puts it in the place of its mark. (Under the lock of the parts.) */
    private Object read(Parts parts, Unread unread) {
        Object value = parts.read(unread.slot);
        // The name is there : nothing is added to the map, and a loop over its names goes on.
        super.put(parts.names[unread.slot], value);
        parts.unread = parts.unread - 1;
        return value;
    }

    /**
     * Reads every part which waits : for what looks at all of this at once. A class of the runner calls it for the
     * methods of a map only a later JDK has.
     */
    protected final void filled() {
        Parts parts = waiting();
        if (parts == null) return;
        synchronized (parts) {
            int left = 0;
            try {
                // A mark stands only under a name the run came with : those names are asked, the map is not walked.
                for (String name : parts.names) {
                    if (super.get(name) instanceof Unread unread) {
                        left++;
                        super.put(name, parts.read(unread.slot));
                        left--;
                    }
                }
            } finally {
                // (A part which can not be read stays a mark : who reads it next is told why.)
                parts.unread = left == 0 ? 0 : parts.names.length;
            }
        }
    }

    @Override
    public Object get(Object key) {
        Parts parts = waiting();
        if (parts == null) return super.get(key);
        synchronized (parts) {
            Object held = super.get(key);
            return held instanceof Unread unread ? read(parts, unread) : held;
        }
    }

    @Override
    public Object put(String key, Object value) {
        Parts parts = waiting();
        if (parts == null) return super.put(key, value);
        synchronized (parts) {
            Object old = super.put(key, value);
            if (!(old instanceof Unread unread)) return old;
            parts.unread = parts.unread - 1;
            // What put gives is what was there : the part is read for that.
            return parts.read(unread.slot);
        }
    }

    @Override
    public Object remove(Object key) {
        Parts parts = waiting();
        if (parts == null) return super.remove(key);
        synchronized (parts) {
            Object old = super.remove(key);
            if (!(old instanceof Unread unread)) return old;
            parts.unread = parts.unread - 1;
            return parts.read(unread.slot);
        }
    }

    @Override
    public void clear() {
        Parts parts = waiting();
        if (parts == null) {
            super.clear();
            return;
        }
        synchronized (parts) {
            super.clear();
            parts.unread = 0;
        }
    }

    // What reads or changes one key : the part at that key is read first.

    @Override
    public Object getOrDefault(Object key, Object otherwise) {
        if (waiting() != null) get(key);
        return super.getOrDefault(key, otherwise);
    }

    @Override
    public Object putIfAbsent(String key, Object value) {
        if (waiting() != null) get(key);
        return super.putIfAbsent(key, value);
    }

    @Override
    public boolean remove(Object key, Object value) {
        if (waiting() != null) get(key);
        return super.remove(key, value);
    }

    @Override
    public boolean replace(String key, Object old, Object value) {
        if (waiting() != null) get(key);
        return super.replace(key, old, value);
    }

    @Override
    public Object replace(String key, Object value) {
        if (waiting() != null) get(key);
        return super.replace(key, value);
    }

    @Override
    public Object computeIfAbsent(String key, Function<? super String, ? extends Object> made) {
        if (waiting() != null) get(key);
        return super.computeIfAbsent(key, made);
    }

    @Override
    public Object computeIfPresent(String key, BiFunction<? super String, ? super Object, ? extends Object> made) {
        if (waiting() != null) get(key);
        return super.computeIfPresent(key, made);
    }

    @Override
    public Object compute(String key, BiFunction<? super String, ? super Object, ? extends Object> made) {
        if (waiting() != null) get(key);
        return super.compute(key, made);
    }

    @Override
    public Object merge(String key, Object value, BiFunction<? super Object, ? super Object, ? extends Object> merged) {
        if (waiting() != null) get(key);
        return super.merge(key, value, merged);
    }

    // What looks at everything : every part which waits is read first.

    @Override
    public boolean containsValue(Object value) {
        filled();
        return super.containsValue(value);
    }

    @Override
    public Set<Map.Entry<String, Object>> entrySet() {
        filled();
        return super.entrySet();
    }

    @Override
    public Collection<Object> values() {
        filled();
        return super.values();
    }

    @Override
    public void forEach(BiConsumer<? super String, ? super Object> each) {
        filled();
        super.forEach(each);
    }

    @Override
    public void replaceAll(BiFunction<? super String, ? super Object, ? extends Object> made) {
        filled();
        super.replaceAll(made);
    }

    @Override
    public boolean equals(Object other) {
        if (other == this) return true;
        filled();
        return super.equals(other);
    }

    @Override
    public int hashCode() {
        filled();
        return super.hashCode();
    }

    /** A copy : an object of its own, which knows nothing of the parts of a run. */
    @Override
    public Object clone() {
        filled();
        Held copy = (Held) super.clone();
        copy.parts = null;
        return copy;
    }

    /** Written by the JDK (java.io) : every part is read first, and what is written holds no mark. */
    protected Object writeReplace() {
        filled();
        return this;
    }
}
