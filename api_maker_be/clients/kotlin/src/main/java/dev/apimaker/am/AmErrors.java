package dev.apimaker.am;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * Errors : what a call of g.sys throws when it fails, and what code throws to answer with errors.
 *
 * <pre>throw new AmErrors("The order is closed.", 409);</pre>
 */
public class AmErrors extends RuntimeException {
    private static final long serialVersionUID = 1L;

    /** The errors : objects of JSON, each with what it says (its code, its message, its field, its type). */
    public final List<ResponseError> errors;

    /** The code of the first error. */
    public final int code;

    /** One error, with the code 500. */
    public AmErrors(String message) {
        this(message, 500);
    }

    /** One error : {@code throw new AmErrors("The order is closed.", 409);} */
    public AmErrors(String message, int code) {
        super(message);
        this.code = code;
        this.errors = new ArrayList<>();
        this.errors.add(new ResponseError(JsonObject.of("code", code, "message", message)));
    }

    /** Errors as the backend gives them : objects with a code and a message, or texts. */
    public AmErrors(List<?> errors) {
        this(objectsOf(errors), true);
    }

    private AmErrors(List<ResponseError> errors, boolean asGiven) {
        super(messageOf(errors));
        this.errors = errors;
        this.code = errors.isEmpty() ? 500 : errors.get(0).getInt("code", 500);
    }

    private static List<ResponseError> objectsOf(List<?> errors) {
        List<ResponseError> objects = new ArrayList<>();
        if (errors == null) return objects;
        for (Object error : errors) {
            if (error instanceof ResponseError known) objects.add(known);
            else if (error instanceof Map<?, ?>) objects.add(new ResponseError(JsonObject.from(error)));
            else if (error != null) objects.add(new ResponseError(JsonObject.of("code", 500, "message", String.valueOf(error))));
        }
        return objects;
    }

    private static String messageOf(List<ResponseError> errors) {
        if (errors.isEmpty() || errors.get(0).get("message") == null) return "Error in code.";
        Object message = errors.get(0).get("message");
        return message instanceof String text ? text : Json.stringify(message);
    }
}
