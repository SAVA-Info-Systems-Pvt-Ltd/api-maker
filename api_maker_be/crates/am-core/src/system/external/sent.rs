//! The request of a call, as it is sent : its address with the values of its path and of its query, its headers
//! with who asks (`auth`), and its body in the form the API it calls takes : JSON, a form, a form of several parts
//! with files, a text, bytes.

use std::path::Path;

use am_value::js::value::{is_empty, is_nullish, is_truthy, to_text};
use bson::{Bson, Document, doc};

use super::asked::{has, one_of, text_of};
use super::oauth;
use crate::consts::header;
use crate::error::{Outcome, Thrown};
use crate::files;

/// The timeout of a call which names none, in milliseconds (`DEFAULT_UNDICI_TIMEOUT`).
pub(super) const DEFAULT_TIMEOUT_MS: i64 = 600_000;
/// The most bytes of the body of a request : what a call sends is read whole before it leaves.
const MOST_SENT: usize = 128 * 1024 * 1024;

/// The body of a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Body {
    /// A text : JSON, a form, XML.
    Text(String),
    /// Bytes which are no text : a file, a form of several parts.
    Bytes(Vec<u8>),
}

/// The request of a call.
#[derive(Debug, Clone)]
pub(super) struct Sent {
    pub(super) method: String,
    pub(super) url: String,
    /// The headers, by their names as the call writes them : each a text.
    pub(super) headers: Document,
    pub(super) body: Body,
    /// The milliseconds the request may take, as the call gives them.
    pub(super) timeout: Bson,
    /// The token the request is sent with is asked of another address first (`auth.type: 'oauth2'`).
    pub(super) oauth: Option<oauth::Asked>,
    /// The header which says who asks, when `auth` set one : a server a redirect leads to is not sent it.
    pub(super) credentials: Option<String>,
}

/// The form of the body of a request (`bodyType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Json,
    Form,
    Multipart,
    Text,
    Xml,
    Binary,
}

const KINDS: [&str; 6] = ["json", "form", "multipart", "text", "xml", "binary"];

/// How the lists of the query are written (`queryArrayFormat`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lists {
    /// As the text of their JSON : `ids=[1,2]`.
    Json,
    /// The key once for each item : `ids=1&ids=2`.
    Repeat,
    /// The same, with brackets after the key : `ids[]=1&ids[]=2`.
    Brackets,
    /// The items in one value : `ids=1,2`.
    Comma,
}

impl Sent {
    /// The request of a call, as the runner of the code sends it (`hitCommonUndiciApi`). The files it names are
    /// read from the folder of the uploads.
    ///
    /// # Errors
    ///
    /// A key which holds what it can not hold, and a file which is not there, as a bad request.
    pub(super) async fn of(uploads: &Path, call: &Document) -> Outcome<Self> {
        let given = |name: &str| call.get(name).filter(|value| !matches!(value, Bson::Undefined));
        let method = given("method").filter(|method| is_truthy(method)).map_or_else(|| "GET".to_owned(), to_text);

        // The headers of the call, as texts, on top of the ones every call is sent with (`getHeadersForUndici`).
        let mut headers = doc! { "x-no-compression": "true", "accept-encoding": "initial" };
        if let Some(Bson::Document(of_call)) = given("headers") {
            for (name, value) in of_call {
                set_header(&mut headers, name, if is_truthy(value) { to_text(value) } else { String::new() });
            }
        }

        let mut url = given("url").map(to_text).unwrap_or_default();
        match given("pathParams").filter(|params| !is_nullish(params)) {
            None => {}
            Some(Bson::Document(params)) => url = with_path_params(&url, params),
            Some(_) => return Err(wrong("Please provide pathParams as object.")),
        }
        let lists = match text_of(call, "queryArrayFormat", "queryArrayFormat")?.as_deref() {
            None | Some("json") => Lists::Json,
            Some("repeat") => Lists::Repeat,
            Some("brackets") => Lists::Brackets,
            Some("comma") => Lists::Comma,
            Some(_) => return Err(wrong(&one_of("queryArrayFormat", &["json", "repeat", "brackets", "comma"]))),
        };
        let mut pairs: Vec<String> = match given("queryParams").filter(|query| !is_empty(query)) {
            Some(Bson::Document(query)) => query_pairs(query, lists),
            _ => Vec::new(),
        };

        // Who asks : a header, a value of the query, or a token which is asked for when the request leaves.
        let (mut oauth, mut credentials) = (None, None);
        match Auth::of(call, given("timeout"))? {
            Auth::None => {}
            Auth::Header(name, value) => {
                set_header(&mut headers, &name, value);
                credentials = Some(name);
            }
            Auth::Query(name, value) => pairs.push(format!("{}={}", form_encoded(&name), form_encoded(&value))),
            Auth::Token(asked) => oauth = Some(*asked),
        }
        url = with_query(&url, &pairs);

        let kind = Kind::of(call, &headers)?;
        let (body, content_type) = body_of(uploads, call, kind, &method, &headers).await?;
        if !header_of(&headers, header::SANDBOX_TIMEOUT).is_some_and(is_truthy) {
            set_header(&mut headers, header::SANDBOX_TIMEOUT, DEFAULT_TIMEOUT_MS.to_string());
        }
        match content_type {
            // The parts of a form are found by what its content type says divides them : it is the one of the body.
            ContentType::Is(content_type) => set_header(&mut headers, "content-type", content_type),
            ContentType::Unless(content_type) => {
                if !header_of(&headers, "content-type").is_some_and(is_truthy) {
                    set_header(&mut headers, "content-type", content_type);
                }
            }
        }
        remove_header(&mut headers, "connection");

        let timeout = given("timeout").filter(|timeout| !is_nullish(timeout)).cloned();
        let timeout = timeout.unwrap_or(Bson::Int64(DEFAULT_TIMEOUT_MS));
        Ok(Self { method, url, headers, body, timeout, oauth, credentials })
    }

    /// What the place the request leaves from is asked (`http`) : the request, its body as a text, or as the
    /// Base64 of its bytes when it is no text.
    pub(super) fn frame(&self) -> Document {
        let mut frame = doc! { "method": &self.method, "url": &self.url, "headers": self.headers.clone() };
        match &self.body {
            Body::Text(text) => {
                frame.insert("body", text);
            }
            Body::Bytes(bytes) => {
                frame.insert("body", "");
                frame.insert("bodyBase64", am_value::base64::encode(bytes));
            }
        }
        frame.insert("timeout", self.timeout.clone());
        frame
    }

    /// Turns the request to where a redirect leads (`Location`), as a browser does : after a 303, and after a
    /// 301 or a 302 of a POST, the request is a GET without a body ; after a 307 or a 308 it is the same request.
    /// A server which is another one is not told who asks : neither the headers which say so by their names, nor
    /// the one `auth` set.
    ///
    /// # Errors
    ///
    /// A redirect which leads to no address of HTTP.
    pub(super) fn follow(&mut self, status: i32, location: &str) -> Outcome<()> {
        let nowhere =
            || Thrown::exception(format!("The redirect of {} leads to '{location}', which is no address.", self.url));
        let from = url::Url::parse(&self.url).map_err(|_| nowhere())?;
        let to = from.join(location.trim()).map_err(|_| nowhere())?;
        if !matches!(to.scheme(), "http" | "https") {
            return Err(nowhere());
        }
        let reads = (status == 303 && self.method != "HEAD") || (matches!(status, 301 | 302) && self.method == "POST");
        if reads {
            "GET".clone_into(&mut self.method);
            self.body = Body::Text(String::new());
            for name in ["content-type", "content-length", "content-encoding"] {
                remove_header(&mut self.headers, name);
            }
        }
        if from.origin() != to.origin() {
            // The name of the server a call gives itself is the name of the server it called first.
            for name in ["authorization", "proxy-authorization", "cookie", "host"] {
                remove_header(&mut self.headers, name);
            }
            if let Some(name) = self.credentials.take() {
                remove_header(&mut self.headers, &name);
            }
            self.oauth = None;
        }
        self.url = to.into();
        Ok(())
    }
}

fn wrong(message: &str) -> Thrown {
    Thrown::validation(vec![message.to_owned()])
}

// ─────────────────────────────────────────────── the headers ───────────────────────────────────────────────

/// A header, whatever the case of its name is written in.
pub(super) fn header_of<'a>(headers: &'a Document, name: &str) -> Option<&'a Bson> {
    headers.iter().find(|(written, _)| written.eq_ignore_ascii_case(name)).map(|(_, value)| value)
}

/// Sets a header : it takes the place of the one of the same name, whatever the case that one is written in.
pub(super) fn set_header(headers: &mut Document, name: &str, value: String) {
    let other: Option<String> =
        headers.keys().find(|written| written.as_str() != name && written.eq_ignore_ascii_case(name)).cloned();
    if let Some(other) = other {
        headers.remove(&other);
    }
    headers.insert(name, value);
}

/// Removes a header, whatever the case of its name is written in.
pub(super) fn remove_header(headers: &mut Document, name: &str) {
    let written: Vec<String> = headers.keys().filter(|written| written.eq_ignore_ascii_case(name)).cloned().collect();
    for name in written {
        headers.remove(&name);
    }
}

// ─────────────────────────────────────────────── the address ───────────────────────────────────────────────

/// A text as a form writes it (`URLSearchParams`) : a space is a `+`, and everything but letters, digits and
/// `*-._` is written as its bytes.
pub(super) fn form_encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => out.push(char::from(byte)),
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// A text as a part of a path writes it (`encodeURIComponent`, and `!'()*` as their bytes too) : everything but
/// letters, digits and `-._~` is written as its bytes.
fn path_encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(char::from(byte)),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// A value of the query or of a form as a text : an object and a list as the text of their JSON.
fn text_of_value(value: &Bson) -> String {
    match value {
        Bson::Document(_) | Bson::Array(_) | Bson::Null => am_value::json::to_string(value),
        other => to_text(other),
    }
}

/// The address with the values of its path (`pathParams`) : `{id}` anywhere before the query, and `:id` where a
/// part of the path starts. A name the call gives no value for stays as it is written.
fn with_path_params(url: &str, params: &Document) -> String {
    let ends = url.find(['?', '#']).unwrap_or(url.len());
    let (path, after) = url.split_at(ends);
    let value_of = |name: &str| {
        params.get(name).filter(|value| !is_nullish(value)).map(|value| path_encoded(&text_of_value(value)))
    };
    let mut out = String::with_capacity(url.len());
    let mut rest = path;
    while let Some(at) = rest.find(['{', ':']) {
        out.push_str(&rest[..at]);
        let opens = &rest[at..=at];
        let follows = &rest[at + 1..];
        if opens == "{" {
            if let Some(closes) = follows.find('}')
                && let Some(value) = value_of(&follows[..closes])
            {
                out.push_str(&value);
                rest = &follows[closes + 1..];
                continue;
            }
        } else if out.ends_with('/') {
            let ends = follows.find(|letter: char| !(letter.is_ascii_alphanumeric() || letter == '_'));
            let name = &follows[..ends.unwrap_or(follows.len())];
            if !name.is_empty()
                && let Some(value) = value_of(name)
            {
                out.push_str(&value);
                rest = &follows[name.len()..];
                continue;
            }
        }
        out.push_str(opens);
        rest = follows;
    }
    out.push_str(rest);
    out.push_str(after);
    out
}

/// The pairs of the query : `name=value`, each written as a form writes it.
fn query_pairs(query: &Document, lists: Lists) -> Vec<String> {
    let pair = |name: &str, text: &str| format!("{}={}", form_encoded(name), form_encoded(text));
    let mut pairs = Vec::with_capacity(query.len());
    for (name, value) in query {
        match (value, lists) {
            (Bson::Array(items), Lists::Repeat) => {
                pairs.extend(items.iter().map(|item| pair(name, &text_of_value(item))));
            }
            (Bson::Array(items), Lists::Brackets) => {
                let name = format!("{name}[]");
                pairs.extend(items.iter().map(|item| pair(&name, &text_of_value(item))));
            }
            (Bson::Array(items), Lists::Comma) => {
                let joined: Vec<String> = items.iter().map(text_of_value).collect();
                pairs.push(pair(name, &joined.join(",")));
            }
            // An object is sent as the text of its JSON.
            (value, _) => pairs.push(pair(name, &text_of_value(value))),
        }
    }
    pairs
}

/// The address with the pairs of its query : after the ones it has already, and before what follows a `#`.
fn with_query(url: &str, pairs: &[String]) -> String {
    if pairs.is_empty() {
        return url.to_owned();
    }
    let (address, fragment) = url.split_at(url.find('#').unwrap_or(url.len()));
    let joins = if !address.contains('?') {
        "?"
    } else if address.ends_with(['?', '&']) {
        ""
    } else {
        "&"
    };
    format!("{address}{joins}{}{fragment}", pairs.join("&"))
}

// ─────────────────────────────────────────────── who asks ───────────────────────────────────────────────

/// Who asks (`auth`), as what the request carries of it.
enum Auth {
    None,
    /// A header : its name and its value.
    Header(String, String),
    /// A value of the query.
    Query(String, String),
    /// A token of OAuth 2, asked for when the request leaves.
    Token(Box<oauth::Asked>),
}

const AUTH_KINDS: [&str; 4] = ["basic", "bearer", "apiKey", "oauth2"];

impl Auth {
    fn of(call: &Document, timeout: Option<&Bson>) -> Outcome<Self> {
        let auth = match call.get("auth").filter(|auth| !is_nullish(auth)) {
            None => return Ok(Self::None),
            Some(Bson::Document(auth)) => auth,
            Some(_) => return Err(wrong("Please provide auth as object.")),
        };
        let text = |name: &str| text_of(auth, name, &format!("auth.{name}"));
        let needed = |name: &str| -> Outcome<String> {
            text(name)?
                .filter(|text| !text.is_empty())
                .ok_or_else(|| wrong(&format!("Please provide auth.{name} as string.")))
        };
        // The kind, or what the keys say it is when the call names none.
        let kind = match text("type")? {
            Some(kind) => kind,
            None if has(auth, "tokenUrl") => "oauth2".to_owned(),
            None if has(auth, "token") => "bearer".to_owned(),
            None if has(auth, "username") => "basic".to_owned(),
            None if has(auth, "value") => "apiKey".to_owned(),
            None => return Err(wrong(&one_of("auth.type", &AUTH_KINDS))),
        };
        match kind.to_ascii_lowercase().as_str() {
            "basic" => {
                let pair =
                    format!("{}:{}", text("username")?.unwrap_or_default(), text("password")?.unwrap_or_default());
                Ok(Self::Header(
                    "authorization".to_owned(),
                    format!("Basic {}", am_value::base64::encode(pair.as_bytes())),
                ))
            }
            "bearer" => {
                let scheme = text("prefix")?.unwrap_or_else(|| "Bearer".to_owned());
                let token = needed("token")?;
                let value = if scheme.is_empty() { token } else { format!("{scheme} {token}") };
                Ok(Self::Header("authorization".to_owned(), value))
            }
            "apikey" | "api_key" => {
                let name = match text("name")?.filter(|name| !name.is_empty()) {
                    Some(name) => name,
                    None => needed("key").map_err(|_| wrong("Please provide auth.name as string."))?,
                };
                let value = needed("value")?;
                match text("in")?.as_deref() {
                    None | Some("header") => Ok(Self::Header(name, value)),
                    Some("query") => Ok(Self::Query(name, value)),
                    Some(_) => Err(wrong(&one_of("auth.in", &["header", "query"]))),
                }
            }
            "oauth2" => Ok(Self::Token(Box::new(oauth::Asked::of(auth, timeout)?))),
            _ => Err(wrong(&one_of("auth.type", &AUTH_KINDS))),
        }
    }
}

// ─────────────────────────────────────────────── the body ───────────────────────────────────────────────

impl Kind {
    /// The form of the body : the one the call names, else the one its body and its content type say.
    fn of(call: &Document, headers: &Document) -> Outcome<Self> {
        if let Some(named) = text_of(call, "bodyType", "bodyType")? {
            return match named.as_str() {
                "json" => Ok(Self::Json),
                "form" => Ok(Self::Form),
                "multipart" => Ok(Self::Multipart),
                "text" => Ok(Self::Text),
                "xml" => Ok(Self::Xml),
                "binary" => Ok(Self::Binary),
                _ => Err(wrong(&one_of("bodyType", &KINDS))),
            };
        }
        let content_type = header_of(headers, "content-type").map(to_text).unwrap_or_default().to_ascii_lowercase();
        Ok(match call.get("body") {
            Some(Bson::Binary(_)) => Self::Binary,
            Some(Bson::String(_)) => Self::Text,
            Some(Bson::Document(_)) if content_type.contains("application/x-www-form-urlencoded") => Self::Form,
            Some(Bson::Document(_)) if content_type.trim_start().starts_with("multipart/") => Self::Multipart,
            _ => Self::Json,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Form => "form",
            Self::Multipart => "multipart",
            Self::Text => "text",
            Self::Xml => "xml",
            Self::Binary => "binary",
        }
    }
}

/// The content type of a body.
enum ContentType {
    /// The one the request has whatever the call says.
    Is(String),
    /// The one the request has when the call names none.
    Unless(String),
}

/// The body of the request of a call, and its content type.
async fn body_of(
    uploads: &Path,
    call: &Document,
    kind: Kind,
    method: &str,
    headers: &Document,
) -> Outcome<(Body, ContentType)> {
    let given = call.get("body").filter(|body| !is_nullish(body));
    let unless = |content_type: &str| ContentType::Unless(content_type.to_owned());
    let not = |what: &str| wrong(&format!("Please provide body as {what} when bodyType is '{}'.", kind.name()));
    match kind {
        Kind::Json => {
            let body = match given.filter(|body| is_truthy(body)) {
                // A text is JSON which is written already.
                Some(Bson::String(text)) => text.clone(),
                Some(body) => am_value::json::to_string(body),
                // A request which reads has no body : many servers refuse one which has. Every other request
                // always has one : without one some servers refuse it.
                None if matches!(method, "GET" | "HEAD") => String::new(),
                None => "{}".to_owned(),
            };
            Ok((Body::Text(body), unless("application/json")))
        }
        Kind::Form => {
            let body = match given {
                None => String::new(),
                Some(Bson::String(text)) => text.clone(),
                Some(Bson::Document(fields)) => form_of(fields),
                Some(_) => return Err(not("object")),
            };
            Ok((Body::Text(body), unless("application/x-www-form-urlencoded")))
        }
        Kind::Text | Kind::Xml => {
            let body = match given {
                None => String::new(),
                Some(Bson::String(text)) => text.clone(),
                Some(_) => return Err(not("string")),
            };
            let content_type =
                if kind == Kind::Xml { "application/xml; charset=utf-8" } else { "text/plain; charset=utf-8" };
            Ok((Body::Text(body), unless(content_type)))
        }
        Kind::Binary => {
            let content = match given {
                None => Content::default(),
                Some(Bson::Binary(binary)) => Content { bytes: binary.bytes.clone(), ..Content::default() },
                // A text is the Base64 of the bytes.
                Some(Bson::String(text)) => {
                    Content { bytes: am_value::base64::decode_like_node(text), ..Content::default() }
                }
                Some(Bson::Document(named)) => match Content::of(uploads, named).await? {
                    Some(content) => content,
                    None => return Err(not("bytes (a Buffer, Base64 text, or { file })")),
                },
                Some(_) => return Err(not("bytes (a Buffer, Base64 text, or { file })")),
            };
            not_too_long(content.bytes.len())?;
            let content_type = content.content_type.unwrap_or_else(|| "application/octet-stream".to_owned());
            Ok((Body::Bytes(content.bytes), ContentType::Unless(content_type)))
        }
        Kind::Multipart => {
            let Some(Bson::Document(fields)) = given else { return Err(not("object")) };
            let mut parts = Vec::new();
            for (name, value) in fields {
                match value {
                    Bson::Undefined => {}
                    // A list is a part for each of its items, under the same name.
                    Bson::Array(items) => {
                        for item in items {
                            parts.push(Part::of(uploads, name, item).await?);
                        }
                    }
                    one => parts.push(Part::of(uploads, name, one).await?),
                }
                not_too_long(parts.iter().map(|part| part.content.bytes.len()).sum())?;
            }
            let boundary = format!("----AMFormBoundary{}", &uuid::Uuid::new_v4().simple().to_string()[..24]);
            // The kind of the parts the call names (`multipart/related`) stays : what divides them is ours.
            let named = header_of(headers, "content-type")
                .map(to_text)
                .and_then(|named| named.split(';').next().map(|kind| kind.trim().to_ascii_lowercase()))
                .filter(|kind| kind.starts_with("multipart/"));
            let content_type = format!("{}; boundary={boundary}", named.as_deref().unwrap_or("multipart/form-data"));
            Ok((Body::Bytes(several_parts(&parts, &boundary)), ContentType::Is(content_type)))
        }
    }
}

fn not_too_long(length: usize) -> Outcome<()> {
    if length > MOST_SENT {
        return Err(wrong(&format!("The body of a call is {MOST_SENT} bytes at most.")));
    }
    Ok(())
}

/// The fields of a form (`application/x-www-form-urlencoded`) : a list is its key once for each item, an object
/// the text of its JSON, and a key without a value is left out.
fn form_of(fields: &Document) -> String {
    let pair = |name: &str, text: &str| format!("{}={}", form_encoded(name), form_encoded(text));
    let mut pairs = Vec::with_capacity(fields.len());
    for (name, value) in fields {
        match value {
            Bson::Undefined => {}
            Bson::Null => pairs.push(pair(name, "")),
            Bson::Array(items) => pairs.extend(items.iter().map(|item| pair(name, &text_of_value(item)))),
            other => pairs.push(pair(name, &text_of_value(other))),
        }
    }
    pairs.join("&")
}

/// Bytes a call sends : a file, or what the call gives as the content.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Content {
    bytes: Vec<u8>,
    /// The name of the file, when it is one.
    name: Option<String>,
    content_type: Option<String>,
}

impl Content {
    /// The bytes an object of a call stands for, `None` for an object which stands for none :
    ///
    /// - `{ file, fileName?, contentType? }` : a file of the folder of the uploads ;
    /// - `{ content, encoding?, fileName?, contentType? }` : a text, the Base64 of bytes (`encoding: 'base64'`), or
    ///   bytes ;
    /// - a file a form sent to a custom API, as the API finds it in `g.req.files` ;
    /// - a `Buffer` as JSON writes it (`{ type: 'Buffer', data: [...] }`).
    async fn of(uploads: &Path, named: &Document) -> Outcome<Option<Self>> {
        let text = |name: &str| text_of(named, name, name);
        if let Some(Bson::String(place)) = named.get("file") {
            let found = files::to_read(uploads, place).await?;
            let name = match text("fileName")? {
                Some(name) => name,
                None => found.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            };
            let content_type = text("contentType")?.or_else(|| mime_of(&name).map(str::to_owned));
            return Ok(Some(Self { bytes: read(&found, place).await?, name: Some(name), content_type }));
        }
        if let Some(content) = named.get("content").filter(|content| !is_nullish(content)) {
            let bytes = match (content, text("encoding")?.as_deref()) {
                (Bson::Binary(binary), _) => binary.bytes.clone(),
                (Bson::String(text), Some("base64")) => am_value::base64::decode_like_node(text),
                (Bson::String(text), None | Some("utf8" | "utf-8")) => text.clone().into_bytes(),
                (Bson::String(_), Some(_)) => return Err(wrong(&one_of("encoding", &["utf8", "base64"]))),
                // A value which is no text is the text of its JSON.
                (other, _) => am_value::json::to_string(other).into_bytes(),
            };
            let name = text("fileName")?;
            let content_type = text("contentType")?.or_else(|| name.as_deref().and_then(mime_of).map(str::to_owned));
            return Ok(Some(Self { bytes, name, content_type }));
        }
        // A file a form sent (`fieldname`, `originalname`, `mimetype`, `filename`, `path`) : it is in the folder of
        // the uploads under `filename`, which is the same place wherever the code runs.
        if let (Some(Bson::String(path)), true) = (named.get("path"), named.contains_key("originalname")) {
            let place = match named.get("filename") {
                Some(Bson::String(filename)) if !filename.is_empty() => filename,
                _ => path,
            };
            let found = files::to_read(uploads, place).await?;
            let name = text("originalname")?.unwrap_or_else(|| place.clone());
            let content_type =
                text("mimetype")?.filter(|kind| !kind.is_empty()).or_else(|| mime_of(&name).map(str::to_owned));
            return Ok(Some(Self { bytes: read(&found, place).await?, name: Some(name), content_type }));
        }
        if let (Some(Bson::String(kind)), Some(Bson::Array(data))) = (named.get("type"), named.get("data"))
            && kind == "Buffer"
        {
            let bytes: Option<Vec<u8>> = data.iter().map(byte_of).collect();
            return Ok(bytes.map(|bytes| Self { bytes, ..Self::default() }));
        }
        Ok(None)
    }
}

/// A whole number from 0 to 255, as the byte it is.
fn byte_of(value: &Bson) -> Option<u8> {
    let number = am_value::js::value::as_number(value).filter(|number| number.fract() == 0.0)?;
    #[expect(clippy::cast_possible_truncation, reason = "a whole number, which is a byte or nothing")]
    let whole = number as i64;
    u8::try_from(whole).ok()
}

async fn read(found: &Path, named: &str) -> Outcome<Vec<u8>> {
    let length = tokio::fs::metadata(found).await.map(|found| found.len()).unwrap_or(0);
    not_too_long(usize::try_from(length).unwrap_or(usize::MAX))?;
    tokio::fs::read(found)
        .await
        .map_err(|error| Thrown::exception(format!("The file '{named}' could not be read : {error}")))
}

/// A part of a form of several parts.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Part {
    name: String,
    content: Content,
}

impl Part {
    /// The part a value of the body is : a file, or a field with the text of the value.
    async fn of(uploads: &Path, name: &str, value: &Bson) -> Outcome<Self> {
        let field = |text: String, content_type: Option<&str>| Content {
            bytes: text.into_bytes(),
            name: None,
            content_type: content_type.map(str::to_owned),
        };
        let content = match value {
            // Bytes are a file, by the name of their field.
            Bson::Binary(binary) => Content {
                bytes: binary.bytes.clone(),
                name: Some(name.to_owned()),
                content_type: Some("application/octet-stream".to_owned()),
            },
            Bson::Document(named) => match Content::of(uploads, named).await? {
                Some(content) => content,
                None => field(am_value::json::to_string(value), Some("application/json")),
            },
            Bson::Array(_) => field(am_value::json::to_string(value), Some("application/json")),
            Bson::Null | Bson::Undefined => field(String::new(), None),
            other => field(to_text(other), None),
        };
        Ok(Self { name: name.to_owned(), content })
    }
}

/// The body of a form of several parts (`multipart/form-data`, RFC 7578).
fn several_parts(parts: &[Part], boundary: &str) -> Vec<u8> {
    // A name in quotes, as a browser writes it : what would end the quotes or the line is written as its bytes.
    let quoted = |text: &str| text.replace('"', "%22").replace('\r', "%0D").replace('\n', "%0A");
    let mut out = Vec::with_capacity(parts.iter().map(|part| part.content.bytes.len() + 256).sum::<usize>() + 64);
    for part in parts {
        out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        out.extend_from_slice(format!("Content-Disposition: form-data; name=\"{}\"", quoted(&part.name)).as_bytes());
        if let Some(name) = &part.content.name {
            out.extend_from_slice(format!("; filename=\"{}\"", quoted(name)).as_bytes());
        }
        out.extend_from_slice(b"\r\n");
        let content_type = match (&part.content.content_type, &part.content.name) {
            (Some(content_type), _) => Some(content_type.as_str()),
            // A file always says what it is.
            (None, Some(_)) => Some("application/octet-stream"),
            (None, None) => None,
        };
        if let Some(content_type) = content_type {
            out.extend_from_slice(format!("Content-Type: {}\r\n", quoted(content_type)).as_bytes());
        }
        out.extend_from_slice(b"\r\n");
        out.extend_from_slice(&part.content.bytes);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    out
}

/// The content type of a file, by the end of its name : the kinds APIs take and give most.
pub(crate) fn mime_of(name: &str) -> Option<&'static str> {
    let (_, ending) = name.rsplit_once('.')?;
    Some(match ending.to_ascii_lowercase().as_str() {
        "pdf" => "application/pdf",
        "json" => "application/json",
        "xml" => "application/xml",
        "zip" => "application/zip",
        "gz" => "application/gzip",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "txt" | "log" => "text/plain",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "md" => "text/markdown",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "tif" | "tiff" => "image/tiff",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        _ => return None,
    })
}

/// The end of the name of a file of a content type (`.pdf`), for the kinds [`mime_of`] knows.
pub(super) fn ending_of(content_type: &str) -> Option<&'static str> {
    let kind = content_type.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    Some(match kind.as_str() {
        "application/pdf" => ".pdf",
        "application/json" => ".json",
        "application/xml" | "text/xml" => ".xml",
        "application/zip" => ".zip",
        "application/gzip" => ".gz",
        "application/msword" => ".doc",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => ".docx",
        "application/vnd.ms-excel" => ".xls",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => ".xlsx",
        "application/vnd.ms-powerpoint" => ".ppt",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => ".pptx",
        "text/plain" => ".txt",
        "text/csv" => ".csv",
        "text/html" => ".html",
        "image/png" => ".png",
        "image/jpeg" => ".jpg",
        "image/gif" => ".gif",
        "image/webp" => ".webp",
        "image/svg+xml" => ".svg",
        "audio/mpeg" => ".mp3",
        "video/mp4" => ".mp4",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    fn uploads() -> tempfile::TempDir {
        let folder = tempfile::tempdir().expect("a folder");
        std::fs::create_dir_all(folder.path().join("reports")).expect("a folder");
        std::fs::write(folder.path().join("reports/a.pdf"), b"%PDF-1.7 \xff\xfe").expect("a file");
        std::fs::write(folder.path().join("0123456789abcdef0123456789abcdef"), b"sent by a form").expect("a file");
        folder
    }

    async fn built(call: Document) -> Sent {
        let folder = uploads();
        Sent::of(folder.path(), &call).await.expect("a request")
    }

    async fn refused(call: Document) -> String {
        let folder = uploads();
        match Sent::of(folder.path(), &call).await {
            Err(Thrown::Errors(errors)) => {
                assert_eq!(errors[0].get("code"), Some(&Bson::Int32(400)), "{errors:?}");
                errors[0].get_str("message").unwrap_or_default().to_owned()
            }
            other => panic!("a bad request, not {other:?}"),
        }
    }

    fn text(sent: &Sent) -> &str {
        match &sent.body {
            Body::Text(text) => text,
            Body::Bytes(_) => panic!("bytes"),
        }
    }

    fn header<'a>(sent: &'a Sent, name: &str) -> Option<&'a str> {
        sent.headers.get_str(name).ok()
    }

    #[tokio::test]
    async fn a_call_of_json_is_sent_as_it_always_was() {
        let sent = built(doc! {
            "url": "http://one/x", "method": "POST", "body": { "a": 1 }, "headers": { "authorization": "abc", "x-number": 5, "x-off": false },
            "queryParams": { "page": 2, "find": { "a b": "c&d" }, "q": "é x", "ids": [1, 2], "none": null }, "timeout": 2000,
        })
        .await;
        assert_eq!(sent.method, "POST");
        assert_eq!(
            sent.url,
            "http://one/x?page=2&find=%7B%22a+b%22%3A%22c%26d%22%7D&q=%C3%A9+x&ids=%5B1%2C2%5D&none=null"
        );
        assert_eq!(
            sent.headers,
            doc! {
                "x-no-compression": "true", "accept-encoding": "initial", "authorization": "abc", "x-number": "5", "x-off": "",
                "x-am-sandbox-timeout": "600000", "content-type": "application/json",
            }
        );
        assert_eq!(
            sent.headers.keys().collect::<Vec<_>>(),
            [
                "x-no-compression",
                "accept-encoding",
                "authorization",
                "x-number",
                "x-off",
                "x-am-sandbox-timeout",
                "content-type"
            ]
        );
        assert_eq!(text(&sent), r#"{"a":1}"#);
        assert_eq!(sent.timeout, bson!(2000));
        assert!(sent.oauth.is_none());
        assert_eq!(
            sent.frame(),
            doc! { "method": "POST", "url": sent.url.clone(), "headers": sent.headers.clone(), "body": r#"{"a":1}"#, "timeout": 2000 }
        );
        // What is not named : a request which reads, with the longest timeout.
        let plain = Sent::of(Path::new("/nowhere"), &doc! { "url": "http://one/text" }).await.expect("a request");
        assert_eq!(
            (plain.method.as_str(), plain.url.as_str(), plain.timeout.clone()),
            ("GET", "http://one/text", Bson::Int64(600_000))
        );
        // A request which reads has no body, every other one always has one.
        assert_eq!(text(&plain), "");
        assert_eq!(text(&built(doc! { "url": "http://one/x", "method": "HEAD" }).await), "");
        for method in ["POST", "PUT", "PATCH", "DELETE", "OPTIONS"] {
            assert_eq!(text(&built(doc! { "url": "http://one/x", "method": method }).await), "{}", "{method}");
        }
        assert_eq!(
            text(&built(doc! { "url": "http://one/x", "method": "GET", "body": { "query": 1 } }).await),
            r#"{"query":1}"#
        );
        assert_eq!(text(&built(doc! { "url": "http://one/x", "method": "POST", "body": [] }).await), "[]");
        // The header which is no header of a request, and the timeout of the sandbox the call names itself.
        let own = built(doc! { "url": "http://one/x", "headers": { "Connection": "close", "connection": "keep-alive", "X-AM-Sandbox-Timeout": "5" } }).await;
        assert_eq!(
            own.headers.keys().collect::<Vec<_>>(),
            ["x-no-compression", "accept-encoding", "X-AM-Sandbox-Timeout", "content-type"]
        );
    }

    #[tokio::test]
    async fn a_header_is_the_same_header_whatever_the_case_of_its_name() {
        let sent = built(doc! {
            "url": "http://one/x", "method": "POST", "body": "<a/>",
            "headers": { "Content-Type": "text/xml", "Accept-Encoding": "gzip", "SOAPAction": "urn:x" },
        })
        .await;
        assert_eq!(
            sent.headers,
            doc! { "x-no-compression": "true", "Content-Type": "text/xml", "Accept-Encoding": "gzip", "SOAPAction": "urn:x", "x-am-sandbox-timeout": "600000" }
        );
        assert_eq!(text(&sent), "<a/>");
        let mut headers = doc! { "A": "1", "b": "2" };
        set_header(&mut headers, "a", "3".to_owned());
        set_header(&mut headers, "b", "4".to_owned());
        assert_eq!(
            headers.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>(),
            ["b=\"4\"", "a=\"3\""]
        );
        assert_eq!(header_of(&headers, "B"), Some(&bson!("4")));
        remove_header(&mut headers, "A");
        assert_eq!(headers, doc! { "b": "4" });
    }

    #[tokio::test]
    async fn the_address_takes_the_values_of_its_path_and_of_its_query() {
        let sent = built(doc! {
            "url": "https://{tenant}.example.com:8443/v1/users/:userId/orders/{order id}/:missing/:userIdentity?fixed=1#top",
            "pathParams": { "tenant": "acme", "userId": 42, "order id": "a/b c", "unused": 1, "nothing": null },
            "queryParams": { "page": 2 },
        })
        .await;
        assert_eq!(
            sent.url,
            "https://acme.example.com:8443/v1/users/42/orders/a%2Fb%20c/:missing/:userIdentity?fixed=1&page=2#top"
        );
        assert_eq!(
            with_path_params("http://h/:a/{b}/x:a?c=:a&d={b}", &doc! { "a": "é", "b": { "k": 1 } }),
            "http://h/%C3%A9/%7B%22k%22%3A1%7D/x:a?c=:a&d={b}"
        );
        assert_eq!(with_path_params("http://h/{open", &doc! { "open": 1 }), "http://h/{open");
        assert_eq!(with_path_params("http://h/:a:b/{a}{b}", &doc! { "a": 1, "b": 2 }), "http://h/1:b/12");
        // A value never names another one.
        assert_eq!(with_path_params("http://h/{a}/{b}", &doc! { "a": "{b}", "b": ":a" }), "http://h/%7Bb%7D/%3Aa");
        assert_eq!(with_query("http://h/x", &[]), "http://h/x");
        assert_eq!(with_query("http://h/x?", &["a=1".to_owned()]), "http://h/x?a=1");
        assert_eq!(with_query("http://h/x?b=2&", &["a=1".to_owned()]), "http://h/x?b=2&a=1");
        assert_eq!(with_query("http://h/x#f?g", &["a=1".to_owned(), "b=2".to_owned()]), "http://h/x?a=1&b=2#f?g");
        assert_eq!(
            refused(doc! { "url": "http://h", "pathParams": [1] }).await,
            "Please provide pathParams as object."
        );
    }

    #[tokio::test]
    async fn the_lists_of_the_query_are_written_as_the_api_reads_them() {
        let query = doc! { "ids": [1, "b c", { "k": 1 }], "one": "x", "empty": [] };
        let url = |format: &'static str| {
            let query = query.clone();
            async move { built(doc! { "url": "http://h/x", "queryParams": query, "queryArrayFormat": format }).await.url }
        };
        assert_eq!(url("json").await, "http://h/x?ids=%5B1%2C%22b+c%22%2C%7B%22k%22%3A1%7D%5D&one=x&empty=%5B%5D");
        assert_eq!(url("repeat").await, "http://h/x?ids=1&ids=b+c&ids=%7B%22k%22%3A1%7D&one=x");
        assert_eq!(url("brackets").await, "http://h/x?ids%5B%5D=1&ids%5B%5D=b+c&ids%5B%5D=%7B%22k%22%3A1%7D&one=x");
        assert_eq!(url("comma").await, "http://h/x?ids=1%2Cb+c%2C%7B%22k%22%3A1%7D&one=x&empty=");
        assert_eq!(
            refused(doc! { "url": "http://h", "queryArrayFormat": "pipes" }).await,
            "Invalid value for queryArrayFormat. Allowed values are [json, repeat, brackets, comma]."
        );
        assert_eq!(form_encoded("a b&c=d/é*-._~"), "a+b%26c%3Dd%2F%C3%A9*-._%7E");
        assert_eq!(path_encoded("a b&c=d/é*-._~"), "a%20b%26c%3Dd%2F%C3%A9%2A-._~");
    }

    #[tokio::test]
    async fn who_asks_is_a_header_or_a_value_of_the_query() {
        let with = |auth: Document| async move {
            built(doc! { "url": "http://h/x?a=1", "headers": { "Authorization": "old" }, "auth": auth }).await
        };
        let basic = with(doc! { "type": "basic", "username": "ada", "password": "s3:cret" }).await;
        assert_eq!(header(&basic, "authorization"), Some("Basic YWRhOnMzOmNyZXQ="));
        assert!(!basic.headers.contains_key("Authorization"), "the header of the call gives way");
        assert_eq!(header(&with(doc! { "username": "ada" }).await, "authorization"), Some("Basic YWRhOg=="));
        assert_eq!(header(&with(doc! { "type": "bearer", "token": "t0k" }).await, "authorization"), Some("Bearer t0k"));
        assert_eq!(header(&with(doc! { "token": "t0k", "prefix": "Token" }).await, "authorization"), Some("Token t0k"));
        assert_eq!(
            header(&with(doc! { "type": "Bearer", "token": "t0k", "prefix": "" }).await, "authorization"),
            Some("t0k")
        );
        assert_eq!(basic.credentials.as_deref(), Some("authorization"));
        let key = with(doc! { "type": "apiKey", "name": "X-Api-Key", "value": "k 1" }).await;
        assert_eq!(key.credentials.as_deref(), Some("X-Api-Key"));
        assert_eq!(
            (header(&key, "X-Api-Key"), header(&key, "Authorization"), key.url.as_str()),
            (Some("k 1"), Some("old"), "http://h/x?a=1")
        );
        let in_query = with(doc! { "type": "apiKey", "key": "api key", "value": "k&1", "in": "query" }).await;
        assert_eq!((in_query.url.as_str(), &in_query.credentials), ("http://h/x?a=1&api+key=k%261", &None));
        assert_eq!(header(&with(doc! { "name": "x-key", "value": 12345 }).await, "x-key"), Some("12345"));
        // A token of OAuth 2 is asked for when the request leaves.
        let oauth = with(doc! { "type": "oauth2", "tokenUrl": "http://id/token", "clientId": "app" }).await;
        assert!(oauth.oauth.is_some() && header(&oauth, "Authorization") == Some("old"));
        assert!(with(doc! { "tokenUrl": "http://id/token", "clientId": "app" }).await.oauth.is_some());

        for (auth, message) in [
            (bson!("ada:secret"), "Please provide auth as object."),
            (bson!({}), "Invalid value for auth.type. Allowed values are [basic, bearer, apiKey, oauth2]."),
            (
                bson!({ "type": "digest" }),
                "Invalid value for auth.type. Allowed values are [basic, bearer, apiKey, oauth2].",
            ),
            (bson!({ "type": "bearer" }), "Please provide auth.token as string."),
            (bson!({ "type": "bearer", "token": true }), "Please provide auth.token as string."),
            (bson!({ "type": "apiKey", "value": "k" }), "Please provide auth.name as string."),
            (bson!({ "type": "apiKey", "name": "x-key" }), "Please provide auth.value as string."),
            (
                bson!({ "type": "apiKey", "name": "x-key", "value": "k", "in": "cookie" }),
                "Invalid value for auth.in. Allowed values are [header, query].",
            ),
            (bson!({ "type": "oauth2", "clientId": "app" }), "Please provide auth.tokenUrl as string."),
            (bson!({ "type": "oauth2", "tokenUrl": "http://id/token" }), "Please provide auth.clientId as string."),
        ] {
            assert_eq!(refused(doc! { "url": "http://h", "auth": auth.clone() }).await, message, "{auth}");
        }
    }

    #[tokio::test]
    async fn the_body_is_written_in_the_form_the_call_names() {
        let post = |more: Document| async move {
            let mut call = doc! { "url": "http://h/x", "method": "POST" };
            call.extend(more);
            built(call).await
        };
        // A form.
        let fields = doc! { "grant type": "client_credentials", "scope": ["a", "b c"], "meta": { "k": 1 }, "empty": null, "count": 3, "on": true, "gone": Bson::Undefined };
        let form = post(doc! { "bodyType": "form", "body": fields.clone() }).await;
        assert_eq!(
            text(&form),
            "grant+type=client_credentials&scope=a&scope=b+c&meta=%7B%22k%22%3A1%7D&empty=&count=3&on=true"
        );
        assert_eq!(header(&form, "content-type"), Some("application/x-www-form-urlencoded"));
        // The content type of the call says the same.
        let by_header = post(
            doc! { "body": fields, "headers": { "Content-Type": "application/x-www-form-urlencoded; charset=utf-8" } },
        )
        .await;
        assert_eq!(text(&by_header), text(&form));
        assert_eq!(header(&by_header, "Content-Type"), Some("application/x-www-form-urlencoded; charset=utf-8"));
        assert_eq!(text(&post(doc! { "bodyType": "form", "body": "a=1&b=2" }).await), "a=1&b=2");
        assert_eq!(text(&post(doc! { "bodyType": "form" }).await), "");
        // A text, XML.
        let plain = post(doc! { "body": "hello" }).await;
        assert_eq!((text(&plain), header(&plain, "content-type")), ("hello", Some("text/plain; charset=utf-8")));
        let xml = post(doc! { "bodyType": "xml", "body": "<a>é</a>" }).await;
        assert_eq!((text(&xml), header(&xml, "content-type")), ("<a>é</a>", Some("application/xml; charset=utf-8")));
        let soap = post(doc! { "bodyType": "xml", "body": "<e/>", "headers": { "content-type": "text/xml" } }).await;
        assert_eq!(header(&soap, "content-type"), Some("text/xml"));
        assert_eq!(text(&post(doc! { "bodyType": "text" }).await), "");
        // JSON which is written already.
        let written = post(doc! { "bodyType": "json", "body": "{\"a\": 1}" }).await;
        assert_eq!((text(&written), header(&written, "content-type")), ("{\"a\": 1}", Some("application/json")));
        // An empty text is no body : JSON has its empty object then.
        assert_eq!(text(&post(doc! { "body": "" }).await), "");
        assert_eq!(text(&post(doc! { "bodyType": "json", "body": "" }).await), "{}");

        for (more, message) in [
            (
                doc! { "bodyType": "yaml" },
                "Invalid value for bodyType. Allowed values are [json, form, multipart, text, xml, binary].",
            ),
            (
                doc! { "bodyType": 5 },
                "Invalid value for bodyType. Allowed values are [json, form, multipart, text, xml, binary].",
            ),
            (doc! { "bodyType": "form", "body": [1] }, "Please provide body as object when bodyType is 'form'."),
            (doc! { "bodyType": "text", "body": { "a": 1 } }, "Please provide body as string when bodyType is 'text'."),
            (doc! { "bodyType": "xml", "body": [1] }, "Please provide body as string when bodyType is 'xml'."),
            (
                doc! { "bodyType": "multipart", "body": "a=1" },
                "Please provide body as object when bodyType is 'multipart'.",
            ),
            (doc! { "bodyType": "multipart" }, "Please provide body as object when bodyType is 'multipart'."),
            (
                doc! { "bodyType": "binary", "body": { "a": 1 } },
                "Please provide body as bytes (a Buffer, Base64 text, or { file }) when bodyType is 'binary'.",
            ),
            (
                doc! { "bodyType": "binary", "body": [1] },
                "Please provide body as bytes (a Buffer, Base64 text, or { file }) when bodyType is 'binary'.",
            ),
        ] {
            assert_eq!(
                refused({
                    let mut call = doc! { "url": "http://h/x", "method": "POST" };
                    call.extend(more.clone());
                    call
                })
                .await,
                message,
                "{more}"
            );
        }
    }

    #[tokio::test]
    async fn bytes_are_sent_as_the_bytes_they_are() {
        let bytes = |sent: &Sent| match &sent.body {
            Body::Bytes(bytes) => bytes.clone(),
            Body::Text(text) => panic!("the text {text}"),
        };
        let binary = Bson::Binary(bson::Binary {
            subtype: bson::spec::BinarySubtype::Generic,
            bytes: vec![0, 159, 146, 150, 255],
        });
        let buffer = built(doc! { "url": "http://h/x", "method": "PUT", "body": binary }).await;
        assert_eq!(bytes(&buffer), [0, 159, 146, 150, 255]);
        assert_eq!(header(&buffer, "content-type"), Some("application/octet-stream"));
        let frame = buffer.frame();
        assert_eq!((frame.get_str("body").ok(), frame.get_str("bodyBase64").ok()), (Some(""), Some("AJ+Slv8=")));
        // A text is the Base64 of the bytes ; a `Buffer` as JSON writes it is its bytes.
        let base64 = built(doc! { "url": "http://h/x", "method": "PUT", "bodyType": "binary", "body": "AJ+Slv8=", "headers": { "content-type": "image/png" } }).await;
        assert_eq!((bytes(&base64), header(&base64, "content-type")), (vec![0, 159, 146, 150, 255], Some("image/png")));
        let json = built(doc! { "url": "http://h/x", "method": "PUT", "bodyType": "binary", "body": { "type": "Buffer", "data": [1, 2, 255] } }).await;
        assert_eq!(bytes(&json), [1, 2, 255]);
        assert_eq!(
            bytes(&built(doc! { "url": "http://h/x", "method": "PUT", "bodyType": "binary" }).await),
            Vec::<u8>::new()
        );
        // A file of the folder of the uploads, by its place there, however the place is written.
        for place in ["reports/a.pdf", "uploads/reports/a.pdf", "/uploads/reports/a.pdf", "./reports/../reports/a.pdf"]
        {
            let file =
                built(doc! { "url": "http://h/x", "method": "PUT", "bodyType": "binary", "body": { "file": place } })
                    .await;
            assert_eq!(
                (bytes(&file), header(&file, "content-type")),
                (b"%PDF-1.7 \xff\xfe".to_vec(), Some("application/pdf")),
                "{place}"
            );
        }
        let folder = uploads();
        let whole = folder.path().join("reports/a.pdf").display().to_string();
        let file = Sent::of(folder.path(), &doc! { "url": "http://h/x", "method": "PUT", "bodyType": "binary", "body": { "file": whole, "contentType": "application/x-pdf" } })
            .await
            .expect("a request");
        assert_eq!(
            (bytes(&file), header(&file, "content-type")),
            (b"%PDF-1.7 \xff\xfe".to_vec(), Some("application/x-pdf"))
        );
        // A file a form sent to a custom API, as the API finds it.
        let sent_by_form = doc! {
            "fieldname": "files", "originalname": "scan.png", "encoding": "7bit", "mimetype": "image/png", "destination": "/srv/am/uploads",
            "filename": "0123456789abcdef0123456789abcdef", "path": "/srv/am/uploads/0123456789abcdef0123456789abcdef", "size": 14,
        };
        let uploaded =
            built(doc! { "url": "http://h/x", "method": "PUT", "bodyType": "binary", "body": sent_by_form }).await;
        assert_eq!(
            (bytes(&uploaded), header(&uploaded, "content-type")),
            (b"sent by a form".to_vec(), Some("image/png"))
        );

        // Nothing outside the folder of the uploads is read.
        for place in ["../secret", "/etc/passwd", "uploads/../../secret", "", "uploads/", "."] {
            assert_eq!(
                refused(doc! { "url": "http://h/x", "method": "PUT", "bodyType": "binary", "body": { "file": place } })
                    .await,
                format!("'{place}' is not in the folder of the uploads."),
                "{place}"
            );
        }
        assert_eq!(
            refused(doc! { "url": "http://h/x", "method": "PUT", "bodyType": "binary", "body": { "file": "reports/none.pdf" } }).await,
            "The file 'reports/none.pdf' is not in the folder of the uploads."
        );
        assert_eq!(
            refused(doc! { "url": "http://h/x", "method": "PUT", "bodyType": "binary", "body": { "file": "reports" } })
                .await,
            "'reports' is no file."
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_link_which_leads_out_of_the_folder_of_the_uploads_is_not_followed() {
        let outside = tempfile::tempdir().expect("a folder");
        std::fs::write(outside.path().join("secret"), b"secret").expect("a file");
        let folder = uploads();
        std::os::unix::fs::symlink(outside.path().join("secret"), folder.path().join("link")).expect("a link");
        std::os::unix::fs::symlink(outside.path(), folder.path().join("out")).expect("a link");
        for place in ["link", "out/secret"] {
            let refused = Sent::of(
                folder.path(),
                &doc! { "url": "http://h/x", "method": "PUT", "bodyType": "binary", "body": { "file": place } },
            )
            .await;
            let Err(Thrown::Errors(errors)) = refused else { panic!("{place} is read") };
            assert_eq!(
                errors[0].get_str("message").ok(),
                Some(format!("'{place}' is not in the folder of the uploads.").as_str())
            );
        }
    }

    #[tokio::test]
    async fn a_form_of_several_parts_carries_fields_and_files() {
        let binary = Bson::Binary(bson::Binary { subtype: bson::spec::BinarySubtype::Generic, bytes: vec![1, 2, 255] });
        let request = built(doc! {
            "url": "http://h/upload", "method": "POST", "bodyType": "multipart",
            "headers": { "Content-Type": "application/json" },
            "body": {
                "title": "Report \"Q3\"", "count": 3, "draft": false, "nothing": null, "gone": Bson::Undefined,
                "tags": ["a", "b"],
                "meta": { "author": "ada" },
                "document": { "file": "reports/a.pdf" },
                "renamed": { "file": "uploads/reports/a.pdf", "fileName": "q3 \"final\".pdf", "contentType": "application/x-pdf" },
                "note": { "content": "héllo", "fileName": "note.txt" },
                "data": { "content": "AQL/", "encoding": "base64", "fileName": "data.bin" },
                "settings": { "content": "{\"a\":1}", "contentType": "application/json" },
                "raw": binary,
            },
        })
        .await;
        let content_type = header(&request, "content-type").expect("a content type").to_owned();
        assert!(
            !request.headers.contains_key("Content-Type"),
            "the content type of a form of several parts is its own"
        );
        let boundary = content_type.strip_prefix("multipart/form-data; boundary=").expect("a boundary");
        assert!(boundary.starts_with("----AMFormBoundary") && boundary.len() == 42, "{boundary}");
        let Body::Bytes(body) = &request.body else { panic!("bytes") };
        let line = |text: &str| format!("--{boundary}\r\n{text}\r\n");
        let mut expected: Vec<u8> = Vec::new();
        expected.extend(line("Content-Disposition: form-data; name=\"title\"\r\n\r\nReport \"Q3\"").into_bytes());
        expected.extend(line("Content-Disposition: form-data; name=\"count\"\r\n\r\n3").into_bytes());
        expected.extend(line("Content-Disposition: form-data; name=\"draft\"\r\n\r\nfalse").into_bytes());
        expected.extend(line("Content-Disposition: form-data; name=\"nothing\"\r\n\r\n").into_bytes());
        expected.extend(line("Content-Disposition: form-data; name=\"tags\"\r\n\r\na").into_bytes());
        expected.extend(line("Content-Disposition: form-data; name=\"tags\"\r\n\r\nb").into_bytes());
        expected.extend(line("Content-Disposition: form-data; name=\"meta\"\r\nContent-Type: application/json\r\n\r\n{\"author\":\"ada\"}").into_bytes());
        expected.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"document\"; filename=\"a.pdf\"\r\nContent-Type: application/pdf\r\n\r\n").into_bytes());
        expected.extend(b"%PDF-1.7 \xff\xfe\r\n");
        expected.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"renamed\"; filename=\"q3 %22final%22.pdf\"\r\nContent-Type: application/x-pdf\r\n\r\n").into_bytes());
        expected.extend(b"%PDF-1.7 \xff\xfe\r\n");
        expected.extend(line("Content-Disposition: form-data; name=\"note\"; filename=\"note.txt\"\r\nContent-Type: text/plain\r\n\r\nhéllo").into_bytes());
        expected.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"data\"; filename=\"data.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n").into_bytes());
        expected.extend(b"\x01\x02\xff\r\n");
        expected.extend(
            line(
                "Content-Disposition: form-data; name=\"settings\"\r\nContent-Type: application/json\r\n\r\n{\"a\":1}",
            )
            .into_bytes(),
        );
        expected.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"raw\"; filename=\"raw\"\r\nContent-Type: application/octet-stream\r\n\r\n").into_bytes());
        expected.extend(b"\x01\x02\xff\r\n");
        expected.extend(format!("--{boundary}--\r\n").into_bytes());
        assert_eq!(String::from_utf8_lossy(body), String::from_utf8_lossy(&expected));
        assert_eq!(body, &expected);
        let frame = request.frame();
        assert_eq!(am_value::base64::decode_like_node(frame.get_str("bodyBase64").expect("bytes")), expected);

        // The files a form sent, handed on as they came, and the kind of parts the call names.
        let handed_on = built(doc! {
            "url": "http://h/upload", "method": "POST", "headers": { "content-type": "Multipart/Related; type=\"application/json\"" },
            "body": { "files": [{ "fieldname": "files", "originalname": "scan.png", "mimetype": "", "filename": "0123456789abcdef0123456789abcdef", "path": "/elsewhere/uploads/0123456789abcdef0123456789abcdef", "size": 14 }] },
        })
        .await;
        let content_type = header(&handed_on, "content-type").expect("a content type");
        let boundary = content_type.strip_prefix("multipart/related; boundary=").expect("the kind of the call");
        let Body::Bytes(body) = &handed_on.body else { panic!("bytes") };
        assert_eq!(
            String::from_utf8_lossy(body),
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"scan.png\"\r\nContent-Type: image/png\r\n\r\nsent by a form\r\n--{boundary}--\r\n"
            )
        );
        assert_eq!(
            refused(doc! { "url": "http://h/upload", "method": "POST", "bodyType": "multipart", "body": { "a": { "file": "none.txt" } } }).await,
            "The file 'none.txt' is not in the folder of the uploads."
        );
        assert_eq!(
            refused(doc! { "url": "http://h/upload", "method": "POST", "bodyType": "multipart", "body": { "a": { "content": "x", "encoding": "hex" } } }).await,
            "Invalid value for encoding. Allowed values are [utf8, base64]."
        );
    }

    #[test]
    fn a_redirect_is_followed_as_a_browser_follows_it() {
        let request = || Sent {
            method: "POST".to_owned(),
            url: "https://one.example.com/a/b?x=1".to_owned(),
            headers: doc! { "Authorization": "Bearer t", "cookie": "a=1", "content-type": "application/json", "x-own": "1" },
            body: Body::Text("{}".to_owned()),
            timeout: bson!(1000),
            oauth: None,
            credentials: None,
        };
        // The same server : the request stays what it is after a 307 or a 308, and is a GET after the others.
        for status in [307, 308] {
            let mut sent = request();
            sent.follow(status, "../c?y=2").expect("followed");
            assert_eq!(
                (sent.method.as_str(), sent.url.as_str(), &sent.body),
                ("POST", "https://one.example.com/c?y=2", &Body::Text("{}".to_owned()))
            );
            assert_eq!(sent.headers.len(), 4);
        }
        for status in [301, 302, 303] {
            let mut sent = request();
            sent.follow(status, "/c").expect("followed");
            assert_eq!(
                (sent.method.as_str(), sent.url.as_str(), &sent.body),
                ("GET", "https://one.example.com/c", &Body::Text(String::new()))
            );
            assert_eq!(sent.headers, doc! { "Authorization": "Bearer t", "cookie": "a=1", "x-own": "1" });
        }
        // What is no POST stays what it is after a 301 or a 302, and a HEAD after a 303 too.
        for (method, status, expected) in [
            ("PUT", 301, "PUT"),
            ("DELETE", 302, "DELETE"),
            ("PUT", 303, "GET"),
            ("HEAD", 303, "HEAD"),
            ("GET", 302, "GET"),
        ] {
            let mut sent = Sent { method: method.to_owned(), ..request() };
            sent.follow(status, "c").expect("followed");
            assert_eq!(
                (sent.method.as_str(), sent.url.as_str()),
                (expected, "https://one.example.com/a/c"),
                "{method} {status}"
            );
        }
        // Another server is not told who asks : another name, another port, another scheme.
        for location in [
            "https://two.example.com/c",
            "https://one.example.com:8443/c",
            "http://one.example.com/c",
            "//two.example.com/c",
        ] {
            let mut sent = request();
            sent.oauth = oauth::Asked::of(&doc! { "tokenUrl": "http://id/token", "clientId": "app" }, None).ok();
            sent.follow(307, location).expect("followed");
            assert_eq!(sent.headers, doc! { "content-type": "application/json", "x-own": "1" }, "{location}");
            assert!(sent.oauth.is_none());
            // Neither with the header `auth` set, nor by the name the call gave the first server.
            let mut sent = request();
            sent.headers.insert("X-Api-Key", "k1");
            sent.headers.insert("Host", "one.internal");
            sent.credentials = Some("x-api-key".to_owned());
            sent.follow(307, location).expect("followed");
            assert_eq!(sent.headers, doc! { "content-type": "application/json", "x-own": "1" }, "{location}");
            assert!(sent.credentials.is_none());
        }
        // The same server is still told.
        let mut sent = request();
        sent.headers.insert("X-Api-Key", "k1");
        sent.credentials = Some("X-Api-Key".to_owned());
        sent.follow(307, "/c").expect("followed");
        assert_eq!(
            (sent.headers.get_str("X-Api-Key").ok(), sent.credentials.as_deref()),
            (Some("k1"), Some("X-Api-Key"))
        );
        for location in ["ftp://one.example.com/c", "mailto:a@b.co", "http://"] {
            let mut sent = request();
            let Err(Thrown::Exception(exception)) = sent.follow(302, location) else {
                panic!("{location} leads nowhere")
            };
            assert_eq!(
                exception.message,
                format!("The redirect of https://one.example.com/a/b?x=1 leads to '{location}', which is no address.")
            );
        }
        let mut nowhere = Sent { url: "not an address".to_owned(), ..request() };
        assert!(nowhere.follow(302, "/c").is_err());
    }

    #[test]
    fn the_kind_of_a_file_is_told_by_the_end_of_its_name() {
        assert_eq!(mime_of("a.PDF"), Some("application/pdf"));
        assert_eq!(mime_of("archive.tar.gz"), Some("application/gzip"));
        assert_eq!(mime_of("photo.jpeg"), Some("image/jpeg"));
        assert_eq!(mime_of("noending"), None);
        assert_eq!(mime_of("a.unknown"), None);
        assert_eq!(ending_of("application/pdf"), Some(".pdf"));
        assert_eq!(ending_of(" Image/JPEG ; q=1"), Some(".jpg"));
        assert_eq!(ending_of("text/xml; charset=utf-8"), Some(".xml"));
        assert_eq!(ending_of("application/octet-stream"), None);
        assert_eq!(ending_of(""), None);
        // Every ending which is given for a kind leads back to that kind, or to one which is the same.
        for kind in [
            "application/pdf",
            "application/json",
            "application/zip",
            "text/csv",
            "image/png",
            "image/jpeg",
            "video/mp4",
        ] {
            let ending = ending_of(kind).expect("an ending");
            assert_eq!(mime_of(&format!("file{ending}")), Some(kind), "{kind}");
        }
    }
}
