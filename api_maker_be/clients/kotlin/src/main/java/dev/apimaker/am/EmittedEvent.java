// What a call of g.sys answers, with the types of its keys. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;
import java.util.Map;

/** What {@code emitEvent} answers : the event, with what each of its listeners returned. */
public final class EmittedEvent extends JsonObject {
    private static final long serialVersionUID = 1L;

    /** Made of the keys of an object of JSON, as they are. */
    public EmittedEvent(Map<String, ?> keys) {
        super(keys);
    }

    /** What the backend answered, as this : without keys when it answered no object. */
    static EmittedEvent of(Object answered) {
        return new EmittedEvent(Read.object(answered));
    }

    /** Name of the event. */
    public String getName() {
        return getString("name");
    }

    /** What the event carries : the {@code g.req.eventData} of its listeners. */
    public Object getEventData() {
        return get("eventData");
    }

    /** The listeners which were asked for. Every listener of the event ran when it is missing. */
    public List<String> getExecuteListeners() {
        return getStrings("executeListeners");
    }

    /** What each listener returned. */
    public List<JsonObject> getOutputArr() {
        return getObjects("outputArr");
    }

    /** The events this one was emitted from : an event does not start itself again. */
    public JsonObject getExecutedEvents() {
        return getObject("executedEvents");
    }
}
