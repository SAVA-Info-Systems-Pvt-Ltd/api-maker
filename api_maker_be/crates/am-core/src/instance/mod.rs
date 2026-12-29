//! The APIs of the tables and collections of an instance : `/api/schema/...` and `/api/gen/...`.
//!
//! [`fill`] finds out what a request is about and who sends it, the modules of the APIs do the work, and `end`
//! makes the answer. An API can call another one inside the process, to fill references or to follow a join :
//! such a call goes the same way ([`call`]), it only is not written as an HTTP answer.
//!
//! A request which needs something this server does not do is given back untouched ([`Handled::NotDone`]) : it is
//! answered with a 501 which says what is missing.

pub mod access;
pub(crate) mod across;
pub mod after;
pub(crate) mod asked;
#[cfg(test)]
mod asked_live_tests;
#[cfg(test)]
mod change_by_id_live_tests;
pub(crate) mod columns;
pub mod context;
pub mod convert;
pub mod deep;
pub mod fill;
pub mod fills;
#[cfg(test)]
mod find_live_tests;
pub mod flat;
pub(crate) mod heard;
pub mod hooks;
pub mod join;
#[cfg(test)]
mod json_live_tests;
#[cfg(test)]
mod kept_callers_tests;
#[cfg(test)]
pub(crate) mod kept_deep_tests;
#[cfg(test)]
mod kept_definitions_tests;
#[cfg(test)]
pub(crate) mod kept_follow_tests;
#[cfg(test)]
mod kept_hooks_tests;
#[cfg(test)]
mod kept_question_tests;
#[cfg(test)]
pub(crate) mod kept_sources_tests;
#[cfg(test)]
mod kept_statements_tests;
#[cfg(test)]
mod kept_trips_tests;
#[cfg(test)]
mod mongo_operators_live_tests;
#[cfg(test)]
mod named_database_live_tests;
mod nested;
#[cfg(test)]
mod open_transactions_tests;
pub(crate) mod outside_tokens;
pub mod path;
pub(crate) mod pipeline;
pub(crate) mod providers;
pub mod read;
pub(crate) mod row_owner;
#[cfg(test)]
pub(crate) mod row_owner_live_tests;
#[cfg(test)]
mod rows_written_live_tests;
pub mod schema;
pub(crate) mod seen;
pub(crate) mod server_writes;
#[cfg(test)]
mod server_writes_live_tests;
pub mod shape;
pub(crate) mod spelling;
pub mod sql;
pub(crate) mod statements;
pub mod stream;
#[cfg(test)]
mod stream_live_tests;
pub mod to_row;
pub mod to_schema;
#[cfg(test)]
mod what_is_left_tests;
#[cfg(test)]
mod where_statements_run_tests;
#[cfg(test)]
mod who_sends_tests;
#[cfg(test)]
mod whose_panel_tests;
#[cfg(test)]
mod whose_transaction_tests;
pub mod write;
pub(crate) mod written;

use std::sync::Arc;

use bson::{Bson, Document};
use futures_util::future::BoxFuture;

use crate::app::App;
use crate::cache::Kept;
use crate::consts::{InstanceApi, InstanceApiKind, header};
use crate::error::{Outcome, Thrown};
use crate::request::{AmData, ApiRequest};
use crate::response::{self, Answer, ByCode, Envelope, Failed, Form, Slot};
use crate::validation;
pub(crate) use schema::{column_paths, json_columns};

/// What became of a request.
#[derive(Debug)]
pub enum Handled {
    /// It was answered.
    Answer(Answer),
    /// It is being answered : the start of the answer, with the rest to come.
    Stream(stream::Streamed),
    /// It is answered with a file : its bytes go out as they are read.
    File(Box<crate::files::Sending>),
    /// It needs something this server does not do, named here. Nothing was changed for it : it is answered with a
    /// 501 which says what is missing.
    NotDone(&'static str),
}

/// A call of an API which is over : its envelope, and what writing it as an answer needs.
#[derive(Debug)]
pub struct Done {
    /// The envelope.
    pub envelope: Envelope,
    /// What the code of a custom API returned, when that is the whole answer : the envelope is not used.
    pub raw: Option<Bson>,
    /// The caller asked for the meta data of the answer.
    pub with_meta: bool,
    /// The id of the request, once the request was understood.
    pub request_id: Option<String>,
    /// The id of the run of code from the admin panel the request belongs to.
    pub code_exec_id: Option<String>,
    /// The answer which was kept for the request : it is the answer, the envelope is not used.
    pub kept: Option<Kept>,
    /// What the answer is kept with once it is written.
    pub making: Option<Box<crate::cache::Making>>,
    /// The call wrote : the request is answered whatever happens from here on.
    pub wrote: bool,
    /// What the code of the account decided about the answer itself (`g.res`).
    pub by_code: ByCode,
    /// The entry the request leaves in the logs of its account, which waits for the answer.
    pub log: Option<Box<crate::logs::entry::Draft>>,
    /// The events the API triggers once the request is answered : the answer is their data. A call which failed
    /// emits none ([`response::worked`]).
    pub events: Option<Box<crate::system::events::Trigger>>,
    /// The clients of the web socket event of the API, told once the request is answered, when the call worked.
    pub ws: Option<Box<crate::ws::Tell>>,
    /// The rows of the answer, written as JSON already : the `data` of the envelope is `null` meanwhile.
    pub rendered: Option<response::Rendered>,
    /// The places of the data `deep` filled, for an answer written as YAML.
    pub fills: fills::Fills,
}

impl Done {
    /// The answer of an error found before the request was understood.
    #[must_use]
    pub fn early(envelope: Envelope) -> Self {
        Self {
            envelope,
            raw: None,
            with_meta: false,
            request_id: None,
            code_exec_id: None,
            kept: None,
            making: None,
            wrote: false,
            by_code: ByCode::default(),
            log: None,
            events: None,
            ws: None,
            rendered: None,
            fills: fills::Fills::default(),
        }
    }

    /// An answer which was kept for the request.
    #[must_use]
    pub fn kept(kept: Kept, request_id: String) -> Self {
        Self { kept: Some(kept), request_id: Some(request_id), ..Self::early(Envelope::new()) }
    }

    /// The HTTP answer.
    #[must_use]
    pub fn into_answer(mut self) -> Answer {
        response::write(&mut self.envelope, self.with_meta, self.request_id.as_deref(), self.code_exec_id.as_deref())
    }

    /// Waits until the clients of the web socket event of the API can be told, before the answer is sent : a
    /// caller is answered as fast as its clients are told, when calls come faster than that
    /// ([`crate::ws::Flow`]). An API without an event, or without clients, waits for nothing.
    pub async fn admitted(&mut self, app: &App) {
        if let Some(ws) = self.ws.as_mut() {
            ws.admitted(app).await;
        }
    }

    /// The HTTP answer, as its kind of content : the one the code of the account named, else the one the caller
    /// asked for (`x-am-content-type-response`).
    ///
    /// # Errors
    ///
    /// See [`response::write_as`].
    pub fn into_answer_as(mut self, app: &Arc<App>, wanted: Option<&str>) -> Result<Answer, &'static str> {
        use crate::logs::entry::{Answered, Sent};

        let (request_id, code_exec_id) = (self.request_id.as_deref(), self.code_exec_id.as_deref());
        let Some(kept) = self.kept else {
            let form = Form {
                with_meta: self.with_meta,
                request_id,
                code_exec_id,
                wanted,
                by_code: &self.by_code,
                // The request wrote, or code of the account ran for it : its answer is written whatever it holds.
                must_answer: self.wrote,
                fills: Some(&self.fills),
            };
            let written = match self.raw.as_mut() {
                Some(raw) => response::write_raw(raw, &form),
                None => response::write_as_with(&mut self.envelope, &form, self.rendered.as_ref()),
            };
            // The events of the API and the clients of its web socket event follow a call which worked only.
            let worked = written.as_ref().is_ok_and(|answer| {
                let answered = match &self.raw {
                    Some(Bson::Document(object)) => Some(object),
                    Some(_) => None,
                    None => Some(&self.envelope),
                };
                response::worked(answer.status, answered)
            });
            if !worked {
                self.events = None;
                self.ws = None;
            }
            // The clients of the web socket event of the API are told of the answer (`triggerWSEvent`).
            if let (Ok(answer), Some(ws)) = (&written, self.ws.take()) {
                let told = match (&self.raw, &self.rendered) {
                    (Some(Bson::Document(object)), _) => crate::ws::Told::Envelope(object.clone()),
                    (Some(_), _) => crate::ws::Told::Envelope(Document::new()),
                    // Rows written as JSON already go as the text of the answer, which holds them as they are : they
                    // are read again only when a client of the event waits for them.
                    (None, Some(rendered)) if rendered.tagged.is_none() && is_json(answer) => {
                        crate::ws::Told::Kept(String::from_utf8_lossy(&answer.body).into_owned())
                    }
                    (None, rendered) => {
                        let mut envelope = self.envelope.clone();
                        if let Some(rendered) = rendered {
                            envelope.insert("data", rendered.values().unwrap_or(Bson::Null));
                        }
                        crate::ws::Told::Envelope(envelope)
                    }
                };
                ws.start(app, told);
            }
            // The entry of the request in the logs of its account is finished with the answer as it is sent,
            // and the events the API triggers are emitted with it.
            let (log, events) = (self.log.take(), self.events.take());
            if let Ok(answer) = &written
                && (log.is_some() || events.is_some())
            {
                let kind = answer.headers.iter().find(|(name, _)| *name == "content-type").map(|(_, kind)| kind);
                let is_json = kind.is_none_or(|kind| kind.starts_with("application/json"));
                let text;
                // What the answer is for JavaScript, once it has the kind of content it is sent as.
                let answered = match (&self.raw, is_json) {
                    (None, true) => Answered::Object(&self.envelope),
                    (Some(Bson::Document(object)), true) => Answered::Object(object),
                    (_, false) if kind.is_some_and(|kind| response::is_bytes(kind)) => Answered::Bytes(&answer.body),
                    (Some(raw @ Bson::Array(_)), true) => Answered::Value(raw),
                    (Some(raw), _) if !matches!(raw, Bson::Document(_) | Bson::Array(_) | Bson::String(_)) => {
                        Answered::Value(raw)
                    }
                    _ => {
                        text = String::from_utf8_lossy(&answer.body).into_owned();
                        Answered::Text(&text)
                    }
                };
                if let Some(draft) = log {
                    let sent = Sent {
                        answered,
                        kept_status: None,
                        kept: false,
                        was_text: matches!(self.raw, Some(Bson::String(_))),
                        headers: Some(&answer.headers),
                        length: answer.body.len(),
                    };
                    crate::logs::finish(app, *draft, &sent);
                }
                if let Some(events) = events {
                    events.start(app, answered.value());
                }
            }
            return written;
        };
        let kept_text = (self.log.is_some() || self.events.is_some() || self.ws.is_some()).then(|| kept.body.clone());
        // What was kept is sent as it was written : with its status and as its kind of content.
        let mut headers = vec![(header::DATA_SOURCE, "cache".to_owned())];
        if let Some(request_id) = request_id.filter(|id| !id.is_empty()) {
            headers.push((header::REQUEST_ID, request_id.to_owned()));
        }
        let kind = kept.content_type.filter(|kind| !kind.is_empty()).or_else(|| wanted.map(str::to_lowercase));
        let mut body = kept.body.into_bytes();
        if let Some(kind) = kind.filter(|kind| kind != "application/json") {
            if response::is_bytes(&kind) {
                // An answer which is bytes was kept as the text the bytes are read from.
                body = response::bytes_of(&String::from_utf8_lossy(&body));
                headers.push(("content-type", kind));
            } else if response::is_media_type(&kind) {
                headers.push(("content-type", kind));
            } else {
                // A text under a name which is no kind of content : fastify sends it as plain text.
                headers.push(("content-type", "text/plain; charset=utf-8".to_owned()));
            }
        }
        let answer = Answer { status: kept.status.unwrap_or(200), headers, more: kept.more, body, kept_as: None };
        // An answer which was kept is a text for the logs, whatever it says.
        if let Some(text) = kept_text {
            // The events and the clients of the web socket event follow a call which worked only : a call which
            // failed can be kept too. The text is read for that only when one of them waits.
            if (self.events.is_some() || self.ws.is_some()) && !response::kept_worked(answer.status, &text) {
                self.events = None;
                self.ws = None;
            }
            if let Some(draft) = self.log.take() {
                let sent = Sent {
                    answered: Answered::Text(&text),
                    kept_status: kept.status,
                    kept: true,
                    was_text: true,
                    headers: Some(&answer.headers),
                    length: answer.body.len(),
                };
                crate::logs::finish(app, *draft, &sent);
            }
            if let Some(ws) = self.ws.take() {
                ws.start(app, crate::ws::Told::Kept(text.clone()));
            }
            if let Some(events) = self.events.take() {
                events.start(app, Bson::String(text));
            }
        }
        Ok(answer)
    }
}

/// What a call from inside is given (`getOnlyDataAndSetLogs`).
#[derive(Debug, Clone, PartialEq)]
pub enum Given {
    /// The envelope of the API.
    Envelope(Envelope),
    /// An answer which is no envelope : a text of its own (XML, YAML, a plain text), or what was kept as JSON
    /// and is no object.
    Other(Bson),
    /// The envelope of the API, whose rows were written already in the form of the runner of the code
    /// ([`AmData::to_code`]) : its `data` is `null` meanwhile.
    Rendered {
        /// The envelope.
        envelope: Envelope,
        /// The rows, as the runner reads them.
        rows: Vec<u8>,
    },
}

impl Done {
    /// [`response::worked`] for a call nothing is sent for (a call from inside) : its status is the one the code
    /// named when it is in charge of the answer, else the one of its envelope, once the envelope is settled.
    /// `answered` is what it answered, when that is an object.
    fn worked_inside(&self, answered: Option<&Document>) -> bool {
        let named = if self.by_code.is_in_charge() {
            self.by_code.status.as_ref()
        } else {
            answered.and_then(|object| object.get("statusCode"))
        };
        let status = match named.filter(|status| am_value::js::value::is_truthy(status)) {
            Some(named) => response::http_status_of(named),
            None => Some(200),
        };
        status.is_some_and(|status| response::worked(status, answered))
    }

    /// The headers an answer which is not sent names itself, for its entry in the logs.
    fn unsent_headers(&self, source: &str) -> Vec<(&'static str, String)> {
        let mut headers = vec![(header::DATA_SOURCE, source.to_owned())];
        if let Some(request_id) = self.request_id.clone().filter(|id| !id.is_empty()) {
            headers.push((header::REQUEST_ID, request_id));
        }
        headers
    }

    /// The envelope of a call API Maker made itself (`writeResponse` without a reply) : the values are the
    /// ones the database gave. An answer which was kept is the text which was kept, read as JSON : its values
    /// are the ones JSON has.
    ///
    /// # Errors
    ///
    /// A kept answer which is no JSON object (it was kept as another kind of content) : what `JSON.parse` says
    /// about it.
    pub(crate) async fn into_envelope(mut self, app: &Arc<App>, wanted: Option<&str>) -> Outcome<Envelope> {
        use crate::logs::entry::{Answered, Sent};
        debug_assert!(self.rendered.is_none(), "rows are written as JSON only for an answer to the caller");

        // The call leaves an entry in the logs like any request, unless it is one API Maker keeps to itself.
        // Nothing is sent for it : the entry has no headers of an answer, and the size of the answer is the
        // size of its JSON.
        if let Some(kept) = self.kept.take() {
            if let Some(draft) = self.log.take() {
                let sent = Sent {
                    answered: Answered::Text(&kept.body),
                    kept_status: kept.status,
                    kept: true,
                    was_text: true,
                    headers: None,
                    length: kept.body.len(),
                };
                crate::logs::finish(app, *draft, &sent);
            }
            let status = kept.status.unwrap_or(200);
            if let Some(events) = self.events.take().filter(|_| response::kept_worked(status, &kept.body)) {
                events.start(app, Bson::String(kept.body.clone()));
            }
            return match am_value::json::parse(&kept.body) {
                Ok(Bson::Document(envelope)) => Ok(envelope),
                Ok(other) => {
                    let found = am_value::js::value::to_text(&other);
                    Err(Thrown::exception(format!("The answer which was kept is no object : {found}")))
                }
                Err(error) => {
                    let message = am_value::json::message_like_node(&kept.body);
                    Err(Thrown::exception(message.unwrap_or_else(|| error.to_string())))
                }
            };
        }
        self.by_code.settle_call(&mut self.envelope, self.with_meta);
        let mut json = None;
        if let Some(draft) = self.log.take() {
            let text = am_value::json::document_to_string(&self.envelope);
            let sent = Sent {
                answered: Answered::Object(&self.envelope),
                kept_status: None,
                kept: false,
                was_text: false,
                headers: None,
                length: text.len(),
            };
            crate::logs::finish(app, *draft, &sent);
            json = Some(text);
        }
        let worked = self.worked_inside(Some(&self.envelope));
        if let Some(events) = self.events.take().filter(|_| worked) {
            events.start(app, Bson::Document(self.envelope.clone()));
        }
        // The answer is kept for the next one who asks (`setResponseInRedisWithMeta`) : as JSON, under the
        // kind of content the request names. A call which failed is not kept, unless code is in charge of
        // its answer.
        if let Some(making) = self.making.take() {
            let in_charge = self.by_code.is_in_charge();
            if in_charge || self.envelope.get("success").is_some_and(am_value::js::value::is_truthy) {
                let kind = self.by_code.content_type.clone();
                let kind = kind.or_else(|| wanted.map(str::to_lowercase).filter(|kind| !kind.is_empty()));
                let status = if in_charge { self.by_code.status.as_ref() } else { self.envelope.get("statusCode") };
                let kept = Kept {
                    body: json.unwrap_or_else(|| am_value::json::document_to_string(&self.envelope)),
                    status: status.and_then(response::http_status_of),
                    content_type: Some(kind.unwrap_or_else(|| "application/json".to_owned())),
                    more: crate::cache::for_everybody(&self.by_code.headers),
                };
                // Kept before the caller goes on : what it does next (a write of the table, which drops
                // what is kept for it) comes after it.
                app.answers.put(&making, &kept).await;
            }
        }
        Ok(self.envelope)
    }

    /// What a call from inside is given of this call : the answer goes the way of every answer
    /// (`writeResponse`), only that nothing is sent.
    pub(crate) async fn into_given(mut self, app: &Arc<App>, wanted: Option<&str>) -> Given {
        self.admitted(app).await;
        use crate::logs::entry::{Answered, Sent};

        if let Some(kept) = self.kept.take() {
            // An answer which was kept is a text for the logs, whatever it says.
            if let Some(draft) = self.log.take() {
                let mut headers = self.unsent_headers("cache");
                if let Some(kind) = kept.content_type.clone().filter(|kind| !kind.is_empty()) {
                    headers.insert(0, ("content-type", kind));
                }
                let sent = Sent {
                    answered: Answered::Text(&kept.body),
                    kept_status: kept.status,
                    kept: true,
                    was_text: true,
                    headers: Some(&headers),
                    length: kept.body.len(),
                };
                crate::logs::finish(app, *draft, &sent);
            }
            // The events and the clients of the web socket event follow a call which worked only.
            let status = kept.status.unwrap_or(200);
            if (self.events.is_some() || self.ws.is_some()) && !response::kept_worked(status, &kept.body) {
                self.events = None;
                self.ws = None;
            }
            if let Some(events) = self.events.take() {
                events.start(app, Bson::String(kept.body.clone()));
            }
            if let Some(ws) = self.ws.take() {
                ws.start(app, crate::ws::Told::Kept(kept.body.clone()));
            }
            // What was kept as JSON is read again. Anything else is the text it is.
            let body = kept.body;
            if body.starts_with('{') || body.starts_with('[') {
                return match am_value::json::parse(&body) {
                    Ok(Bson::Document(envelope)) => Given::Envelope(envelope),
                    Ok(other) => Given::Other(other),
                    Err(_) => Given::Other(Bson::String(body)),
                };
            }
            return Given::Other(Bson::String(body));
        }
        // What the code of a custom API returned as its whole answer : an object is the answer as it is, a
        // text the text.
        match self.raw.take() {
            Some(Bson::Document(object)) => self.envelope = object,
            Some(other) => {
                if let Some(draft) = self.log.take() {
                    let headers = self.unsent_headers("api");
                    let text;
                    let (answered, length) = match &other {
                        Bson::String(text) => (Answered::Text(text), text.len()),
                        value => {
                            text = am_value::json::to_string(value);
                            (Answered::Value(value), text.len())
                        }
                    };
                    let sent = Sent {
                        answered,
                        kept_status: None,
                        kept: false,
                        was_text: false,
                        headers: Some(&headers),
                        length,
                    };
                    crate::logs::finish(app, *draft, &sent);
                }
                if !self.worked_inside(None) {
                    self.events = None;
                    self.ws = None;
                }
                if let Some(events) = self.events.take() {
                    events.start(app, other.clone());
                }
                // What is no object has no rows for the clients of the web socket event.
                if let Some(ws) = self.ws.take() {
                    ws.start(app, crate::ws::Told::Envelope(Document::new()));
                }
                return Given::Other(other);
            }
            None => {}
        }
        let form = Form {
            with_meta: self.with_meta,
            request_id: None,
            code_exec_id: None,
            wanted,
            by_code: &self.by_code,
            must_answer: true,
            fills: Some(&self.fills),
        };
        let inside = response::write_inside(&mut self.envelope, &form);
        // The events of the API and the clients of its web socket event follow a call which worked only.
        if !self.worked_inside(Some(&self.envelope)) {
            self.events = None;
            self.ws = None;
        }
        // Rows written already for the runner go to the code as they are, unless something else has to see them :
        // they are read back into values then.
        if let Some(rendered) = self.rendered.take() {
            let alone = self.log.is_none() && self.events.is_none() && self.ws.is_none() && self.making.is_none();
            if alone && matches!(inside, response::Inside::Envelope) {
                return Given::Rendered { envelope: self.envelope, rows: rendered.json };
            }
            let rows = am_value::json::parse(&String::from_utf8_lossy(&rendered.json)).unwrap_or(Bson::Null);
            self.envelope.insert("data", am_sandbox::value::read(rows));
        }
        // The envelope as JSON, once it is written : the logs measure it, and it is what is kept.
        let mut json: Option<String> = None;
        // A call of code leaves an entry in the logs like a request : nothing is sent, so its answer is
        // measured as the text it would be.
        if let Some(draft) = self.log.take() {
            let mut headers = self.unsent_headers("api");
            let (answered, length) = match &inside {
                response::Inside::Envelope => {
                    let length = json.insert(am_value::json::document_to_string(&self.envelope)).len();
                    (Answered::Object(&self.envelope), length)
                }
                response::Inside::Text { text, kind } => {
                    headers.insert(0, ("content-type", kind.clone()));
                    (Answered::Text(text), text.len())
                }
            };
            let sent =
                Sent { answered, kept_status: None, kept: false, was_text: false, headers: Some(&headers), length };
            crate::logs::finish(app, *draft, &sent);
        }
        if let Some(events) = self.events.take() {
            let answer = match &inside {
                response::Inside::Envelope => Bson::Document(self.envelope.clone()),
                response::Inside::Text { text, .. } => Bson::String(text.clone()),
            };
            events.start(app, answer);
        }
        if let Some(ws) = self.ws.take() {
            ws.start(app, crate::ws::Told::Envelope(self.envelope.clone()));
        }
        // The answer is kept for the next one who asks, whoever asked.
        if let Some(making) = self.making.take() {
            let (body, kind) = match &inside {
                response::Inside::Envelope => (
                    json.take().unwrap_or_else(|| am_value::json::document_to_string(&self.envelope)),
                    "application/json".to_owned(),
                ),
                response::Inside::Text { text, kind } => (text.clone(), kind.clone()),
            };
            let status = self.envelope.get("statusCode").and_then(response::http_status_of);
            // Kept before the code goes on : a write it makes next drops what is kept, this answer too.
            let more = crate::cache::for_everybody(&self.by_code.headers);
            app.answers.put(&making, &Kept { body, status, content_type: Some(kind), more }).await;
        }
        match inside {
            response::Inside::Envelope => Given::Envelope(self.envelope),
            response::Inside::Text { text, .. } => Given::Other(Bson::String(text)),
        }
    }
}

/// Whether an answer is written as JSON : it names no other kind of content.
fn is_json(answer: &Answer) -> bool {
    let kind = answer.headers.iter().find(|(name, _)| *name == "content-type").map(|(_, kind)| kind);
    kind.is_none_or(|kind| kind.starts_with("application/json"))
}

/// Keeps an answer which is on its way under the key of its request (`setResponseInRedisWithMeta`), whatever
/// it says.
pub(crate) fn keep(app: &Arc<App>, making: Box<crate::cache::Making>, answer: &Answer) {
    // An answer which is bytes is kept as the text they were read from, under the kind of content as it was
    // named.
    let (kind, body) = match answer.kept_as.clone() {
        Some((kind, text)) => (Some(kind), text),
        None => {
            let kind = answer.headers.iter().find(|(name, _)| *name == "content-type");
            (kind.map(|(_, kind)| kind.clone()), String::from_utf8_lossy(&answer.body).into_owned())
        }
    };
    let kept = Kept {
        body,
        status: Some(answer.status),
        content_type: Some(kind.unwrap_or_else(|| "application/json".to_owned())),
        more: crate::cache::for_everybody(&answer.more),
    };
    // The answer is not held up, and what is asked of Redis after it comes after it.
    let keeper = Arc::clone(app);
    app.background.start(async move { keeper.answers.put(&making, &kept).await });
}

/// What a call of an API gave.
#[derive(Debug)]
pub enum Ran {
    /// Its envelope.
    Done(Box<Done>),
    /// Its rows are on their way : the answer is made while they arrive.
    Stream(Box<stream::Started>),
    /// See [`Handled::NotDone`].
    NotDone(&'static str),
}

/// What an API threw, with what it had produced by then : an error after the rows were read is answered with
/// the rows.
#[derive(Debug)]
pub struct Failure {
    /// What was thrown.
    pub thrown: Thrown,
    /// The rows, when they were read already.
    pub data: Slot,
    /// The warnings : nothing, unless the answer names them as none.
    pub warnings: Slot,
    /// The number of rows the query matches, when it was counted already.
    pub total_count: Slot,
}

impl From<Thrown> for Box<Failure> {
    fn from(thrown: Thrown) -> Self {
        Self::new(Failure { thrown, data: Slot::Absent, warnings: Slot::Absent, total_count: Slot::Absent })
    }
}

/// The result of an API.
pub type Api<T> = Result<T, Box<Failure>>;

/// Answers a request for an API of a table.
pub async fn handle(app: &Arc<App>, request: ApiRequest, kind: InstanceApi) -> Handled {
    if let Some(what) = headers_not_done_yet(&request) {
        return Handled::NotDone(what);
    }
    let wanted = request.header(header::CONTENT_TYPE_RESPONSE).map(str::to_owned);
    let mut done = match refuse_invalid_headers(&request) {
        Some(done) => done,
        None => match run(app, request, kind, To::Caller).await {
            Ran::Done(done) => *done,
            Ran::Stream(started) => return stream::answer(app, *started).await,
            Ran::NotDone(what) => return Handled::NotDone(what),
        },
    };
    let making = done.making.take();
    done.admitted(app).await;
    match done.into_answer_as(app, wanted.as_deref()) {
        Ok(answer) => {
            // The answer is kept once it is on its way.
            if let Some(making) = making {
                keep(app, making, &answer);
            }
            Handled::Answer(answer)
        }
        Err(what) => Handled::NotDone(what),
    }
}

/// Calls an API for a request which is being answered (`queryMock` and its kind). The envelope comes back as
/// it is, with the values the database gave.
///
/// # Errors
///
/// [`Thrown::NotDone`] when the call needs something this server does not do.
pub async fn call(app: &Arc<App>, request: ApiRequest, kind: InstanceApi) -> Outcome<Envelope> {
    let wanted = request.header(header::CONTENT_TYPE_RESPONSE).map(str::to_owned);
    match run(app, request, kind, To::Inside).await {
        Ran::Done(done) => done.into_envelope(app, wanted.as_deref()).await,
        Ran::Stream(started) => Err(not_inside(app, &started)),
        Ran::NotDone(what) => Err(Thrown::NotDone(what)),
    }
}

/// Calls an API for code of the account (`sgApiHit`). The answer goes the way of every answer, only that
/// nothing is sent : the code is given the envelope, or the text the answer is.
///
/// # Errors
///
/// [`Thrown::NotDone`] when the call needs something this server does not do.
pub async fn call_from_code(app: &Arc<App>, request: ApiRequest, kind: InstanceApi) -> Outcome<Given> {
    let wanted = request.header(header::CONTENT_TYPE_RESPONSE).map(str::to_owned);
    match run(app, request, kind, To::Code).await {
        Ran::Done(done) => Ok(done.into_given(app, wanted.as_deref()).await),
        Ran::Stream(started) => Err(not_inside(app, &started)),
        Ran::NotDone(what) => Err(Thrown::NotDone(what)),
    }
}

/// Calls an API which gives its rows as they arrive, for code of the account (`sgApiHitStream`) : the rows are
/// handed to `rows` a bunch at a time, nothing is written.
///
/// # Errors
///
/// The errors of the API, what `rows` gave back, and [`Thrown::NotDone`] when the call needs something this
/// server does not do.
pub async fn stream_from_code(
    app: &Arc<App>,
    request: ApiRequest,
    kind: InstanceApi,
    rows: &dyn stream::Rows,
) -> Outcome<()> {
    match run(app, request, kind, To::Inside).await {
        Ran::Stream(started) => stream::deliver(app, *started, rows).await,
        // No row is on its way : the API failed before it read any, or it was answered without reading. What
        // an answer holds as its rows is handed over like rows which arrive.
        Ran::Done(done) => match done.into_given(app, None).await {
            Given::Envelope(mut envelope) => {
                if let Some(Bson::Array(errors)) = envelope.get("errors")
                    && !errors.is_empty()
                {
                    return Err(Thrown::Errors(
                        errors.iter().filter_map(|error| error.as_document().cloned()).collect(),
                    ));
                }
                match envelope.remove("data") {
                    Some(Bson::Array(found)) if !found.is_empty() => rows.take(found).await,
                    _ => Ok(()),
                }
            }
            Given::Other(_) | Given::Rendered { .. } => Ok(()),
        },
        Ran::NotDone(what) => Err(Thrown::NotDone(what)),
    }
}

/// Rows as they arrive are an answer for a caller outside : nothing inside asks for them.
fn not_inside(app: &App, started: &stream::Started) -> Thrown {
    leave_cycle(app, &started.am);
    app.release(&started.request);
    Thrown::NotDone("rows as they arrive, for a call from inside")
}

/// Where the answer of a call goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum To {
    /// To the caller of the HTTP request, as it is written ([`AmData::to_caller`]).
    Caller,
    /// To code of the account ([`AmData::to_code`]).
    Code,
    /// To API Maker itself.
    Inside,
}

/// Runs an API : for a request from outside, and for the calls APIs make themselves.
fn run(app: &Arc<App>, mut request: ApiRequest, kind: InstanceApi, to: To) -> BoxFuture<'_, Ran> {
    use InstanceApiKind as K;
    Box::pin(async move {
        app.cycles.hold(&request.cycle_id());
        let ran = match fill::fill(app, &mut request, kind).await {
            fill::Filled::NotDone(what) => Ran::NotDone(what),
            fill::Filled::Answered(done) => Ran::Done(done),
            fill::Filled::Ready(mut am) => {
                am.to_caller = to == To::Caller;
                am.to_code = to == To::Code;
                // A question about a column its groups hide from the caller is refused, before a hook adds its own.
                let refused = if asked::is_due(&request, &am, kind) {
                    asked::check(app, &mut request, &am, kind).await.err()
                } else {
                    None
                };
                let result = match kind.kind {
                    _ if refused.is_some() => Err(refused.unwrap_or_else(|| Thrown::exception("")).into()),
                    K::DeleteById => write::delete_by_id(app, &mut request, &mut am).await,
                    K::QueryDelete => write::query_delete(app, &mut request, &mut am).await,
                    K::BulkInsert => write::insert(app, &mut request, &mut am).await,
                    K::MasterSave => write::master_save(app, &mut request, &mut am).await,
                    K::UpdateById => write::update_by_id(app, &mut request, &mut am).await,
                    K::ReplaceById => write::replace_by_id(app, &mut request, &mut am).await,
                    K::UpdateMany => write::update_many(app, &mut request, &mut am).await,
                    K::ArrayOperations => write::array_operations(app, &mut request, &mut am).await,
                    K::GetById => read::get_by_id(app, &mut request, &mut am).await,
                    K::GetAll => read::get_all(app, &mut request, &mut am).await,
                    K::Query => read::query(app, &mut request, &mut am).await,
                    K::Count => read::count(app, &mut request, &mut am).await,
                    K::Distinct => read::distinct(app, &mut request, &mut am).await,
                    K::DistinctQuery => read::distinct_query(app, &mut request, &mut am).await,
                    K::Aggregate => read::aggregate(app, &mut request, &mut am).await,
                    K::GetAllStream | K::QueryStream => {
                        let opened = if kind.kind == K::GetAllStream {
                            stream::get_all(app, &mut request, &mut am).await
                        } else {
                            stream::query(app, &mut request, &mut am).await
                        };
                        match opened {
                            // The call goes on while the rows arrive : it is over when the last one went out.
                            Ok(stream::Opened::Rows(flow)) => {
                                return Ran::Stream(Box::new(stream::Started { request, am, flow }));
                            }
                            Ok(stream::Opened::Nothing(envelope)) => Ok(envelope),
                            Err(failure) => Err(failure),
                        }
                    }
                };
                if let (true, Some(transactions)) = (am.common.wrote, &am.common.internals.transactions) {
                    transactions.note_write();
                }
                match result {
                    Err(failure)
                        if matches!(failure.thrown, Thrown::NotDone(_))
                            && !am.common.wrote
                            && !am.common.code.ran_code =>
                    {
                        leave_cycle(app, &am);
                        let Thrown::NotDone(what) = failure.thrown else { unreachable!("matched just above") };
                        Ran::NotDone(what)
                    }
                    Err(failure) if matches!(failure.thrown, Thrown::NotDone(_)) => {
                        // The request wrote already, or code of the account ran for it : it can not be given
                        // back untouched. It is answered as an error which says what is missing.
                        let Thrown::NotDone(what) = failure.thrown else { unreachable!("matched just above") };
                        tracing::error!(api = %am.common.api.unique_id, what, "a request which wrote or ran code needs what is not done here");
                        let done = if am.common.wrote { "The data was written" } else { "The code of the account ran" };
                        let message =
                            format!("{done}, but the answer needs what this server does not do yet : {what}.");
                        let mut done = end(app, &mut am, Err(Thrown::exception(message).into())).await;
                        done.events = crate::system::events::Trigger::of(&am.common, || {
                            Some(hooks::request_info(&request, &am.common))
                        });
                        done.ws = crate::ws::Tell::of(&am.common);
                        done.log = crate::logs::begin(app, &request, &am.common, Some(&am), true).await;
                        Ran::Done(Box::new(done))
                    }
                    result => {
                        let mut done = end(app, &mut am, result).await;
                        done.events = crate::system::events::Trigger::of(&am.common, || {
                            Some(hooks::request_info(&request, &am.common))
                        });
                        done.ws = crate::ws::Tell::of(&am.common);
                        done.log = crate::logs::begin(app, &request, &am.common, Some(&am), true).await;
                        Ran::Done(Box::new(done))
                    }
                }
            }
        };
        app.release(&request);
        ran
    })
}

/// Headers whose meaning is not implemented here yet.
fn headers_not_done_yet(request: &ApiRequest) -> Option<&'static str> {
    let set = |name: &str| {
        request.headers.get(name).is_some_and(|value| !matches!(value, Bson::String(text) if text.is_empty()))
    };
    // An answer or a payload which is encrypted.
    // `x-am-test-hook` changes nothing for an API of a table, `x-am-code-exec-id` puts the call in its run.
    if set(header::INTER_COMM) {
        return Some("call from a sandbox");
    }
    None
}

/// The headers API Maker gives a meaning to are validated before anything else (`ValidateHeadersOnRequest`).
pub(crate) fn refuse_invalid_headers(request: &ApiRequest) -> Option<Done> {
    const VALIDATED: [&str; 9] = [
        header::NO_COMPRESSION,
        header::AUTHORIZATION_AM,
        header::META,
        header::CONTENT_TYPE_RESPONSE,
        header::CACHE_CONTROL,
        header::SANDBOX_TIMEOUT,
        header::GET_ENCRYPTED_DATA,
        header::RESPONSE_CASE,
        header::RESPONSE_OBJECT_TYPE,
    ];
    if !VALIDATED.iter().any(|name| request.headers.contains_key(*name)) {
        return None;
    }
    let mut holder = Document::new();
    holder.insert("headers", request.headers.clone());
    let messages = validation::validate("CrudGenHeaders", &Bson::Document(holder), true).err()?;
    Some(Done::early(response::thrown(Thrown::validation(messages), Failed::EARLY)))
}

/// The call is over : the API can be called again by the same request.
fn leave_cycle(app: &App, am: &AmData) {
    app.cycles.leave(&am.common.cycle_id(), &am.common.code.tracked);
}

/// Makes the envelope of an API and does what follows every call (`apiCallEndCommon`).
async fn end(app: &Arc<App>, am: &mut AmData, result: Api<Envelope>) -> Done {
    let mut envelope = match result {
        Ok(envelope) => envelope,
        Err(failure) => {
            let Failure { thrown, data, warnings, total_count } = *failure;
            // What a driver throws is answered in the words of its kind of database, when that has its own.
            let own = match &thrown {
                Thrown::Exception(exception) => am.engine.error_of(am, exception),
                _ => None,
            };
            match own {
                Some(error) => response::failure(vec![error], Failed::EARLY),
                None => {
                    let with = Failed { data, logs: Slot::Absent, warnings, total_count };
                    response::thrown(thrown, with)
                }
            }
        }
    };
    // What the code of the account logged goes to the log of the request, not to the caller.
    envelope.remove("logs");
    crate::logs::keep_of(app, &am.common, &am.common.code.headers).await;
    // What the code of the account decided about the answer itself : its status, its kind of content, its
    // headers (`writeResponse`).
    let by_code = ByCode::of(&am.common.code.res);
    leave_cycle(app, am);
    // What was kept and depends on the table goes before the answer does, also when the call failed.
    if am.kind.modifies_data() {
        after::cleanup(app, am).await;
    }
    Done {
        envelope,
        raw: None,
        with_meta: am.common.is_having_meta_header,
        request_id: Some(am.common.request_id.clone()),
        code_exec_id: am.common.internals.code_exec_id.clone(),
        kept: None,
        making: am.common.making.take(),
        wrote: am.common.wrote || am.common.code.ran_code,
        by_code,
        log: None,
        events: None,
        ws: None,
        rendered: am.rendered.take(),
        fills: std::mem::take(&mut am.fills),
    }
}

/// The time a request took so far, the way the answer states it (`setExecutionTime`).
pub fn set_execution_time(meta: &mut Document, request_time: i64) {
    if request_time == 0 {
        return;
    }
    // A request served within the same millisecond took 0 ms (the Node edition stated the clock instead).
    let millis = (now_millis() - request_time).max(0);
    let text = if millis > 1000 {
        #[expect(clippy::cast_precision_loss, reason = "a duration of a request")]
        let seconds = millis as f64 / 1000.0;
        format!("{seconds:.3}s")
    } else {
        format!("{millis}ms")
    };
    meta.insert("executionTime", text);
    meta.insert("executionTimeMS", am_value::json5::number_value(to_f64(millis)));
}

#[expect(clippy::cast_precision_loss, reason = "milliseconds since 1970 fit a double exactly")]
fn to_f64(millis: i64) -> f64 {
    millis as f64
}

/// Milliseconds since 1970.
#[must_use]
pub fn now_millis() -> i64 {
    bson::DateTime::now().timestamp_millis()
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    fn request(headers: Document, query: Document) -> ApiRequest {
        ApiRequest { headers, query: Bson::Document(query), ..ApiRequest::default() }
    }

    #[test]
    fn requests_which_need_more_are_given_back() {
        let of_headers = |headers: Document| headers_not_done_yet(&request(headers, doc! {}));
        assert_eq!(of_headers(doc! { "x-am-meta": "true" }), None);
        assert_eq!(of_headers(doc! { "x-am-content-type-response": "application/json" }), None);
        assert_eq!(of_headers(doc! { "x-am-content-type-response": "text/xml" }), None);
        assert_eq!(of_headers(doc! { "x-am-get-encrypted-data": "get_only_encryption" }), None);
        assert_eq!(of_headers(doc! { "x-am-encrypted-payload": "true" }), None);
        assert_eq!(of_headers(doc! { "x-am-response-case": "camelCase" }), None);
        assert_eq!(of_headers(doc! { "x-am-inter-comm": "x" }), Some("call from a sandbox"));
    }

    #[test]
    fn a_header_with_a_wrong_value_is_refused_before_anything_else() {
        let refused = refuse_invalid_headers(&request(doc! { "x-am-meta": "maybe" }, doc! {})).expect("refused");
        let answer = refused.into_answer();
        assert_eq!(answer.status, 400);
        assert_eq!(
            String::from_utf8(answer.body).expect("utf-8"),
            r#"{"success":false,"statusCode":400,"data":null,"logs":null,"errors":[{"message":"For x-am-meta header, please provide 'true' to get meta info and 'false' to avoid meta info.","code":400}],"warnings":null}"#
        );
        assert!(refuse_invalid_headers(&request(doc! { "x-am-meta": "true", "accept": "*/*" }, doc! {})).is_none());
        assert!(refuse_invalid_headers(&request(doc! { "accept": "*/*" }, doc! {})).is_none());
    }

    fn kept(body: &str, status: Option<u16>, content_type: Option<&str>) -> Done {
        let content_type = content_type.map(str::to_owned);
        let kept = Kept { body: body.to_owned(), status, content_type, ..Kept::default() };
        Done::kept(kept, "r1".to_owned())
    }

    fn header_of<'a>(answer: &'a Answer, name: &str) -> Option<&'a str> {
        answer.headers.iter().find(|(named, _)| *named == name).map(|(_, value)| value.as_str())
    }

    #[tokio::test]
    async fn a_kept_answer_goes_out_as_it_was_written() {
        let (app, _root) = crate::testing::app().await;
        let answer = kept("<a/>", Some(201), Some("text/xml")).into_answer_as(&app, None).expect("an answer");
        assert_eq!((answer.status, answer.body.as_slice()), (201, b"<a/>".as_slice()));
        assert_eq!(header_of(&answer, header::DATA_SOURCE), Some("cache"));
        assert_eq!(header_of(&answer, header::REQUEST_ID), Some("r1"));
        assert_eq!(header_of(&answer, "content-type"), Some("text/xml"));
        // JSON names no kind of content : the server writes its own.
        let answer =
            kept(r#"{"success":true}"#, None, Some("application/json")).into_answer_as(&app, None).expect("an answer");
        assert_eq!((answer.status, header_of(&answer, "content-type")), (200, None));
        // A kept answer without a kind is the one the caller asks for, and a name which is no kind is plain text.
        let answer = kept("a: 1", None, None).into_answer_as(&app, Some("TEXT/YAML")).expect("an answer");
        assert_eq!(header_of(&answer, "content-type"), Some("text/yaml"));
        let answer = kept("x", None, Some("nonsense")).into_answer_as(&app, None).expect("an answer");
        assert_eq!(header_of(&answer, "content-type"), Some("text/plain; charset=utf-8"));
    }

    #[tokio::test]
    async fn a_kept_answer_is_read_again_for_a_call_from_inside() {
        let (app, _root) = crate::testing::app().await;
        let text = r#"{"success":true,"data":[{"a":1,"at":"2024-01-01T00:00:00.000Z"}]}"#;
        let envelope = kept(text, Some(200), Some("application/json")).into_envelope(&app, None).await.expect("read");
        assert_eq!(Bson::Document(envelope), am_value::json::parse(text).expect("JSON"));
        // What is no object, or no JSON, is an error : the one `JSON.parse` throws.
        let Err(Thrown::Exception(no_object)) = kept("[1]", None, None).into_envelope(&app, None).await else {
            panic!("refused")
        };
        assert!(no_object.message.starts_with("The answer which was kept is no object"), "{}", no_object.message);
        assert!(matches!(kept("<a/>", None, None).into_envelope(&app, None).await, Err(Thrown::Exception(_))));
    }

    #[tokio::test]
    async fn a_kept_answer_is_given_to_code_as_what_it_is() {
        let (app, _root) = crate::testing::app().await;
        let given = |body: &'static str| {
            let app = Arc::clone(&app);
            async move { kept(body, None, None).into_given(&app, None).await }
        };
        let Ok(Bson::Document(object)) = am_value::json::parse(r#"{"data":1}"#) else { panic!("JSON") };
        assert_eq!(given(r#"{"data":1}"#).await, Given::Envelope(object));
        assert_eq!(given("[1,2]").await, Given::Other(am_value::json::parse("[1,2]").expect("JSON")));
        assert_eq!(given("<a/>").await, Given::Other(Bson::String("<a/>".to_owned())));
        // Text which only looks like JSON is the text it is.
        assert_eq!(given("{oops").await, Given::Other(Bson::String("{oops".to_owned())));
    }

    #[tokio::test]
    async fn rows_written_for_the_runner_go_to_code_as_they_are_unless_they_are_kept() {
        let (app, _root) = crate::testing::app().await;
        let written = || {
            let mut done = Done::early(doc! { "success": true, "statusCode": 200, "data": Bson::Null });
            done.rendered = Some(response::Rendered { json: br#"[{"a":1}]"#.to_vec(), rows: 1, tagged: None });
            done
        };
        // Nothing else looks at them : the code is given the text.
        match written().into_given(&app, None).await {
            Given::Rendered { envelope, rows } => {
                assert_eq!(rows, br#"[{"a":1}]"#);
                assert_eq!(envelope.get("data"), Some(&Bson::Null));
            }
            other => panic!("the rows as they were written : {other:?}"),
        }
        // They are kept with the answer : read back, the envelope holds them.
        let mut done = written();
        done.making = Some(Box::new(crate::cache::Making::of("AM:temp:user:x:instance-api:shop:main:orders:hash")));
        match done.into_given(&app, None).await {
            Given::Envelope(envelope) => {
                assert_eq!(envelope.get("data"), Some(&am_value::json::parse(r#"[{"a":1}]"#).expect("JSON")));
            }
            other => panic!("the envelope with its rows : {other:?}"),
        }
    }

    /// The answer of a call of an API with a web socket event, whose clients are to be told of it.
    fn telling(user: &Arc<Document>, envelope: Document) -> Done {
        let mut am = crate::request::Common::of_account(Arc::clone(user));
        am.code.ws_event = Some(crate::ws::keys::Event {
            kind: "CUSTOM_APIS".to_owned(),
            api_name: "orders".to_owned(),
            ..crate::ws::keys::Event::default()
        });
        let mut done = Done::early(envelope);
        done.ws = crate::ws::Tell::of(&am);
        assert!(done.ws.is_some(), "the API has a web socket event");
        done
    }

    /// How many times the clients of web socket events were told, once what was started behind the answers is over.
    async fn told(app: &App) -> u64 {
        app.background.wait_for_all().await;
        app.ws_flow.tellings()
    }

    #[tokio::test]
    async fn the_clients_of_the_web_socket_event_of_an_api_hear_of_the_calls_which_worked_only() {
        let (app, _root) = crate::testing::app().await;
        let user = Arc::new(doc! { "_id": bson::oid::ObjectId::new() });
        let failed = || doc! { "success": false, "statusCode": 400, "data": Bson::Null, "errors": [{ "code": 400 }] };
        let fine = || doc! { "success": true, "statusCode": 200, "data": [{ "a": 1 }] };

        // Over HTTP.
        telling(&user, failed()).into_answer_as(&app, None).expect("an answer");
        assert_eq!(told(&app).await, 0, "a call which failed tells nobody");
        telling(&user, fine()).into_answer_as(&app, None).expect("an answer");
        assert_eq!(told(&app).await, 1);
        // A status which is no success makes the envelope one of a call which failed.
        telling(&user, doc! { "success": true, "statusCode": 404, "data": Bson::Null })
            .into_answer_as(&app, None)
            .expect("an answer");
        assert_eq!(told(&app).await, 1);

        // A call from code.
        telling(&user, failed()).into_given(&app, None).await;
        assert_eq!(told(&app).await, 1);
        telling(&user, fine()).into_given(&app, None).await;
        assert_eq!(told(&app).await, 2);

        // An answer which was kept : one of a call which failed can be kept too.
        let kept_one = |body: &str, status: u16| {
            let mut done = telling(&user, Document::new());
            done.kept = Some(Kept { body: body.to_owned(), status: Some(status), ..Kept::default() });
            done
        };
        let kept_failure = r#"{"success":false,"statusCode":500,"errors":[]}"#;
        let kept_success = r#"{"success":true,"statusCode":200,"data":[]}"#;
        kept_one(kept_failure, 500).into_answer_as(&app, None).expect("an answer");
        assert_eq!(told(&app).await, 2);
        kept_one(kept_success, 200).into_answer_as(&app, None).expect("an answer");
        assert_eq!(told(&app).await, 3);
        kept_one(kept_failure, 500).into_given(&app, None).await;
        assert_eq!(told(&app).await, 3);
        kept_one(kept_success, 200).into_given(&app, None).await;
        assert_eq!(told(&app).await, 4);
    }

    #[test]
    fn a_call_from_inside_worked_by_the_status_of_its_envelope_or_the_one_its_code_named() {
        let with_code = |res: Document| {
            let mut done = Done::early(Document::new());
            done.by_code = ByCode::of(&res);
            done
        };
        let alone = with_code(Document::new());
        assert!(alone.worked_inside(Some(&doc! { "success": true, "statusCode": 200 })));
        assert!(!alone.worked_inside(Some(&doc! { "success": false, "statusCode": 400 })));
        assert!(!alone.worked_inside(Some(&doc! { "success": true, "statusCode": 999 })));
        // The code in charge of the answer : the status it named.
        let in_charge = |status: Bson| with_code(doc! { "contentType": "application/json", "statusCode": status });
        assert!(in_charge(Bson::Int32(201)).worked_inside(Some(&doc! { "a": 1 })));
        assert!(!in_charge(Bson::Int32(404)).worked_inside(Some(&doc! { "a": 1 })));
        assert!(!in_charge(Bson::Int32(200)).worked_inside(Some(&doc! { "success": false })));
        assert!(!in_charge(Bson::String("no status".to_owned())).worked_inside(None));
        assert!(with_code(doc! { "contentType": "text/plain" }).worked_inside(None));
    }

    #[test]
    fn an_answer_is_json_unless_it_names_another_kind_of_content() {
        let answer = |kind: Option<&str>| Answer {
            status: 200,
            headers: kind.map(|kind| vec![("content-type", kind.to_owned())]).unwrap_or_default(),
            more: Vec::new(),
            body: Vec::new(),
            kept_as: None,
        };
        assert!(is_json(&answer(None)));
        assert!(is_json(&answer(Some("application/json"))));
        assert!(is_json(&answer(Some("application/json; charset=utf-8"))));
        assert!(!is_json(&answer(Some("text/xml"))));
        assert!(!is_json(&answer(Some("text/plain"))));
    }

    #[test]
    fn the_time_of_a_request_is_stated_in_milliseconds_or_seconds() {
        let mut meta = doc! { "executionTime": "0ms", "executionTimeMS": 0 };
        set_execution_time(&mut meta, now_millis() - 15);
        assert!(meta.get_str("executionTime").expect("a time").ends_with("ms"));
        set_execution_time(&mut meta, now_millis() - 2500);
        assert!(meta.get_str("executionTime").expect("a time").starts_with("2.5"));
        assert!(meta.get_str("executionTime").expect("a time").ends_with('s'));
        // Within the same millisecond : a few milliseconds at most, not the time of the clock
        set_execution_time(&mut meta, now_millis());
        let taken = meta
            .get("executionTimeMS")
            .and_then(Bson::as_f64)
            .or_else(|| meta.get_i32("executionTimeMS").ok().map(f64::from));
        assert!(taken.is_some_and(|taken| (0.0..1000.0).contains(&taken)), "{meta}");
        set_execution_time(&mut meta, now_millis() + 50);
        assert_eq!(meta.get_str("executionTime").ok(), Some("0ms"));
    }
}
