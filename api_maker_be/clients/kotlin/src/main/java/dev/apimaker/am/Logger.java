package dev.apimaker.am;

import java.util.ArrayList;
import java.util.List;

/** g.logger : what it is given goes to the logs of the answer. */
public final class Logger {
    private final Run run;

    Logger(Run run) {
        this.run = run;
    }

    private void write(Object[] parts) {
        List<String> written = new ArrayList<>();
        if (parts != null) {
            for (Object part : parts) {
                if (part == null) written.add("null");
                else if (part instanceof String text) written.add(text);
                else if (part instanceof Throwable error) written.add(Json.pretty(Json.map("code", 500, "message", error.getClass().getSimpleName() + ": " + error.getMessage())));
                else written.add(Json.pretty(part));
            }
        }
        run.log(String.join(" ", written));
    }

    /** Writes to the logs of the answer. */
    public void log(Object... parts) {
        write(parts);
    }

    /** Writes to the logs of the answer. */
    public void debug(Object... parts) {
        write(parts);
    }

    /** Writes to the logs of the answer. */
    public void info(Object... parts) {
        write(parts);
    }

    /** Writes to the logs of the answer. */
    public void warn(Object... parts) {
        write(parts);
    }

    /** Writes to the logs of the answer. */
    public void error(Object... parts) {
        write(parts);
    }
}
