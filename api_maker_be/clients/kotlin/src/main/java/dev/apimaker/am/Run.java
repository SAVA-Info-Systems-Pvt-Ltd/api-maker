// One run of code, for the runner : its request and its answer, how its calls reach the backend, and the frame which
// answers it.
//
// A run comes in parts, or as one object. In parts (the backend sends them to a runner which says `parts`), the
// frame of the run is its head and then the text of each part of g.req, and of what an API made : the request and the
// answer are made of those texts where they stand, and a part is read when the code reads it (Held.java). As one
// object, the request was read whole with its frame, and is written once as it came, to be held against what the code
// leaves of it.
//
// Either way the frame which answers the run says the same : the parts of the request which are no longer the value
// they came as, and the answer.

package dev.apimaker.am;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** For the runner : one run of code, and what its calls go through. */
public final class Run {
    /** How the runner sends a call to the backend, and waits for its answer. */
    @FunctionalInterface
    public interface Caller {
        /** The answer of the backend : {@code ok}, {@code value} or {@code errors}, {@code logs}. */
        Map<String, Object> call(Run run, String api, List<Object> args, Rows each);
    }

    /** The part of a request the runner reads itself for every run ({@link #ready}) : it never waits to be read. */
    private static final String READ_FOR_EVERY_RUN = "params";

    /** The id of the run. */
    public final Object id;

    /** The request. */
    public final Request req;

    /** The answer. */
    public final Response res;

    private final Caller caller;

    /**
     * The request as JSON when the run started, of a request which came as one object : what the code changed is
     * found against it. Nothing for a run in parts : each part has the text it came as.
     */
    private final String before;

    /** For the runner : a run which came as one object. The request and the answer are the objects it read, as they are. */
    public Run(Object id, Map<String, Object> req, Map<String, Object> res, Caller caller) {
        this.id = id;
        // Only what the code changed of the request goes back. The request is written once as it came : most code
        // leaves it alone, and then it is the same text when the code is done.
        this.before = Json.stringify(req);
        this.req = new Request(req);
        this.res = new Response(res);
        this.caller = caller;
    }

    /**
     * For the runner : a run in parts. {@code req} has no key yet, {@code res} has the keys the head of the run says.
     * {@code parts} is what the head says of the parts of the request (the name of each and the length of its text
     * in bytes, in turn) : their texts stand one after the other in {@code frame}, from {@code at} on. {@code output}
     * is what the head says of what an API made (the length of its text, which stands after the parts), or nothing.
     *
     * A frame which does not hold exactly what its head says is refused : nothing of it is used.
     */
    public Run(Object id, Request req, Response res, byte[] frame, int at, Object parts, Object output, Caller caller) {
        if (!(parts instanceof List<?> named)) throw new IllegalArgumentException("A run in parts does not name its parts.");
        this.id = id;
        this.req = req;
        this.res = res;
        this.caller = caller;
        this.before = null;
        int end = req.lay(frame, at, named, READ_FOR_EVERY_RUN);
        if (output != null) end = res.layOne("output", frame, end, output);
        if (end != frame.length) throw new IllegalArgumentException("A run in parts holds more than its head says.");
    }

    /**
     * For the runner, before any code runs : what g always has is made when it is missing. A part which waits to be
     * read is not read to see that it is there : what its text starts with says what it is.
     */
    public void ready() {
        // The body of a save of several rows, or of a custom API which takes a list, is a list : it stays.
        if (!req.holds("body")) req.set("body", new JsonObject());
        for (String name : List.of("query", "params", "headers")) {
            if (!req.holdsObject(name)) req.set(name, new JsonObject());
        }
        for (String name : List.of("shared", "headers")) {
            if (!(res.get(name) instanceof Map<?, ?>)) res.set(name, new JsonObject());
        }
        for (String name : List.of("errors", "warnings", "logs")) {
            if (!(res.get(name) instanceof List<?>)) res.set(name, new ArrayList<Object>());
        }
        // An event which is tested gets what was sent as its data.
        if ("/test--hook".equals(Json.get(req, "params", "tail")) && "true".equalsIgnoreCase(String.valueOf(Json.get(req, "headers", "x-am-test-event")))) {
            req.set("eventData", req.get("body"));
            req.set("body", null);
        }
    }

    /** For the runner : what a piece of code returned is the output of the answer. What an API made is not read to be replaced. */
    public void returned(Object output) {
        res.set("output", output);
        res.set("isReturnByUser", true);
    }

    /**
     * For the runner : the frame which answers the run, {@code {"t":"done","id":7,"req":{…},"res":{…},"plain":true}}.
     * {@code req} holds the parts of the request which are no longer what they came as ({@code {}} when the code
     * changed nothing), {@code res} the answer : without what an API made, when the run came in parts and no code
     * touched it. What the code left and can not be written (it holds itself) is thrown, in words.
     */
    public String done() {
        StringBuilder out = new StringBuilder(256).append("{\"t\":\"done\",\"id\":");
        Json.write(out, id, Json.DEEPEST - 1);
        out.append(",\"req\":");
        if (before == null) req.changedInto(out);
        else changedInto(out);
        out.append(",\"res\":");
        res.leftInto(out);
        return out.append(",\"plain\":true}").toString();
    }

    /** Writes what the code changed of a request which came as one object : each part which is not written as it was. */
    private void changedInto(StringBuilder out) {
        StringBuilder now = new StringBuilder(before.length() + 16);
        boolean same;
        try {
            // (A part can be as deep as the backend reads, and the request holds the parts.)
            Json.write(now, req, Json.DEEPEST + 1);
            same = before.contentEquals(now);
        } catch (Json.Deeper deeper) {
            // A part holds itself, or is nested too deep : which one is said below, where each is written.
            same = false;
        }
        if (same) {
            out.append("{}");
            return;
        }
        // The code changed the request : each part of it which is not what it was goes back.
        Map<String, String> was = new HashMap<>();
        for (Map.Entry<String, Object> entry : Json.object(Json.parse(before)).entrySet()) was.put(entry.getKey(), Json.stringify(entry.getValue()));
        boolean any = false;
        for (Map.Entry<String, Object> entry : req.entrySet()) {
            now.setLength(0);
            int deep = Held.written(now, entry.getValue(), Json.DEEPEST, "g.req", entry.getKey());
            String text = was.get(entry.getKey());
            if (text != null && text.contentEquals(now)) continue;
            // It stands inside the frame and inside the changed parts : two deep already.
            if (deep > Json.DEEPEST - 2) throw Held.tooDeep("g.req", entry.getKey());
            out.append(any ? ',' : '{');
            any = true;
            Json.quote(out, entry.getKey());
            out.append(':').append(now);
        }
        out.append(any ? "}" : "{}");
    }

    /**
     * For the runner : a message as the text of its frame. The backend reads lists and objects no deeper than 512
     * inside each other ({@code Json.DEEPEST}), and takes nothing of a frame which goes deeper : such a message is
     * refused here, in words. A value which holds itself is one.
     */
    public static String frame(Map<String, Object> message) {
        StringBuilder out = new StringBuilder(128);
        try {
            Json.write(out, message, Json.DEEPEST);
        } catch (Json.Deeper deeper) {
            throw new AmErrors("What is said to the backend holds itself, or lists and objects more than " + Json.DEEPEST + " deep : it can not be sent.");
        }
        return out.toString();
    }

    synchronized void log(String text) {
        if (!(res.get("logs") instanceof List<?>)) res.put("logs", new ArrayList<>());
        res.getList("logs").add(text);
    }

    private Object answer(Map<String, Object> answer) {
        if (answer.get("logs") instanceof List<?> logs) {
            for (Object log : logs) log(String.valueOf(log));
        }
        if (Boolean.TRUE.equals(answer.get("ok"))) return answer.get("value");
        if (answer.get("errors") instanceof List<?> errors) throw new AmErrors(errors);
        throw new AmErrors("The backend did not say what went wrong.");
    }

    private static List<Object> listed(Object[] args) {
        List<Object> list = new ArrayList<>();
        if (args != null) {
            for (Object arg : args) list.add(arg);
        }
        return list;
    }

    /**
     * A call of the backend : what it answers, its errors thrown. The functions of the mocks {@code test.mock} is
     * given stay here : the backend is given a number for each ({@link MockFunction}).
     */
    Object call(String api, Object... args) {
        List<Object> given = listed(args);
        if ("test.mock".equals(api)) given.replaceAll(arg -> MockFunction.handedOver(id, arg));
        return answer(caller.call(this, api, given, null));
    }

    /** A call of the backend which is asked for its whole answer : the errors of the API are in it. */
    Object full(String api, Object... args) {
        List<Object> given = listed(args);
        given.add(JsonObject.of("$full", true));
        return answer(caller.call(this, api, given, null));
    }

    /** A call of the backend which hands its rows over as they arrive. */
    void stream(String api, Object query, Rows each) {
        if (each == null) throw new AmErrors(api + " takes a query and a function which gets each row.");
        answer(caller.call(this, api, listed(new Object[] { query }), each));
    }
}
