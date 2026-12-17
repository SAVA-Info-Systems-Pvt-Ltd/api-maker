// The library of g in Java and Kotlin : the calls of g.sys with their types (classes written from types.ts), the
// values of JSON and the errors. The app gets g from dev.apimaker.ApiMakerG : what a call takes is a class of its
// own (GetAll, GetById, Query…), what it answers has a type : rows are objects of JSON (JsonObject, a Map).

package dev.apimaker.am;

import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/** g : the calls of g.sys, and the logger. */
public final class G {
    /** What all the code of the sandbox shares. */
    private static final Map<String, Object> SHARED = new ConcurrentHashMap<>();

    /** The request : {@code g.req.getBody().getString("name")}. What code puts into it is the request of what runs after it. */
    public final Request req;

    /** The answer : {@code g.res.setStatusCode(201)}. */
    public final Response res;

    /** The calls of the backend. */
    public final Sys sys;

    /** The logs of the answer. */
    public final Logger logger;

    /** What all the code of the sandbox shares, whatever piece of code wrote it. */
    public final Map<String, Object> shared = SHARED;

    /** For the runner. */
    public G(Run run) {
        this.req = run.req;
        this.res = run.res;
        this.sys = new Sys(run);
        this.logger = new Logger(run);
    }
}
