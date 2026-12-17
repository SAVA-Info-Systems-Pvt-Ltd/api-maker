// What a call of g.sys takes, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.Map;

/**
 * A mock written in the code of a test case, next to the small test ({@code mocks: [...]}) or added while
 * it runs ({@code g.sys.test.mock(...)}). It answers a {@code g.sys} call instead of the real API.
 *
 * <p>{@code new Mock("db.getAll")}
 */
public final class Mock extends Params<Mock> {
    /** Nothing is set yet : each key is set by the method of its name. */
    public Mock() {
    }

    /** Made with what it is about : {@code method}. A value which is null is left out. */
    public Mock(String method) {
        method(method);
    }

    /** Made of the keys of an object of JSON, as they are : what a request brought, or a map of the code. */
    public Mock(Map<String, ?> keys) {
        super(keys);
    }

    /**
     * The mocked call : the id of the API ({@code SCHEMA_GET_ALL}) or its name in code ({@code
     * g.sys.db.getAll}, {@code db.getAll}).
     *
     * <p>Required.
     */
    public Mock method(String method) {
        return put("method", method);
    }

    /**
     * When the mock applies : one entry per argument of the call, in order. An object matches an argument
     * which has (at least) the same keys with the same values, at any depth, a string, a number or a
     * boolean must be equal, a function is called with the argument and must return true. No {@code when}
     * : the mock answers every call of the method.
     */
    public Mock when(Object when) {
        return put("when", when);
    }

    /** {@code when}, under a name which is no word of Kotlin : code of Kotlin writes it without backticks. */
    public Mock whenever(Object when) {
        return when(when);
    }

    /**
     * The condition of the first argument of the call, a function of the test : the mock answers when it
     * returns true.
     */
    public Mock whenMatches(MockFunction.Condition function) {
        return put("when", function);
    }

    /**
     * The answer : a value, or a function called with the arguments of the call : what it returns is the
     * answer, what it throws the failure of the call.
     */
    public Mock returns(Object returns) {
        return put("return", returns);
    }

    /**
     * The answer, computed from the arguments of the call by a function of the test : what it returns is
     * the answer, what it throws the failure of the call.
     */
    public Mock answers(MockFunction.Answer function) {
        return put("return", function);
    }

    /**
     * The call fails with these errors instead, as the API would fail : a text (the message), an error
     * {@code { message, code }}, a list of errors, or {@code true}. An error without a {@code code} has
     * 500.
     */
    public Mock error(Object error) {
        return put("error", error);
    }

    /**
     * The mock answers this many calls, then the next mock (or the real API) answers. No {@code times} :
     * every call.
     */
    public Mock times(long times) {
        return put("times", times);
    }
}
