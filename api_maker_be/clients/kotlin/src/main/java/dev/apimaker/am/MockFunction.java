package dev.apimaker.am;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicLong;

/**
 * The functions of the mocks of the tests : an answer computed from the arguments of the call ({@code new
 * Mock("db.getAll").answers(args -> List.of(Map.of("id", 1)))}), a condition which looks at an argument ({@code
 * .whenMatches(query -> "orders".equals(JsonObject.from(query).getString("collection")))}). They stay in this process :
 * the backend is given a number for each, and asks for it when the mock answers a call ({@code mockFunction}). Each
 * is kept with the id of the run which handed it over, until its test is over.
 */
public final class MockFunction {
    private MockFunction() {
    }

    /** An answer computed from the arguments of the call : what it returns is the answer, what it throws the failure of the call. */
    @FunctionalInterface
    public interface Answer extends ToJson {
        /** The answer of a call given these arguments : objects are {@link JsonObject}. */
        Object answer(List<Object> args) throws Exception;

        @Override
        default Object toJson() {
            return Json.map("$fn", keep("", this));
        }
    }

    /** A condition on the argument of the call at its place in {@code when} : the mock answers when it returns true. */
    @FunctionalInterface
    public interface Condition extends ToJson {
        /** Whether the mock answers a call given this argument : an object is a {@link JsonObject}. */
        boolean matches(Object arg) throws Exception;

        @Override
        default Object toJson() {
            return Json.map("$fn", keep("", this));
        }
    }

    /** Number → the id of the run, and the function. */
    private static final Map<Long, Object[]> KEPT = new ConcurrentHashMap<>();
    private static final AtomicLong NUMBERS = new AtomicLong();

    private static long keep(String run, Object function) {
        long number = NUMBERS.incrementAndGet();
        KEPT.put(number, new Object[] { run, function });
        return number;
    }

    /** What {@code test.mock} is given, its functions handed over as {@code {"$fn": n}} : the functions stay here. */
    static Object handedOver(Object run, Object value) {
        if (value instanceof Answer || value instanceof Condition) return Json.map("$fn", keep(String.valueOf(run), value));
        if (value instanceof ToJson shaped && !(value instanceof Map<?, ?>)) {
            Object said = shaped.toJson();
            return said == value ? value : handedOver(run, said);
        }
        if (value instanceof Map<?, ?> object) {
            Map<String, Object> out = new LinkedHashMap<>();
            for (Map.Entry<?, ?> entry : object.entrySet()) out.put(String.valueOf(entry.getKey()), handedOver(run, entry.getValue()));
            return out;
        }
        if (value instanceof Iterable<?> items) {
            List<Object> out = new ArrayList<>();
            for (Object item : items) out.add(handedOver(run, item));
            return out;
        }
        if (value instanceof Object[] items) {
            List<Object> out = new ArrayList<>();
            for (Object item : items) out.add(handedOver(run, item));
            return out;
        }
        return value;
    }

    /** For the runner : the test of a run is over, the functions of its mocks are of no use any more. */
    public static void forget(G g) {
        String run = String.valueOf(g.sys.runId());
        KEPT.entrySet().removeIf(kept -> run.equals(kept.getValue()[0]));
    }

    /**
     * For the runner ({@code mockFunction}) : the function of a mock, called with the arguments of the call (or the
     * argument a condition is about). What it gives is the answer, what it throws the failure of the call.
     */
    public static Object call(long number, List<Object> args) throws Exception {
        Object[] kept = KEPT.get(number);
        if (kept == null) throw new IllegalStateException("The function of this mock is gone : the test which gave it is over.");
        List<Object> given = new ArrayList<>();
        for (Object arg : args) given.add(arg instanceof Map<?, ?> ? JsonObject.from(arg) : arg);
        if (kept[1] instanceof Condition condition) return condition.matches(given.isEmpty() ? null : given.get(0));
        return ((Answer) kept[1]).answer(given);
    }
}
