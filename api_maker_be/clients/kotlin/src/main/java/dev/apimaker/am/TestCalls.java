// The calls of a part of g.sys, with their types. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;

/** g.sys.test : Helpers of the test cases. Only available while a test case runs. */
public final class TestCalls {
    private final Run run;

    TestCalls(Run run) {
        this.run = run;
    }

    /**
     * Runs a custom API of this account here, in the process of the test, with the mocks of the test in
     * effect for every {@code g.sys} call the API makes. Returns what the API returned. The errors it
     * throws are thrown here. The pre and post hooks of the API are not run : this is the code of the API
     * alone. With {@code getFullResponse} true : {@code { data, statusCode, headers, logs, warnings,
     * shared }}.
     */
    public Object runCustomApi(RunCustomApi options) {
        return run.call("test.runCustomApi", options);
    }

    /**
     * runCustomApi with the whole answer of the API : its {@code data}, {@code statusCode}, {@code
     * headers}, {@code logs}, {@code warnings} and {@code shared}.
     */
    public RunCustomApiResponse runCustomApiFull(RunCustomApi options) {
        return RunCustomApiResponse.of(run.call("test.runCustomApi", options, true));
    }

    /**
     * Adds one or more mocks for the rest of the small test. They win over the mocks of the test case
     * document. A mock answers with a value, with errors ({@code error}), or with a function of the
     * arguments of the call, as many times as it says ({@code times}).
     */
    public void mock(Mock mock) {
        run.call("test.mock", mock);
    }

    /** Adds several mocks for the rest of the small test. */
    public void mocks(List<Mock> mocks) {
        run.call("test.mock", mocks);
    }

    /**
     * Removes the mocks of {@code method} for the rest of the small test, or every mock when no method is
     * given.
     */
    public void clearMocks() {
        run.call("test.clearMocks");
    }

    /**
     * Removes the mocks of {@code method} for the rest of the small test, or every mock when no method is
     * given.
     */
    public void clearMocks(String method) {
        run.call("test.clearMocks", method);
    }

    /** The calls the mocks answered so far in this small test, optionally only those of {@code method}. */
    public List<MockCall> calls() {
        return Read.list(run.call("test.calls"), MockCall::of);
    }

    /** The calls the mocks answered so far in this small test, optionally only those of {@code method}. */
    public List<MockCall> calls(String method) {
        return Read.list(run.call("test.calls", method), MockCall::of);
    }
}
