package dev.apimaker.am;

/** g.sys : the calls of the backend. */
public final class Sys {
    private final Run run;

    /** g.sys.db */
    public final Db db;

    /** g.sys.system */
    public final SystemApis system;

    /** g.sys.cache */
    public final Cache cache;

    /** g.sys.test : inside a test case. */
    public final TestCalls test;

    Sys(Run run) {
        this.run = run;
        this.db = new Db(run);
        this.system = new SystemApis(run);
        this.cache = new Cache(run);
        this.test = new TestCalls(run);
    }

    /** Calls an API of the backend by its name in JavaScript ({@code db.getAll}). */
    public Object call(String api, Object... args) {
        return run.call(api, args);
    }

    /** The id of the run of this g. */
    Object runId() {
        return run.id;
    }
}
