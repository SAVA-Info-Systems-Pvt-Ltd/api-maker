//! The APIs which answer with rows as they arrive : `GET .../stream` and `POST .../query-stream`.
//!
//! The rows come from the database a bunch at a time ([`crate::rows`]). A bunch gets the references its query
//! asks for and the shape its caller asked for, is written as JSON and goes out, while the next bunch is read.
//! The answer is `{ "data": [` rows `], "success": true, "statusCode": 200, "meta": ... }` (`meta` for the admin
//! panel only), or, for a caller who asks for the objects only (`x-am-send-only-objects-in-stream`), every row
//! followed by a splitter.
//!
//! What goes wrong before the first row went out is answered as the error it is, with its status. Once rows
//! are on their way the status is sent : an error then ends the list, and the answer says so after it.

use std::sync::Arc;

use am_value::js::value::{is_truthy, to_text};
use am_value::json::raw::Form;
use am_value::json::{write_bson, write_document};
use bson::{Bson, Document};
use bytes::Bytes;
use tokio::sync::{mpsc, oneshot};

use super::hooks::{self, Query};
use super::join::Joined;
use super::read::{self, aqp_context, collection_of, find_of, query_body, sort_of, sql_selection};
use super::{Api, Failure, Handled, columns, deep, set_execution_time, shape, sql};
use crate::app::App;
use crate::aqp;
use crate::consts::{AccessType, header, status};
use crate::error::{Exception, Outcome, ResponseError, Thrown};
use crate::request::{AmData, ApiRequest};
use crate::response::{self, Answer, Envelope, Failed, Slot};
use crate::rows::{Arriving, BUNCH, Bunches, Counted as _, Written};
use crate::validation;

/// What is written of an answer goes out in pieces of about this many bytes (`writePieceChars`) : a piece per
/// row would cost a frame of the transfer encoding, and a write to the socket, for every row.
const PIECE: usize = 64 * 1024;
/// What an answer of rows starts with.
const START: &[u8] = b"{ \"data\": [";
/// What follows every row of an answer of objects only (`jsonSplitterInStream`).
const SPLITTER: &str = "€•‣₹γ";
/// The kind of content of an answer of objects only.
const TEXT: &str = "text/plain";
/// The kind of content of every other answer of rows as they arrive : JSON, without a character set.
const JSON: &str = "application/json";

/// An answer whose body is sent while it is made.
#[derive(Debug)]
pub struct Streamed {
    /// The HTTP status.
    pub status: u16,
    /// Headers of the answer, besides the ones every answer has.
    pub headers: Vec<(&'static str, String)>,
    /// The start of the body : what was made of it already.
    pub first: Bytes,
    /// The rest of the body, piece by piece.
    pub rest: mpsc::Receiver<Bytes>,
}

/// What an API of rows as they arrive has once its query is ready.
#[derive(Debug)]
pub(super) enum Opened {
    /// The query can match no row : the answer is an empty list, written like the answer of any other API.
    Nothing(Envelope),
    /// The rows are on their way.
    Rows(Box<Flow>),
}

/// The rows of a query on their way, and what making the answer of them needs.
#[derive(Debug)]
pub struct Flow {
    rows: Read,
    /// The query : it names the references to fill.
    query: Document,
    /// The number of rows the query matches, when it asked for it.
    total: Slot,
    /// The rows the references of the bunches read so far.
    remembered: deep::Remembered,
}

/// How the rows of a query arrive.
#[derive(Debug)]
enum Read {
    /// As values : what goes out is made of them.
    Values(Bunches),
    /// Written as JSON already, in a form : as JSON for an answer nothing changes the rows of ([`goes_as_read`]), or
    /// in the form of the runner of code which takes them so ([`written_for_code`]).
    Written(Bunches<Written>, Form),
}

/// A bunch of rows, as they arrive ([`Read`]).
#[derive(Debug)]
enum Bunch {
    Values(Vec<Bson>),
    Written(Written),
}

impl Bunch {
    fn count(&self) -> usize {
        match self {
            Self::Values(rows) => rows.len(),
            Self::Written(rows) => rows.count(),
        }
    }
}

impl Read {
    /// The next bunch : [`BUNCH`] rows, fewer at the end, none after it.
    async fn next(&mut self) -> Outcome<Bunch> {
        match self {
            Self::Values(rows) => rows.next().await.map(Bunch::Values),
            Self::Written(rows, _) => rows.next().await.map(Bunch::Written),
        }
    }

    /// The form the rows are written in : `None` for values.
    fn form(&self) -> Option<Form> {
        match self {
            Self::Values(_) => None,
            Self::Written(_, form) => Some(*form),
        }
    }
}

/// A request whose rows are on their way.
#[derive(Debug)]
pub struct Started {
    /// The request.
    pub request: ApiRequest,
    /// What is known about it.
    pub am: Box<AmData>,
    /// Its rows.
    pub flow: Box<Flow>,
}

/// `GET .../stream` : the rows the query string asks for.
///
/// # Errors
///
/// What the Node.js backend throws for the same request, before it reads the rows.
pub(super) async fn get_all(app: &Arc<App>, request: &mut ApiRequest, am: &mut AmData) -> Api<Opened> {
    let mut sent = request.query.as_document().cloned().unwrap_or_default();
    let read = aqp::read(&mut sent, &[], aqp_context(am));
    request.query = Bson::Document(sent);
    let mut query = read?;
    if !query.get("find").is_some_and(is_truthy) {
        query.insert("find", Document::new());
    }
    request.headers.insert(header::REQUEST_ID, am.common.request_id.clone());
    // What a hook returns is the answer, as one piece : the rows are not read.
    if let Some(answer) = hooks::before(app, request, &mut am.common, Query::Read(&mut query)).await? {
        return read::finish(app, request, am, answer, Slot::Absent).map(Opened::Nothing);
    }
    validation::validate("CrudGenAqp", &Bson::Document(query.clone()), true).map_err(Thrown::validation)?;
    open(app, request, am, query, false).await
}

/// `POST .../query-stream` : the rows the query of the body asks for. Without a limit it gives every row.
///
/// # Errors
///
/// What the Node.js backend throws for the same request, before it reads the rows.
pub(super) async fn query(app: &Arc<App>, request: &mut ApiRequest, am: &mut AmData) -> Api<Opened> {
    let mut body = query_body(request, am, read::Asks::Rows)?;
    if !body.get("find").is_some_and(is_truthy) {
        body.insert("find", Document::new());
    }
    request.headers.insert(header::REQUEST_ID, am.common.request_id.clone());
    if let Some(answer) = hooks::before_on_body(app, request, &mut am.common, &mut body).await? {
        return read::finish(app, request, am, answer, Slot::Absent).map(Opened::Nothing);
    }
    validation::validate("CrudGenQuery", &Bson::Document(body.clone()), true).map_err(Thrown::validation)?;
    open(app, request, am, body, true).await
}

/// Makes the query ready and sends it.
async fn open(
    app: &Arc<App>,
    request: &ApiRequest,
    am: &mut AmData,
    mut query: Document,
    from_body: bool,
) -> Api<Opened> {
    // A query which can match nothing is answered before its values are looked at.
    if read::join_find(app, request, am, &mut query).await? == Joined::MatchesNothing {
        return nothing(app, request, am, Slot::Absent).map(Opened::Nothing);
    }
    read::convert_find(am, &mut query)?;
    if am.is_documents() {
        return open_documents(app, request, am, query, from_body).await;
    }
    let total = read::total_of(app, am, &query).await?;
    let sort = sort_of(query.get("sort"));
    query.insert("sort", sort);

    // The rows were counted : errors from here on are answered with the count.
    let counted = |thrown: Thrown| {
        Box::new(Failure { thrown, data: Slot::Absent, warnings: Slot::Absent, total_count: total.clone() })
    };
    if !sql::prepare(am, &mut query).map_err(counted)? {
        return nothing(app, request, am, total).map(Opened::Nothing);
    }
    let select = sql_selection(app, am, &mut query, from_body).await.map_err(counted)?;
    let for_code = written_for_code(request, am, &query);
    let form = if goes_as_read(request, am, &query) { Some(Form::Json) } else { for_code };
    let rows = match (sql::stream_rows(app, am, &mut query, select, from_body, form).await.map_err(counted)?, for_code)
    {
        (Arriving::Written(rows, form), _) => Read::Written(rows, form),
        // Code which takes its rows written gets each bunch written while it looks at the one before.
        (Arriving::Values(rows), Some(form)) => Read::Written(crate::rows::written(rows, form), form),
        (Arriving::Values(rows), None) => Read::Values(rows),
    };
    Ok(Opened::Rows(Box::new(Flow { rows, query, total, remembered: deep::Remembered::default() })))
}

/// [`open`] for a collection of documents. The rows are counted, when the query asks for it, while the first of
/// them are read : a count which fails is the answer all the same, before any row went out.
async fn open_documents(
    app: &Arc<App>,
    request: &ApiRequest,
    am: &mut AmData,
    mut query: Document,
    from_body: bool,
) -> Api<Opened> {
    let to_count = query.get("getTotalCount").is_some_and(is_truthy).then(|| match query.get("find") {
        Some(Bson::Document(find)) => find.clone(),
        _ => Document::new(),
    });
    let sort = sort_of(query.get("sort"));
    query.insert("sort", sort);
    // Written as JSON straight from the bytes the database sends : for a caller, or in the form of the runner of code
    // which takes them so. Else as values.
    let written =
        if goes_as_read(request, am, &query) { Some(Form::Json) } else { written_for_code(request, am, &query) };

    let am: &AmData = am;
    let opening = async {
        let collection = collection_of(app, am).await?;
        // The rows of a query string are as many as a query gives at most. A query of a body gives all it
        // matches, unless it sets a limit itself.
        let max_rows = (!from_body).then_some(crate::consts::MAX_ROWS_RETURN);
        let find = find_of(app, am, &collection, &mut query, max_rows).await?;
        Ok(match written {
            Some(form) => Read::Written(find.written_rows_as(form), form),
            None => Read::Values(find.rows()),
        })
    };
    let counting = async {
        let Some(find) = to_count else { return Ok(Slot::Absent) };
        let collection = collection_of(app, am).await?;
        read::count_rows(&collection, find).await.map(Slot::Value)
    };
    let (rows, total): (Outcome<Read>, Outcome<Slot>) = tokio::join!(opening, counting);
    // A count which fails is the answer : the reader of the rows stops once they are dropped.
    let total = total?;
    let rows = rows.map_err(|thrown| {
        Box::new(Failure { thrown, data: Slot::Absent, warnings: Slot::Absent, total_count: total.clone() })
    })?;
    Ok(Opened::Rows(Box::new(Flow { rows, query, total, remembered: deep::Remembered::default() })))
}

/// Whether the rows of a request go out as the database gives them, written as JSON straight from what it sends : to
/// the caller of the request, with no reference to fill, no column the groups of the API user keep from it, in their
/// shape and in their case.
fn goes_as_read(request: &ApiRequest, am: &AmData, query: &Document) -> bool {
    let columns_kept = am.common.api_access_type != AccessType::Public
        && am.schema.is_some()
        && columns::are_set(am.common.api_user.as_ref());
    am.to_caller && !columns_kept && unchanged_on_the_way(request, query)
}

/// The form the rows of a request go to code in, written as JSON once : the form of the runner of the code, when it
/// takes its rows written so ([`Rows::form`]) and nothing changes them on their way. Code reads every column of its
/// account : what the groups of an API user keep from it does not concern it.
fn written_for_code(request: &ApiRequest, am: &AmData, query: &Document) -> Option<Form> {
    am.common.internals.code_rows.filter(|_| !am.to_caller && unchanged_on_the_way(request, query))
}

/// Whether the rows of a request go as the database gives them ([`deliver`] and [`produce`] change nothing of them) :
/// no reference to fill, nested objects which stay objects, names in their own case.
fn unchanged_on_the_way(request: &ApiRequest, query: &Document) -> bool {
    !deep::is_asked(query.get("deep"))
        && !shape::flattens(request.header(header::RESPONSE_OBJECT_TYPE))
        && request.header(header::RESPONSE_CASE).and_then(shape::Case::parse).is_none()
}

/// The answer of a query which can match no row (`returnResponseForStreamApis`).
fn nothing(app: &App, request: &ApiRequest, am: &mut AmData, total: Slot) -> Api<Envelope> {
    read::finish(app, request, am, Bson::Array(Vec::new()), total)
}

/// Answers a request whose rows are on their way. The rows are read, and the answer is made, by a task of
/// its own : it goes on while the answer is sent, and ends what it holds of the database whatever becomes of
/// the caller.
pub(super) async fn answer(app: &Arc<App>, started: Started) -> Handled {
    let Started { request, am, flow } = started;
    let (head, begun) = oneshot::channel();
    let (pieces, rest) = mpsc::channel(1);
    let writer = Writer {
        only_objects: request.header(header::SEND_ONLY_OBJECTS) == Some("true"),
        request_id: am.common.request_id.clone(),
        written: 0,
        piece: Vec::new(),
        head: Some(head),
        rest: Some(rest),
        pieces,
        // The hooks which come before the API ran already : what they left is what the answer ends with.
        warnings: am
            .common
            .code
            .res
            .get("warnings")
            .filter(|warnings| !matches!(warnings, Bson::Undefined))
            .cloned()
            .into(),
    };
    tokio::spawn(produce(Arc::clone(app), request, am, *flow, writer));
    match begun.await {
        Ok(Head::Whole(answer)) => Handled::Answer(answer),
        Ok(Head::Flowing(streamed)) => Handled::Stream(streamed),
        Ok(Head::NotDone(what)) => Handled::NotDone(what),
        // The task ended without a word : it was stopped, or it panicked.
        Err(_) => {
            let mut envelope =
                response::thrown(Thrown::exception("The rows could not be read to their end."), Failed::EARLY);
            Handled::Answer(response::write(&mut envelope, false, None, None))
        }
    }
}

/// How an answer begins.
#[derive(Debug)]
enum Head {
    /// It is complete : an error before the first row went out, or rows which were all there at once.
    Whole(Answer),
    /// Its start, with the rest to come.
    Flowing(Streamed),
    /// Nothing of it was made : the request needs what is not done here.
    NotDone(&'static str),
}

/// The caller is gone : nobody reads the answer any more.
#[derive(Debug, PartialEq, Eq)]
struct Gone;

/// Reads the rows a bunch at a time and makes the answer of them (`writeStreamData`).
async fn produce(app: Arc<App>, request: ApiRequest, mut am: Box<AmData>, mut flow: Flow, mut writer: Writer) {
    // What the API had produced when it failed (`sandboxRes.output`) : the bunch it was working on.
    let mut output = Slot::Absent;
    let mut thrown: Option<Thrown> = None;
    let mut gone = false;
    loop {
        let bunch = tokio::select! {
            bunch = flow.rows.next() => bunch,
            // A caller who goes away stops the query at once : nobody waits for its rows.
            () = writer.left() => {
                gone = true;
                break;
            }
        };
        let bunch = match bunch {
            Ok(bunch) => bunch,
            Err(error) => {
                thrown = Some(error);
                break;
            }
        };
        let count = bunch.count();
        if count == 0 {
            break;
        }
        let last = count < BUNCH;
        let sent = match bunch {
            // Rows written as JSON already go out as they are.
            Bunch::Written(written) => writer.written(&written).await,
            Bunch::Values(bunch) => {
                let mut rows = Bson::Array(bunch);
                // What the groups of the API user do not let it read is taken out of every bunch.
                if let Err(error) = super::columns::check(&am, super::columns::Sending::User, &mut rows) {
                    output = Slot::Value(rows);
                    thrown = Some(error);
                    break;
                }
                if let Err(error) =
                    references(&app, &request, &mut am, &mut flow.query, &mut flow.remembered, &mut rows).await
                {
                    output = Slot::Value(rows);
                    thrown = Some(error);
                    break;
                }
                let rows = shaped(&request, rows);
                match rows.as_array() {
                    Some(rows) => writer.rows(rows).await,
                    None => Ok(()),
                }
            }
        };
        // The last bunch goes out with the end of the answer.
        let sent = if last || sent.is_err() { sent } else { writer.send().await };
        if sent.is_err() {
            gone = true;
            break;
        }
        if last {
            break;
        }
    }
    // The reader of the rows stops, and gives its connection back, when nobody takes its rows any more.
    drop(flow.rows);
    // The call is over (`streamFinishedPostWork`) : before the end of the answer, so that the caller can not
    // send its next request while this one still counts as running.
    super::leave_cycle(&app, &am);
    app.release(&request);
    if gone {
        return;
    }
    match thrown {
        None => {
            writer.succeed(&mut am, &flow.total).await;
        }
        Some(Thrown::NotDone(what)) if !writer.has_begun() => writer.not_done(what),
        Some(thrown) => {
            let errors = errors_of(&am, thrown);
            writer.fail(errors, output, &flow.total).await;
        }
    }
}

/// What takes the rows of a request as they arrive, for code which asked for them one by one
/// (`callbackObjectSinkForStream`).
pub trait Rows: Send + Sync {
    /// Takes the next rows. Gives back once they were looked at : the rows after them are read then.
    ///
    /// # Errors
    ///
    /// What looking at a row threw : no more rows are read.
    fn take<'a>(&'a self, rows: Vec<Bson>) -> futures_util::future::BoxFuture<'a, Outcome<()>>;

    /// The form of JSON this takes rows written in ([`Rows::take_written`]) : they are written once, straight from what
    /// the database sends when it can, and no value is made of them on the way. `None` : this takes values only.
    fn form(&self) -> Option<Form> {
        None
    }

    /// [`Rows::take`] for rows written as JSON already, in [`Rows::form`]. Unless this says otherwise, they are read
    /// back into the values they stand for.
    ///
    /// # Errors
    ///
    /// See [`Rows::take`].
    fn take_written<'a>(&'a self, rows: Written) -> futures_util::future::BoxFuture<'a, Outcome<()>> {
        let values = values_of(&rows, self.form());
        self.take(values)
    }
}

/// Rows written as JSON in a form, read back into the values they stand for.
fn values_of(rows: &Written, form: Option<Form>) -> Vec<Bson> {
    rows.rows()
        .filter_map(|row| am_value::json::parse(&String::from_utf8_lossy(row)).ok())
        .map(|row| if form == Some(Form::Tagged) { am_sandbox::value::read(row) } else { row })
        .collect()
}

/// Hands the rows of a request to what takes them, a bunch at a time (`writeStreamData` for a call of code) :
/// the next bunch is read once the one before was taken.
///
/// # Errors
///
/// What kept the rows from being read, in the errors an answer of rows would name, and what `rows` gave back.
pub(super) async fn deliver(app: &Arc<App>, started: Started, rows: &dyn Rows) -> Outcome<()> {
    let Started { request, mut am, flow } = started;
    let mut flow = *flow;
    // Rows written already in the form of what takes them go to it as they are : nothing changes them on their way
    // ([`written_for_code`]), and the next bunch is written while this one is looked at.
    let as_written = flow.rows.form().is_some_and(|form| rows.form() == Some(form));
    let mut thrown: Option<Thrown> = None;
    loop {
        let bunch = match flow.rows.next().await {
            Ok(Bunch::Written(written)) if as_written => {
                let count = written.count();
                if count == 0 {
                    break;
                }
                if let Err(error) = rows.take_written(written).await {
                    thrown = Some(error);
                    break;
                }
                if count < BUNCH {
                    break;
                }
                continue;
            }
            Ok(Bunch::Values(bunch)) => bunch,
            // Rows written in another form than the one of what takes them are read back into values.
            Ok(Bunch::Written(written)) => values_of(&written, flow.rows.form()),
            Err(error) => {
                thrown = Some(error);
                break;
            }
        };
        if bunch.is_empty() {
            break;
        }
        let last = bunch.len() < BUNCH;
        let mut bunch = Bson::Array(bunch);
        if let Err(error) = references(app, &request, &mut am, &mut flow.query, &mut flow.remembered, &mut bunch).await
        {
            thrown = Some(error);
            break;
        }
        if let Bson::Array(bunch) = shaped(&request, bunch)
            && let Err(error) = rows.take(bunch).await
        {
            thrown = Some(error);
            break;
        }
        if last {
            break;
        }
    }
    // The reader of the rows stops, and gives its connection back, when nobody takes its rows any more.
    drop(flow.rows);
    super::leave_cycle(app, &am);
    app.release(&request);
    match thrown {
        None => Ok(()),
        Some(thrown) => Err(Thrown::Errors(errors_of(&am, thrown))),
    }
}

/// Fills the references the `deep` of a query asks for in the rows of a bunch. What the bunches before read is not
/// asked for again ([`deep::Remembered`]).
async fn references(
    app: &Arc<App>,
    request: &ApiRequest,
    am: &mut AmData,
    query: &mut Document,
    remembered: &mut deep::Remembered,
    rows: &mut Bson,
) -> Outcome<()> {
    if !deep::is_asked(query.get("deep")) {
        return Ok(());
    }
    let Some(asked) = query.get_mut("deep") else { return Ok(()) };
    let mut errors = std::mem::take(&mut am.deep_errors);
    // The rows of a bunch go out as JSON : nothing is noted of the places filled.
    let mut fills = super::fills::Fills::default();
    let filled =
        deep::populate_remembering(app, am, &request.headers, asked, rows, &mut errors, &mut fills, Some(remembered))
            .await;
    am.deep_errors = errors;
    filled?;
    if am.deep_errors.is_empty() { Ok(()) } else { Err(Thrown::Errors(am.deep_errors.clone())) }
}

/// Rows in the shape the headers of a request ask for : nested objects as columns, names in another case.
fn shaped(request: &ApiRequest, rows: Bson) -> Bson {
    let mut rows = shape::flat(rows, request.header(header::RESPONSE_OBJECT_TYPE));
    if let Some(case) = request.header(header::RESPONSE_CASE).and_then(shape::Case::parse) {
        shape::change_case(&mut rows, case);
    }
    rows
}

/// The errors an answer of rows names for what was thrown while the rows were read
/// (`StreamUtils.getErrorResponse`) : errors for the client as they are, an exception in the words of the kind
/// of database of the request.
fn errors_of(am: &AmData, thrown: Thrown) -> Vec<ResponseError> {
    let envelope = match thrown {
        Thrown::Errors(errors) => response::failure(errors, Failed::EMPTY),
        Thrown::Exception(exception) => match am.engine.error_of(am, &exception) {
            // The words of the kind of database of the request.
            Some(error) => response::failure(vec![error], Failed::EMPTY),
            None => response::failure(vec![mongo_error(&exception)], Failed::EMPTY),
        },
        // Rows went out already : the request can not be given back untouched any more.
        Thrown::NotDone(what) => {
            tracing::error!(api = %am.common.api.unique_id, what, "an answer which began needs what is not done here");
            let message = format!("The rows could not all be read : this server does not do {what} yet.");
            response::failure(vec![mongo_error(&Exception::new(message))], Failed::EMPTY)
        }
    };
    envelope
        .get_array("errors")
        .map(|errors| errors.iter().filter_map(|error| error.as_document().cloned()).collect())
        .unwrap_or_default()
}

/// The error an exception of the driver of MongoDB is answered with (`getErrorObjectMongo`). The driver throws
/// it while the rows are read : it comes as it was thrown, with what the server said.
fn mongo_error(exception: &Exception) -> ResponseError {
    let code = super::write::mongo_code(exception);
    let stack = exception.stack.clone().unwrap_or_else(|| {
        let name = if code.is_some() { "MongoServerError" } else { "Error" };
        format!("{name}: {}", exception.message)
    });
    let mut error = ResponseError::new();
    error.insert("message", super::write::mongo_words(code, exception));
    error.insert("systemMessage", exception.errmsg().cloned().unwrap_or(Bson::Undefined));
    error.insert("stack", stack);
    error.insert("code", status::INTERNAL_SERVER_ERROR);
    error.insert("field", Bson::Undefined);
    error
}

/// Writes an answer of rows, and sends what is written piece by piece.
#[derive(Debug)]
struct Writer {
    /// The caller asked for the objects only.
    only_objects: bool,
    /// The id of the request.
    request_id: String,
    /// The rows written so far.
    written: usize,
    /// What is written and did not go out yet.
    piece: Vec<u8>,
    /// Where the start of the answer goes : there until the answer began.
    head: Option<oneshot::Sender<Head>>,
    /// The other end of `pieces` : it goes with the start of an answer which is not complete.
    rest: Option<mpsc::Receiver<Bytes>>,
    /// Where the rest of the answer goes.
    pieces: mpsc::Sender<Bytes>,
    /// The warnings the code of the account left (`g.res.warnings`), which go out after the rows.
    warnings: Slot,
}

impl Writer {
    /// Whether something of the answer went out (`isFirstChunkWritten`).
    fn has_begun(&self) -> bool {
        self.head.is_none()
    }

    /// Ends when the caller is gone.
    async fn left(&mut self) {
        match self.head.as_mut() {
            Some(head) => head.closed().await,
            None => self.pieces.closed().await,
        }
    }

    /// The headers of an answer of rows (`setRawHeaders`, and what `writeStreamData` adds).
    fn headers(&self) -> Vec<(&'static str, String)> {
        let kind = if self.only_objects { TEXT } else { JSON };
        let mut headers = vec![
            (header::CONTENT_TYPE, kind.to_owned()),
            ("access-control-allow-headers", "*".to_owned()),
            ("access-control-allow-methods", "GET, POST, OPTIONS, PUT, PATCH, DELETE".to_owned()),
        ];
        if !self.request_id.is_empty() {
            headers.push((header::REQUEST_ID, self.request_id.clone()));
        }
        headers.push((header::DATA_SOURCE, "api".to_owned()));
        headers
    }

    /// Writes the rows of a bunch, and sends every piece which is complete.
    async fn rows(&mut self, rows: &[Bson]) -> Result<(), Gone> {
        for row in rows {
            if self.only_objects {
                // Only objects are sent : there is nothing else among the rows of a database.
                if !matches!(row, Bson::Document(_) | Bson::Array(_) | Bson::Null) {
                    continue;
                }
                write_bson(&mut self.piece, row);
                self.piece.extend_from_slice(SPLITTER.as_bytes());
            } else {
                self.piece.extend_from_slice(if self.written == 0 { START } else { b"," });
                write_bson(&mut self.piece, row);
            }
            self.written += 1;
            if self.piece.len() >= PIECE {
                self.send().await?;
            }
        }
        Ok(())
    }

    /// [`Writer::rows`] for rows written as JSON already. Every row of a collection is an object : none is left out.
    async fn written(&mut self, rows: &Written) -> Result<(), Gone> {
        for row in rows.rows() {
            if self.only_objects {
                self.piece.extend_from_slice(row);
                self.piece.extend_from_slice(SPLITTER.as_bytes());
            } else {
                self.piece.extend_from_slice(if self.written == 0 { START } else { b"," });
                self.piece.extend_from_slice(row);
            }
            self.written += 1;
            if self.piece.len() >= PIECE {
                self.send().await?;
            }
        }
        Ok(())
    }

    /// Sends what is written : as the start of the answer when nothing went out yet.
    async fn send(&mut self) -> Result<(), Gone> {
        if self.piece.is_empty() {
            return Ok(());
        }
        let piece = Bytes::from(std::mem::take(&mut self.piece));
        match (self.head.take(), self.rest.take()) {
            (Some(head), Some(rest)) => {
                let start = Streamed { status: 200, headers: self.headers(), first: piece, rest };
                head.send(Head::Flowing(start)).map_err(|_| Gone)
            }
            _ => self.pieces.send(piece).await.map_err(|_| Gone),
        }
    }

    /// Ends the answer with what is written and `tail`. `status` is the one of an answer nothing went out of.
    async fn end(mut self, status: u16, tail: &[u8]) {
        self.piece.extend_from_slice(tail);
        match self.head.take() {
            Some(head) => {
                let answer = Answer {
                    status,
                    headers: self.headers(),
                    more: Vec::new(),
                    body: std::mem::take(&mut self.piece),
                    kept_as: None,
                };
                let _ = head.send(Head::Whole(answer));
            }
            None if self.piece.is_empty() => {}
            None => {
                let _ = self.pieces.send(Bytes::from(std::mem::take(&mut self.piece))).await;
            }
        }
    }

    /// Gives the request back : nothing of it was answered.
    fn not_done(mut self, what: &'static str) {
        if let Some(head) = self.head.take() {
            let _ = head.send(Head::NotDone(what));
        }
    }

    /// Ends an answer whose rows were all read (`endResponse` without an error). The meta data only goes to a caller
    /// who asked for it, as [`response::settle`] keeps it for every other answer : the admin panel
    /// ([`ApiRequest::meta_for_the_panel_only`]). Any other caller is not told the groups which let it in.
    async fn succeed(mut self, am: &mut AmData, total: &Slot) {
        let with_meta = am.common.is_having_meta_header;
        // A caller who asks for the meta data is told what ran the code of the request.
        if with_meta {
            let ran_by = am.common.code.res.get("runBy").cloned().unwrap_or(Bson::Undefined);
            am.common.meta.insert("runBy", ran_by);
        }
        let arrived = am.common.request_time;
        set_execution_time(&mut am.common.meta, arrived);
        if self.only_objects {
            return self.end(200, b"").await;
        }
        if self.written == 0 {
            self.piece.extend_from_slice(START);
        }
        let tail = success_tail(with_meta.then_some(&am.common.meta), &self.warnings, total);
        self.end(200, &tail).await;
    }

    /// Ends an answer with the errors of what was thrown (`endResponse` with an error). `output` is what the
    /// API had produced by then.
    async fn fail(mut self, errors: Vec<ResponseError>, output: Slot, total: &Slot) {
        let listed: Vec<Bson> = errors.iter().cloned().map(Bson::Document).collect();
        if self.only_objects {
            // The errors are an object of their own, whether rows went out before or not.
            let mut tail = Vec::with_capacity(256);
            write_bson(&mut tail, &Bson::Array(listed));
            return self.end(200, &tail).await;
        }
        if self.has_begun() {
            // The status went out with the first rows : the answer says after its rows that it failed.
            let mut tail = Vec::with_capacity(256);
            tail.extend_from_slice(b"], \"success\": false, \"statusCode\": 500, \"errors\": ");
            write_bson(&mut tail, &Bson::Array(listed));
            write_warnings(&mut tail, &self.warnings);
            write_total(&mut tail, total);
            tail.push(b'}');
            return self.end(200, &tail).await;
        }
        // Nothing went out : the answer of an API which failed, with what it had produced by then.
        let warnings = std::mem::replace(&mut self.warnings, Slot::Absent);
        let with = Failed { data: output, logs: Slot::NULL, warnings, total_count: total.clone() };
        let envelope = response::failure(errors, with);
        let code = envelope.get_i32("statusCode").unwrap_or(status::INTERNAL_SERVER_ERROR);
        let mut body = Vec::with_capacity(256);
        write_document(&mut body, &envelope);
        self.piece.clear();
        self.end(u16::try_from(code).unwrap_or(500), &body).await;
    }
}

/// What an answer whose rows were all read ends with : the end of the list of rows, and what follows it. `meta` is
/// the meta data of a caller who asked for it : `None` leaves it out of the answer.
fn success_tail(meta: Option<&Document>, warnings: &Slot, total: &Slot) -> Vec<u8> {
    let mut tail = Vec::with_capacity(256);
    tail.extend_from_slice(b"], \"success\": true, \"statusCode\": 200");
    match meta {
        None => {}
        Some(meta) if meta.is_empty() => tail.extend_from_slice(b", \"meta\": null"),
        Some(meta) => {
            tail.extend_from_slice(b", \"meta\": ");
            write_document(&mut tail, meta);
        }
    }
    write_warnings(&mut tail, warnings);
    write_total(&mut tail, total);
    tail.push(b'}');
    tail
}

/// `, "warnings": [...]` for a request whose code left warnings. An empty list is left out.
fn write_warnings(out: &mut Vec<u8>, warnings: &Slot) {
    if let Slot::Value(Bson::Array(list)) = warnings
        && !list.is_empty()
    {
        out.extend_from_slice(b", \"warnings\": ");
        write_bson(out, &Bson::Array(list.clone()));
    }
}

/// `, "totalCount": 5` for a query which asked for the number of rows it matches. A count of none is left out.
fn write_total(out: &mut Vec<u8>, total: &Slot) {
    if let Slot::Value(count) = total
        && is_truthy(count)
    {
        out.extend_from_slice(b", \"totalCount\": ");
        out.extend_from_slice(to_text(count).as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use bson::{bson, doc};

    use super::*;

    /// A writer, and the two ends its answer comes out of.
    fn writer(only_objects: bool) -> (Writer, oneshot::Receiver<Head>) {
        let (head, begun) = oneshot::channel();
        let (pieces, rest) = mpsc::channel(1);
        let writer = Writer {
            only_objects,
            request_id: "r1".to_owned(),
            written: 0,
            piece: Vec::new(),
            head: Some(head),
            rest: Some(rest),
            pieces,
            warnings: Slot::Absent,
        };
        (writer, begun)
    }

    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).into_owned()
    }

    /// The whole answer : its status, its kind of content and its body.
    async fn whole(begun: oneshot::Receiver<Head>) -> (u16, String, String) {
        let kind = |headers: &[(&'static str, String)]| {
            headers.iter().find(|(name, _)| *name == "content-type").map(|(_, kind)| kind.clone()).unwrap_or_default()
        };
        match begun.await.expect("the answer begins") {
            Head::Whole(answer) => (answer.status, kind(&answer.headers), text(&answer.body)),
            Head::Flowing(mut streamed) => {
                let mut body = streamed.first.to_vec();
                while let Some(piece) = streamed.rest.recv().await {
                    body.extend_from_slice(&piece);
                }
                (streamed.status, kind(&streamed.headers), text(&body))
            }
            Head::NotDone(what) => (0, String::new(), what.to_owned()),
        }
    }

    #[tokio::test]
    async fn rows_which_are_all_there_at_once_are_one_answer() {
        let (mut writer, begun) = writer(false);
        writer.rows(&[bson!({ "a": 1 }), bson!({ "a": 2 })]).await.expect("written");
        assert!(!writer.has_begun());
        let mut tail = b"], \"success\": true, \"statusCode\": 200, \"meta\": ".to_vec();
        write_document(&mut tail, &doc! { "executionTime": "1ms", "executionTimeMS": 1 });
        write_total(&mut tail, &Slot::Value(bson!(2)));
        tail.push(b'}');
        writer.end(200, &tail).await;
        assert_eq!(
            whole(begun).await,
            (
                200,
                "application/json".to_owned(),
                r#"{ "data": [{"a":1},{"a":2}], "success": true, "statusCode": 200, "meta": {"executionTime":"1ms","executionTimeMS":1}, "totalCount": 2}"#
                    .to_owned()
            )
        );
    }

    #[tokio::test]
    async fn rows_of_several_bunches_go_out_piece_by_piece() {
        let (mut writer, begun) = writer(false);
        let reading = tokio::spawn(whole(begun));
        writer.rows(&[bson!({ "a": 1 })]).await.expect("written");
        writer.send().await.expect("sent");
        assert!(writer.has_begun());
        writer.rows(&[bson!({ "a": 2 })]).await.expect("written");
        writer.send().await.expect("sent");
        // An error after rows went out ends the list, and the answer says that it failed.
        writer.fail(vec![doc! { "message": "lost", "code": 500 }], Slot::Absent, &Slot::Value(bson!(7))).await;
        assert_eq!(
            reading.await.expect("read"),
            (
                200,
                "application/json".to_owned(),
                r#"{ "data": [{"a":1},{"a":2}], "success": false, "statusCode": 500, "errors": [{"message":"lost","code":500}], "totalCount": 7}"#
                    .to_owned()
            )
        );
    }

    #[tokio::test]
    async fn the_warnings_of_the_code_go_out_after_the_rows() {
        let warnings = || Slot::Value(bson!([{ "code": 401, "message": "This is warning!" }]));
        // After the rows which were read, whether the answer worked ...
        let (mut worked, begun) = writer(false);
        worked.warnings = warnings();
        worked.rows(&[bson!({ "a": 1 })]).await.expect("written");
        // Meta data asked for, and empty : `null`, as the Node.js backend writes it.
        let tail = success_tail(Some(&Document::new()), &worked.warnings, &Slot::Value(bson!(3)));
        worked.end(200, &tail).await;
        assert_eq!(
            whole(begun).await.2,
            r#"{ "data": [{"a":1}], "success": true, "statusCode": 200, "meta": null, "warnings": [{"code":401,"message":"This is warning!"}], "totalCount": 3}"#
        );

        // ... or failed after its first rows went out.
        let (mut failed, begun) = writer(false);
        failed.warnings = warnings();
        let reading = tokio::spawn(whole(begun));
        failed.rows(&[bson!({ "a": 1 })]).await.expect("written");
        failed.send().await.expect("sent");
        failed.fail(vec![doc! { "message": "lost", "code": 500 }], Slot::Absent, &Slot::Absent).await;
        assert_eq!(
            reading.await.expect("read").2,
            r#"{ "data": [{"a":1}], "success": false, "statusCode": 500, "errors": [{"message":"lost","code":500}], "warnings": [{"code":401,"message":"This is warning!"}]}"#
        );

        // An answer which failed before its first row names them like every answer which failed does, also
        // when there is none. A list without warnings is not written after rows.
        let (mut early, begun) = writer(false);
        early.warnings = Slot::Value(bson!([]));
        early.fail(vec![doc! { "code": 400, "message": "wrong" }], Slot::Absent, &Slot::Absent).await;
        assert_eq!(
            whole(begun).await.2,
            r#"{"success":false,"statusCode":400,"logs":null,"errors":[{"code":400,"message":"wrong"}],"warnings":[]}"#
        );
        let mut tail = Vec::new();
        write_warnings(&mut tail, &Slot::Value(bson!([])));
        write_warnings(&mut tail, &Slot::Absent);
        assert!(tail.is_empty());
    }

    #[tokio::test]
    async fn an_error_before_the_first_row_is_the_answer_with_its_status() {
        let (writer, begun) = writer(false);
        let errors = vec![doc! { "code": 400, "message": "wrong" }];
        writer.fail(errors, Slot::Value(bson!([{ "a": 1 }])), &Slot::Value(bson!(0))).await;
        assert_eq!(
            whole(begun).await,
            (
                400,
                "application/json".to_owned(),
                r#"{"success":false,"statusCode":400,"data":[{"a":1}],"logs":null,"errors":[{"code":400,"message":"wrong"}],"totalCount":0}"#
                    .to_owned()
            )
        );
    }

    #[tokio::test]
    async fn objects_only_are_rows_with_a_splitter_and_errors_as_they_are() {
        let (mut first, begun) = writer(true);
        first.rows(&[bson!({ "a": 1 }), bson!(5), bson!({ "a": 2 })]).await.expect("written");
        first.fail(vec![doc! { "message": "lost" }], Slot::Absent, &Slot::Absent).await;
        assert_eq!(
            whole(begun).await,
            (200, "text/plain".to_owned(), r#"{"a":1}€•‣₹γ{"a":2}€•‣₹γ[{"message":"lost"}]"#.to_owned())
        );

        let (empty, begun) = writer(true);
        empty.end(200, b"").await;
        assert_eq!(whole(begun).await, (200, "text/plain".to_owned(), String::new()));
    }

    #[tokio::test]
    async fn a_piece_goes_out_as_soon_as_it_is_complete() {
        let (mut writer, begun) = writer(false);
        let reading = tokio::spawn(whole(begun));
        let long = "x".repeat(PIECE);
        writer.rows(&[bson!({ "a": long.clone() }), bson!({ "a": 1 })]).await.expect("written");
        // The first row was a piece of its own : the answer began with it.
        assert!(writer.has_begun());
        writer.end(200, b"]}").await;
        let (status, _, body) = reading.await.expect("read");
        assert_eq!(status, 200);
        assert_eq!(body.len(), START.len() + long.len() + 8 + 8 + 2);
        assert!(body.ends_with(r#""},{"a":1}]}"#));
    }

    #[tokio::test]
    async fn a_writer_knows_when_its_caller_is_gone() {
        let (mut first, begun) = writer(false);
        drop(begun);
        first.left().await;
        first.rows(&[bson!({ "a": 1 })]).await.expect("written");
        assert_eq!(first.send().await, Err(Gone));

        // Once the answer began, the caller is gone when it does not take the pieces any more.
        let (mut second, begun) = writer(false);
        second.rows(&[bson!({ "a": 1 })]).await.expect("written");
        second.send().await.expect("sent");
        drop(begun.await);
        second.left().await;
        second.rows(&[bson!({ "a": 2 })]).await.expect("written");
        assert_eq!(second.send().await, Err(Gone));
    }

    fn asked_with(headers: Document) -> ApiRequest {
        ApiRequest { headers, ..ApiRequest::default() }
    }

    #[test]
    fn the_rows_of_a_bunch_get_the_shape_and_the_case_the_caller_asked_for() {
        let rows = || bson!([{ "first_name": "a", "home": { "city_name": "Pune" } }]);
        assert_eq!(shaped(&asked_with(doc! {}), rows()), rows());
        assert_eq!(
            shaped(&asked_with(doc! { "x-am-response-case": "camelCase" }), rows()),
            bson!([{ "firstName": "a", "home": { "cityName": "Pune" } }])
        );
        assert_eq!(
            shaped(&asked_with(doc! { "x-am-response-object-type": "make_flat" }), rows()),
            bson!([{ "first_name": "a", "home_city_name": "Pune" }])
        );
        // Flat first, then in the case asked for.
        assert_eq!(
            shaped(
                &asked_with(doc! { "x-am-response-object-type": "make_flat", "x-am-response-case": "camelCase" }),
                rows()
            ),
            bson!([{ "firstName": "a", "homeCityName": "Pune" }])
        );
        assert_eq!(shaped(&asked_with(doc! { "x-am-response-case": "noSuchCase" }), rows()), rows());
        assert_eq!(shaped(&asked_with(doc! { "x-am-response-object-type": "no_action" }), rows()), rows());
    }

    #[tokio::test]
    async fn objects_only_leave_out_what_is_no_object_and_end_with_nothing() {
        let (mut writer, begun) = writer(true);
        writer
            .rows(&[Bson::Null, bson!([1]), bson!("text"), bson!(5), bson!(true), bson!({ "a": 1 })])
            .await
            .expect("written");
        assert_eq!(writer.written, 3);
        writer.end(200, b"").await;
        assert_eq!(whole(begun).await, (200, "text/plain".to_owned(), "null€•‣₹γ[1]€•‣₹γ{\"a\":1}€•‣₹γ".to_owned()));
    }

    #[tokio::test]
    async fn the_rows_of_many_bunches_are_one_list() {
        let (mut writer, begun) = writer(false);
        let reading = tokio::spawn(whole(begun));
        for bunch in 0..3_i64 {
            let rows: Vec<Bson> = (0..BUNCH as i64).map(|n| bson!({ "n": bunch * BUNCH as i64 + n })).collect();
            writer.rows(&rows).await.expect("written");
            writer.send().await.expect("sent");
        }
        writer.end(200, &success_tail(None, &Slot::Absent, &Slot::Value(bson!(3000)))).await;
        let (status, kind, body) = reading.await.expect("read");
        assert_eq!((status, kind.as_str()), (200, "application/json"));
        let Ok(Bson::Document(answer)) = am_value::json::parse(&body) else { panic!("one object : {body}") };
        let rows = answer.get_array("data").expect("the rows");
        assert_eq!(rows.len(), 3 * BUNCH);
        let numbers: Vec<i64> = rows
            .iter()
            .filter_map(|row| row.as_document()?.get("n").and_then(am_value::js::value::as_number))
            .map(|n| n as i64)
            .collect();
        assert!(numbers.iter().enumerate().all(|(at, n)| *n == at as i64), "in their order");
        assert_eq!(answer.get("success"), Some(&Bson::Boolean(true)));
        assert_eq!(answer.get("meta"), None, "no meta data was asked for");
        assert!(answer.get("totalCount").is_some());
    }

    #[tokio::test]
    async fn an_answer_with_no_rows_is_an_empty_list() {
        let (writer, begun) = writer(false);
        let mut tail = START.to_vec();
        tail.extend(success_tail(Some(&doc! { "executionTime": "0ms" }), &Slot::Absent, &Slot::Absent));
        writer.end(200, &tail).await;
        assert_eq!(
            whole(begun).await.2,
            r#"{ "data": [], "success": true, "statusCode": 200, "meta": {"executionTime":"0ms"}}"#
        );
    }

    #[tokio::test]
    async fn a_request_which_needs_what_is_not_done_is_given_back_before_its_first_row() {
        let (writer, begun) = writer(false);
        writer.not_done("something");
        assert_eq!(whole(begun).await, (0, String::new(), "something".to_owned()));
    }

    /// A request for the rows of a table of MongoDB.
    fn am_data() -> AmData {
        AmData {
            common: crate::request::Common::of_account(Arc::new(Document::new())),
            kind: crate::consts::InstanceApi { kind: crate::consts::InstanceApiKind::QueryStream, schema: false },
            schema: None,
            instance: Arc::new(doc! { "type": "MONGO_DB" }),
            engine: Arc::new(crate::engine::mongo::MongoDb::default()),
            deep_errors: Vec::new(),
            to_caller: true,
            to_code: false,
            rendered: None,
            fills: crate::instance::fills::Fills::default(),
        }
    }

    /// The answer of a request whose one row was read, with `meta` noted while it was handled, for a caller who
    /// asked for the meta data or not.
    async fn succeeded(meta: Document, with_meta: bool) -> Document {
        let mut am = am_data();
        am.common.meta = meta;
        am.common.is_having_meta_header = with_meta;
        let (mut writer, begun) = writer(false);
        writer.rows(&[bson!({ "a": 1 })]).await.expect("written");
        writer.succeed(&mut am, &Slot::Value(bson!(1))).await;
        let (status, kind, body) = whole(begun).await;
        assert_eq!((status, kind.as_str()), (200, "application/json"));
        let Ok(Bson::Document(answer)) = am_value::json::parse(&body) else { panic!("one object : {body}") };
        answer
    }

    #[tokio::test]
    async fn only_a_caller_who_asked_for_the_meta_data_is_told_it() {
        let groups = bson!([{ "groupId": "g1", "groupName": "Everyone", "hasAccess": true }]);
        let noted = || doc! { "executionTime": "0ms", "executionTimeMS": 0, "apiAccessGroups": groups.clone() };

        // A caller outside the admin panel : its header was taken out ([`ApiRequest::meta_for_the_panel_only`]).
        // Nothing says how the call ran, nor which groups let it in.
        let outside = succeeded(noted(), false).await;
        assert_eq!(outside.get("meta"), None, "{outside:?}");
        assert_eq!(outside.get("success"), Some(&Bson::Boolean(true)));
        assert_eq!(outside.get_array("data").map(Vec::len).ok(), Some(1));
        assert!(outside.contains_key("totalCount"), "{outside:?}");

        // The admin panel, which asked for it.
        let panel = succeeded(noted(), true).await;
        let meta = panel.get_document("meta").expect("the meta data");
        assert_eq!(meta.get("apiAccessGroups"), Some(&groups));
        assert!(meta.contains_key("executionTime") && meta.contains_key("executionTimeMS"), "{meta:?}");
        assert_eq!(panel.get_array("data").map(Vec::len).ok(), Some(1));
    }

    #[test]
    fn what_is_thrown_while_rows_are_read_is_named_in_the_errors_of_the_answer() {
        let am = am_data();
        // Errors for the client as they are.
        let errors = errors_of(&am, Thrown::Errors(vec![doc! { "code": 400, "message": "wrong" }]));
        assert_eq!(errors, [doc! { "code": 400, "message": "wrong" }]);
        // What this server does not do, once rows went out : the request can not be given back any more.
        let errors = errors_of(&am, Thrown::NotDone("rows of a kind"));
        let said = errors[0].get_str("message").unwrap_or_default();
        assert!(said.contains("does not do rows of a kind yet"), "{said}");
        assert_eq!(errors[0].get_i32("code").ok(), Some(500));
        // An exception of the driver, as the driver threw it.
        let errors = errors_of(&am, Thrown::exception("no connection"));
        assert_eq!(errors[0].get_str("message").ok(), Some("no connection"));
        assert_eq!(errors.len(), 1);
    }

    #[tokio::test]
    async fn rows_written_as_json_already_go_out_as_rows_of_values_do() {
        let values = [bson!({ "a": 1, "b": "x" }), bson!({ "a": 2, "list": [1, { "c": null }] })];
        let mut written = Written::new();
        for row in &values {
            write_bson(&mut written.json, row);
            written.ended_row();
        }
        for only_objects in [false, true] {
            let (mut of_values, begun) = writer(only_objects);
            of_values.rows(&values).await.expect("written");
            of_values.end(200, b"]}").await;
            let (mut of_text, begun_too) = writer(only_objects);
            of_text.written(&written).await.expect("written");
            assert_eq!(of_text.written, 2);
            of_text.end(200, b"]}").await;
            assert_eq!(whole(begun_too).await, whole(begun).await, "objects only : {only_objects}");
        }
        // A long bunch goes out piece by piece.
        let (mut long, begun) = writer(false);
        let reading = tokio::spawn(whole(begun));
        let mut many = Written::new();
        for _ in 0..BUNCH {
            many.json.extend_from_slice(format!(r#"{{"text":"{}"}}"#, "x".repeat(100)).as_bytes());
            many.ended_row();
        }
        long.written(&many).await.expect("written");
        assert!(long.has_begun(), "more than a piece went out before the end");
        long.end(200, b"]}").await;
        let (_, _, body) = reading.await.expect("read");
        assert_eq!(body.matches(r#"{"text":""#).count(), BUNCH);
        assert!(body.starts_with(r#"{ "data": [{"text":"#) && body.ends_with(r#""}]}"#));
    }

    #[test]
    fn rows_go_out_as_read_when_nothing_changes_them() {
        let asked = |headers: Document| ApiRequest { headers, ..ApiRequest::default() };
        let plain = || asked(doc! {});
        let am = am_data();
        assert!(goes_as_read(&plain(), &am, &doc! { "find": {} }));
        // References to fill, another shape, another case.
        assert!(!goes_as_read(&plain(), &am, &doc! { "deep": ["customer_id"] }));
        assert!(goes_as_read(&plain(), &am, &doc! { "deep": [] }));
        assert!(!goes_as_read(&asked(doc! { "x-am-response-object-type": "make_flat" }), &am, &doc! {}));
        assert!(goes_as_read(&asked(doc! { "x-am-response-object-type": "no_action" }), &am, &doc! {}));
        assert!(!goes_as_read(&asked(doc! { "x-am-response-case": "camelCase" }), &am, &doc! {}));
        assert!(goes_as_read(&asked(doc! { "x-am-response-case": "noSuchCase" }), &am, &doc! {}));
        // Code is handed values.
        let for_code = AmData { to_caller: false, ..am_data() };
        assert!(!goes_as_read(&plain(), &for_code, &doc! {}));

        // Columns the groups of the API user keep from it, in a table with a schema, for an API which is not public.
        let group = |fields: Document| {
            Some(crate::request::ApiUser {
                document: Arc::new(doc! { "username": "u" }),
                groups: Arc::new([Arc::new(doc! { "name": "g", "fields": fields })]),
            })
        };
        let mut kept = am_data();
        kept.schema = Some(Arc::new(doc! { "databaseName": "main", "collectionName": "orders" }));
        kept.common.api_user = group(doc! { "shop": { "main": { "orders": { "secret": false } } } });
        assert!(!goes_as_read(&plain(), &kept, &doc! {}));
        kept.common.api_access_type = crate::consts::AccessType::Public;
        assert!(goes_as_read(&plain(), &kept, &doc! {}));
        let mut open = am_data();
        open.schema = Some(Arc::new(doc! { "databaseName": "main", "collectionName": "orders" }));
        open.common.api_user = group(doc! {});
        assert!(goes_as_read(&plain(), &open, &doc! {}));
    }

    #[test]
    fn rows_go_to_code_written_in_its_form_when_it_takes_them_so_and_nothing_changes_them() {
        let asked = |headers: Document| ApiRequest { headers, ..ApiRequest::default() };
        let plain = || asked(doc! {});
        let mut am = AmData { to_caller: false, ..am_data() };
        // Code which takes values.
        assert_eq!(written_for_code(&plain(), &am, &doc! {}), None);
        for form in [Form::Json, Form::Tagged] {
            am.common.internals.code_rows = Some(form);
            assert_eq!(written_for_code(&plain(), &am, &doc! { "find": {} }), Some(form));
            assert_eq!(written_for_code(&plain(), &am, &doc! { "deep": [] }), Some(form));
            // References to fill, another shape, another case : the rows are values on their way.
            assert_eq!(written_for_code(&plain(), &am, &doc! { "deep": ["customer_id"] }), None);
            let flat = asked(doc! { "x-am-response-object-type": "make_flat" });
            assert_eq!(written_for_code(&flat, &am, &doc! {}), None);
            assert_eq!(written_for_code(&asked(doc! { "x-am-response-case": "camelCase" }), &am, &doc! {}), None);
            let no_case = asked(doc! { "x-am-response-case": "noSuchCase" });
            assert_eq!(written_for_code(&no_case, &am, &doc! {}), Some(form));
        }
        // Never for a caller : what goes out to one is JSON as it reads it.
        let mut caller = am_data();
        caller.common.internals.code_rows = Some(Form::Tagged);
        assert_eq!(written_for_code(&plain(), &caller, &doc! {}), None);
    }

    #[test]
    fn rows_written_in_a_form_are_read_back_into_their_values() {
        let row = Bson::Document(doc! { "a": 1, "at": bson::DateTime::from_millis(5), "list": [1, "x"] });
        let mut tagged = Written::new();
        am_sandbox::value::write(&mut tagged.json, &row);
        tagged.ended_row();
        let mut plain = Written::new();
        write_bson(&mut plain.json, &row);
        plain.ended_row();
        assert_eq!(values_of(&tagged, Some(Form::Tagged)), [row]);
        assert_eq!(
            values_of(&plain, Some(Form::Json)),
            [bson!({ "a": 1, "at": "1970-01-01T00:00:00.005Z", "list": [1, "x"] })]
        );
    }

    /// What takes the rows of a test : each bunch it took, written or as values (read back), and the bunch whose
    /// rows make it throw.
    struct Taken {
        form: Option<Form>,
        fails_at: Option<usize>,
        bunches: parking_lot::Mutex<Vec<(bool, Vec<Bson>)>>,
    }

    impl Taken {
        fn new(form: Option<Form>, fails_at: Option<usize>) -> Self {
            Self { form, fails_at, bunches: parking_lot::Mutex::default() }
        }

        fn took(&self, written: bool, rows: Vec<Bson>) -> futures_util::future::BoxFuture<'_, Outcome<()>> {
            let count = {
                let mut bunches = self.bunches.lock();
                bunches.push((written, rows));
                bunches.len()
            };
            let fails = self.fails_at == Some(count);
            Box::pin(async move {
                if fails { Err(Thrown::Errors(vec![doc! { "code": 400, "message": "no more" }])) } else { Ok(()) }
            })
        }

        /// `n` of every row it took, in its order.
        fn numbers(&self) -> Vec<i64> {
            let bunches = self.bunches.lock();
            let rows = bunches.iter().flat_map(|(_, rows)| rows.iter());
            #[expect(clippy::cast_possible_truncation, reason = "the small numbers of the rows of the test")]
            let numbers = rows
                .filter_map(|row| row.as_document()?.get("n").and_then(am_value::js::value::as_number))
                .map(|n| n as i64)
                .collect();
            numbers
        }
    }

    impl Rows for Taken {
        fn take<'a>(&'a self, rows: Vec<Bson>) -> futures_util::future::BoxFuture<'a, Outcome<()>> {
            self.took(false, rows)
        }

        fn form(&self) -> Option<Form> {
            self.form
        }

        fn take_written<'a>(&'a self, rows: Written) -> futures_util::future::BoxFuture<'a, Outcome<()>> {
            self.took(true, values_of(&rows, self.form))
        }
    }

    /// A request for code whose rows arrive written in a form, in bunches of these sizes : `{ n, at }`, `n` from 1.
    fn started(form: Form, sizes: &[usize]) -> Started {
        let (feed, bunches) = crate::rows::channel::<Written>();
        let sizes = sizes.to_vec();
        tokio::spawn(async move {
            let mut n = 0_i64;
            for size in sizes {
                let Some(turn) = feed.turn().await else { return };
                let mut bunch = Written::new();
                for _ in 0..size {
                    n += 1;
                    let row = Bson::Document(doc! { "n": n, "at": bson::DateTime::from_millis(n) });
                    match form {
                        Form::Json => write_bson(&mut bunch.json, &row),
                        Form::Tagged => am_sandbox::value::write(&mut bunch.json, &row),
                    }
                    bunch.ended_row();
                }
                turn.give(bunch);
            }
        });
        let flow = Flow {
            rows: Read::Written(bunches, form),
            query: Document::new(),
            total: Slot::Absent,
            remembered: deep::Remembered::default(),
        };
        Started {
            request: ApiRequest::default(),
            am: Box::new(AmData { to_caller: false, ..am_data() }),
            flow: Box::new(flow),
        }
    }

    #[tokio::test]
    async fn rows_written_in_the_form_of_what_takes_them_go_to_it_as_they_are() {
        let (app, _root) = crate::testing::app().await;
        let every = |count: i64| (1..=count).collect::<Vec<i64>>();
        for form in [Form::Json, Form::Tagged] {
            let taken = Taken::new(Some(form), None);
            deliver(&app, started(form, &[BUNCH, BUNCH, 3]), &taken).await.expect("delivered");
            let sizes: Vec<(bool, usize)> =
                taken.bunches.lock().iter().map(|(written, rows)| (*written, rows.len())).collect();
            assert_eq!(sizes, [(true, BUNCH), (true, BUNCH), (true, 3)], "{form:?}");
            assert_eq!(taken.numbers(), every(2003), "{form:?}");
            // A full last bunch : the end of the rows comes as an empty one.
            let taken = Taken::new(Some(form), None);
            deliver(&app, started(form, &[BUNCH, 0]), &taken).await.expect("delivered");
            assert_eq!(taken.numbers(), every(1000), "{form:?}");
        }
        // What takes values only gets the rows read back into the values they stand for.
        let taken = Taken::new(None, None);
        deliver(&app, started(Form::Tagged, &[2]), &taken).await.expect("delivered");
        let row = |n: i32| bson!({ "n": n, "at": bson::DateTime::from_millis(i64::from(n)) });
        let bunches = taken.bunches.lock().clone();
        assert_eq!(bunches, [(false, vec![row(1), row(2)])]);
        // Rows of another form than the one of what takes them are read back too.
        let taken = Taken::new(Some(Form::Json), None);
        deliver(&app, started(Form::Tagged, &[1]), &taken).await.expect("delivered");
        assert_eq!(taken.bunches.lock().clone(), [(false, vec![row(1)])]);
        // What throws ends the call : no bunch is taken after it.
        let taken = Taken::new(Some(Form::Tagged), Some(2));
        let failed = deliver(&app, started(Form::Tagged, &[BUNCH, BUNCH, BUNCH, 1]), &taken).await;
        assert!(
            matches!(&failed, Err(Thrown::Errors(errors)) if errors[0].get_str("message").ok() == Some("no more")),
            "{failed:?}"
        );
        assert_eq!(taken.bunches.lock().len(), 2);
    }

    #[test]
    fn a_count_of_no_rows_is_left_out() {
        let written = |total: Slot| {
            let mut out = Vec::new();
            write_total(&mut out, &total);
            text(&out)
        };
        assert_eq!(written(Slot::Value(bson!(12))), r#", "totalCount": 12"#);
        assert_eq!(written(Slot::Value(bson!("12"))), r#", "totalCount": 12"#);
        assert_eq!(written(Slot::Value(bson!(0))), "");
        assert_eq!(written(Slot::Absent), "");
    }

    #[test]
    fn an_error_of_the_driver_of_mongodb_is_answered_with_what_the_server_said() {
        let mut exception = Exception::new("unknown top level operator: $foo.");
        exception.fields.insert("code", 2);
        exception.fields.insert("errmsg", "unknown top level operator: $foo.");
        assert_eq!(
            am_value::json::document_to_string(&mongo_error(&exception)),
            r#"{"message":"unknown top level operator: $foo.","systemMessage":"unknown top level operator: $foo.","stack":"MongoServerError: unknown top level operator: $foo.","code":500}"#
        );
        // An error the server did not make has nothing the server said.
        assert_eq!(
            am_value::json::document_to_string(&mongo_error(&Exception::new("no connection"))),
            r#"{"message":"no connection","stack":"Error: no connection","code":500}"#
        );
    }
}
