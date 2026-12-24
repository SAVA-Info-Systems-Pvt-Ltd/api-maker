//! The events of an account (`am_events`, `EventUtils`).
//!
//! An event has a name and listeners, which are pieces of code. Emitting it (`emit-event`, or
//! `g.sys.system.emitEvent` from code) runs the listeners one after the other, and answers what each of them
//! returned. A listener can emit events itself : the events which are being emitted go with every call
//! (`executedEvents`), and an event which is among them is refused, so that a chain of events ends.
//!
//! An event can also name APIs which trigger it : once such an API answered, the event is emitted behind the
//! answer, with the answer as its data ([`Trigger`]).

use std::sync::Arc;

use am_sandbox::Code;
use am_value::js::value::{is_truthy, to_text};
use bson::{Bson, Document, doc};

use crate::app::{App, collection};
use crate::code::{self, CodeToRun, Exchange, hash_code};
use crate::consts::{header, status};
use crate::error::{Outcome, ResponseError, Thrown};
use crate::request::{ApiRequest, Common, Sender};

/// The category the code of a listener runs as (`EAPICategory.EVENTS`).
const CATEGORY: &str = "EVENTS";

/// The request an event is emitted for, as its listeners are told about it (`sandboxReqTemp`).
struct Emitter<'a> {
    user: &'a Arc<Document>,
    request_id: &'a str,
    headers: &'a Document,
    params: &'a Document,
    auth: &'a Document,
    /// What the request is about (`reqInfo`), when its API says so.
    info: Option<&'a Document>,
    /// The listeners see the values as they are, see [`Exchange::as_is`].
    as_is: bool,
    /// The answers the code which emits the event runs for ([`Exchange::for_answers`]) : it waits for the listeners, what
    /// they write is written for it. None for an event an API triggers : its answer was made before.
    for_answers: Option<Arc<str>>,
    /// Where the tables are noted whose rows that code reads ([`Exchange::made_of`]) : it gets what the listeners return.
    made_of: Option<Arc<crate::cache::MadeOf>>,
    /// The request that code runs for ([`Exchange::for_request`]).
    for_request: Option<u64>,
}

/// What the listeners of the events of one request leave behind.
struct Left<'a> {
    /// `g.res`, which the listeners share.
    res: &'a mut Document,
    /// How long they waited for their sandboxes.
    waited_ms: &'a mut u64,
    /// The event which was emitted last.
    event: &'a mut Option<String>,
}

/// `emit-event` : one event, or a list of them. Each is answered with its name, the listeners which ran and
/// what they returned; an event which was not emitted with `null`.
///
/// # Errors
///
/// What went wrong with the events and their listeners : the answer has what was emitted as well
/// (`g.res.output`).
pub(super) async fn emit(app: &Arc<App>, request: &ApiRequest, am: &mut Common) -> Outcome<Bson> {
    let (events, is_list) = match &request.body {
        Bson::Array(events) => (events.clone(), true),
        one => (vec![one.clone()], false),
    };
    // The events which are being emitted : the ones the code of the request was started by, else the ones a
    // call names, else none.
    let known = am.code.req.get("executedEvents").filter(|known| is_truthy(known)).cloned();
    let user = Arc::clone(&am.user);
    let (request_id, params, auth) = (am.request_id.clone(), am.base_params.clone(), am.auth.clone());
    let mut headers = request.headers.clone();
    headers.insert(header::REQUEST_ID, request_id.clone());
    let emitter = Emitter {
        user: &user,
        request_id: &request_id,
        headers: &headers,
        params: &params,
        auth: &auth,
        info: None,
        as_is: am.internals.is_api_request_from_user == Some(false),
        for_answers: crate::cache::for_answers(am),
        made_of: crate::cache::noted_by_code(am),
        for_request: am.internals.sender.map(|sender| sender.request),
    };
    am.code.ran_code = true;
    let mut left = Left { res: &mut am.code.res, waited_ms: &mut am.code.waited_ms, event: &mut am.code.event };

    let mut outputs = Vec::with_capacity(events.len());
    let mut errors: Vec<ResponseError> = Vec::new();
    // The events a call names are noted in what the call sent : the body of the request shows them afterwards.
    let mut noted: Vec<Bson> = Vec::new();
    let mut changed = false;
    for event in &events {
        let empty = Document::new();
        let of_call = event.as_document().unwrap_or(&empty);
        let named = of_call.get("executedEvents").filter(|named| is_truthy(named));
        let mut executed = match known.as_ref().or(named) {
            Some(Bson::Document(executed)) => executed.clone(),
            _ => doc! { "eventNameMap": {}, "eventNameArr": [] },
        };
        outputs.push(execute(app, &emitter, &mut left, of_call, &mut executed, &mut errors).await?);
        let mut after = event.clone();
        if known.is_none()
            && named.is_some()
            && let Bson::Document(after) = &mut after
        {
            after.insert("executedEvents", executed);
            changed = true;
        }
        noted.push(after);
    }
    if changed {
        am.code.body_seen = Some(if is_list { Bson::Array(noted) } else { noted.swap_remove(0) });
    }
    let output = if is_list { Bson::Array(outputs) } else { outputs.into_iter().next().unwrap_or(Bson::Undefined) };
    if errors.is_empty() {
        return Ok(output);
    }
    am.code.res.insert("output", output);
    Err(Thrown::Errors(errors))
}

/// Emits one event (`executeEvent`) : its listeners run in their order, all of them or the ones which are
/// named.
async fn execute(
    app: &Arc<App>,
    emitter: &Emitter<'_>,
    left: &mut Left<'_>,
    event: &Document,
    executed: &mut Document,
    errors: &mut Vec<ResponseError>,
) -> Outcome<Bson> {
    let name = event.get("name").map_or_else(|| "undefined".to_owned(), to_text);
    let asked: Vec<String> = match event.get("executeListeners") {
        Some(Bson::Array(names)) => names.iter().map(to_text).collect(),
        _ => Vec::new(),
    };
    let known = executed.get_document("eventNameMap").ok().and_then(|map| map.get(&name)).is_some_and(is_truthy);
    if known {
        note(executed, &name, false);
        let chain: Vec<String> = match executed.get_array("eventNameArr") {
            Ok(names) => names.iter().map(|name| format!("({})", to_text(name))).collect(),
            Err(_) => Vec::new(),
        };
        let message = format!("Circular chain found in event emitting. {}", chain.join(" ➜ "));
        errors.push(doc! { "message": message, "code": status::BAD_REQUEST });
        return Ok(Bson::Null);
    }

    let Ok(user) = emitter.user.get_object_id("_id") else { return Ok(Bson::Null) };
    let Some(found) = app.find_one(collection::EVENTS, doc! { "name": &name, "user": user }).await? else {
        let message = format!("Event not found with name: '{name}', adminId: '{}'", user.to_hex());
        errors.push(doc! { "message": message, "code": status::BAD_REQUEST });
        return Ok(Bson::Null);
    };
    // The entry of the request in the logs names the event.
    *left.event = Some(found.get_str("name").unwrap_or(&name).to_owned());
    note(executed, &name, true);

    let listeners: Vec<&Document> = match found.get_array("eventListeners") {
        Ok(listeners) => listeners.iter().filter_map(Bson::as_document).collect(),
        Err(_) => Vec::new(),
    };
    let name_of = |listener: &Document| listener.get("name").map(to_text).unwrap_or_default();
    let before = errors.len();
    for wanted in &asked {
        if !listeners.iter().any(|listener| name_of(listener) == *wanted) {
            let message = format!("Listener not found with name '{wanted}'.");
            errors.push(doc! { "message": message, "code": status::BAD_REQUEST });
        }
    }
    let mut ran: Vec<Bson> = Vec::new();
    let mut outputs: Vec<Bson> = Vec::new();
    if errors.len() == before {
        for listener in listeners {
            let listener_name = name_of(listener);
            if !asked.is_empty() && !asked.contains(&listener_name) {
                continue;
            }
            listen(app, emitter, left, event.get("eventData"), listener, executed, errors).await;
            ran.push(Bson::String(listener_name.clone()));
            let mut output = Document::new();
            output.insert("listenerName", listener_name);
            output.insert("output", left.res.get("output").cloned().unwrap_or(Bson::Undefined));
            outputs.push(Bson::Document(output));
        }
    }
    let mut emitted = Document::new();
    emitted.insert("name", found.get("name").cloned().unwrap_or(Bson::Undefined));
    emitted.insert("executeListeners", ran);
    emitted.insert("outputArr", outputs);
    Ok(Bson::Document(emitted))
}

/// Notes an event among the ones which are being emitted.
fn note(executed: &mut Document, name: &str, in_map: bool) {
    if in_map {
        match executed.get_mut("eventNameMap") {
            Some(Bson::Document(map)) => {
                map.insert(name, 1);
            }
            _ => {
                executed.insert("eventNameMap", doc! { name: 1 });
            }
        }
    }
    match executed.get_mut("eventNameArr") {
        Some(Bson::Array(names)) => names.push(Bson::String(name.to_owned())),
        _ => {
            executed.insert("eventNameArr", vec![Bson::String(name.to_owned())]);
        }
    }
}

/// Runs the code of one listener (`executeEventListenerCode`). What it returns is `g.res.output` afterwards;
/// what it throws goes to `errors`, and the listeners after it run all the same.
async fn listen(
    app: &Arc<App>,
    emitter: &Emitter<'_>,
    left: &mut Left<'_>,
    data: Option<&Bson>,
    listener: &Document,
    executed: &Document,
    errors: &mut Vec<ResponseError>,
) {
    let admin = emitter.user.get_object_id("_id").map(|id| id.to_hex()).unwrap_or_default();
    let text = listener.get_str("apiCodeStrJS").unwrap_or_default();
    let stored_hash = listener.get_str("apiCodeStrJSHash").ok().filter(|hash| !hash.is_empty());
    let run = CodeToRun {
        code: Code {
            api_category: CATEGORY.to_owned(),
            code: text.to_owned(),
            hash: Some(stored_hash.map_or_else(|| hash_code(&format!("{admin}{text}")), str::to_owned)),
            // The lines of an error of a listener are the ones of what was compiled (the Node.js backend hands
            // no source map on for it).
            source_map: None,
            kind: None,
            name: None,
            source_file: None,
            do_not_return_on_output: false,
        },
        native: listener.get("runOnNativeProcess").cloned().unwrap_or(Bson::Undefined),
        language: crate::code::language_of(listener),
        runtime: crate::code::runtime_of(listener),
        separate: None,
    };
    // A listener may take the minutes its event gives it, else as long as any code of a request.
    let timeout = code::Timed::EventListener.timeout_ms(app, listener);

    // What the listener is given : the data of the event, and the request which emitted it.
    let mut req = Document::new();
    req.insert("eventData", data.cloned().unwrap_or(Bson::Undefined));
    req.insert("headers", emitter.headers.clone());
    req.insert("executedEvents", executed.clone());
    req.insert("requestId", emitter.request_id);
    req.insert("params", emitter.params.clone());
    req.insert("auth", if emitter.auth.is_empty() { Bson::Undefined } else { Bson::Document(emitter.auth.clone()) });
    req.insert("reqInfo", emitter.info.cloned().map_or(Bson::Undefined, Bson::Document));

    // The listeners of an event share `g.res` : what one of them left there (its errors too, which the next
    // one is then answered with again) is what the next one finds.
    let mut exchange = Exchange {
        req,
        res: std::mem::take(left.res),
        waited_ms: 0,
        as_is: emitter.as_is,
        quiet: false,
        for_answers: emitter.for_answers.clone(),
        made_of: emitter.made_of.clone(),
        for_request: emitter.for_request,
        ..Exchange::default()
    };
    let ran = code::run(app, CATEGORY, emitter.user, &[run], &mut exchange, timeout.max(1)).await;
    *left.res = exchange.res;
    *left.waited_ms = left.waited_ms.saturating_add(exchange.waited_ms);
    match ran {
        Ok(()) => {}
        Err(Thrown::Errors(thrown)) => errors.extend(thrown),
        Err(Thrown::Exception(exception)) => {
            let mut error = Document::new();
            error.insert("stack", exception.stack.map_or(Bson::Undefined, Bson::String));
            error.insert("message", exception.message);
            error.extend(exception.fields);
            errors.push(error);
        }
        Err(Thrown::NotDone(what)) => {
            errors.push(doc! { "message": format!("Not done by this backend yet : {what}."), "code": 500 });
        }
    }
}

/// The events an API triggers once it answered (`triggerEventFrom…ApiHit`), with what their listeners are told
/// about the request. A call which failed triggers none ([`crate::response::worked`]) : the Node.js backend
/// emitted them after any call.
#[derive(Debug, Clone)]
pub struct Trigger {
    events: Vec<Arc<Document>>,
    user: Arc<Document>,
    request_id: String,
    params: Document,
    auth: Document,
    info: Option<Document>,
    /// The listeners are one sender, and not the request : it can still go on when code called the API, in a transaction which
    /// is not theirs.
    number: u64,
}

impl Trigger {
    /// The events the API of a request triggers, when it triggers any. A call API Maker makes itself triggers
    /// none. `info` is what the request was, made only for an API which triggers something : most trigger nothing.
    pub(crate) fn of(am: &Common, info: impl FnOnce() -> Option<Document>) -> Option<Box<Self>> {
        if am.code.triggers.is_empty() || am.internals.is_internal_api_call {
            return None;
        }
        let info = info();
        Some(Box::new(Self {
            events: am.code.triggers.clone(),
            user: Arc::clone(&am.user),
            request_id: am.request_id.clone(),
            params: am.base_params.clone(),
            auth: am.auth.clone(),
            info,
            number: Sender::number_of_a_run(),
        }))
    }

    /// Emits the events behind the answer of the request, which is their data (`triggerEvents`). A caller who
    /// waits for the work behind the answers (`x-am-wait-background-tasks`) waits for their listeners.
    pub(crate) fn start(self: Box<Self>, app: &Arc<App>, answer: Bson) {
        let work_of = Arc::clone(app);
        app.background.start(async move {
            let app = work_of;
            for event in &self.events {
                self.emit(&app, event, &answer).await;
            }
            app.request_is_over(self.number);
        });
    }

    /// Emits one event, and leaves its entry in the logs of the account : what its listeners threw is in
    /// neither.
    async fn emit(&self, app: &Arc<App>, event: &Document, answer: &Bson) {
        let started = crate::instance::now_millis();
        let headers = doc! {
            "content-type": "application/json",
            header::CONTENT_TYPE_RESPONSE: "application/json",
            header::REQUEST_ID: &self.request_id,
        };
        let emitter = Emitter {
            user: &self.user,
            request_id: &self.request_id,
            headers: &headers,
            params: &self.params,
            auth: &self.auth,
            info: self.info.as_ref(),
            as_is: false,
            for_answers: None,
            made_of: None,
            for_request: Some(self.number),
        };
        let mut body = Document::new();
        body.insert("name", event.get("name").cloned().unwrap_or(Bson::Undefined));
        body.insert("eventData", answer.clone());
        body.insert("executeListeners", Vec::<Bson>::new());
        body.insert("outputArr", Vec::<Bson>::new());

        let (mut res, mut waited_ms, mut emitted) = (Document::new(), 0, None);
        let mut left = Left { res: &mut res, waited_ms: &mut waited_ms, event: &mut emitted };
        let mut executed = doc! { "eventNameMap": {}, "eventNameArr": [] };
        let mut errors = Vec::new();
        let output = match execute(app, &emitter, &mut left, &body, &mut executed, &mut errors).await {
            Ok(output) => output,
            Err(thrown) => {
                tracing::warn!(?thrown, "an event which an API triggers could not be emitted");
                return;
            }
        };

        let Ok(user) = self.user.get_object_id("_id") else { return };
        let lines = res.get_array("logs").map(Vec::as_slice).unwrap_or_default();
        let warnings: Vec<ResponseError> = match res.get_array("warnings") {
            Ok(warnings) => warnings.iter().filter_map(Bson::as_document).cloned().collect(),
            Err(_) => Vec::new(),
        };
        let mut envelope = crate::response::success(
            crate::response::Slot::Value(output),
            crate::response::Slot::Absent,
            lines,
            &Document::new(),
            &warnings,
        );
        envelope.remove("logs");
        let triggered = crate::logs::entry::Triggered {
            user,
            event: emitted.unwrap_or_default(),
            request_id: self.request_id.clone(),
            payload: am_value::json::document_to_string(&body),
            headers,
            logs: crate::logs::text_of(app, lines).await,
            started,
            waited_ms,
        };
        crate::logs::finish_triggered(app, triggered, &envelope).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_is_noted_among_the_ones_which_are_being_emitted() {
        let mut executed = doc! { "eventNameMap": {}, "eventNameArr": [] };
        note(&mut executed, "first", true);
        note(&mut executed, "second", true);
        // An event which is refused is named in the chain only.
        note(&mut executed, "first", false);
        assert_eq!(
            executed,
            doc! { "eventNameMap": { "first": 1, "second": 1 }, "eventNameArr": ["first", "second", "first"] }
        );
        // What a caller sent need not have both.
        let mut partial = Document::new();
        note(&mut partial, "only", true);
        assert_eq!(partial, doc! { "eventNameMap": { "only": 1 }, "eventNameArr": ["only"] });
    }
}
