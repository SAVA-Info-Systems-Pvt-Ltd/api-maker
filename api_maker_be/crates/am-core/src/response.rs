//! The answer of an API.
//!
//! Every API answers with one object, the envelope :
//!
//! ```json
//! { "success": true, "statusCode": 200, "data": [...] }
//! { "success": false, "statusCode": 400, "errors": [{ "code": 400, "message": "..." }] }
//! ```
//!
//! Clients and tests compare whole bodies, so the keys are written in the order the Node.js backend writes them,
//! and a key it leaves out (`undefined` there) is left out here, while one it writes as `null` is written as
//! `null`. That is why [`Slot`] has three states.

use am_value::js::value::{as_number, is_empty, is_truthy, to_number, to_text};
use bson::{Bson, Document};

use crate::consts::{header, status};
use crate::error::{Exception, ResponseError, Thrown, status_of};

/// The envelope. Keys are in the order they are written.
pub type Envelope = Document;

/// Rows already written as JSON, straight from what the database sent ([`am_value::json::raw`]) : the `data`
/// of an envelope which goes out as JSON, the envelope holding `null` in its place meanwhile.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rendered {
    /// The JSON list of the rows.
    pub json: Vec<u8>,
    /// How many rows it holds.
    pub rows: usize,
    /// The rows as the runner of the code wrote them, when their values say what they are ([`am_sandbox::KeptList`]) :
    /// the values are read from there. `None` when the JSON is what they are.
    pub tagged: Option<Vec<u8>>,
}

impl Rendered {
    /// The rows as values, for who needs them so after all : the dates and ids they are when their runner said so.
    /// `None` for rows which can not be read.
    #[must_use]
    pub fn values(&self) -> Option<Bson> {
        let read = |text: &[u8]| std::str::from_utf8(text).ok().and_then(|text| am_value::json::parse(text).ok());
        match &self.tagged {
            Some(tagged) => read(tagged).map(am_sandbox::value::read),
            None => read(&self.json),
        }
    }
}

/// A value of the envelope which can be left out.
#[derive(Debug, Clone, PartialEq)]
pub enum Slot {
    /// Not written at all (`undefined`).
    Absent,
    /// Written, also when it is `null`.
    Value(Bson),
}

impl Slot {
    /// `null`, written.
    pub const NULL: Self = Self::Value(Bson::Null);

    fn write(self, envelope: &mut Envelope, key: &str) {
        if let Self::Value(value) = self {
            envelope.insert(key, value);
        }
    }
}

impl From<Option<Bson>> for Slot {
    fn from(value: Option<Bson>) -> Self {
        value.map_or(Self::Absent, Self::Value)
    }
}

/// The envelope of an answer which worked (`getSuccessObject`).
#[must_use]
pub fn success(data: Slot, total_count: Slot, logs: &[Bson], meta: &Document, warnings: &[ResponseError]) -> Envelope {
    let mut envelope = Envelope::new();
    envelope.insert("success", true);
    envelope.insert("statusCode", status::OK);
    envelope.insert(
        "data",
        match data {
            Slot::Absent | Slot::Value(Bson::Undefined) => Bson::Null,
            Slot::Value(data) => data,
        },
    );
    if let Slot::Value(count) = total_count
        && !matches!(count, Bson::Null | Bson::Undefined)
    {
        envelope.insert("totalCount", count);
    }
    if !warnings.is_empty() {
        envelope.insert("warnings", warnings.to_vec());
    }
    if !meta.is_empty() {
        envelope.insert("meta", meta.clone());
    }
    if !logs.is_empty() {
        envelope.insert("logs", logs.to_vec());
    }
    envelope
}

/// What the envelope of a failed answer carries besides its errors.
#[derive(Debug, Clone, PartialEq)]
pub struct Failed {
    /// What was produced before the error.
    pub data: Slot,
    /// The lines the code of the account logged.
    pub logs: Slot,
    /// Warnings of the request.
    pub warnings: Slot,
    /// The number of rows the query matches.
    pub total_count: Slot,
}

impl Failed {
    /// An error before anything was produced : `data` and `warnings` are written as `null`.
    pub const EARLY: Self =
        Self { data: Slot::NULL, logs: Slot::NULL, warnings: Slot::NULL, total_count: Slot::Absent };
    /// An error of an API which had produced nothing yet : only the errors are written.
    pub const EMPTY: Self =
        Self { data: Slot::Absent, logs: Slot::Absent, warnings: Slot::Absent, total_count: Slot::Absent };
}

/// The envelope of an answer which failed (`getErrorResponse`).
#[must_use]
pub fn failure(errors: Vec<ResponseError>, with: Failed) -> Envelope {
    let mut kept: Vec<ResponseError> = Vec::with_capacity(errors.len());
    for mut error in errors {
        // An error which says nothing is left out : ajv-errors writes those.
        let message = error.get("message").cloned();
        if !message.as_ref().is_some_and(is_truthy) && error.is_empty() {
            continue;
        }
        if let Some(Bson::String(stack)) = error.get("stack") {
            let lines: Vec<Bson> = stack.split('\n').map(|line| Bson::String(line.to_owned())).collect();
            error.insert("stack", lines);
        }
        match message {
            // A number, a boolean, null : left as it is. No message at all stays no message.
            None
            | Some(
                Bson::Null | Bson::Undefined | Bson::Boolean(_) | Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_),
            ) => {}
            Some(Bson::String(text)) if text.is_empty() => {
                error.insert("message", "Unknown error found.");
            }
            Some(_) => {}
        }
        kept.push(error);
    }

    let code = status_of(&mut kept);
    let mut envelope = Envelope::new();
    envelope.insert("success", false);
    envelope.insert("statusCode", code);
    with.data.write(&mut envelope, "data");
    with.logs.write(&mut envelope, "logs");
    envelope.insert("errors", kept);
    with.warnings.write(&mut envelope, "warnings");
    with.total_count.write(&mut envelope, "totalCount");
    envelope
}

/// The error an exception is answered with when the database of the request is MongoDB (`getErrorObjectMongo`).
#[must_use]
pub fn mongo_exception(exception: &Exception) -> ResponseError {
    // The error of the driver reaches this place as the plain object the database layer made of it, which has
    // no `errmsg` any more : no `systemMessage` is written.
    let mut error = ResponseError::new();
    error.insert("message", exception.message.clone());
    if let Some(stack) = &exception.stack {
        error.insert("stack", stack.clone());
    }
    error.insert("code", status::INTERNAL_SERVER_ERROR);
    error
}

/// The envelope for what an API threw (`getErrorResponse` for a list of errors, `getErrorsFromException` for
/// anything else, with MongoDB as the database of the request).
#[must_use]
pub fn thrown(thrown: Thrown, with: Failed) -> Envelope {
    match thrown {
        Thrown::Errors(errors) => failure(errors, with),
        // The places of `data` and `warnings` of an exception are written as `null`.
        Thrown::Exception(exception) => failure(vec![mongo_exception(&exception)], Failed::EARLY),
        // What this server does not do, said as an error of the answer.
        Thrown::NotDone(what) => {
            let exception = Exception::new(format!("This request needs what this server does not do yet : {what}."));
            failure(vec![mongo_exception(&exception)], Failed::EARLY)
        }
    }
}

/// An answer, ready to be sent.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    /// The HTTP status.
    pub status: u16,
    /// Headers of the answer, besides the ones every answer has.
    pub headers: Vec<(&'static str, String)>,
    /// Headers the code of the account gave the answer (`g.res.headers`). The headers above win.
    pub more: Vec<(String, String)>,
    /// The body : JSON text, unless the headers say another kind of content.
    pub body: Vec<u8>,
    /// What is kept of an answer which is bytes, in place of its body : the kind of content as it was named,
    /// and the text the bytes were read from. Bytes the code returned as they are are kept as their base64,
    /// under a kind which is bytes.
    pub kept_as: Option<(String, String)>,
}

/// What the code of the account decided about the answer itself (`g.res`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ByCode {
    /// The kind of content the code gave the answer : `g.res.contentType`, or `content-type` among
    /// `g.res.headers`. With one the code is in charge of the answer : the envelope goes out as it is, with
    /// the status the code named.
    pub content_type: Option<String>,
    /// The status the code named (`g.res.statusCode`), when it is one JavaScript takes as true.
    pub status: Option<Bson>,
    /// The headers the code gave the answer (`g.res.headers`).
    pub headers: Vec<(String, String)>,
}

impl ByCode {
    /// What `g.res` says about the answer.
    #[must_use]
    pub fn of(res: &Document) -> Self {
        let named = |value: Option<&Bson>| value.filter(|value| is_truthy(value)).cloned();
        let headers = res.get("headers").and_then(Bson::as_document);
        let content_type =
            named(res.get("contentType")).or_else(|| named(headers.and_then(|headers| headers.get("content-type"))));
        Self {
            content_type: content_type.as_ref().map(to_text),
            status: named(res.get("statusCode")),
            headers: headers
                .map(|headers| headers.iter().map(|(name, value)| (name.clone(), to_text(value))).collect())
                .unwrap_or_default(),
        }
    }

    /// Whether the code is in charge of the answer.
    #[must_use]
    pub fn is_in_charge(&self) -> bool {
        self.content_type.is_some()
    }

    /// Finishes the envelope of a call which was made from inside (`writeResponse` with the reply of such a
    /// call, which takes any status) : the status the code named is the one of the envelope, unless the code
    /// is in charge.
    pub fn settle_call(&self, envelope: &mut Envelope, with_meta: bool) {
        if self.is_in_charge() {
            return;
        }
        if let Some(status) = &self.status {
            envelope.insert("statusCode", status.clone());
        }
        let _http_status = settle_as_it_is(envelope, with_meta);
    }
}

/// The HTTP status a value stands for, the way fastify takes it (`reply.code`) : a number from 100 to 599, also
/// when it is written as a text.
#[must_use]
pub fn http_status_of(value: &Bson) -> Option<u16> {
    let number = to_number(value);
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "checked to be from 100 to 599")]
    (100.0..=599.0).contains(&number).then_some(number as u16)
}

/// Whether a call worked, from what it answered : its status is below 400, and what it answered, when that is an
/// object, does not say that it failed (its `success`, when it has one, is true). The envelope of a call which
/// failed says `false`. The events an API triggers and the clients of its web socket event follow a call which
/// worked only.
#[must_use]
pub fn worked(status: u16, answered: Option<&Document>) -> bool {
    status < 400 && answered.is_none_or(|object| object.get("success").is_none_or(is_truthy))
}

/// [`worked`] for an answer which was kept : its status, and its text, read for its `success` when it is an object
/// of JSON. Any other text (XML, YAML, a plain text) is told by its status alone.
#[must_use]
pub fn kept_worked(status: u16, text: &str) -> bool {
    if status >= 400 {
        return false;
    }
    if !text.trim_start().starts_with('{') {
        return true;
    }
    match am_value::json::parse(text) {
        Ok(Bson::Document(object)) => worked(status, Some(&object)),
        _ => true,
    }
}

/// Whether a value is this number for JavaScript (`===`).
fn is_number(value: &Bson, number: i32) -> bool {
    as_number(value).is_some_and(|value| value == f64::from(number))
}

/// The part of [`settle`] which every caller gets : the status of the envelope is decided, the meta data only
/// stays for a caller who asked for it, and only 200 and 201 are a success. Gives the HTTP status, when the
/// status of the envelope is one HTTP knows.
fn settle_as_it_is(envelope: &mut Envelope, with_meta: bool) -> Option<u16> {
    // A status the envelope names is taken as it is, whatever kind of value it is (`getStatusCode`).
    let named = envelope.get("statusCode").filter(|code| is_truthy(code)).cloned();
    let code = named.unwrap_or_else(|| {
        let success = envelope.get("success").is_some_and(is_truthy);
        Bson::Int32(if success {
            status::OK
        } else {
            let mut errors: Vec<ResponseError> = envelope
                .get_array("errors")
                .map(|errors| errors.iter().filter_map(|error| error.as_document().cloned()).collect())
                .unwrap_or_default();
            status_of(&mut errors)
        })
    });
    let http_status = http_status_of(&code);
    if !with_meta {
        envelope.remove("meta");
    }
    if !is_number(&code, status::OK) && !is_number(&code, status::CREATED) {
        envelope.insert("success", false);
    }
    envelope.insert("statusCode", code);
    http_status
}

/// Finishes the envelope of an answer (`writeResponse`, the part every caller gets) : the status of the envelope
/// is decided, and the meta data only stays for a caller who asked for it. Gives the HTTP status.
pub fn settle(envelope: &mut Envelope, with_meta: bool) -> u16 {
    settle_as_it_is(envelope, with_meta).unwrap_or_else(|| {
        // A status HTTP does not know : fastify refuses it, the envelope says an internal error, and the answer
        // goes out with the status it had before, which is 200.
        envelope.insert("statusCode", status::INTERNAL_SERVER_ERROR);
        envelope.insert("success", false);
        200
    })
}

/// The headers every answer of an API has.
fn headers_of(request_id: Option<&str>, code_exec_id: Option<&str>) -> Vec<(&'static str, String)> {
    let mut headers = vec![(header::DATA_SOURCE, "api".to_owned())];
    if let Some(request_id) = request_id.filter(|id| !id.is_empty()) {
        headers.push((header::REQUEST_ID, request_id.to_owned()));
    }
    if let Some(code_exec_id) = code_exec_id.filter(|id| !id.is_empty()) {
        headers.push((header::CODE_EXEC_ID, code_exec_id.to_owned()));
    }
    headers
}

/// The envelope as JSON text.
fn json_of(envelope: &Envelope) -> Vec<u8> {
    let mut body = Vec::with_capacity(256);
    am_value::json::write_document(&mut body, envelope);
    body
}

/// The envelope as JSON text, with rows already written as JSON for its `data`. The keys of an envelope are
/// names, none of them an index of an array : they are written in their order.
fn json_with_rows(envelope: &Envelope, rows: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(rows.len() + 256);
    body.push(b'{');
    let mut first = true;
    for (key, value) in envelope {
        if matches!(value, Bson::Undefined) {
            continue;
        }
        if !std::mem::take(&mut first) {
            body.push(b',');
        }
        am_value::json::write_string(&mut body, key);
        body.push(b':');
        if key == "data" {
            body.extend_from_slice(rows);
        } else {
            am_value::json::write_bson(&mut body, value);
        }
    }
    body.push(b'}');
    body
}

/// Finishes the envelope of an answer and makes the answer of it (`writeResponse`, for JSON answers).
#[must_use]
pub fn write(envelope: &mut Envelope, with_meta: bool, request_id: Option<&str>, code_exec_id: Option<&str>) -> Answer {
    let http_status = settle(envelope, with_meta);
    Answer {
        status: http_status,
        headers: headers_of(request_id, code_exec_id),
        more: Vec::new(),
        body: json_of(envelope),
        kept_as: None,
    }
}

/// The kinds of content which are bytes (`CS.imageOrBinaryMime`) : an answer of one of them which was kept as
/// a text is that text read as base64.
#[must_use]
pub fn is_bytes(kind: &str) -> bool {
    matches!(
        kind,
        "application/octet-stream"
            | "application/binary"
            | "application/x-binary"
            | "application/x-octet-stream"
            | "image/png"
            | "image/webp"
            | "image/bmp"
            | "image/tiff"
            | "image/svg+xml"
            | "image/heic"
            | "image/heif"
            | "image/x-icon"
            | "image/gif"
            | "image/jpeg"
            | "image/jpg"
            | "image/pjpeg"
            | "image/x-ms-bmp"
    )
}

/// The bytes of an answer which is bytes (`getBase64OfBinaryResponse`, `Buffer.from(text, 'base64')`) : a data
/// URL (`data:image/gif;base64,R0lG...`) without its prefix, base64 text as it is.
#[must_use]
pub fn bytes_of(text: &str) -> Vec<u8> {
    const MARKER: &str = "base64,";
    let text = text.find(MARKER).map_or(text, |at| &text[at + MARKER.len()..]);
    am_value::base64::decode_like_node(text)
}

/// Whether fastify takes a text as the kind of content of an answer (`ContentType`) : `type/subtype`, both made
/// of the letters a name of HTTP may have, with or without parameters.
#[must_use]
pub fn is_media_type(kind: &str) -> bool {
    let token = |text: &str| {
        !text.is_empty()
            && text.chars().all(|letter| letter.is_ascii_alphanumeric() || "_!#$%&'*+.^`|~-".contains(letter))
    };
    let media_type = kind.split_once(';').map_or(kind, |(media_type, _)| media_type);
    media_type.split_once('/').is_some_and(|(kind, subtype)| {
        token(kind.trim_start()) && token(subtype.trim_end_matches(|letter: char| letter.is_whitespace()))
    })
}

/// The header an answer of bytes says its kind of content with : the kind as it was named, when fastify takes
/// it as one.
#[must_use]
pub fn kind_of_bytes(kind: &str) -> String {
    if is_media_type(kind) { kind.to_owned() } else { "application/octet-stream".to_owned() }
}

/// The answer the server gives for an error which is thrown while the answer is written : the error as it is,
/// by the error handler of the server (`getErrorObject`), without the headers of an answer of an API.
fn answer_of_handler(error: Document, more: Vec<(String, String)>) -> Answer {
    let envelope = bson::doc! {
        "success": false,
        "statusCode": status::INTERNAL_SERVER_ERROR,
        "data": Bson::Null,
        "errors": [error],
        "stackTraceErrors": [],
    };
    Answer { status: 500, headers: Vec::new(), more, body: json_of(&envelope), kept_as: None }
}

/// The answer of the error handler of the server (`setErrorHandler`, `getErrorObject`) for an error a route did
/// not catch : `{ success, statusCode, data: null, errors: [error], stackTraceErrors: [] }`. The status is the
/// `code` of the error as `parseInt` reads it, 500 when that is no number (or 0). A status HTTP does not know
/// (the code 66 of a refusal of MongoDB) makes fastify refuse it : its own answer, outside the envelope.
#[must_use]
pub fn uncaught(error: Document) -> Answer {
    let code = error.get("code").map(parse_int).filter(|code| *code != 0.0 && !code.is_nan());
    let Some(code) = code else { return answer_of_handler(error, Vec::new()) };
    if !(100.0..=599.0).contains(&code) {
        let message = format!("Called reply with an invalid status code: {}", to_text(&Bson::Double(code)));
        let refused = bson::doc! {
            "statusCode": status::INTERNAL_SERVER_ERROR,
            "code": "FST_ERR_BAD_STATUS_CODE",
            "error": "Internal Server Error",
            "message": message,
        };
        return Answer { status: 500, headers: Vec::new(), more: Vec::new(), body: json_of(&refused), kept_as: None };
    }
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole number from 100 to 599")]
    let status = code as u16;
    let envelope = bson::doc! {
        "success": false,
        "statusCode": i32::from(status),
        "data": Bson::Null,
        "errors": [error],
        "stackTraceErrors": [],
    };
    Answer { status, headers: Vec::new(), more: Vec::new(), body: json_of(&envelope), kept_as: None }
}

/// `parseInt(value)` : the whole number at the start of the text of a value (`0x` for hexadecimal), `NaN` when
/// there is none.
fn parse_int(value: &Bson) -> f64 {
    let text = to_text(value);
    let text = text.trim_start_matches(am_value::js::number::is_js_white_space);
    let (sign, rest) = match text.as_bytes().first() {
        Some(b'-') => (-1.0, &text[1..]),
        Some(b'+') => (1.0, &text[1..]),
        _ => (1.0, text),
    };
    let (radix, rest) = match rest.get(..2) {
        Some("0x" | "0X") => (16, &rest[2..]),
        _ => (10, rest),
    };
    let digits: Vec<u32> = rest.chars().map_while(|letter| letter.to_digit(radix)).collect();
    if digits.is_empty() {
        return f64::NAN;
    }
    sign * digits.iter().fold(0.0, |number, digit| number * f64::from(radix) + f64::from(*digit))
}

/// The answer fastify gives when the code of the account, in charge of the answer, names a status HTTP does not
/// know : its own error (`FST_ERR_BAD_STATUS_CODE`). The headers of the code are not part of that answer :
/// fastify refuses the status before they are set.
fn refused_status(named: &Bson) -> Answer {
    let message = format!("Called reply with an invalid status code: {}", to_text(named));
    let error = bson::doc! {
        "code": "FST_ERR_BAD_STATUS_CODE",
        "name": "FastifyError",
        "statusCode": status::INTERNAL_SERVER_ERROR,
        "message": &message,
        "stack": format!("FastifyError: {message}"),
    };
    answer_of_handler(error, Vec::new())
}

/// The answer for an error which the caller asked for as `application/octet-stream`. The Node.js backend makes
/// nothing of such an answer and then fails on reading it : what its error handler says is what a caller gets.
fn error_as_bytes(more: Vec<(String, String)>) -> Answer {
    const MESSAGE: &str = "Cannot read properties of null (reading 'success')";
    answer_of_handler(bson::doc! { "stack": format!("TypeError: {MESSAGE}"), "message": MESSAGE }, more)
}

/// What an answer is written for.
#[derive(Debug, Clone, Copy)]
pub struct Form<'a> {
    /// The caller asked for the meta data of the answer.
    pub with_meta: bool,
    /// The id of the request.
    pub request_id: Option<&'a str>,
    /// The id of the run of code from the admin panel the request belongs to.
    pub code_exec_id: Option<&'a str>,
    /// The kind of content the caller asked for (`x-am-content-type-response`), as it was sent.
    pub wanted: Option<&'a str>,
    /// What the code of the account decided about the answer.
    pub by_code: &'a ByCode,
    /// The request wrote, or code ran for it : what can not be written as its kind of content is written as
    /// JSON.
    pub must_answer: bool,
    /// The places of the data `deep` filled : an answer written as YAML names the rows which are one object in
    /// the Node.js backend.
    pub fills: Option<&'a crate::instance::fills::Fills>,
}

/// Finishes the envelope of an answer and writes it as its kind of content (`writeResponse`,
/// `getResponseStringFromDataAndSetContentType`) : the kind the code of the account named, else the one the
/// caller asked for with `x-am-content-type-response`. XML, YAML, the text itself for an answer which is a
/// text, the bytes for one which is bytes, JSON for everything else.
///
/// The code which names a kind of content is in charge of the answer : the envelope goes out as it is, with
/// the status the code named.
///
/// # Errors
///
/// The name of what this backend does not write : a value XML or YAML have no form for here. Never for an
/// answer which must be given here.
pub fn write_as(envelope: &mut Envelope, form: &Form<'_>) -> Result<Answer, &'static str> {
    write_as_with(envelope, form, None)
}

/// [`write_as`] for an envelope whose `data` is rows already written as JSON : they take its place when the
/// answer is JSON.
///
/// # Errors
///
/// See [`write_as`].
pub fn write_as_with(
    envelope: &mut Envelope,
    form: &Form<'_>,
    rendered: Option<&Rendered>,
) -> Result<Answer, &'static str> {
    let by_code = form.by_code;
    // What the code named is taken as it is written, what the caller asked for in small letters.
    let kind = by_code.content_type.clone().unwrap_or_else(|| form.wanted.map(str::to_lowercase).unwrap_or_default());
    let http_status = if by_code.is_in_charge() {
        let named = by_code.status.clone().unwrap_or(Bson::Int32(status::OK));
        match http_status_of(&named) {
            Some(http_status) => http_status,
            None => return Ok(refused_status(&named)),
        }
    } else {
        if let Some(status) = &by_code.status {
            envelope.insert("statusCode", status.clone());
        }
        let http_status = settle(envelope, form.with_meta);
        // The value is compared as it was sent : in other letters it is a kind like any other.
        if form.wanted == Some("application/octet-stream") && !envelope.get("success").is_some_and(is_truthy) {
            return Ok(error_as_bytes(by_code.headers.clone()));
        }
        http_status
    };
    let mut answer = Answer {
        status: http_status,
        headers: headers_of(form.request_id, form.code_exec_id),
        more: by_code.headers.clone(),
        body: Vec::new(),
        kept_as: None,
    };
    let body = match body_as(envelope, &kind, form.fills) {
        Ok(body) => body,
        Err(what) if form.must_answer => {
            tracing::error!(what, "an answer which can not be written as its kind of content is written as JSON");
            Body::Json
        }
        Err(what) => return Err(what),
    };
    match body {
        Body::Json => {
            answer.body = match rendered {
                Some(rendered) => json_with_rows(envelope, &rendered.json),
                None => json_of(envelope),
            };
        }
        Body::Text(text) => {
            answer.body = text.into_bytes();
            answer.headers.push(("content-type", kind));
        }
        Body::Bytes { bytes, text } => {
            answer.body = bytes;
            answer.headers.push(("content-type", kind_of_bytes(&kind)));
            answer.kept_as = Some((kind, text));
        }
    }
    Ok(answer)
}

/// The header an answer which is a text says its kind of content with, the way fastify sends a text : a name
/// which is no kind of content is plain text, and a kind of JSON says that it is UTF-8.
fn kind_of_text(kind: &str) -> String {
    if !is_media_type(kind) {
        return "text/plain; charset=utf-8".to_owned();
    }
    let (media_type, parameters) = kind.split_once(';').unwrap_or((kind, ""));
    if media_type.to_ascii_lowercase().contains("json") && !parameters.to_ascii_lowercase().contains("charset") {
        return format!("{}; charset=utf-8", kind.trim().trim_end_matches(';'));
    }
    kind.to_owned()
}

/// Writes what the code of a custom API returned as the whole answer (`writeResponse` for a value which is no
/// envelope) : the code named a kind of content, and with it took charge of the answer. An object goes the way
/// of an envelope, a text is sent as it is, or as the bytes it stands for, and bytes are sent as they are.
///
/// # Errors
///
/// See [`write_as`].
pub fn write_raw(value: &mut Bson, form: &Form<'_>) -> Result<Answer, &'static str> {
    let by_code = form.by_code;
    let kind = by_code.content_type.clone().unwrap_or_default();
    let named = by_code.status.clone().unwrap_or(Bson::Int32(status::OK));
    let answer = |http_status: u16| Answer {
        status: http_status,
        headers: headers_of(form.request_id, form.code_exec_id),
        more: by_code.headers.clone(),
        body: Vec::new(),
        kept_as: None,
    };
    match value {
        Bson::Document(object) => write_as(object, form),
        Bson::String(text) => {
            // A status HTTP does not know is an internal error here, and the text still goes out.
            let mut answer = answer(http_status_of(&named).unwrap_or(500));
            if is_bytes(&kind) {
                answer.body = bytes_of(text);
                answer.headers.push(("content-type", kind_of_bytes(&kind)));
                answer.kept_as = Some((kind, text.clone()));
            } else {
                answer.body = text.clone().into_bytes();
                if kind != "application/json" {
                    answer.headers.push(("content-type", kind_of_text(&kind)));
                }
            }
            Ok(answer)
        }
        // Bytes (a `Buffer` of the code) : fastify sends them as they are, whatever the kind of content, under the
        // kind the code named. A status HTTP does not know is refused, as for any object. They are kept as their
        // base64 under a kind which is bytes, which gives them back as they are.
        Bson::Binary(binary) => {
            let Some(http_status) = http_status_of(&named) else { return Ok(refused_status(&named)) };
            let mut answer = answer(http_status);
            answer.body = binary.bytes.clone();
            answer.headers.push(("content-type", kind_of_bytes(&kind)));
            let kept_kind = if is_bytes(&kind) { kind } else { "application/octet-stream".to_owned() };
            answer.kept_as = Some((kept_kind, am_value::base64::encode(&binary.bytes)));
            Ok(answer)
        }
        // Nothing was returned : nothing is written, not even the status the code named. The answer goes out
        // empty, under the kind of content as the code named it.
        Bson::Undefined => {
            let mut answer = answer(200);
            answer.headers.push(("content-type", kind));
            Ok(answer)
        }
        Bson::Array(_) | Bson::Null => {
            let Some(http_status) = http_status_of(&named) else { return Ok(refused_status(&named)) };
            let mut answer = answer(http_status);
            let written = match kind.as_str() {
                "text/xml" | "application/xml" => {
                    am_value::xml::write(value).map(Some).map_err(|_| "XML of a value of a special kind")
                }
                "text/yaml" => am_value::yaml::write(value).map(Some).map_err(|_| "YAML of a value of a special kind"),
                _ => Ok(None),
            };
            match written {
                Ok(Some(text)) => {
                    answer.body = text.into_bytes();
                    answer.headers.push(("content-type", kind));
                }
                Ok(None) => am_value::json::write_bson(&mut answer.body, value),
                Err(what) if form.must_answer => {
                    tracing::error!(
                        what,
                        "an answer which can not be written as its kind of content is written as JSON"
                    );
                    am_value::json::write_bson(&mut answer.body, value);
                }
                Err(what) => return Err(what),
            }
            Ok(answer)
        }
        // A number, a boolean : the status the code named is not looked at, and only JSON has a form for them.
        other => {
            if kind == "application/json" || kind.is_empty() {
                let mut answer = answer(200);
                am_value::json::write_bson(&mut answer.body, other);
                return Ok(answer);
            }
            // What sends the answer takes the length of a text or of bytes, and fails on anything else.
            let shown = format!("{} ({})", am_value::js::value::type_of(other), to_text(other));
            let message = format!(
                "The \"string\" argument must be of type string or an instance of Buffer or ArrayBuffer. Received type {shown}"
            );
            let error = bson::doc! {
                "stack": format!("TypeError [ERR_INVALID_ARG_TYPE]: {message}"),
                "code": "ERR_INVALID_ARG_TYPE",
                "message": &message,
            };
            // The answer was on its way already : it has the headers of an answer of an API.
            let mut refused = answer_of_handler(error, by_code.headers.clone());
            refused.headers = headers_of(form.request_id, form.code_exec_id);
            Ok(refused)
        }
    }
}

/// What a call from inside is given of an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inside {
    /// The envelope, as it is now.
    Envelope,
    /// The answer as a text of its kind of content : the caller gets the text.
    Text {
        /// The text.
        text: String,
        /// Its kind of content.
        kind: String,
    },
}

/// Finishes the envelope of a call which was made from inside, the way every answer is finished
/// (`writeResponse`) : an answer which is JSON is its envelope, any other one the text it is written as.
/// Nothing refuses a status there, and bytes are nothing a caller inside can read : they are the envelope.
pub fn write_inside(envelope: &mut Envelope, form: &Form<'_>) -> Inside {
    let by_code = form.by_code;
    let kind = by_code.content_type.clone().unwrap_or_else(|| form.wanted.map(str::to_lowercase).unwrap_or_default());
    by_code.settle_call(envelope, form.with_meta);
    match body_as(envelope, &kind, form.fills) {
        Ok(Body::Text(text)) => Inside::Text { text, kind },
        Ok(Body::Json | Body::Bytes { .. }) | Err(_) => Inside::Envelope,
    }
}

/// The body of an answer.
enum Body {
    /// The envelope, as JSON.
    Json,
    /// A text of the kind of content of the answer.
    Text(String),
    /// Bytes, and the text they were read from.
    Bytes { bytes: Vec<u8>, text: String },
}

/// The body of an envelope as a kind of content (`getResponseStringFromDataAndSetContentType`).
fn body_as(
    envelope: &mut Envelope,
    kind: &str,
    fills: Option<&crate::instance::fills::Fills>,
) -> Result<Body, &'static str> {
    if kind.is_empty() || kind == "application/json" {
        return Ok(Body::Json);
    }
    let failed = envelope.get_array("errors").is_ok_and(|errors| !errors.is_empty());
    let text_of_data = match envelope.get("data") {
        Some(Bson::String(text)) => Some(text.clone()),
        _ => None,
    };
    Ok(match kind {
        "text/xml" | "application/xml" => {
            // What is `undefined` in the answer itself is no part of it; deeper down it prints as that word.
            let mut known: Document = envelope
                .iter()
                .filter(|(_, value)| !matches!(value, Bson::Undefined))
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect();
            if let Some(Bson::Array(errors)) = known.get_mut("errors") {
                for error in errors.iter_mut() {
                    if let Some(text) = error.as_document().and_then(thrown_error_text) {
                        *error = Bson::String(text);
                    }
                }
            }
            Body::Text(am_value::xml::write(&Bson::Document(known)).map_err(|_| "XML of a value of a special kind")?)
        }
        "text/yaml" => {
            envelope.remove("logs");
            let envelope = Bson::Document(envelope.clone());
            let text = match fills.filter(|fills| !fills.is_empty()) {
                // The data of the answer is below `data`.
                Some(fills) => {
                    am_value::yaml::write_with_shared(&envelope, &|steps, value| match steps.split_first() {
                        Some((am_value::yaml::Step::Key("data"), steps)) => fills.identity(steps, value),
                        _ => None,
                    })
                }
                None => am_value::yaml::write(&envelope),
            };
            Body::Text(text.map_err(|_| "YAML of a value of a special kind")?)
        }
        // An answer which is a text is that text. Errors, and any other answer, stay JSON.
        "text/plain" | "text/html" => text_of_data.filter(|_| !failed).map_or(Body::Json, Body::Text),
        // Anything else is bytes, which an answer carries as base64 text. An error is never bytes.
        _ => match text_of_data {
            Some(text) if envelope.get("success").is_some_and(is_truthy) => {
                Body::Bytes { bytes: bytes_of(&text), text }
            }
            _ => Body::Json,
        },
    })
}

/// What XML shows of an error which is the error a driver threw : such an error is an `Error` of JavaScript
/// there, which prints as its name and its message, not as its properties. These errors are the ones which
/// start with their stack (see `sql_error` of the APIs of tables).
fn thrown_error_text(error: &Document) -> Option<String> {
    if error.keys().next().map(String::as_str) != Some("stack") {
        return None;
    }
    let name = error.get_str("name").ok().unwrap_or("Error");
    let message = error.get_str("message").ok().unwrap_or_default();
    Some(match (name.is_empty(), message.is_empty()) {
        (true, _) => message.to_owned(),
        (false, true) => name.to_owned(),
        (false, false) => format!("{name}: {message}"),
    })
}

/// `SGeneralUtils.isEmpty` : nothing, an empty text, an empty list or an empty object. Numbers and booleans are
/// empty too.
#[must_use]
pub fn is_blank(value: &Bson) -> bool {
    is_empty(value)
}

#[cfg(test)]
mod tests {
    use bson::{bson, doc};

    use super::*;

    fn text(envelope: &Envelope) -> String {
        am_value::json::document_to_string(envelope)
    }

    #[test]
    fn a_call_worked_when_its_status_and_its_answer_say_so() {
        // An envelope says it : a call which failed says `false`, whatever its status.
        assert!(worked(200, Some(&doc! { "success": true, "statusCode": 200 })));
        assert!(worked(201, Some(&doc! { "success": true, "statusCode": 201 })));
        assert!(!worked(400, Some(&doc! { "success": false, "statusCode": 400 })));
        assert!(!worked(200, Some(&doc! { "success": false, "statusCode": 500 })));
        // What code answered, in charge of the answer : its status, and its own `success` when it has one.
        assert!(worked(200, Some(&doc! { "a": 1 })));
        assert!(worked(302, Some(&doc! { "a": 1 })));
        assert!(!worked(404, Some(&doc! { "a": 1 })));
        assert!(!worked(200, Some(&doc! { "success": false, "a": 1 })));
        assert!(!worked(200, Some(&doc! { "success": Bson::Null })));
        // A text, bytes, a list : the status alone.
        assert!(worked(200, None));
        assert!(!worked(500, None));
    }

    #[test]
    fn a_kept_answer_worked_when_its_status_and_its_text_say_so() {
        assert!(kept_worked(200, r#"{"success":true,"statusCode":200,"data":[]}"#));
        assert!(!kept_worked(200, r#"{"success":false,"statusCode":999,"errors":[]}"#));
        assert!(!kept_worked(400, r#"{"success":false,"statusCode":400}"#));
        assert!(kept_worked(200, r#"  {"a":1}"#));
        // What is no object of JSON is told by its status alone.
        assert!(kept_worked(200, "<a><success>false</success></a>"));
        assert!(kept_worked(200, "[1,2]"));
        assert!(kept_worked(200, "{oops"));
        assert!(!kept_worked(503, "busy"));
    }

    /// What an answer is written for, when the caller asked for a kind of content and no code decided anything.
    fn form<'a>(wanted: Option<&'a str>, by_code: &'a ByCode) -> Form<'a> {
        Form {
            with_meta: false,
            request_id: None,
            code_exec_id: None,
            wanted,
            by_code,
            must_answer: false,
            fills: None,
        }
    }

    fn kind_of(answer: &Answer) -> Option<String> {
        answer.headers.iter().find(|(name, _)| *name == "content-type").map(|(_, kind)| kind.clone())
    }

    #[test]
    fn an_uncaught_error_answers_with_the_status_of_its_code() {
        let body = |answer: &Answer| String::from_utf8_lossy(&answer.body).into_owned();
        let plain = uncaught(doc! { "message": "x", "code": "ECONNREFUSED" });
        assert_eq!((plain.status, body(&plain)), (500, r#"{"success":false,"statusCode":500,"data":null,"errors":[{"message":"x","code":"ECONNREFUSED"}],"stackTraceErrors":[]}"#.to_owned()));
        let named = uncaught(doc! { "message": "x", "code": "404 not found" });
        assert_eq!((named.status, body(&named)), (404, r#"{"success":false,"statusCode":404,"data":null,"errors":[{"message":"x","code":"404 not found"}],"stackTraceErrors":[]}"#.to_owned()));
        assert_eq!(uncaught(doc! { "code": 0 }).status, 500);
        let refused = uncaught(
            doc! { "message": "Performing an update on the path '_id' would modify the immutable field '_id'", "code": 66 },
        );
        assert_eq!(
            (refused.status, body(&refused)),
            (500, r#"{"statusCode":500,"code":"FST_ERR_BAD_STATUS_CODE","error":"Internal Server Error","message":"Called reply with an invalid status code: 66"}"#.to_owned())
        );
        assert_eq!(parse_int(&Bson::String("  0x1F!".to_owned())), 31.0);
        assert_eq!(parse_int(&Bson::String("-12.5".to_owned())), -12.0);
        assert!(parse_int(&Bson::Boolean(true)).is_nan());
    }

    #[test]
    fn an_answer_is_written_as_the_kind_the_caller_asked_for() {
        let answer = || success(Slot::Value(bson!([{ "a": 1 }])), Slot::Absent, &[], &Document::new(), &[]);
        let nothing = ByCode::default();
        let written =
            |kind: &str| write_as(&mut answer(), &form(Some(kind), &nothing)).unwrap_or_else(|what| panic!("{what}"));

        let xml = written("Text/XML");
        assert_eq!(kind_of(&xml).as_deref(), Some("text/xml"));
        assert_eq!(
            String::from_utf8_lossy(&xml.body),
            "<?xml version='1.0'?>\n<root>\n    <success>true</success>\n    <statusCode>200</statusCode>\n    <data>\n        <_el>\n            <a>1</a>\n        </_el>\n    </data>\n</root>"
        );
        let yaml = written("text/yaml");
        assert_eq!(kind_of(&yaml).as_deref(), Some("text/yaml"));
        assert_eq!(String::from_utf8_lossy(&yaml.body), "success: true\nstatusCode: 200\ndata:\n  - a: 1\n");

        // Rows are no text : the answer stays JSON, whatever kind of text or bytes was asked for.
        for kind in ["text/plain", "text/html", "application/octet-stream", "application/json"] {
            let plain = written(kind);
            assert_eq!(kind_of(&plain), None, "{kind}");
            assert_eq!(String::from_utf8_lossy(&plain.body), r#"{"success":true,"statusCode":200,"data":[{"a":1}]}"#);
        }
        let mut text = success(Slot::Value(bson!("hello")), Slot::Absent, &[], &Document::new(), &[]);
        let plain = write_as(&mut text, &form(Some("text/plain"), &nothing)).unwrap_or_else(|what| panic!("{what}"));
        assert_eq!((kind_of(&plain).as_deref(), plain.body.as_slice()), (Some("text/plain"), b"hello".as_slice()));

        // An answer which is a text is the bytes that text stands for, when bytes are asked for. What is kept
        // of it is the text.
        let mut text = success(Slot::Value(bson!("aGVsbG8=")), Slot::Absent, &[], &Document::new(), &[]);
        let bytes = write_as(&mut text, &form(Some("image/png"), &nothing)).unwrap_or_else(|what| panic!("{what}"));
        assert_eq!((kind_of(&bytes).as_deref(), bytes.body.as_slice()), (Some("image/png"), b"hello".as_slice()));
        assert_eq!(bytes.kept_as, Some(("image/png".to_owned(), "aGVsbG8=".to_owned())));

        // An error which is asked for as bytes : the Node.js backend fails on it, and says so. In other letters
        // the kind is one like any other, and an error is never bytes.
        let failed = || failure(vec![doc! { "code": 400, "message": "no" }], Failed::EMPTY);
        let crashed = write_as(&mut failed(), &form(Some("application/octet-stream"), &nothing))
            .unwrap_or_else(|what| panic!("{what}"));
        assert_eq!((crashed.status, crashed.headers.len()), (500, 0));
        assert_eq!(
            String::from_utf8_lossy(&crashed.body),
            r#"{"success":false,"statusCode":500,"data":null,"errors":[{"stack":"TypeError: Cannot read properties of null (reading 'success')","message":"Cannot read properties of null (reading 'success')"}],"stackTraceErrors":[]}"#
        );
        let answer = write_as(&mut failed(), &form(Some("Application/Octet-Stream"), &nothing))
            .unwrap_or_else(|what| panic!("{what}"));
        assert_eq!((answer.status, kind_of(&answer)), (400, None));
        assert_eq!(
            String::from_utf8_lossy(&answer.body),
            r#"{"success":false,"statusCode":400,"errors":[{"code":400,"message":"no"}]}"#
        );

        // What XML has no form for here is said as what is not done, unless the answer must be given : then it
        // is JSON.
        let buffer = bson!({ "type": "Buffer", "data": [1, 2] });
        let special = || success(Slot::Value(buffer.clone()), Slot::Absent, &[], &Document::new(), &[]);
        assert_eq!(
            write_as(&mut special(), &form(Some("text/xml"), &nothing)).err(),
            Some("XML of a value of a special kind")
        );
        let here = Form { must_answer: true, ..form(Some("text/xml"), &nothing) };
        let answer = write_as(&mut special(), &here).unwrap_or_else(|what| panic!("{what}"));
        assert_eq!((answer.status, kind_of(&answer)), (200, None));
        assert_eq!(
            String::from_utf8_lossy(&answer.body),
            r#"{"success":true,"statusCode":200,"data":{"type":"Buffer","data":[1,2]}}"#
        );
    }

    #[test]
    fn the_status_the_code_names_is_the_one_of_the_answer() {
        let answer = || success(Slot::Value(bson!("x")), Slot::Absent, &[], &doc! { "executionTimeMS": 3 }, &[]);
        let written = |by_code: &ByCode| {
            let answer = write_as(&mut answer(), &form(None, by_code)).unwrap_or_else(|what| panic!("{what}"));
            (answer.status, String::from_utf8_lossy(&answer.body).into_owned())
        };
        let named = |status: Bson| ByCode { status: Some(status), ..ByCode::default() };

        assert_eq!(written(&named(bson!(201))), (201, r#"{"success":true,"statusCode":201,"data":"x"}"#.to_owned()));
        assert_eq!(written(&named(bson!(404))), (404, r#"{"success":false,"statusCode":404,"data":"x"}"#.to_owned()));
        // A status written as a text stays a text, and is no success even when it says 200.
        assert_eq!(
            written(&named(bson!("404"))),
            (404, r#"{"success":false,"statusCode":"404","data":"x"}"#.to_owned())
        );
        assert_eq!(
            written(&named(bson!("200"))),
            (200, r#"{"success":false,"statusCode":"200","data":"x"}"#.to_owned())
        );
        // A status HTTP does not know : the envelope says an internal error, the answer goes out as 200.
        assert_eq!(written(&named(bson!(999))), (200, r#"{"success":false,"statusCode":500,"data":"x"}"#.to_owned()));
        assert_eq!(written(&named(bson!("no"))), (200, r#"{"success":false,"statusCode":500,"data":"x"}"#.to_owned()));
    }

    #[test]
    fn the_code_which_names_a_kind_of_content_is_in_charge_of_the_answer() {
        let res = |res: Document| ByCode::of(&res);
        let meta = doc! { "executionTimeMS": 3 };
        let answer = |data: Bson| success(Slot::Value(data), Slot::Absent, &[], &meta, &[]);
        let written = |envelope: &mut Envelope, by_code: &ByCode, wanted: Option<&str>| {
            let answer = write_as(envelope, &form(wanted, by_code)).unwrap_or_else(|what| panic!("{what}"));
            (answer.status, kind_of(&answer), String::from_utf8_lossy(&answer.body).into_owned())
        };

        // The envelope goes out as it is : with its meta data, and with its own status in it.
        let json = res(doc! { "contentType": "application/json", "statusCode": 555 });
        assert!(json.is_in_charge());
        let mut failed = failure(vec![doc! { "code": 401, "message": "no" }], Failed::EMPTY);
        assert_eq!(
            written(&mut failed, &json, None),
            (555, None, r#"{"success":false,"statusCode":401,"errors":[{"code":401,"message":"no"}]}"#.to_owned())
        );
        let created = res(doc! { "contentType": "application/json", "statusCode": 201 });
        assert_eq!(
            written(&mut answer(bson!({ "a": 1 })), &created, Some("text/xml")),
            (201, None, r#"{"success":true,"statusCode":200,"data":{"a":1},"meta":{"executionTimeMS":3}}"#.to_owned())
        );

        // A text is that text, whatever the caller asked for, with the status the code named or 200.
        let text = res(doc! { "contentType": "text/plain", "statusCode": 404 });
        assert_eq!(
            written(&mut answer(bson!("missing")), &text, Some("text/xml")),
            (404, Some("text/plain".to_owned()), "missing".to_owned())
        );
        let by_header = res(doc! { "headers": { "content-type": "text/html", "x-one": 1 }, "statusCode": 0 });
        assert_eq!(
            by_header.headers,
            vec![("content-type".to_owned(), "text/html".to_owned()), ("x-one".to_owned(), "1".to_owned())]
        );
        assert_eq!(
            written(&mut answer(bson!("<b>x</b>")), &by_header, None),
            (200, Some("text/html".to_owned()), "<b>x</b>".to_owned())
        );
        // A header named with capitals is a header, and no kind of content.
        assert!(!res(doc! { "headers": { "Content-Type": "text/html" } }).is_in_charge());

        // Any other kind is bytes : under its name when that is a kind of content, as bytes without a kind
        // otherwise. A kind is compared as it is written.
        for (kind, sent_as) in
            [("image/gif", "image/gif"), ("asdf", "application/octet-stream"), ("Text/Plain", "Text/Plain")]
        {
            let bytes = res(doc! { "contentType": kind });
            assert_eq!(
                written(&mut answer(bson!("data:image/gif;base64,aGVsbG8=")), &bytes, None),
                (200, Some(sent_as.to_owned()), "hello".to_owned()),
                "{kind}"
            );
        }
        // An error is never bytes, and its status is the one the code named or 200.
        let octets = res(doc! { "contentType": "application/octet-stream" });
        let mut failed = failure(vec![doc! { "code": 500, "message": "bad" }], Failed::EMPTY);
        assert_eq!(
            written(&mut failed, &octets, Some("application/octet-stream")),
            (200, None, r#"{"success":false,"statusCode":500,"errors":[{"code":500,"message":"bad"}]}"#.to_owned())
        );

        // A status HTTP does not know is refused by fastify, in its own words.
        let unknown = res(doc! { "contentType": "application/json", "statusCode": 999, "headers": { "x-one": 1 } });
        let refused = write_as(&mut answer(bson!(1)), &form(None, &unknown)).unwrap_or_else(|what| panic!("{what}"));
        assert_eq!((refused.status, refused.headers.len(), refused.more.len()), (500, 0, 0));
        assert_eq!(
            String::from_utf8_lossy(&refused.body),
            r#"{"success":false,"statusCode":500,"data":null,"errors":[{"code":"FST_ERR_BAD_STATUS_CODE","name":"FastifyError","statusCode":500,"message":"Called reply with an invalid status code: 999","stack":"FastifyError: Called reply with an invalid status code: 999"}],"stackTraceErrors":[]}"#
        );
    }

    #[test]
    fn bytes_the_code_returns_are_the_answer_as_they_are() {
        // The first bytes of a picture, as `Buffer.from(…)` gives them to the code : they are no text.
        let picture = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR".to_vec();
        // The caller asks for XML : the code is in charge, and what the caller asked for is not looked at.
        let written = |res: Document, bytes: &[u8]| {
            let by_code = ByCode::of(&res);
            let mut value =
                Bson::Binary(bson::Binary { subtype: bson::spec::BinarySubtype::Generic, bytes: bytes.to_vec() });
            write_raw(&mut value, &form(Some("text/xml"), &by_code)).unwrap_or_else(|what| panic!("{what}"))
        };

        // A proxy of files (`g.res.output = buffer`) : the bytes, under the kind `g.res.contentType` names, which is
        // the one of the answer, and with the headers of the code, which go out beside the ones of the answer.
        let headers = doc! {
            "content-type": "image/png",
            "content-disposition": "inline; filename*=UTF-8''a%20b.png",
            "cache-control": "public, max-age=31536000, immutable",
        };
        let answer = written(
            doc! { "contentType": "application/octet-stream", "statusCode": 200, "headers": headers.clone() },
            &picture,
        );
        assert_eq!((answer.status, kind_of(&answer).as_deref()), (200, Some("application/octet-stream")));
        assert_eq!(answer.body, picture);
        assert_eq!(answer.more, headers.iter().map(|(name, value)| (name.clone(), to_text(value))).collect::<Vec<_>>());
        // What is kept of it gives the same bytes back.
        let (kept_kind, kept_text) = answer.kept_as.expect("kept as bytes");
        assert_eq!((kept_kind.as_str(), bytes_of(&kept_text)), ("application/octet-stream", picture.clone()));

        // Whatever kind the code names, bytes are sent as they are, under that kind when it is a kind of content.
        // They are kept under it when it is one of bytes, else as bytes without a kind.
        for (kind, sent_as, kept_as) in [
            ("image/png", "image/png", "image/png"),
            ("application/pdf", "application/pdf", "application/octet-stream"),
            ("application/json", "application/json", "application/octet-stream"),
            ("text/xml", "text/xml", "application/octet-stream"),
            ("text/plain", "text/plain", "application/octet-stream"),
            ("asdf", "application/octet-stream", "application/octet-stream"),
        ] {
            let answer = written(doc! { "contentType": kind }, &picture);
            assert_eq!((answer.status, kind_of(&answer).as_deref()), (200, Some(sent_as)), "{kind}");
            assert_eq!(answer.body, picture, "{kind}");
            let (kept_kind, kept_text) = answer.kept_as.expect("kept as bytes");
            assert_eq!((kept_kind.as_str(), bytes_of(&kept_text)), (kept_as, picture.clone()), "{kind}");
        }
        // No bytes at all : an empty answer of that kind.
        let empty = written(doc! { "contentType": "image/png" }, &[]);
        assert_eq!((empty.status, kind_of(&empty).as_deref(), empty.body.len()), (200, Some("image/png"), 0));

        // The status the code named is the one of the answer ; one HTTP does not know is refused by fastify, in its
        // own words, without the headers of the code.
        assert_eq!(written(doc! { "contentType": "image/png", "statusCode": 404 }, &picture).status, 404);
        let refused = written(doc! { "contentType": "image/png", "statusCode": 999, "headers": headers }, &picture);
        assert_eq!((refused.status, refused.headers.len(), refused.more.len()), (500, 0, 0));
        assert!(String::from_utf8_lossy(&refused.body).contains("Called reply with an invalid status code: 999"));

        // What is neither a text nor bytes still fails where fastify takes the length of what it sends.
        let by_code = ByCode::of(&doc! { "contentType": "text/plain" });
        let failed = write_raw(&mut bson!(5), &form(None, &by_code)).unwrap_or_else(|what| panic!("{what}"));
        assert_eq!(failed.status, 500);
        assert!(
            String::from_utf8_lossy(&failed.body)
                .contains("must be of type string or an instance of Buffer or ArrayBuffer. Received type number (5)")
        );
    }

    #[test]
    fn a_call_from_inside_gets_the_envelope_the_way_the_code_left_it() {
        let meta = doc! { "executionTimeMS": 3 };
        let answer = || success(Slot::Value(bson!("x")), Slot::Absent, &[], &meta, &[]);
        let mut envelope = answer();
        ByCode { status: Some(bson!(404)), ..ByCode::default() }.settle_call(&mut envelope, false);
        assert_eq!(text(&envelope), r#"{"success":false,"statusCode":404,"data":"x"}"#);
        // A status HTTP does not know stays : nothing sends it.
        let mut envelope = answer();
        ByCode { status: Some(bson!(999)), ..ByCode::default() }.settle_call(&mut envelope, true);
        assert_eq!(text(&envelope), r#"{"success":false,"statusCode":999,"data":"x","meta":{"executionTimeMS":3}}"#);
        // In charge : nothing is touched.
        let mut envelope = answer();
        let in_charge = ByCode::of(&doc! { "contentType": "text/plain", "statusCode": 404 });
        in_charge.settle_call(&mut envelope, false);
        assert_eq!(text(&envelope), r#"{"success":true,"statusCode":200,"data":"x","meta":{"executionTimeMS":3}}"#);

        // An answer which is a text of its own is that text for the caller, any other one its envelope.
        let nothing = ByCode::default();
        assert_eq!(
            write_inside(&mut answer(), &form(None, &in_charge)),
            Inside::Text { text: "x".to_owned(), kind: "text/plain".to_owned() }
        );
        assert_eq!(write_inside(&mut answer(), &form(None, &nothing)), Inside::Envelope);
        assert_eq!(write_inside(&mut answer(), &form(Some("image/png"), &nothing)), Inside::Envelope);
        let Inside::Text { text: yaml, kind } = write_inside(&mut answer(), &form(Some("Text/YAML"), &nothing)) else {
            panic!("a text")
        };
        assert_eq!((yaml.as_str(), kind.as_str()), ("success: true\nstatusCode: 200\ndata: x\n", "text/yaml"));
    }

    #[test]
    fn kinds_of_content_are_told_apart_like_fastify_tells_them() {
        for kind in ["text/plain", "Text/Plain", "image/svg+xml", "application/json; charset=utf-8", " a/b "] {
            assert!(is_media_type(kind), "{kind}");
        }
        for kind in ["asdf", "", "a/", "/b", "a b/c", "a/b c", "undefined"] {
            assert!(!is_media_type(kind), "{kind}");
        }
        assert!(is_bytes("image/gif") && is_bytes("application/octet-stream"));
        assert!(!is_bytes("text/plain") && !is_bytes("Image/Gif"));
        assert_eq!(bytes_of("data:image/gif;base64,aGVsbG8="), b"hello");
        assert_eq!(bytes_of("aGVsbG8="), b"hello");
    }

    #[test]
    fn a_success_is_written_like_the_node_backend_writes_it() {
        let envelope = success(Slot::Value(bson!([{ "a": 1 }])), Slot::Absent, &[], &Document::new(), &[]);
        assert_eq!(text(&envelope), r#"{"success":true,"statusCode":200,"data":[{"a":1}]}"#);

        let envelope = success(Slot::Absent, Slot::Value(bson!(5)), &[], &doc! { "executionTime": "1ms" }, &[]);
        assert_eq!(
            text(&envelope),
            r#"{"success":true,"statusCode":200,"data":null,"totalCount":5,"meta":{"executionTime":"1ms"}}"#
        );
        let envelope = success(Slot::Value(Bson::Undefined), Slot::NULL, &[], &Document::new(), &[]);
        assert_eq!(text(&envelope), r#"{"success":true,"statusCode":200,"data":null}"#);
    }

    #[test]
    fn a_failure_writes_what_it_was_given_and_leaves_out_the_rest() {
        let errors =
            vec![doc! { "code": 400, "message": "Unable to convert '1' to objectId based on your schema type." }];
        let envelope = failure(errors.clone(), Failed::EMPTY);
        assert_eq!(
            text(&envelope),
            r#"{"success":false,"statusCode":400,"errors":[{"code":400,"message":"Unable to convert '1' to objectId based on your schema type."}]}"#
        );
        let mut envelope = failure(errors, Failed::EARLY);
        let answer = write(&mut envelope, false, None, None);
        assert_eq!(answer.status, 400);
        assert_eq!(
            String::from_utf8(answer.body).expect("utf-8"),
            r#"{"success":false,"statusCode":400,"data":null,"logs":null,"errors":[{"code":400,"message":"Unable to convert '1' to objectId based on your schema type."}],"warnings":null}"#
        );
    }

    #[test]
    fn errors_are_tidied() {
        let envelope = failure(
            vec![
                doc! {},
                doc! { "message": "", "code": 400 },
                doc! { "message": "m", "stack": "Error: m\n    at a\n    at b" },
                doc! { "message": "hello" },
            ],
            Failed::EMPTY,
        );
        assert_eq!(
            text(&envelope),
            r#"{"success":false,"statusCode":400,"errors":[{"message":"Unknown error found.","code":400},{"message":"m","stack":["Error: m","    at a","    at b"]},{"message":"hello"}]}"#
        );
    }

    #[test]
    fn the_answer_takes_its_status_from_the_envelope() {
        let mut envelope = success(Slot::NULL, Slot::Absent, &[], &doc! { "executionTimeMS": 3 }, &[]);
        let answer = write(&mut envelope, false, Some("r1"), None);
        assert_eq!(answer.status, 200);
        assert_eq!(String::from_utf8(answer.body).expect("utf-8"), r#"{"success":true,"statusCode":200,"data":null}"#);
        assert_eq!(answer.headers, vec![("x-am-data-source", "api".to_owned()), ("x-am-request-id", "r1".to_owned())]);

        let mut envelope = success(Slot::NULL, Slot::Absent, &[], &doc! { "executionTimeMS": 3 }, &[]);
        envelope.insert("statusCode", 201);
        let answer = write(&mut envelope, true, None, Some("c1"));
        assert_eq!(answer.status, 201);
        assert_eq!(
            String::from_utf8(answer.body).expect("utf-8"),
            r#"{"success":true,"statusCode":201,"data":null,"meta":{"executionTimeMS":3}}"#
        );
        assert_eq!(answer.headers[1], ("x-am-code-exec-id", "c1".to_owned()));

        // A status which is not 200 or 201 is not a success, whatever the envelope says.
        let mut envelope = success(Slot::NULL, Slot::Absent, &[], &Document::new(), &[]);
        envelope.insert("statusCode", 404);
        let answer = write(&mut envelope, false, None, None);
        assert_eq!(answer.status, 404);
        assert_eq!(String::from_utf8(answer.body).expect("utf-8"), r#"{"success":false,"statusCode":404,"data":null}"#);
    }

    #[test]
    fn an_exception_is_an_internal_error() {
        let envelope = thrown(Thrown::exception("connection closed"), Failed::EMPTY);
        assert_eq!(
            text(&envelope),
            r#"{"success":false,"statusCode":500,"data":null,"logs":null,"errors":[{"message":"connection closed","code":500}],"warnings":null}"#
        );
    }

    /// Rows written already go out as their JSON. Who needs them as values reads the dates and ids they are from what
    /// their runner wrote, when its values say what they are ; else from their JSON.
    #[test]
    fn rows_written_already_are_read_as_the_values_they_are() {
        let tagged =
            br#"[{"_id":{"$am":"o","v":"60ae24c8c37cd955cc144162"},"at":{"$am":"d","v":5},"gone":{"$am":"u"}}]"#;
        let json = br#"[{"_id":"60ae24c8c37cd955cc144162","at":"1970-01-01T00:00:00.005Z"}]"#;
        let id = bson::oid::ObjectId::parse_str("60ae24c8c37cd955cc144162").expect("an id");
        let of_runner = Rendered { json: json.to_vec(), rows: 1, tagged: Some(tagged.to_vec()) };
        assert_eq!(
            of_runner.values(),
            Some(bson!([{ "_id": id, "at": bson::DateTime::from_millis(5), "gone": Bson::Undefined }]))
        );
        let of_database = Rendered { json: json.to_vec(), rows: 1, tagged: None };
        assert_eq!(
            of_database.values(),
            Some(bson!([{ "_id": "60ae24c8c37cd955cc144162", "at": "1970-01-01T00:00:00.005Z" }]))
        );
        let envelope = success(Slot::NULL, Slot::Absent, &[], &Document::new(), &[]);
        assert_eq!(
            String::from_utf8(json_with_rows(&envelope, &of_runner.json)).ok().as_deref(),
            Some(
                r#"{"success":true,"statusCode":200,"data":[{"_id":"60ae24c8c37cd955cc144162","at":"1970-01-01T00:00:00.005Z"}]}"#
            )
        );
        assert_eq!(Rendered { json: b"[1,".to_vec(), rows: 1, tagged: None }.values(), None);
    }
}
