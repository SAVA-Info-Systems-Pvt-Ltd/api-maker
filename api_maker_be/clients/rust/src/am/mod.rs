//! The library of `g` in Rust : the calls of `g.sys` with their types (`typed.rs`, written from `types.ts`), the
//! values of JSON and the errors. The app gets `g` from [`crate::G`] : what a call takes is a type of its own
//! ([`GetAll`], [`GetById`], [`Query`]…), what it answers has a type : rows are a `Vec<Value>`. The values are plain
//! JSON ([`Value`] of `serde_json`) ; a row is read as a struct of the app with [`To`].

pub use serde_json::{self, Map, Value, json};

/// What every type a call takes is, besides its keys : a value of JSON, and made of one.
macro_rules! taken {
    ($name:ident) => {
        impl From<$name> for Value {
            fn from(taken: $name) -> Self {
                Self::Object(taken.0)
            }
        }

        /// The keys of an object of JSON, as they are : what a request brought, or what `json!` wrote.
        impl From<Value> for $name {
            fn from(keys: Value) -> Self {
                match keys {
                    Value::Object(keys) => Self(keys),
                    _ => Self::default(),
                }
            }
        }

        /// Written as the object of JSON it is : also inside `json!`.
        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                self.0.serialize(serializer)
            }
        }
    };
}

/// What every struct a call answers is, besides its fields : the value of JSON it was answered as.
macro_rules! given {
    ($name:ident) => {
        impl From<$name> for Value {
            fn from(given: $name) -> Self {
                given.raw
            }
        }

        /// Written as the object of JSON it was answered as : also inside `json!`.
        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                self.raw.serialize(serializer)
            }
        }
    };
}

mod typed;

pub use typed::*;

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, Once, OnceLock};

// ───────────────────────────────────────── errors ─────────────────────────────────────────

/// Errors : what a call of `g.sys` answers when it fails, and what `main` returns to answer with errors.
/// Any error converts into it, so `?` works on everything.
#[derive(Debug, Clone, PartialEq)]
pub struct Errors {
    /// The errors : objects with a `code` and a `message`.
    pub list: Vec<Value>,
}

impl Errors {
    /// The message of the first error.
    #[must_use]
    pub fn message(&self) -> String {
        match self.list.first().and_then(|error| error.get("message")) {
            Some(Value::String(message)) => message.clone(),
            Some(other) => other.to_string(),
            None => "Error in code.".to_owned(),
        }
    }

    /// The code of the first error.
    #[must_use]
    pub fn code(&self) -> u64 {
        self.list.first().and_then(|error| error.get("code")).and_then(Value::as_u64).unwrap_or(500)
    }
}

impl std::fmt::Display for Errors {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message())
    }
}

impl<E: std::error::Error> From<E> for Errors {
    fn from(error: E) -> Self {
        let message = error.to_string();
        Self { list: vec![json!({ "code": 500, "message": message, "stack": [message] })] }
    }
}

impl Errors {
    /// The errors, each with what it says : its code, its message, its field, its type.
    #[must_use]
    pub fn details(&self) -> Vec<ResponseError> {
        self.list.iter().cloned().map(ResponseError::of).collect()
    }
}

/// An error the API answers with : `return Err(am::fail(409, "The order is closed."))`.
pub fn fail(code: u16, message: impl Into<String>) -> Errors {
    Errors { list: vec![json!({ "code": code, "message": message.into() })] }
}

// ───────────────────────────────────────── bytes ─────────────────────────────────────────

/// Bytes which are the answer of the API as they are (a picture a proxy of files sends) : what `main` returns, or
/// what [`Response::set_output`] is given, under the kind of content the code names. A value of JSON has nothing
/// which stands for bytes : this is the form the runner hands them over in.
///
/// ```ignore
/// pub fn main(g: &mut G) -> Result<Value, Errors> {
///     g.res.set_content_type("image/png");
///     Ok(am::bytes(std::fs::read("logo.png")?))
/// }
/// ```
#[must_use]
pub fn bytes(bytes: impl AsRef<[u8]>) -> Value {
    json!({ "$am": "b", "v": base64(bytes.as_ref()) })
}

/// The text of bytes in base64, with its padding.
fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let at = |index: usize| u32::from(chunk.get(index).copied().unwrap_or(0));
        let three = (at(0) << 16) | (at(1) << 8) | at(2);
        for (index, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            let letter = LETTERS[((three >> shift) & 63) as usize];
            text.push(if index <= chunk.len() { char::from(letter) } else { '=' });
        }
    }
    text
}

// ───────────────────────────────────────── what a call is given ─────────────────────────────────────────

/// What [`Sys::call`] can be given : one value (`json!({ … })`), several (a tuple or a `Vec`), or nothing (`()`).
pub trait Args {
    /// The arguments of the call.
    fn into_args(self) -> Vec<Value>;
}

impl Args for Value {
    fn into_args(self) -> Vec<Value> {
        vec![self]
    }
}

impl Args for &Value {
    fn into_args(self) -> Vec<Value> {
        vec![self.clone()]
    }
}

impl Args for &str {
    fn into_args(self) -> Vec<Value> {
        vec![Value::String(self.to_owned())]
    }
}

impl Args for String {
    fn into_args(self) -> Vec<Value> {
        vec![Value::String(self)]
    }
}

impl Args for Vec<Value> {
    fn into_args(self) -> Vec<Value> {
        self
    }
}

impl Args for () {
    fn into_args(self) -> Vec<Value> {
        Vec::new()
    }
}

impl<A: Into<Value>, B: Into<Value>> Args for (A, B) {
    fn into_args(self) -> Vec<Value> {
        vec![self.0.into(), self.1.into()]
    }
}

impl<A: Into<Value>, B: Into<Value>, C: Into<Value>> Args for (A, B, C) {
    fn into_args(self) -> Vec<Value> {
        vec![self.0.into(), self.1.into(), self.2.into()]
    }
}

// ───────────────────────────────────────── what a call answers ─────────────────────────────────────────

/// Reads what the backend answers as what a call gives, and makes what a call sends.
#[allow(dead_code, reason = "what the written calls read with : which of them, types.ts says")]
mod read {
    use super::{Map, Value};

    /// The arguments of a call : what was left out after the last one which was given is not sent.
    pub(crate) fn given(mut args: Vec<Value>) -> Vec<Value> {
        while args.last().is_some_and(Value::is_null) {
            args.pop();
        }
        args
    }

    /// A list of names which can be left out : nothing for an empty one.
    pub(crate) fn listed(names: &[&str]) -> Value {
        if names.is_empty() { Value::Null } else { Value::from(names) }
    }

    /// The object at a key of an object, made when none is there : `queryParams` of a get all.
    pub(crate) fn under<'a>(of: &'a mut Map<String, Value>, key: &str) -> &'a mut Map<String, Value> {
        let inner = of.entry(key.to_owned()).or_insert_with(|| Value::Object(Map::new()));
        if !inner.is_object() {
            *inner = Value::Object(Map::new());
        }
        match inner {
            Value::Object(inner) => inner,
            _ => unreachable!("it was just made an object"),
        }
    }

    /// A row : nothing when what was answered is no object.
    pub(crate) fn into_row(answered: Value) -> Option<Value> {
        answered.is_object().then_some(answered)
    }

    /// A list as it was answered : an empty one for what is none.
    pub(crate) fn into_values(answered: Value) -> Vec<Value> {
        match answered {
            Value::Array(items) => items,
            _ => Vec::new(),
        }
    }

    /// A list of what `one` reads of each item.
    pub(crate) fn into_list<T>(answered: Value, one: impl FnMut(Value) -> T) -> Vec<T> {
        into_values(answered).into_iter().map(one).collect()
    }

    /// The texts of a list : what is no text among them is left out.
    pub(crate) fn into_texts(answered: Value) -> Vec<String> {
        into_values(answered).into_iter().filter_map(into_text_or_none).collect()
    }

    /// A text : nothing when what was answered is none.
    pub(crate) fn into_text_or_none(answered: Value) -> Option<String> {
        match answered {
            Value::String(text) => Some(text),
            _ => None,
        }
    }

    /// A text : an empty one when what was answered is none.
    pub(crate) fn into_text(answered: Value) -> String {
        into_text_or_none(answered).unwrap_or_default()
    }

    pub(crate) fn into_whole(answered: Value) -> i64 {
        whole(&answered)
    }

    pub(crate) fn into_number(answered: Value) -> f64 {
        number(&answered)
    }

    pub(crate) fn into_flag(answered: Value) -> bool {
        flag(&answered)
    }

    /// The text a value is : an empty one when it is none.
    pub(crate) fn text(value: &Value) -> String {
        value.as_str().unwrap_or_default().to_owned()
    }

    pub(crate) fn text_or_none(value: &Value) -> Option<String> {
        value.as_str().map(str::to_owned)
    }

    /// The whole number a value is, when it is a number : a number with a part after its point without that part.
    pub(crate) fn whole_or_none(value: &Value) -> Option<i64> {
        #[allow(clippy::cast_possible_truncation, reason = "a count, a status code")]
        value.as_i64().or_else(|| value.as_f64().map(|number| number as i64))
    }

    /// The whole number a value is : 0 when it is no number.
    pub(crate) fn whole(value: &Value) -> i64 {
        whole_or_none(value).unwrap_or(0)
    }

    pub(crate) fn number_or_none(value: &Value) -> Option<f64> {
        value.as_f64()
    }

    pub(crate) fn number(value: &Value) -> f64 {
        value.as_f64().unwrap_or(0.0)
    }

    pub(crate) fn flag_or_none(value: &Value) -> Option<bool> {
        value.as_bool()
    }

    /// Whether a value is true.
    pub(crate) fn flag(value: &Value) -> bool {
        value.as_bool().unwrap_or(false)
    }

    /// The items of a list : none for what is no list.
    pub(crate) fn values(value: &Value) -> Vec<Value> {
        value.as_array().cloned().unwrap_or_default()
    }

    pub(crate) fn texts(value: &Value) -> Vec<String> {
        value.as_array().map(|items| items.iter().filter_map(text_or_none).collect()).unwrap_or_default()
    }

    /// A list of what `one` reads of each item of a list.
    pub(crate) fn list<T>(value: &Value, one: impl FnMut(Value) -> T) -> Vec<T> {
        values(value).into_iter().map(one).collect()
    }
}

/// What a save answers : the row which was saved when one row was given, the rows when a list was. A save made with
/// `return_data: Some(false)` answers how many rows it saved, and no row.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    /// What the API answered, as it is : an object for one row, a list for several.
    pub raw: Value,
}

impl Saved {
    /// What the backend answered, as this.
    #[must_use]
    pub fn of(raw: Value) -> Self {
        Self { raw }
    }

    /// Whether several rows were saved : a list was given.
    #[must_use]
    pub fn is_list(&self) -> bool {
        self.raw.is_array()
    }

    /// The saved row : the first one when several were saved, nothing when none was or the save answered how many
    /// it saved.
    #[must_use]
    pub fn row(&self) -> Option<&Value> {
        match &self.raw {
            _ if self.is_count() => None,
            Value::Array(rows) => rows.first().filter(|row| row.is_object()),
            row => row.is_object().then_some(row),
        }
    }

    /// The saved rows : one when one row was saved, none when the save answered how many it saved.
    #[must_use]
    pub fn rows(&self) -> Vec<&Value> {
        match &self.raw {
            _ if self.is_count() => Vec::new(),
            Value::Array(rows) => rows.iter().filter(|row| row.is_object()).collect(),
            row if row.is_object() => vec![row],
            _ => Vec::new(),
        }
    }

    /// Whether the save answered how many rows it saved, and no row (`return_data: Some(false)`).
    #[must_use]
    pub fn is_count(&self) -> bool {
        self.raw.as_object().is_some_and(|answer| answer.len() == 1 && answer.contains_key("savedRowsCount"))
    }

    /// How many rows were saved : what a save with `return_data: Some(false)` answers, the rows answered otherwise.
    #[must_use]
    pub fn saved_rows_count(&self) -> i64 {
        match self.raw.get("savedRowsCount").and_then(Value::as_i64) {
            Some(count) if self.is_count() => count,
            _ => i64::try_from(self.rows().len()).unwrap_or(i64::MAX),
        }
    }
}

impl From<Saved> for Value {
    fn from(saved: Saved) -> Self {
        saved.raw
    }
}

impl serde::Serialize for Saved {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.raw.serialize(serializer)
    }
}

/// Reads a value of JSON as a type of the code : a row as a struct whose fields are its columns
/// (`#[derive(serde::Deserialize)]`).
///
/// ```ignore
/// let products: Vec<Product> = g.sys.db.get_all(GetAll::new("mongodb", "shop", "products"))?.to()?;
/// ```
pub trait To {
    /// The value as a `T`.
    ///
    /// # Errors
    ///
    /// What the value has which a `T` has not, in the words of `serde`.
    fn to<T: serde::de::DeserializeOwned>(self) -> Result<T, Errors>;
}

impl To for Value {
    fn to<T: serde::de::DeserializeOwned>(self) -> Result<T, Errors> {
        Ok(serde_json::from_value(self)?)
    }
}

impl To for &Value {
    fn to<T: serde::de::DeserializeOwned>(self) -> Result<T, Errors> {
        Ok(T::deserialize(self)?)
    }
}

impl To for Vec<Value> {
    fn to<T: serde::de::DeserializeOwned>(self) -> Result<T, Errors> {
        Value::Array(self).to()
    }
}

impl To for Option<Value> {
    fn to<T: serde::de::DeserializeOwned>(self) -> Result<T, Errors> {
        self.unwrap_or(Value::Null).to()
    }
}

/// The request (`g.req`) : the object of JSON it is (`g.req["added"] = json!(1)`), with a method for each key it is
/// known to have (`g.req.body()`, `g.req.query_mut()`). What code puts into it is the request of what runs after it.
///
/// Each of its parts (`body`, `headers`, `auth`…) is read from the JSON it came as when the code first asks for it,
/// by its method or by its name. The request as the one value it is (`&*g.req`, `g.req.as_object()`) reads them all.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Request(Parts);

/// The answer (`g.res`) : the object of JSON it is, with a method for each key it is known to have
/// (`g.res.set_status_code(201)`, `g.res.headers_mut()["x-one"] = json!("a")`).
///
/// What an API made (`output`, for the hooks which run after it) is read from the JSON it came as when the code
/// first asks for it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response(Parts);

// ───────────────────────────────────────── the parts of the request and of the answer ─────────────────────────────────────────

static NULL: Value = Value::Null;

/// What a request or an answer came as : the names of its members in their order, and the JSON of the members which
/// came as a text of their own (every part of a request ; `output` of an answer, when an API made it). Every copy of
/// the request shares it.
#[derive(Debug, Default)]
struct Came {
    /// `the request`, or `the answer` : what an error names.
    of: &'static str,
    names: String,
    texts: Vec<u8>,
    /// Where the name and the text of each member end : each starts where the one before it ends.
    ends: Vec<(usize, usize)>,
    /// How many texts were read : what the tests of this crate count.
    #[cfg(test)]
    reads: std::sync::atomic::AtomicUsize,
}

impl Came {
    fn of(of: &'static str, names: usize, texts: usize, members: usize) -> Self {
        Self { of, names: String::with_capacity(names), texts: Vec::with_capacity(texts), ends: Vec::with_capacity(members), ..Self::default() }
    }

    /// One more member : its name, and the text it came as (none for a member which came as a value).
    fn push(&mut self, name: &str, text: &[u8]) {
        self.names.push_str(name);
        self.texts.extend_from_slice(text);
        self.ends.push((self.names.len(), self.texts.len()));
    }

    fn count(&self) -> usize {
        self.ends.len()
    }

    fn starts(&self, at: usize) -> (usize, usize) {
        at.checked_sub(1).and_then(|before| self.ends.get(before)).copied().unwrap_or((0, 0))
    }

    fn name(&self, at: usize) -> &str {
        let (from, to) = (self.starts(at).0, self.ends.get(at).map_or(0, |ends| ends.0));
        self.names.get(from..to).unwrap_or_default()
    }

    fn text(&self, at: usize) -> &[u8] {
        let (from, to) = (self.starts(at).1, self.ends.get(at).map_or(0, |ends| ends.1));
        self.texts.get(from..to).unwrap_or_default()
    }

    fn at(&self, name: &str) -> Option<usize> {
        (0..self.count()).find(|at| self.name(*at) == name)
    }

    /// The value the text of a member says. A text `serde_json` does not read (it is nested deeper than it goes) is
    /// said with the name of the member.
    fn read(&self, at: usize) -> Result<Value, String> {
        #[cfg(test)]
        {
            self.reads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            tests::READS.with(|reads| reads.set(reads.get() + 1));
        }
        serde_json::from_slice(self.text(at)).map_err(|error| format!("'{}' of {} can not be read : {error}", self.name(at), self.of))
    }

    /// The same for the code which asked for the member : what can not be read ends it as a panic of its own does,
    /// and is the error of its run.
    fn value(&self, at: usize) -> Value {
        self.read(at).unwrap_or_else(|unread| panic!("{unread}"))
    }

    /// Whether a value is what the member came as. Nothing is what a text is which can not be read.
    fn is(&self, at: usize, now: &Value) -> bool {
        self.read(at).is_ok_and(|was| ffi::same(&was, now))
    }
}

/// A request, or an answer : its members, each read when the code asks for it.
///
/// A member which is only read (`&self`) can not be changed : nothing is done with it when the code is over. One which
/// is borrowed to be changed, or set, is held against the text it came as. Once the code asks for the whole as the
/// value it is (`Deref`, `DerefMut`), every member is read.
pub(crate) struct Parts {
    came: Arc<Came>,
    /// What each member which came is, once it was read or set.
    read: Vec<OnceLock<Value>>,
    /// The members which were borrowed to be changed, or set.
    touched: Vec<bool>,
    /// What the code added, in the order it did.
    more: Map<String, Value>,
    /// The whole as one value, once it was asked for.
    whole: OnceLock<Value>,
    /// `whole` is all there is : the code was handed it to change, or put it there. (`read` and `more` are empty then.)
    one: bool,
    /// The code was handed the whole to change : any member may have changed, or be gone.
    all: bool,
}

/// What the code left of a request which is not what came.
#[derive(Debug, Default, PartialEq)]
struct LeftOfRequest {
    /// The parts which are not what they came as, and the ones which were added.
    changed: Vec<(String, Value)>,
    /// The parts the code took away.
    gone: Vec<String>,
    /// What the code left in the place of the request, when that is no object.
    instead: Option<Value>,
}

/// What became of `output` of an answer.
#[derive(Debug, Default, PartialEq)]
enum Output {
    /// The code never touched it : it is what came, or there is none.
    #[default]
    Same,
    /// What it is now : the code read it, changed it or set it.
    Now(Value),
    /// The code took it away.
    Gone,
}

/// What the code left of an answer.
#[derive(Debug, Default, PartialEq)]
struct LeftOfAnswer {
    /// Its members, in their order. `output` is among them as nothing when it is there : it goes by itself.
    members: Vec<(String, Value)>,
    output: Output,
}

/// What the request and the answer are indexed by : what a `Value` is indexed by (a text, a place in a list). The
/// module is private : the trait bounds the indexes of [`Request`] and [`Response`], and no code names it (`use
/// am::*` brings nothing of it).
mod index {
    /// What names a key.
    pub enum By<'a> {
        Name(&'a str),
        At(usize),
    }

    /// What a `Value` is indexed by : `str`, `String`, `usize`, and references to them.
    pub trait Key {
        fn by(&self) -> By<'_>;
    }

    impl Key for str {
        fn by(&self) -> By<'_> {
            By::Name(self)
        }
    }

    impl Key for String {
        fn by(&self) -> By<'_> {
            By::Name(self)
        }
    }

    impl Key for usize {
        fn by(&self) -> By<'_> {
            By::At(*self)
        }
    }

    impl<T: Key + ?Sized> Key for &T {
        fn by(&self) -> By<'_> {
            (**self).by()
        }
    }
}

use index::{By, Key};

impl Parts {
    /// The members as they came : `known` are the ones which came as values, by their places.
    fn of(came: Came, known: impl IntoIterator<Item = (usize, Value)>) -> Self {
        let count = came.count();
        let mut read: Vec<OnceLock<Value>> = (0..count).map(|_| OnceLock::new()).collect();
        for (at, value) in known {
            if let Some(part) = read.get_mut(at) {
                *part = OnceLock::from(value);
            }
        }
        Self { came: Arc::new(came), read, touched: vec![false; count], more: Map::new(), whole: OnceLock::new(), one: false, all: false }
    }

    /// One value which is all there is.
    fn one(value: Value) -> Self {
        Self { came: Arc::default(), read: Vec::new(), touched: Vec::new(), more: Map::new(), whole: OnceLock::from(value), one: true, all: true }
    }

    fn is_touched(&self, at: usize) -> bool {
        self.touched.get(at).copied().unwrap_or(false)
    }

    /// The whole as one value, to read : made of copies of what was read and of what the texts say, the members stay
    /// where they are (the code may hold them).
    fn whole(&self) -> &Value {
        self.whole.get_or_init(|| {
            let mut whole = Map::new();
            for (at, part) in self.read.iter().enumerate() {
                whole.insert(self.came.name(at).to_owned(), part.get().cloned().unwrap_or_else(|| self.came.value(at)));
            }
            for (name, value) in &self.more {
                whole.insert(name.clone(), value.clone());
            }
            Value::Object(whole)
        })
    }

    /// Makes the whole the one value which is all there is from now on : the members are moved into it. A member
    /// which can not be read leaves everything as it was, and is said.
    fn settle(&mut self) -> Result<(), String> {
        if self.one {
            return Ok(());
        }
        if self.whole.get().is_none() {
            for (at, part) in self.read.iter().enumerate() {
                if part.get().is_none() {
                    let _ = part.set(self.came.read(at)?);
                }
            }
            let mut whole = Map::new();
            for (at, part) in std::mem::take(&mut self.read).into_iter().enumerate() {
                whole.insert(self.came.name(at).to_owned(), part.into_inner().unwrap_or(Value::Null));
            }
            whole.append(&mut self.more);
            self.whole = OnceLock::from(Value::Object(whole));
        }
        self.read = Vec::new();
        self.more = Map::new();
        self.one = true;
        Ok(())
    }

    /// The whole as the one value which is all there is, for the code to change.
    fn settled(&mut self) -> &mut Value {
        if let Err(unread) = self.settle() {
            panic!("{unread}");
        }
        if self.whole.get().is_none() {
            self.whole = OnceLock::from(Value::Null);
        }
        self.whole.get_mut().unwrap_or_else(|| unreachable!("the whole was just made"))
    }

    /// A key, to read : `Value::Null` for what is not there.
    fn by(&self, key: &By<'_>) -> &Value {
        if let Some(whole) = self.whole.get() {
            return match key {
                By::Name(name) => &whole[*name],
                By::At(at) => &whole[*at],
            };
        }
        // (No whole : the members are the ones of an object, which has nothing at a place of a list.)
        let By::Name(name) = key else { return &NULL };
        match self.came.at(name) {
            Some(at) => self.read.get(at).map_or(&NULL, |part| part.get_or_init(|| self.came.value(at))),
            None => self.more.get(*name).unwrap_or(&NULL),
        }
    }

    /// A key, to change where it is : it is made when it is not there.
    fn by_mut(&mut self, key: &By<'_>) -> &mut Value {
        let name = match key {
            // Once the whole was asked for it is the request : what was read of it stays read.
            By::Name(name) if !self.one && self.whole.get().is_none() => *name,
            _ => {
                if let By::Name(name) = key
                    && let Some(touched) = self.came.at(name).and_then(|at| self.touched.get_mut(at))
                {
                    *touched = true;
                }
                let whole = self.settled();
                return match key {
                    By::Name(name) => &mut whole[*name],
                    By::At(at) => &mut whole[*at],
                };
            }
        };
        let Some(at) = self.came.at(name).filter(|at| *at < self.read.len() && *at < self.touched.len()) else {
            return self.more.entry(name).or_insert(Value::Null);
        };
        self.touched[at] = true;
        if self.read[at].get().is_none() {
            self.read[at] = OnceLock::from(self.came.value(at));
        }
        self.read[at].get_mut().unwrap_or_else(|| unreachable!("the member was just read"))
    }

    /// Sets a key : what was there is not read first.
    fn set(&mut self, name: &str, value: Value) {
        if self.one || self.whole.get().is_some() {
            *self.by_mut(&By::Name(name)) = value;
            return;
        }
        match self.came.at(name).filter(|at| *at < self.read.len() && *at < self.touched.len()) {
            Some(at) => {
                self.touched[at] = true;
                self.read[at] = OnceLock::from(value);
            }
            None => {
                self.more.insert(name.to_owned(), value);
            }
        }
    }

    /// The whole, to change : every member may be changed, or taken away, from now on.
    fn whole_mut(&mut self) -> &mut Value {
        // (Said only once the whole is there : a member which can not be read leaves everything as it was.)
        self.settled();
        self.all = true;
        self.settled()
    }

    fn into_value(mut self) -> Value {
        std::mem::take(self.settled())
    }

    /// What the code left, when it is another request (or answer) than the one its run was given
    /// (`std::mem::take`, a copy the code kept) : what that one knows of its members says nothing of what `came`, so
    /// it is one value from here on, of which every member is held against what came.
    fn of_the_run(&mut self, came: &Arc<Came>) -> Result<(), String> {
        if !Arc::ptr_eq(&self.came, came) {
            self.settle()?;
            self.came = Arc::clone(came);
            self.touched = Vec::new();
            self.all = true;
        }
        Ok(())
    }

    /// What the code left of a request which is not what `came` (what its run was given) : a part which was only
    /// read is not looked at. `Err` : what the code left can not be read.
    fn left(mut self, came: &Arc<Came>) -> Result<LeftOfRequest, String> {
        self.of_the_run(came)?;
        let mut left = LeftOfRequest::default();
        if !self.one {
            for (at, part) in self.read.iter_mut().enumerate() {
                if self.touched.get(at).copied().unwrap_or(false)
                    && let Some(now) = part.take()
                    && !self.came.is(at, &now)
                {
                    left.changed.push((self.came.name(at).to_owned(), now));
                }
            }
            left.changed.extend(std::mem::take(&mut self.more));
            return Ok(left);
        }
        match self.whole.take() {
            Some(Value::Object(whole)) => {
                let mut there = vec![false; self.came.count()];
                for (name, now) in whole {
                    match self.came.at(&name) {
                        Some(at) => {
                            if let Some(there) = there.get_mut(at) {
                                *there = true;
                            }
                            if (self.all || self.is_touched(at)) && !self.came.is(at, &now) {
                                left.changed.push((name, now));
                            }
                        }
                        None => left.changed.push((name, now)),
                    }
                }
                left.gone = there.iter().enumerate().filter(|(_, there)| !**there).map(|(at, _)| self.came.name(at).to_owned()).collect();
            }
            other => left.instead = Some(other.unwrap_or(Value::Null)),
        }
        Ok(left)
    }

    /// What the code left of an answer (`came` : what its run was given) : all of it but an `output` which came as
    /// a text and was never touched. `Err` : what the code left can not be read.
    fn answer(mut self, came: &Arc<Came>) -> Result<LeftOfAnswer, String> {
        self.of_the_run(came)?;
        let mut left = LeftOfAnswer::default();
        let member = |left: &mut LeftOfAnswer, name: String, value: Value| {
            if name == "output" {
                left.output = Output::Now(value);
                left.members.push((name, Value::Null));
            } else {
                left.members.push((name, value));
            }
        };
        if self.one {
            // What is no object is no answer : nothing is left in it.
            if let Some(Value::Object(whole)) = self.whole.take() {
                for (name, value) in whole {
                    member(&mut left, name, value);
                }
            }
            if left.output == Output::Same {
                left.output = Output::Gone;
            }
            return Ok(left);
        }
        // What was read through the whole was read : `output` goes back then, as when it is read by its name.
        let mut whole = match self.whole.take() {
            Some(Value::Object(whole)) => Some(whole),
            _ => None,
        };
        for (at, part) in self.read.iter_mut().enumerate() {
            let name = self.came.name(at);
            match part.take().or_else(|| whole.as_mut().and_then(|whole| whole.remove(name))) {
                Some(value) => member(&mut left, name.to_owned(), value),
                // (Only a member which came as a text can be unread : it stands among the others, as nothing.)
                None => left.members.push((name.to_owned(), Value::Null)),
            }
        }
        for (name, value) in std::mem::take(&mut self.more) {
            member(&mut left, name, value);
        }
        Ok(left)
    }
}

impl Default for Parts {
    /// Nothing : what `std::mem::take` leaves in the place of a request.
    fn default() -> Self {
        Self::one(Value::Null)
    }
}

impl Clone for Parts {
    /// The copy shares the texts which came, and has its own of what was read of them.
    fn clone(&self) -> Self {
        Self { came: Arc::clone(&self.came), read: self.read.clone(), touched: self.touched.clone(), more: self.more.clone(), whole: self.whole.clone(), one: self.one, all: self.all }
    }
}

impl PartialEq for Parts {
    fn eq(&self, other: &Self) -> bool {
        self.whole() == other.whole()
    }
}

impl std::fmt::Debug for Parts {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self.whole(), formatter)
    }
}

impl std::ops::Index<&str> for Parts {
    type Output = Value;

    fn index(&self, name: &str) -> &Value {
        self.by(&By::Name(name))
    }
}

impl std::ops::IndexMut<&str> for Parts {
    fn index_mut(&mut self, name: &str) -> &mut Value {
        self.by_mut(&By::Name(name))
    }
}

/// What the request and the answer are, besides the methods of their keys : the value of JSON itself.
macro_rules! context {
    ($name:ident) => {
        impl std::ops::Deref for $name {
            type Target = Value;

            fn deref(&self) -> &Value {
                self.0.whole()
            }
        }

        impl std::ops::DerefMut for $name {
            fn deref_mut(&mut self) -> &mut Value {
                self.0.whole_mut()
            }
        }

        /// A key of it, read by itself : what else it holds stays unread.
        impl<I: Key> std::ops::Index<I> for $name {
            type Output = Value;

            fn index(&self, index: I) -> &Value {
                self.0.by(&index.by())
            }
        }

        impl<I: Key> std::ops::IndexMut<I> for $name {
            fn index_mut(&mut self, index: I) -> &mut Value {
                self.0.by_mut(&index.by())
            }
        }

        impl From<$name> for Value {
            fn from(context: $name) -> Self {
                context.0.into_value()
            }
        }

        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                self.0.whole().serialize(serializer)
            }
        }
    };
}

context!(Request);
context!(Response);

// ───────────────────────────────────────── g ─────────────────────────────────────────

/// The runner a piece of code runs in, and the run : what the calls of the backend go through.
#[derive(Clone)]
struct Link {
    host: *const ffi::Host,
    ctx: *mut c_void,
    /// What the calls and the logger wrote, in order : it goes to the logs of the answer.
    logs: Arc<Mutex<Vec<Value>>>,
    /// Nobody keeps what the code logs : the logger writes nothing.
    quiet: bool,
}

// SAFETY: the two pointers are the runner's : the host is a table of functions which is never changed, and the
// context is read by the runner only. Its functions may be called from any thread : each call waits for its own
// answer.
unsafe impl Send for Link {}
// SAFETY: the same : nothing of a link is changed through a shared reference but its logs, which are locked.
unsafe impl Sync for Link {}

impl Link {
    fn host(&self) -> &ffi::Host {
        // SAFETY: the runner gives a host which outlives every run.
        unsafe { &*self.host }
    }

    /// What the runner answered, as JSON.
    fn read(&self, buffer: ffi::Buffer) -> Value {
        // SAFETY: the buffer was made by the runner, and is not freed yet : it is read where it is.
        let read = serde_json::from_slice(unsafe { buffer.as_slice() }).unwrap_or(Value::Null);
        // SAFETY: the buffer goes back to the runner which made it, once : what was read of it is a value of its own.
        unsafe { (self.host().free)(buffer) };
        read
    }

    /// What a call was answered : the value is handed to the code as it was read, nothing of it is copied.
    fn answer(&self, mut answer: Value) -> Result<Value, Errors> {
        if let Some(Value::Array(logs)) = answer.get_mut("logs").map(Value::take)
            && !logs.is_empty()
        {
            self.logs.lock().unwrap_or_else(std::sync::PoisonError::into_inner).extend(logs);
        }
        if answer.get("ok") == Some(&Value::Bool(true)) {
            return Ok(answer.get_mut("value").map_or(Value::Null, Value::take));
        }
        let list = match answer.get_mut("errors").map(Value::take) {
            Some(Value::Array(errors)) => errors,
            _ => vec![json!({ "code": 500, "message": "The backend did not say what went wrong." })],
        };
        Err(Errors { list })
    }

    /// A call which is asked for its whole answer : the errors of the API are in it.
    fn full(&self, api: &str, mut args: Vec<Value>) -> Result<Value, Errors> {
        args.push(json!({ "$full": true }));
        self.call(api, args)
    }

    fn call(&self, api: &str, args: Vec<Value>) -> Result<Value, Errors> {
        let args = serde_json::to_vec(&args)?;
        // SAFETY: the runner reads both texts during the call only.
        let answer = unsafe { (self.host().call)(self.ctx, api.as_ptr(), api.len(), args.as_ptr(), args.len()) };
        let answer = self.read(answer);
        self.answer(answer)
    }

    fn stream(&self, api: &str, query: Value, mut each: impl FnMut(Value) -> Result<(), Errors>) -> Result<(), Errors> {
        let args = serde_json::to_vec(&vec![query])?;
        // SAFETY: as for a call.
        let stream = unsafe { (self.host().stream_open)(self.ctx, api.as_ptr(), api.len(), args.as_ptr(), args.len()) };
        let mut failed = None;
        loop {
            // SAFETY: the stream is the one just opened.
            let mut next = self.read(unsafe { (self.host().stream_next)(self.ctx, stream) });
            // The rows are the function's own : each is handed over as it came, not copied.
            if let Some(Value::Array(rows)) = next.get_mut("rows").map(Value::take) {
                // After a failure, the rows still arriving are taken without the function.
                for row in rows {
                    if failed.is_none()
                        && let Err(error) = each(row)
                    {
                        failed = Some(error);
                    }
                }
                continue;
            }
            let done = self.answer(next.get("done").cloned().unwrap_or(Value::Null));
            return match failed {
                Some(error) => Err(error),
                None => done.map(|_| ()),
            };
        }
    }

    fn shared(&self, op: u32, key: &str, value: &[u8]) -> Value {
        // SAFETY: the runner reads both texts during the call only.
        let answer = unsafe { (self.host().shared)(self.ctx, op, key.as_ptr(), key.len(), value.as_ptr(), value.len()) };
        self.read(answer)
    }
}

/// `g.sys.db` : the calls of the tables, and of the generated APIs (`get_all_gen`…), each with its types (`typed.rs`).
pub struct Db {
    link: Link,
    /// The same calls, each with its whole answer : `g.sys.db.full.get_all(…)`.
    pub full: DbFull,
}

/// `g.sys.db.full` : the calls of `g.sys.db`, each with its whole answer.
pub struct DbFull {
    link: Link,
}

/// `g.sys.system`
pub struct System {
    link: Link,
    /// The same calls, each with its whole answer.
    pub full: SystemFull,
}

/// `g.sys.system.full` : the calls of `g.sys.system`, each with its whole answer.
pub struct SystemFull {
    link: Link,
}

/// `g.sys.cache`
pub struct Cache {
    link: Link,
    /// The same calls, each with its whole answer.
    pub full: CacheFull,
}

/// `g.sys.cache.full` : the calls of `g.sys.cache`, each with its whole answer.
pub struct CacheFull {
    link: Link,
}

/// `g.sys.test` : what a test case uses. The backend runs the custom API and keeps the mocks of the test.
pub struct Tests {
    link: Link,
}

/// `g.sys` : the calls of the backend.
pub struct Sys {
    /// `g.sys.db`
    pub db: Db,
    /// `g.sys.system`
    pub system: System,
    /// `g.sys.cache`
    pub cache: Cache,
    /// `g.sys.test` : for a test case.
    pub test: Tests,
    link: Link,
}

impl Sys {
    /// Calls an API of the backend by its name in JavaScript (`db.getAll`).
    ///
    /// # Errors
    ///
    /// What the backend answers when the call fails.
    pub fn call(&self, api: &str, args: impl Args) -> Result<Value, Errors> {
        self.link.call(api, args.into_args())
    }
}

/// What a logger can write : a text as it is, a value as JSON.
pub trait Loggable {
    /// The line written.
    fn line(&self) -> String;
}

impl Loggable for &str {
    fn line(&self) -> String {
        (*self).to_owned()
    }
}

impl Loggable for String {
    fn line(&self) -> String {
        self.clone()
    }
}

impl Loggable for &String {
    fn line(&self) -> String {
        (*self).clone()
    }
}

impl Loggable for Value {
    fn line(&self) -> String {
        pretty(self)
    }
}

impl Loggable for &Value {
    fn line(&self) -> String {
        pretty(self)
    }
}

impl Loggable for &Errors {
    fn line(&self) -> String {
        pretty(&Value::Array(self.list.clone()))
    }
}

/// A value as JSON, indented by four spaces as the runners of every language write it.
fn pretty(value: &Value) -> String {
    use serde::Serialize as _;
    let mut out = Vec::new();
    let mut writer = serde_json::Serializer::with_formatter(&mut out, serde_json::ser::PrettyFormatter::with_indent(b"    "));
    let _ = value.serialize(&mut writer);
    String::from_utf8(out).unwrap_or_default()
}

/// `g.logger` : what it is given goes to the logs of the answer.
pub struct Logger {
    link: Link,
}

impl Logger {
    fn write(&self, what: &dyn Loggable) {
        // A line nobody can read costs what it is written with.
        if self.link.quiet {
            return;
        }
        self.link.logs.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(Value::String(what.line()));
    }

    /// Writes to the logs of the answer.
    pub fn log(&self, what: impl Loggable) {
        self.write(&what);
    }

    /// Writes to the logs of the answer.
    pub fn debug(&self, what: impl Loggable) {
        self.write(&what);
    }

    /// Writes to the logs of the answer.
    pub fn info(&self, what: impl Loggable) {
        self.write(&what);
    }

    /// Writes to the logs of the answer.
    pub fn warn(&self, what: impl Loggable) {
        self.write(&what);
    }

    /// Writes to the logs of the answer.
    pub fn error(&self, what: impl Loggable) {
        self.write(&what);
    }
}

/// `g.shared` : values all the code of the sandbox shares, whatever piece of code wrote them.
pub struct Shared {
    link: Link,
}

impl Shared {
    /// A value : `None` when it is not there.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<Value> {
        let answer = self.link.shared(ffi::SHARED_GET, key, &[]);
        (answer.get("found") == Some(&Value::Bool(true))).then(|| answer.get("value").cloned().unwrap_or(Value::Null))
    }

    /// Keeps a value.
    pub fn set(&self, key: &str, value: impl Into<Value>) {
        let value = serde_json::to_vec(&value.into()).unwrap_or_default();
        self.link.shared(ffi::SHARED_SET, key, &value);
    }

    /// Changes a value with what `change` makes of it, while no other run changes a shared value. Gives the new
    /// value.
    pub fn update(&self, key: &str, change: impl FnOnce(Option<Value>) -> Value) -> Value {
        /// The lock goes whatever happens, also when `change` panics.
        struct Locked<'a>(&'a Link);
        impl Drop for Locked<'_> {
            fn drop(&mut self) {
                self.0.shared(ffi::SHARED_UNLOCK, "", &[]);
            }
        }
        self.link.shared(ffi::SHARED_LOCK, "", &[]);
        let _locked = Locked(&self.link);
        let new = change(self.get(key));
        self.set(key, new.clone());
        new
    }
}

/// What the code of an account gets : the request, the answer, the calls of the backend, the logger and what all the
/// code of the sandbox shares.
pub struct G {
    /// The request : `g.req.body()["id"]`.
    pub req: Request,
    /// The answer : `g.res.set_status_code(201)`.
    pub res: Response,
    /// The calls of the backend.
    pub sys: Sys,
    /// The logs of the answer.
    pub logger: Logger,
    /// What all the code of the sandbox shares.
    pub shared: Shared,
}

// ───────────────────────────────────────── between the runner and the code ─────────────────────────────────────────

/// What the runner and a piece of code give each other : functions of C, texts of JSON, names. Neither side sees a
/// type of Rust of the other.
pub mod ffi {
    use std::ffi::c_void;

    use super::Value;

    /// The version of what the runner and the code give each other.
    pub const ABI: u32 = 2;
    /// [`Host::shared`] : a value.
    pub const SHARED_GET: u32 = 0;
    /// [`Host::shared`] : keeps a value.
    pub const SHARED_SET: u32 = 1;
    /// [`Host::shared`] : waits until no other run changes a shared value.
    pub const SHARED_LOCK: u32 = 2;
    /// [`Host::shared`] : the change is over.
    pub const SHARED_UNLOCK: u32 = 3;

    /// How deep lists and objects are nested, at most, in what a piece of code leaves to be written : in a part of
    /// the request, in a member of the answer, in what it returns. With the two objects each of these stands in, in
    /// the frame which answers the run, that is what the reader of the backend takes (512) : a frame it refuses is an
    /// answer which holds nothing.
    pub const DEEPEST: usize = 510;

    /// A text of the runner, which stays where it is while the code is called : the code copies what it keeps.
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Text {
        /// The first byte : null for no text.
        pub ptr: *const u8,
        /// How many bytes.
        pub len: usize,
    }

    impl Text {
        /// No text.
        pub const NONE: Self = Self { ptr: std::ptr::null(), len: 0 };

        /// The text of bytes which stay where they are for as long as it is used.
        #[must_use]
        pub fn of(bytes: &[u8]) -> Self {
            Self { ptr: bytes.as_ptr(), len: bytes.len() }
        }

        /// Whether there is one.
        #[must_use]
        pub fn is_some(&self) -> bool {
            !self.ptr.is_null()
        }

        /// The bytes : none for no text.
        ///
        /// # Safety
        ///
        /// The bytes are still where they were when the text was made.
        #[must_use]
        pub unsafe fn bytes<'a>(self) -> &'a [u8] {
            if self.ptr.is_null() || self.len == 0 {
                return &[];
            }
            // SAFETY: as the caller says.
            unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
        }
    }

    /// A part of the request of a run : its name, and the JSON it is.
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Part {
        /// The name, as the text it is (not as JSON).
        pub name: Text,
        /// The JSON of the part.
        pub text: Text,
    }

    /// What a piece of code is given to run on. Nothing of it is read before the code asks for it, but the answer.
    #[repr(C)]
    pub struct Given {
        /// The parts of the request, in their order.
        pub parts: *const Part,
        /// How many parts.
        pub count: usize,
        /// The request itself as JSON, when the code which ran before left in its place what is no object : it has
        /// no parts then. [`Text::NONE`] otherwise.
        pub whole: Text,
        /// The answer so far : the JSON of an object.
        pub res: Text,
        /// `output` of the answer as JSON, when it goes by itself (what an API made, what the code before returned) :
        /// the answer has the member, with nothing under it. [`Text::NONE`] otherwise.
        pub output: Text,
        /// Nobody keeps what the code logs.
        pub quiet: bool,
    }

    // What a piece of code left, as `am_run` gives it to the runner : records, one after the other. A record is its
    // kind (one byte), the length of its name (4 bytes) and of its text (8 bytes), both little endian, then the name
    // and the text. The texts are JSON as `serde_json` writes it.

    /// A part of the request which is not what it came as, or which the code added : its name, and what it is now.
    pub const LEFT_PART: u8 = b'p';
    /// A part of the request the code took away : its name.
    pub const LEFT_GONE: u8 = b'g';
    /// What the code left in the place of the request, which is no object.
    pub const LEFT_INSTEAD: u8 = b'i';
    /// The answer : an object. `output` is among its members, with nothing under it, when it is there.
    pub const LEFT_ANSWER: u8 = b'r';
    /// `output` of the answer as it is now. Not said for one which came as a text and was never touched.
    pub const LEFT_OUTPUT: u8 = b'o';
    /// The code took `output` of the answer away.
    pub const LEFT_NO_OUTPUT: u8 = b'n';
    /// What the code returned.
    pub const LEFT_RETURNED: u8 = b'v';
    /// The errors the code ended with : a list.
    pub const LEFT_ERRORS: u8 = b'e';
    /// The last record : what was left is all there.
    pub const LEFT_END: u8 = b'.';

    /// The kind and the two lengths of a record.
    const RECORD_HEAD: usize = 13;

    /// Writes a record : `text` writes its text. What `text` refuses leaves nothing of the record.
    ///
    /// # Errors
    ///
    /// What `text` refuses.
    pub fn record<E>(out: &mut Vec<u8>, kind: u8, name: &str, text: impl FnOnce(&mut Vec<u8>) -> Result<(), E>) -> Result<(), E> {
        let start = out.len();
        out.push(kind);
        out.extend_from_slice(&u32::try_from(name.len()).unwrap_or(u32::MAX).to_le_bytes());
        out.extend_from_slice(&[0; 8]);
        out.extend_from_slice(name.as_bytes());
        let from = out.len();
        if let Err(refused) = text(out) {
            out.truncate(start);
            return Err(refused);
        }
        let length = u64::try_from(out.len().saturating_sub(from)).unwrap_or(u64::MAX).to_le_bytes();
        if let Some(place) = out.get_mut(start + 5..start + RECORD_HEAD) {
            place.copy_from_slice(&length);
        }
        Ok(())
    }

    /// The records of what a piece of code left : the kind, the name and the text of each. They end at a record which
    /// is cut short : who reads them waits for [`LEFT_END`].
    #[must_use]
    pub fn records(left: &[u8]) -> Records<'_> {
        Records(left)
    }

    /// See [`records`].
    pub struct Records<'a>(&'a [u8]);

    impl<'a> Iterator for Records<'a> {
        type Item = (u8, &'a [u8], &'a [u8]);

        fn next(&mut self) -> Option<Self::Item> {
            let (head, rest) = self.0.split_at_checked(RECORD_HEAD)?;
            let name = usize::try_from(u32::from_le_bytes(head.get(1..5)?.try_into().ok()?)).ok()?;
            let text = usize::try_from(u64::from_le_bytes(head.get(5..RECORD_HEAD)?.try_into().ok()?)).ok()?;
            let (name, rest) = rest.split_at_checked(name)?;
            let (text, rest) = rest.split_at_checked(text)?;
            self.0 = rest;
            Some((*head.first()?, name, text))
        }
    }

    /// Whether two values are written as the same JSON : the same members in the same order, the same numbers. (`==`
    /// takes the members of an object in any order, and `0.0` for `-0.0`.) It is how a part of a request is held
    /// against what it came as : the order of its names means something to who reads it (a sort, the stages of a
    /// pipeline).
    #[must_use]
    pub fn same(one: &Value, other: &Value) -> bool {
        match (one, other) {
            (Value::Object(one), Value::Object(other)) => {
                one.len() == other.len() && one.iter().zip(other).all(|((name, value), (other_name, other_value))| name == other_name && same(value, other_value))
            }
            (Value::Array(one), Value::Array(other)) => one.len() == other.len() && one.iter().zip(other).all(|(one, other)| same(one, other)),
            (Value::Number(one), Value::Number(other)) => one == other && (!one.is_f64() || one.as_f64().map(f64::to_bits) == other.as_f64().map(f64::to_bits)),
            _ => one == other,
        }
    }

    /// Bytes one side made : the side which made them frees them.
    #[repr(C)]
    pub struct Buffer {
        /// The first byte.
        pub ptr: *mut u8,
        /// How many bytes.
        pub len: usize,
        /// The room the bytes have.
        pub cap: usize,
    }

    impl Buffer {
        /// Bytes given away : the side which made them frees them ([`Buffer::into_vec`]).
        #[must_use]
        pub fn from_vec(bytes: Vec<u8>) -> Self {
            let mut bytes = std::mem::ManuallyDrop::new(bytes);
            Self { ptr: bytes.as_mut_ptr(), len: bytes.len(), cap: bytes.capacity() }
        }

        /// The bytes back, to be freed.
        ///
        /// # Safety
        ///
        /// The buffer was made by [`Buffer::from_vec`] on this side.
        #[must_use]
        pub unsafe fn into_vec(self) -> Vec<u8> {
            // SAFETY: as the caller says.
            unsafe { Vec::from_raw_parts(self.ptr, self.len, self.cap) }
        }

        /// The bytes, to be read.
        ///
        /// # Safety
        ///
        /// The buffer was made by [`Buffer::from_vec`] and is not freed yet.
        #[must_use]
        pub unsafe fn as_slice(&self) -> &[u8] {
            // SAFETY: as the caller says.
            unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
        }
    }

    /// What the runner gives a piece of code. Every function waits until it has its answer : the answers are
    /// [`Buffer`]s of the runner, freed with [`Host::free`].
    #[repr(C)]
    pub struct Host {
        /// A call of the backend : `api` and the arguments as JSON. Answers `{ ok, value, errors, logs }`.
        pub call: unsafe extern "C" fn(ctx: *mut c_void, api: *const u8, api_len: usize, args: *const u8, args_len: usize) -> Buffer,
        /// A call which hands its rows over as they arrive : gives the stream they come in.
        pub stream_open: unsafe extern "C" fn(ctx: *mut c_void, api: *const u8, api_len: usize, args: *const u8, args_len: usize) -> u64,
        /// The next rows of a stream `{ rows }`, or the answer of its call `{ done }`.
        pub stream_next: unsafe extern "C" fn(ctx: *mut c_void, stream: u64) -> Buffer,
        /// What all the code shares : `op` is one of the `SHARED_…` constants. Answers `{ found, value }`.
        pub shared: unsafe extern "C" fn(ctx: *mut c_void, op: u32, key: *const u8, key_len: usize, value: *const u8, value_len: usize) -> Buffer,
        /// Frees a buffer of the runner.
        pub free: unsafe extern "C" fn(buffer: Buffer),
    }
}

/// The lines of the backtrace of a panic which are in the code of the account : `  at main.rs:6 in helper`.
fn frames_of(backtrace: &str) -> Vec<String> {
    let lines: Vec<&str> = backtrace.lines().collect();
    let mut frames = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let line = line.trim();
        let Some(place) = line.strip_prefix("at ") else { continue };
        let Some(at) = place.rfind("/src/code.rs:") else { continue };
        let position = &place[at + "/src/code.rs:".len()..];
        let number = position.split(':').next().unwrap_or_default();
        let function = index
            .checked_sub(1)
            .and_then(|before| lines.get(before))
            .map(|name| name.trim())
            // `5: amcode_c3::code::helper`, or the name alone for a function which was inlined.
            .map(|name| name.split_once(": ").map_or(name, |(_, name)| name))
            .map_or("?", |name| name.rsplit("::").next().unwrap_or(name));
        frames.push(format!("  at main.rs:{number} in {function}"));
    }
    frames
}

std::thread_local! {
    static PANIC: std::cell::RefCell<Option<(String, Vec<String>)>> = const { std::cell::RefCell::new(None) };
}

/// What a panic said, and where in the code it happened, as the error of a run.
fn panicked(what: &str) -> Value {
    let (message, frames) = PANIC.with(|panic| panic.borrow_mut().take()).unwrap_or_else(|| (format!("{what} panicked"), Vec::new()));
    let message = format!("panic: {message}");
    let mut stack = vec![message.clone()];
    stack.extend(frames);
    json!({ "code": 500, "message": message, "stack": stack })
}

/// A value as `serde_json` writes it, for as long as its lists and objects are nested no deeper than the number says :
/// what is deeper is refused, and is not gone into (whatever the code built is walked no deeper than that).
struct Bounded<'a>(&'a Value, usize);

impl serde::Serialize for Bounded<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::{Error as _, SerializeMap as _, SerializeSeq as _};
        let deeper = || self.1.checked_sub(1).ok_or_else(|| S::Error::custom(format!("it is nested deeper than {} lists and objects", ffi::DEEPEST)));
        match self.0 {
            Value::Array(items) => {
                let room = deeper()?;
                let mut list = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    list.serialize_element(&Bounded(item, room))?;
                }
                list.end()
            }
            Value::Object(members) => {
                let room = deeper()?;
                let mut object = serializer.serialize_map(Some(members.len()))?;
                for (name, value) in members {
                    object.serialize_entry(name, &Bounded(value, room))?;
                }
                object.end()
            }
            leaf => leaf.serialize(serializer),
        }
    }
}

/// Writes a value the code left, when it is nested no deeper than the backend reads ([`ffi::DEEPEST`]).
fn written(out: &mut Vec<u8>, value: &Value) -> serde_json::Result<()> {
    serde_json::to_writer(out, &Bounded(value, ffi::DEEPEST))
}

/// The same for a list of values.
fn written_list(out: &mut Vec<u8>, values: &[Value]) -> serde_json::Result<()> {
    out.push(b'[');
    for (at, value) in values.iter().enumerate() {
        if at > 0 {
            out.push(b',');
        }
        serde_json::to_writer(&mut *out, &Bounded(value, ffi::DEEPEST.saturating_sub(1)))?;
    }
    out.push(b']');
    Ok(())
}

/// Lets go of values which may be nested deeper than a function can call itself : nothing of them is dropped from
/// inside what holds it.
fn dismantle(values: Vec<Value>) {
    let mut rest = values;
    while let Some(value) = rest.pop() {
        match value {
            Value::Array(items) => rest.extend(items),
            Value::Object(members) => rest.extend(members.into_iter().map(|(_, value)| value)),
            _ => {}
        }
    }
}

/// What a run answers when what its code left can not be handed to the runner : nothing of the request changed, an
/// empty answer, and why.
fn failed(why: &str) -> Vec<u8> {
    let nothing = |_: &mut Vec<u8>| Ok::<(), serde_json::Error>(());
    let mut out = Vec::with_capacity(96 + why.len());
    let _ = ffi::record(&mut out, ffi::LEFT_ANSWER, "", |out| {
        out.extend_from_slice(b"{}");
        Ok::<(), serde_json::Error>(())
    });
    let _ = ffi::record(&mut out, ffi::LEFT_ERRORS, "", |out| serde_json::to_writer(out, &json!([{ "code": 500, "message": why }])));
    let _ = ffi::record(&mut out, ffi::LEFT_END, "", nothing);
    out
}

/// Runs `main` for the runner.
///
/// What the run is given (`given`) are the parts of its request as the JSON each is, the answer so far, and what an
/// API made as JSON : a part is read when the code reads it. What goes back are the records of [`ffi`] : the parts of
/// the request which are not what they came as, the answer, what the code returned and the errors it ended with.
/// What the code only read, or never touched, is not among them.
///
/// # Safety
///
/// `host` is the host of the runner, which outlives every run, and `ctx` the context the runner gave for this run :
/// both are handed back to the runner with every call the code makes. `given` is null, or what the runner gives this
/// run : every text of it stays where it is until this is back. [`export!`] calls this with what `am_run` was given ;
/// nothing else does.
#[doc(hidden)]
pub unsafe fn run(host: *const ffi::Host, ctx: *mut c_void, given: *const ffi::Given, main: fn(&mut G) -> Result<Value, Errors>) -> Vec<u8> {
    static HOOK: Once = Once::new();
    // What a panic says, and where in the code it happened : the answer says it, nothing is printed.
    HOOK.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            let message = match info.payload().downcast_ref::<&str>() {
                Some(text) => (*text).to_owned(),
                None => info.payload().downcast_ref::<String>().cloned().unwrap_or_else(|| "the code panicked".to_owned()),
            };
            let frames = frames_of(&std::backtrace::Backtrace::force_capture().to_string());
            PANIC.with(|panic| *panic.borrow_mut() = Some((message, frames)));
        }));
    });
    // Nothing leaves this function as a panic : `am_run` is a function of C, and a panic which reaches it ends the
    // runner with every run in it. The code runs inside a `catch_unwind` of its own ; this one is for what is done
    // around it.
    // SAFETY: as the caller says.
    match catch_unwind(AssertUnwindSafe(|| unsafe { ran(host, ctx, given, main) })) {
        Ok(Ok(left)) => left,
        Ok(Err(why)) => failed(&why),
        Err(_) => {
            let said = PANIC.with(|panic| panic.borrow_mut().take()).map_or_else(String::new, |(message, _)| format!(" : {message}"));
            failed(&format!("What the code left could not be taken{said}"))
        }
    }
}

/// `g.sys` whose calls go through `host`, outside a run : a client of an app (`clients/rust` of API Maker) gives a host
/// of its own, which sends the calls to the engine over HTTP. `ctx` is handed back to the host with every call.
///
/// # Safety
///
/// `host` and `ctx` stay valid, and the functions of `host` take `ctx`, for as long as the `Sys` or a part of it is used.
#[doc(hidden)]
#[must_use]
pub unsafe fn sys_of(host: *const ffi::Host, ctx: *mut c_void) -> Sys {
    let link = Link { host, ctx, logs: Arc::default(), quiet: true };
    Sys {
        db: Db { link: link.clone(), full: DbFull { link: link.clone() } },
        system: System { link: link.clone(), full: SystemFull { link: link.clone() } },
        cache: Cache { link: link.clone(), full: CacheFull { link: link.clone() } },
        test: Tests { link: link.clone() },
        link,
    }
}

/// What [`run`] does. `Err` : why what the code left can not be handed to the runner.
///
/// # Safety
///
/// As [`run`].
unsafe fn ran(host: *const ffi::Host, ctx: *mut c_void, given: *const ffi::Given, main: fn(&mut G) -> Result<Value, Errors>) -> Result<Vec<u8>, String> {
    // SAFETY: null, or what the runner gives this run.
    let given = unsafe { given.as_ref() };
    // SAFETY: every text of what the run is given stays where it is while the code is called : the bytes are copied
    // into what the request and the answer keep, and read from there.
    let bytes = |text: ffi::Text| unsafe { text.bytes() };
    let parts: &[ffi::Part] = match given {
        // SAFETY: `count` parts at `parts`, which stay where they are while the code is called.
        Some(given) if !given.parts.is_null() && given.count > 0 => unsafe { std::slice::from_raw_parts(given.parts, given.count) },
        _ => &[],
    };
    let req = match given.filter(|given| given.whole.is_some()) {
        // What is no object has no parts : it is the request, as the one value it is.
        Some(given) => Parts::one(serde_json::from_slice(bytes(given.whole)).unwrap_or(Value::Null)),
        None => {
            let (names, texts) = parts.iter().fold((0, 0), |(names, texts), part| (names + part.name.len, texts + part.text.len));
            let mut came = Came::of("the request", names, texts, parts.len());
            for part in parts {
                came.push(&String::from_utf8_lossy(bytes(part.name)), bytes(part.text));
            }
            Parts::of(came, [])
        }
    };
    // The answer : its members as the values they are, but what an API made, which stays the text it came as.
    let said = given.map_or(&[][..], |given| bytes(given.res));
    let said: Map<String, Value> = if said.is_empty() { Map::new() } else { serde_json::from_slice(said).map_err(|error| format!("The answer the run was given can not be read : {error}"))? };
    let mut output = given.filter(|given| given.output.is_some()).map(|given| bytes(given.output));
    let mut came = Came::of("the answer", 96, output.map_or(0, <[u8]>::len), said.len() + 1);
    let mut known = Vec::with_capacity(said.len());
    for (name, value) in said {
        match output.take_if(|_| name == "output") {
            Some(text) => came.push(&name, text),
            None => {
                known.push((came.count(), value));
                came.push(&name, &[]);
            }
        }
    }
    // (What goes by itself has its member in the answer : it is made when the runner left it out.)
    if let Some(text) = output {
        came.push("output", text);
    }
    let res = Parts::of(came, known);
    // What the run was given : what the code leaves is held against it, whatever the code made of `g.req` itself.
    let came = (Arc::clone(&req.came), Arc::clone(&res.came));
    let link = Link { host, ctx, logs: Arc::default(), quiet: given.is_some_and(|given| given.quiet) };
    let mut g = G {
        req: Request(req),
        res: Response(res),
        sys: Sys {
            db: Db { link: link.clone(), full: DbFull { link: link.clone() } },
            system: System { link: link.clone(), full: SystemFull { link: link.clone() } },
            cache: Cache { link: link.clone(), full: CacheFull { link: link.clone() } },
            test: Tests { link: link.clone() },
            link: link.clone(),
        },
        logger: Logger { link: link.clone() },
        shared: Shared { link: link.clone() },
    };
    let ran = catch_unwind(AssertUnwindSafe(|| main(&mut g)));
    let logged = std::mem::take(&mut *link.logs.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
    let G { req, res, .. } = g;
    let unread = |why: String| format!("What the code left can not be read : {why}");
    let (req, mut res) = (req.0.left(&came.0).map_err(unread)?, res.0.answer(&came.1).map_err(unread)?);
    // The logs of the calls and of the logger follow the ones which were there.
    if !logged.is_empty() {
        match res.members.iter_mut().find(|(name, _)| name == "logs") {
            Some((_, Value::Array(logs))) => logs.extend(logged),
            Some((_, logs)) => *logs = Value::Array(logged),
            None => res.members.push(("logs".to_owned(), Value::Array(logged))),
        }
    }
    let ended = match ran {
        Ok(Ok(Value::Null)) => None,
        Ok(Ok(returned)) => Some((ffi::LEFT_RETURNED, vec![returned])),
        Ok(Err(errors)) => Some((ffi::LEFT_ERRORS, errors.list)),
        Err(_) => Some((ffi::LEFT_ERRORS, vec![panicked("the code")])),
    };
    let mut out = Vec::with_capacity(256);
    let nothing = |_: &mut Vec<u8>| -> serde_json::Result<()> { Ok(()) };
    let write = |out: &mut Vec<u8>| -> serde_json::Result<()> {
        for (name, now) in &req.changed {
            ffi::record(out, ffi::LEFT_PART, name, |out| written(out, now))?;
        }
        for name in &req.gone {
            ffi::record(out, ffi::LEFT_GONE, name, nothing)?;
        }
        if let Some(instead) = &req.instead {
            ffi::record(out, ffi::LEFT_INSTEAD, "", |out| written(out, instead))?;
        }
        ffi::record(out, ffi::LEFT_ANSWER, "", |out| -> serde_json::Result<()> {
            out.push(b'{');
            for (at, (name, value)) in res.members.iter().enumerate() {
                if at > 0 {
                    out.push(b',');
                }
                serde_json::to_writer(&mut *out, name)?;
                out.push(b':');
                written(out, value)?;
            }
            out.push(b'}');
            Ok(())
        })?;
        match &res.output {
            Output::Same => {}
            Output::Now(output) => ffi::record(out, ffi::LEFT_OUTPUT, "", |out| written(out, output))?,
            Output::Gone => ffi::record(out, ffi::LEFT_NO_OUTPUT, "", nothing)?,
        }
        match &ended {
            Some((ffi::LEFT_RETURNED, returned)) => ffi::record(out, ffi::LEFT_RETURNED, "", |out| written(out, returned.first().unwrap_or(&NULL)))?,
            Some((kind, errors)) => ffi::record(out, *kind, "", |out| written_list(out, errors))?,
            None => {}
        }
        ffi::record(out, ffi::LEFT_END, "", nothing)
    };
    let wrote = write(&mut out);
    if wrote.is_err() {
        // What is nested too deep to be written is too deep to be dropped the usual way, too.
        let LeftOfRequest { changed, instead, .. } = req;
        let mut values: Vec<Value> = changed.into_iter().chain(std::mem::take(&mut res.members)).map(|(_, value)| value).chain(instead).collect();
        if let Output::Now(output) = std::mem::take(&mut res.output) {
            values.push(output);
        }
        values.extend(ended.map(|(_, values)| values).unwrap_or_default());
        dismantle(values);
    }
    wrote.map(|()| out).map_err(|error| format!("What the code left can not be written as JSON : {error}"))
}

/// A test of a test case : what it returns as errors, or panics with (`assert_eq!`), is its failure.
pub type TestFn = fn(&mut G) -> Result<(), Errors>;

/// Runs the tests of a test case for [`tests!`], one after the other : each starts with the mocks of the test case.
/// With `req.testCaseListOnly` nothing runs : the names only. Nothing for a file without tests.
///
/// # Errors
///
/// None : the failure of a test is part of what is returned.
#[doc(hidden)]
pub fn run_tests(g: &mut G, tests: &[(&str, TestFn)]) -> Result<Value, Errors> {
    if tests.is_empty() {
        return Ok(Value::Null);
    }
    if g.req["testCaseListOnly"] == Value::Bool(true) {
        return Ok(Value::Array(tests.iter().map(|(name, _)| json!({ "name": name })).collect()));
    }
    let mut results = Vec::with_capacity(tests.len());
    for (name, test) in tests {
        let started = std::time::Instant::now();
        mocks::forget();
        let ran = match g.sys.call("test.begin", json!({ "name": name })) {
            Ok(_) => catch_unwind(AssertUnwindSafe(|| test(g))),
            Err(errors) => Ok(Err(errors)),
        };
        let failure = match ran {
            Ok(Ok(())) => None,
            Ok(Err(errors)) => Some(errors.list.first().cloned().unwrap_or_else(|| json!({ "code": 500, "message": "The test failed." }))),
            Err(_) => Some(panicked("the test")),
        };
        let duration = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let mut result = json!({ "smallTestCasePass": failure.is_none(), "name": name, "durationMS": duration });
        if let Some(failure) = failure {
            result["error"] = failure;
        }
        results.push(result);
    }
    mocks::forget();
    Ok(Value::Array(results))
}

impl Mock {
    /// The answer, computed from the arguments of the call by a function of the test : what it returns is the answer,
    /// what it returns as errors the failure of the call.
    ///
    /// ```ignore
    /// Mock::new("db.getById").answers(|args| Ok(json!({ "id": args[0]["id"], "name": "Ada" })))
    /// ```
    #[must_use]
    pub fn answers(self, answer: impl Fn(&[Value]) -> Result<Value, Errors> + Send + Sync + 'static) -> Self {
        self.with("return", mocks::keep(Box::new(answer)))
    }

    /// The condition of the first argument of the call, a function of the test : the mock answers when it returns
    /// true.
    ///
    /// ```ignore
    /// Mock::new("db.getAll").when_matches(|query| query["collection"] == "orders")
    /// ```
    #[must_use]
    pub fn when_matches(self, condition: impl Fn(&Value) -> bool + Send + Sync + 'static) -> Self {
        let asked = move |args: &[Value]| Ok(Value::Bool(condition(args.first().unwrap_or(&Value::Null))));
        self.with("when", mocks::keep(Box::new(asked)))
    }
}

/// The functions of the mocks of the tests of this library ([`Mock::answers`], [`Mock::when_matches`]) : they stay
/// here, by their numbers. What `test.mock` is given names each with its number and the functions of this library
/// which call it and free what it gives : the runner gives the backend a number of its own for it, and calls it when
/// a mock answers a call. Each is kept with the thread of the test which made it, until that test is over.
#[doc(hidden)]
pub mod mocks {
    use std::collections::BTreeMap;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::{Errors, Value, ffi, json};

    type Function = Box<dyn Fn(&[Value]) -> Result<Value, Errors> + Send + Sync>;
    type Kept = (std::thread::ThreadId, std::sync::Arc<dyn Fn(&[Value]) -> Result<Value, Errors> + Send + Sync>);

    static KEPT: Mutex<BTreeMap<u64, Kept>> = Mutex::new(BTreeMap::new());
    static NUMBERS: AtomicU64 = AtomicU64::new(0);

    /// What stands for a function in what a mock is made of.
    pub(crate) fn keep(function: Function) -> Value {
        let number = NUMBERS.fetch_add(1, Ordering::Relaxed) + 1;
        KEPT.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(number, (std::thread::current().id(), function.into()));
        json!({ "$fn": number, "$at": call as *const () as usize, "$free": free as *const () as usize })
    }

    /// The test of this thread is over : the functions of its mocks are of no use any more.
    pub(crate) fn forget() {
        let thread = std::thread::current().id();
        KEPT.lock().unwrap_or_else(std::sync::PoisonError::into_inner).retain(|_, (of, _)| *of != thread);
    }

    /// For the runner : the function `number`, called with the arguments of the call as JSON (`args`, `len` bytes).
    /// Gives `{ ok, value }` or `{ ok: false, errors }` as JSON, freed with [`free`].
    ///
    /// # Safety
    ///
    /// `args` is `len` bytes which stay as they are during the call.
    pub unsafe extern "C" fn call(number: u64, args: *const u8, len: usize) -> ffi::Buffer {
        let args: Vec<Value> = if args.is_null() || len == 0 {
            Vec::new()
        } else {
            // SAFETY: as the caller says.
            serde_json::from_slice(unsafe { std::slice::from_raw_parts(args, len) }).unwrap_or_default()
        };
        // The function runs with the list unlocked : it may make mocks itself.
        let function = KEPT.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&number).map(|(_, function)| function.clone());
        let said = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match function {
            Some(function) => function(&args),
            None => Err(Errors { list: vec![json!({ "code": 500, "message": "The function of this mock is gone : the test which gave it is over." })] }),
        }));
        let told = match said {
            Ok(Ok(value)) => json!({ "ok": true, "value": value }),
            Ok(Err(errors)) => json!({ "ok": false, "errors": errors.list }),
            Err(_) => json!({ "ok": false, "errors": [super::panicked("the function of the mock")] }),
        };
        ffi::Buffer::from_vec(serde_json::to_vec(&told).unwrap_or_default())
    }

    /// For the runner : frees what [`call`] gave.
    ///
    /// # Safety
    ///
    /// The buffer is one [`call`] gave, not freed yet.
    pub unsafe extern "C" fn free(buffer: ffi::Buffer) {
        // SAFETY: as the caller says.
        drop(unsafe { buffer.into_vec() });
    }
}

/// The tests of a test case, in the place of its `main` : each a `fn(g: &mut G) -> Result<(), Errors>`.
///
/// ```ignore
/// fn adds_the_tax(g: &mut G) -> Result<(), Errors> {
///     let out = g.sys.test.run_custom_api(RunCustomApi::new("orders").body(json!({ "amount": 100 })))?;
///     assert_eq!(out["total"], json!(120.0));
///     Ok(())
/// }
///
/// am::tests!(adds_the_tax);
/// ```
#[allow(unused_macros)]
macro_rules! tests {
    ($($test:ident),* $(,)?) => {
        /// Runs the tests of this test case.
        pub fn main(g: &mut $crate::am::G) -> ::std::result::Result<$crate::am::Value, $crate::am::Errors> {
            $crate::am::run_tests(g, &[$((stringify!($test), $test as $crate::am::TestFn)),*])
        }
    };
}

/// Makes `main` of a piece of code the one the runner calls.
#[allow(unused_macros)]
macro_rules! export {
    ($main:path) => {
        /// The version of what the runner and the code give each other.
        #[unsafe(no_mangle)]
        pub extern "C" fn am_abi() -> u32 {
            $crate::am::ffi::ABI
        }

        /// Runs the code : `given` is what the runner gives the run, the parts of its request as the JSON each is.
        ///
        /// # Safety
        ///
        /// The runner gives a host which outlives the run, and what the run is given, of which every text stays where
        /// it is until this is back.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn am_run(host: *const $crate::am::ffi::Host, ctx: *mut ::std::ffi::c_void, given: *const $crate::am::ffi::Given) -> $crate::am::ffi::Buffer {
            // SAFETY: the host, the context and what the run is given are the ones of the runner.
            $crate::am::ffi::Buffer::from_vec(unsafe { $crate::am::run(host, ctx, given, $main) })
        }

        /// Frees what [`am_run`] gave.
        ///
        /// # Safety
        ///
        /// The buffer is one [`am_run`] gave, not freed yet.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn am_free(buffer: $crate::am::ffi::Buffer) {
            // SAFETY: as the runner says.
            drop(unsafe { buffer.into_vec() });
        }

        /// What the counters of a build for a test run counted since they were last asked, as JSON, by file (`0` the
        /// code, `1` and on its utility classes) : `{ "file": { "line": times } }`, freed with [`am_free`].
        #[unsafe(no_mangle)]
        pub extern "C" fn am_coverage() -> $crate::am::ffi::Buffer {
            $crate::am::ffi::Buffer::from_vec($crate::am::coverage::take())
        }
    };
}

/// The counters of a build for a test run : the runner writes a call of [`__hit`] before each statement of the code, and
/// one of [`__hit_in`] before each statement of its utility classes.
#[doc(hidden)]
pub mod coverage {
    use std::sync::Mutex;

    /// Times each line ran, by file (`0` the code, `1` and on its utility classes) and by line : each library has its
    /// own.
    static COUNTS: Mutex<Vec<Vec<u64>>> = Mutex::new(Vec::new());

    /// A line of a file of the build ran.
    pub fn hit(file: u32, line: u32) {
        let (file, line) = (file as usize, line as usize);
        let mut counts = COUNTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if counts.len() <= file {
            counts.resize_with(file + 1, Vec::new);
        }
        let lines = &mut counts[file];
        if lines.len() <= line {
            lines.resize(line + 1, 0);
        }
        lines[line] += 1;
    }

    /// What was counted, as JSON (`{ "file": { "line": times } }`, the files and lines which ran), and the counters back
    /// at 0.
    #[must_use]
    pub fn take() -> Vec<u8> {
        let counts = std::mem::take(&mut *COUNTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        let counted: serde_json::Map<String, serde_json::Value> = counts
            .iter()
            .enumerate()
            .filter(|(_, lines)| lines.iter().any(|times| *times > 0))
            .map(|(file, lines)| {
                let lines: serde_json::Map<String, serde_json::Value> = lines
                    .iter()
                    .enumerate()
                    .filter(|(_, times)| **times > 0)
                    .map(|(line, times)| (line.to_string(), serde_json::Value::from(*times)))
                    .collect();
                (file.to_string(), serde_json::Value::Object(lines))
            })
            .collect();
        serde_json::to_vec(&counted).unwrap_or_default()
    }
}

/// Counts a line of the code of a build for a test run.
#[doc(hidden)]
#[inline]
pub fn __hit(line: u32) {
    coverage::hit(0, line);
}

/// Counts a line of a utility class of a build for a test run (`file`, from 1).
#[doc(hidden)]
#[inline]
pub fn __hit_in(file: u32, line: u32) {
    coverage::hit(file, line);
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::ffi::c_void;

    use super::*;

    std::thread_local! {
        /// The buffers the host of the tests gave on this thread, and the ones it was given back : a run is on the
        /// thread which starts it, so each test counts its own.
        static GIVEN: Cell<usize> = const { Cell::new(0) };
        static FREED: Cell<usize> = const { Cell::new(0) };
        /// The texts of requests and of answers which were read on this thread.
        pub(crate) static READS: Cell<usize> = const { Cell::new(0) };
    }

    fn given_bytes(bytes: Vec<u8>) -> ffi::Buffer {
        GIVEN.with(|given| given.set(given.get() + 1));
        ffi::Buffer::from_vec(bytes)
    }

    fn given(answer: &Value) -> ffi::Buffer {
        given_bytes(serde_json::to_vec(answer).unwrap_or_default())
    }

    /// A runner which answers the calls the way a backend does.
    unsafe extern "C" fn call(_ctx: *mut c_void, api: *const u8, api_len: usize, args: *const u8, args_len: usize) -> ffi::Buffer {
        // SAFETY: the texts are the ones the crate gives, with their lengths.
        let (api, args) = unsafe { (std::slice::from_raw_parts(api, api_len), std::slice::from_raw_parts(args, args_len)) };
        let args: Value = serde_json::from_slice(args).unwrap_or(Value::Null);
        match String::from_utf8_lossy(api).as_ref() {
            "db.getAll" => given(&json!({ "t": "result", "ok": true, "value": [{ "_id": "1", "asked": args }, { "_id": "2" }], "logs": ["a log", "another"] })),
            "db.none" => given(&json!({ "ok": true })),
            "db.fails" => given(&json!({ "ok": false, "errors": [{ "code": 404, "message": "none" }], "logs": ["tried"] })),
            "db.silent" => given(&json!({ "ok": false })),
            _ => given_bytes(b"no json".to_vec()),
        }
    }

    unsafe extern "C" fn stream_open(_ctx: *mut c_void, _api: *const u8, _api_len: usize, _args: *const u8, _args_len: usize) -> u64 {
        1
    }

    unsafe extern "C" fn stream_next(_ctx: *mut c_void, _stream: u64) -> ffi::Buffer {
        given(&json!({ "done": { "ok": true, "value": null } }))
    }

    unsafe extern "C" fn shared(_ctx: *mut c_void, _op: u32, _key: *const u8, _key_len: usize, _value: *const u8, _value_len: usize) -> ffi::Buffer {
        given(&json!({ "found": false, "value": null }))
    }

    unsafe extern "C" fn free(buffer: ffi::Buffer) {
        FREED.with(|freed| freed.set(freed.get() + 1));
        // SAFETY: every buffer of the host was made by `given`.
        drop(unsafe { buffer.into_vec() });
    }

    static HOST: ffi::Host = ffi::Host { call, stream_open, stream_next, shared, free };

    type Main = fn(&mut G) -> Result<Value, Errors>;

    /// What a piece of code left, as its runner reads it.
    #[derive(Debug, Default)]
    struct Told {
        /// The parts of the request which are not what they came as, and the ones which were added, in the order
        /// they were said.
        req: Map<String, Value>,
        /// The parts which were taken away.
        gone: Vec<String>,
        /// What stands in the place of the request, when that is no object.
        instead: Option<Value>,
        /// The answer : `output` is nothing in it.
        res: Value,
        /// `output` of the answer as it is now, when the code touched it.
        output: Option<Value>,
        /// The code took `output` away.
        no_output: bool,
        returned: Option<Value>,
        errors: Option<Value>,
        /// How many texts of the request and of the answer were read meanwhile, on the thread of the run.
        reads: usize,
    }

    /// What a run is given, as the runner gives it : the parts of the request with the JSON of each, the request
    /// itself when it is no object, the answer, what goes by itself as `output`, and whether nobody keeps the logs.
    #[derive(Default)]
    struct Hands<'a> {
        parts: Vec<(&'a str, &'a [u8])>,
        whole: Option<&'a [u8]>,
        res: &'a [u8],
        output: Option<&'a [u8]>,
        quiet: bool,
    }

    /// Runs `main` on what a runner hands over, and reads what it left as the runner does.
    fn told_of(hands: &Hands<'_>, main: Main) -> Told {
        let parts: Vec<ffi::Part> = hands.parts.iter().map(|(name, text)| ffi::Part { name: ffi::Text::of(name.as_bytes()), text: ffi::Text::of(text) }).collect();
        let given = ffi::Given {
            parts: parts.as_ptr(),
            count: parts.len(),
            whole: hands.whole.map_or(ffi::Text::NONE, ffi::Text::of),
            res: ffi::Text::of(hands.res),
            output: hands.output.map_or(ffi::Text::NONE, ffi::Text::of),
            quiet: hands.quiet,
        };
        let before = READS.with(Cell::get);
        // SAFETY: the host of the tests is a static, none of its functions reads the context, and what the run is
        // given outlives the call.
        let left = unsafe { run(&raw const HOST, std::ptr::null_mut(), &raw const given, main) };
        let mut told = Told { reads: READS.with(Cell::get) - before, ..Told::default() };
        // (What is nested deeper than `serde_json` reads is written all the same : it is said as a text here.)
        let read = |text: &[u8]| serde_json::from_slice::<Value>(text).unwrap_or_else(|error| Value::String(format!("unread : {error}")));
        let mut ended = false;
        for (kind, name, text) in ffi::records(&left) {
            assert!(!ended, "a record after the last one");
            let name = String::from_utf8_lossy(name).into_owned();
            match kind {
                ffi::LEFT_PART => {
                    told.req.insert(name, read(text));
                }
                ffi::LEFT_GONE => told.gone.push(name),
                ffi::LEFT_INSTEAD => told.instead = Some(read(text)),
                ffi::LEFT_ANSWER => told.res = read(text),
                ffi::LEFT_OUTPUT => told.output = Some(read(text)),
                ffi::LEFT_NO_OUTPUT => told.no_output = true,
                ffi::LEFT_RETURNED => told.returned = Some(read(text)),
                ffi::LEFT_ERRORS => told.errors = Some(read(text)),
                ffi::LEFT_END => ended = true,
                other => panic!("a record of an unknown kind : {other}"),
            }
        }
        assert!(ended, "what the code left is cut short");
        told
    }

    /// The same for a request and an answer as values (`input` is `{ req, res }`) : `output` of the answer goes by
    /// itself when it is a list or an object, as the backend sends what an API made.
    fn told_by(input: &Value, main: Main) -> Told {
        let empty = Map::new();
        let req = input.get("req").and_then(Value::as_object).unwrap_or(&empty);
        let mut res = input.get("res").and_then(Value::as_object).cloned().unwrap_or_default();
        let output = res.get("output").filter(|output| output.is_object() || output.is_array()).map(|output| serde_json::to_vec(output).unwrap_or_default());
        if output.is_some() {
            res.insert("output".to_owned(), json!(0));
        }
        let texts: Vec<Vec<u8>> = req.values().map(|part| serde_json::to_vec(part).unwrap_or_default()).collect();
        let res = serde_json::to_vec(&res).unwrap_or_default();
        let hands = Hands { parts: req.keys().map(String::as_str).zip(texts.iter().map(Vec::as_slice)).collect(), whole: None, res: &res, output: output.as_deref(), quiet: false };
        told_of(&hands, main)
    }

    /// What a piece of code leaves : the request and the answer whole, as they are after it, made of what came and
    /// of what the code says it left.
    fn ran(input: &Value, main: Main) -> Value {
        let told = told_by(input, main);
        let req = match told.instead {
            Some(instead) => instead,
            None => {
                let mut req = input.get("req").and_then(Value::as_object).cloned().unwrap_or_default();
                req.retain(|name, _| !told.gone.contains(name));
                req.extend(told.req);
                Value::Object(req)
            }
        };
        let mut res = told.res;
        // `output` : what it is now, or what came when the code left it alone.
        let came = input.get("res").and_then(|res| res.get("output")).filter(|_| !told.no_output).cloned();
        if let Some(output) = told.output.or(came)
            && res.get("output").is_some()
        {
            res["output"] = output;
        }
        let mut out = json!({ "req": req, "res": res });
        if let Some(returned) = told.returned {
            out["output"] = returned;
        }
        if let Some(errors) = told.errors {
            out["errors"] = errors;
        }
        out
    }

    #[test]
    fn the_rows_of_a_call_are_what_the_code_returns() {
        let input = json!({ "req": { "body": { "a": 1 }, "headers": { "h": "x" } }, "res": { "logs": ["before"], "statusCode": 200 } });
        let out = ran(&input, |g| Ok(g.sys.db.get_all(GetAll::default().collection("customers"))?.into()));
        assert_eq!(out["output"], json!([{ "_id": "1", "asked": [{ "collection": "customers" }] }, { "_id": "2" }]));
        // The request is as it was given, the logs of the call follow the ones which were there.
        assert_eq!(out["req"], input["req"]);
        assert_eq!(out["res"], json!({ "logs": ["before", "a log", "another"], "statusCode": 200 }));
        assert!(out.get("errors").is_none());
    }

    #[test]
    fn what_the_code_changes_goes_back_and_nothing_is_returned() {
        let out = ran(&json!({ "req": { "body": {} }, "res": {} }), |g| {
            g.req.body_mut()["seen"] = json!(true);
            g.res.set_status_code(201);
            Ok(Value::Null)
        });
        assert_eq!(out, json!({ "req": { "body": { "seen": true } }, "res": { "statusCode": 201 } }));
    }

    #[test]
    fn a_request_without_its_parts_is_given_empty_ones() {
        let out = ran(&json!({}), |g| Ok(json!({ "req": g.req, "res": g.res })));
        assert_eq!(out, json!({ "req": {}, "res": {}, "output": { "req": {}, "res": {} } }));
        // A run which is given nothing at all as well.
        // SAFETY: the host of the tests is a static, and none of its functions reads the context.
        let left = unsafe { run(&raw const HOST, std::ptr::null_mut(), std::ptr::null(), |g| Ok(json!([g.req.body(), g.res.output(), 1]))) };
        let said: Vec<(u8, String)> = ffi::records(&left).map(|(kind, _, text)| (kind, String::from_utf8_lossy(text).into_owned())).collect();
        assert_eq!(said, [(ffi::LEFT_ANSWER, "{}".to_owned()), (ffi::LEFT_RETURNED, "[null,null,1]".to_owned()), (ffi::LEFT_END, String::new())]);
        // An answer which can not be read is the error of the run : no code runs on what it was not given.
        let told = told_of(&Hands { res: b"{no json", ..Hands::default() }, |_| Ok(json!(1)));
        assert_eq!((told.returned, &told.res), (None, &json!({})));
        assert!(told.errors.is_some_and(|errors| errors[0]["message"].as_str().is_some_and(|message| message.starts_with("The answer the run was given can not be read : "))));
    }

    #[test]
    fn the_errors_of_the_code_and_of_a_call_are_its_answer() {
        let out = ran(&json!({ "req": {}, "res": {} }), |_| Err(fail(400, "no")));
        assert_eq!(out["errors"], json!([{ "code": 400, "message": "no" }]));
        assert!(out.get("output").is_none());
        // What the backend refused, with what it logged meanwhile.
        let out = ran(&json!({ "req": {}, "res": {} }), |g| g.sys.call("db.fails", json!({})));
        assert_eq!(out["errors"], json!([{ "code": 404, "message": "none" }]));
        assert_eq!(out["res"]["logs"], json!(["tried"]));
        // A backend which does not say why, and an answer which can not be read.
        for api in ["db.silent", "db.unreadable"] {
            let out = match api {
                "db.silent" => ran(&json!({}), |g| g.sys.call("db.silent", ())),
                _ => ran(&json!({}), |g| g.sys.call("db.unreadable", ())),
            };
            assert_eq!(out["errors"][0]["message"], json!("The backend did not say what went wrong."), "{api}");
        }
        // A call which is answered nothing gives nothing.
        let out = ran(&json!({}), |g| Ok(json!({ "none": g.sys.call("db.none", ())? })));
        assert_eq!(out["output"], json!({ "none": null }));
    }

    #[test]
    fn a_panic_of_the_code_is_an_error_of_its_run() {
        let out = ran(&json!({ "req": { "body": { "a": 1 } }, "res": {} }), |g| {
            g.res["statusCode"] = json!(202);
            panic!("boom {}", 7)
        });
        assert_eq!(out["errors"][0]["code"], json!(500));
        assert_eq!(out["errors"][0]["message"], json!("panic: boom 7"));
        assert_eq!(out["errors"][0]["stack"][0], json!("panic: boom 7"));
        // What the code did before is kept.
        assert_eq!(out["res"]["statusCode"], json!(202));
        assert_eq!(out["req"], json!({ "body": { "a": 1 } }));
    }

    #[test]
    fn what_a_call_takes_is_the_object_of_json_the_api_takes() {
        // The keys `queryParams` holds are keys of a get all : they are written under it.
        let query = GetAll::new("mongodb", "shop", "products").no_cycle(true).find(json!({ "price": { "$gt": 10 } })).limit(10).with("cursor", "abc");
        assert_eq!(
            Value::from(query.clone()),
            json!({ "instance": "mongodb", "database": "shop", "collection": "products", "noCycle": true, "queryParams": { "find": { "price": { "$gt": 10 } }, "limit": 10 }, "cursor": "abc" })
        );
        // It is JSON inside `json!` too, and it is made of JSON : what a request brought.
        assert_eq!(json!({ "asked": query })["asked"]["queryParams"]["limit"], json!(10));
        assert_eq!(Value::from(GetById::from(json!({ "collection": "users", "id": 5 })).select("name")), json!({ "collection": "users", "id": 5, "select": "name" }));
        assert_eq!(Value::from(GetById::from(json!("no object"))), json!({}));
        // What is made with more than its table is made with its table alone too.
        assert_eq!(Value::from(Save::on("mongodb", "shop", "products")), json!({ "instance": "mongodb", "database": "shop", "collection": "products" }));
        assert_eq!(Value::from(Save::new("mongodb", "shop", "products", json!({ "name": "Cap" })))["saveData"], json!({ "name": "Cap" }));
        // A key which is a word of Rust, or a method every type has, is named with `_` ; `return` is `returns`.
        assert_eq!(Value::from(Mock::new("db.count").when(json!([{ "a": 1 }])).returns(7)), json!({ "method": "db.count", "when": [{ "a": 1 }], "return": 7 }));
        assert_eq!(Value::from(IndexDefinition::default().type_("btree")), json!({ "type": "btree" }));
        assert_eq!(Value::from(DataProcess::new("a.output.id", "b.body.id")), json!({ "from": "a.output.id", "to": "b.body.id" }));
        // A list of what a call takes is a list of JSON.
        let operations = ArrayOperations::default().operations([ArrayOperation::new("push", "tags").data_to_push(["c"]).position(1)]);
        assert_eq!(Value::from(operations), json!({ "operations": [{ "operation": "push", "path": "tags", "dataToPush": ["c"], "position": 1 }] }));
    }

    #[test]
    fn what_a_call_answers_is_read_by_its_fields() {
        let changed = UpdateManyResult::of(json!({ "updatedRowsCount": 3, "more": true }));
        assert_eq!((changed.updated_rows_count, &changed.raw["more"]), (3, &json!(true)));
        assert_eq!(json!({ "changed": changed }), json!({ "changed": { "updatedRowsCount": 3, "more": true } }));
        // What is not there, or is something else, is the empty value of its type : a struct is always made.
        let none = RemoveByQueryResult::of(json!("nothing"));
        assert_eq!((none.deleted_rows_count, none.deleted_rows.len()), (0, 0));
        // A key which may be left out is an `Option`.
        let wrong = ResponseError::of(json!({ "message": "Required.", "field": "name", "code": 400 }));
        assert_eq!((wrong.message.as_deref(), wrong.field.as_deref(), wrong.type_.as_deref()), (Some("Required."), Some("name"), None));
        // The whole answer of a call : its data by the type of the call, its errors and its warnings by theirs.
        let whole = ApiResponse::of(json!({ "success": true, "statusCode": 200, "data": 2, "totalCount": 9, "warnings": [{ "message": "slow" }] }), |data| data.as_i64().unwrap_or(0));
        assert_eq!((whole.success, whole.status_code, whole.data, whole.total_count, whole.errors.len()), (true, 200, 2, Some(9), 0));
        assert_eq!(whole.warnings[0].message.as_deref(), Some("slow"));
        // One row, or several : what a save answers.
        let one = Saved::of(json!({ "_id": 1 }));
        assert_eq!((one.is_list(), one.row(), one.rows().len()), (false, Some(&json!({ "_id": 1 })), 1));
        let several = Saved::of(json!([{ "_id": 1 }, { "_id": 2 }]));
        assert_eq!((several.is_list(), several.row(), several.rows().len()), (true, Some(&json!({ "_id": 1 })), 2));
        assert_eq!((Saved::of(Value::Null).row(), Saved::of(Value::Null).rows().len()), (None, 0));
    }

    #[test]
    fn a_value_of_json_is_read_as_a_struct_of_the_code() {
        #[derive(serde::Deserialize, Debug, PartialEq)]
        struct Product {
            name: String,
            price: f64,
        }
        let rows = vec![json!({ "name": "Pen", "price": 2.5, "more": 1 }), json!({ "name": "Ink", "price": 4 })];
        let products: Vec<Product> = rows.clone().to().expect("the rows as products");
        assert_eq!(products, [Product { name: "Pen".to_owned(), price: 2.5 }, Product { name: "Ink".to_owned(), price: 4.0 }]);
        // One row, by value or by reference, and a row which may not be there.
        let pen: Product = (&rows[0]).to().expect("a product");
        assert_eq!(pen.name, "Pen");
        let none: Option<Product> = None::<Value>.to().expect("nothing");
        assert_eq!(none, None);
        let ink: Option<Product> = Some(rows[1].clone()).to().expect("a product");
        assert_eq!(ink.map(|ink| ink.price), Some(4.0));
        // What the value has not is said in the words of serde, as errors of the call.
        let refused = json!({ "name": "Pen" }).to::<Product>().expect_err("no price");
        assert_eq!((refused.code(), refused.message()), (500, "missing field `price`".to_owned()));
    }

    #[test]
    fn the_request_and_the_answer_are_read_and_changed_by_their_keys() {
        let out = ran(&json!({ "req": { "body": { "a": 1 }, "query": {}, "isApiRequestFromUser": true }, "res": { "errors": [{ "code": 1, "message": "before" }] } }), |g| {
            let read = json!({ "a": g.req.body()["a"], "missing": g.req.params()["id"], "user": g.req.is_api_request_from_user(), "before": g.res.errors()[0].message });
            g.req.query_mut()["find"]["owner"] = json!(5);
            g.req.set_headers(json!({ "x": "y" }));
            g.res.set_status_code(201);
            g.res.set_content_type("text/plain");
            g.res.headers_mut()["x-one"] = json!("a");
            Ok(json!({ "read": read, "status": g.res.status_code(), "type": g.res.content_type() }))
        });
        assert_eq!(out["output"], json!({ "read": { "a": 1, "missing": null, "user": true, "before": "before" }, "status": 201, "type": "text/plain" }));
        assert_eq!(out["req"], json!({ "body": { "a": 1 }, "query": { "find": { "owner": 5 } }, "isApiRequestFromUser": true, "headers": { "x": "y" } }));
        assert_eq!(out["res"]["statusCode"], json!(201));
        assert_eq!(out["res"]["headers"], json!({ "x-one": "a" }));
    }

    #[test]
    fn every_answer_of_the_runner_is_given_back_to_it() {
        let _ = ran(&json!({}), |g| {
            for _ in 0..5 {
                g.sys.db.get_all(GetAll::default().collection("c"))?;
            }
            let _ = g.sys.call("db.fails", ());
            let _ = g.sys.call("db.unreadable", ());
            Ok(Value::Null)
        });
        assert_eq!((GIVEN.with(Cell::get), FREED.with(Cell::get)), (7, 7));
    }

    // ───────────────────────────────────────── a request in parts ─────────────────────────────────────────

    /// A request whose parts are long, as the tests of the runner of JavaScript have it (`tests/runner.rs`).
    fn long_request() -> Value {
        let long = "x".repeat(80);
        json!({
            "body": { "text": long, "kept": true },
            "params": { "apiPath": "test" },
            "query": { "find": { "name": long }, "limit": "5" },
            "headers": { "x-long": long, "accept": "*/*" },
            "auth": { "authAMDB": { "name": long, "country": "India" } },
            "apiUser": { "username": long, "groupsDB": [{ "name": "all" }] },
            "requestId": "r1",
            "list": [long, "b"],
            "stopExecutionOnReturn": true,
        })
    }

    fn of_long(main: Main) -> Told {
        told_by(&json!({ "req": long_request(), "res": { "errors": [] } }), main)
    }

    /// What the code changed of the request, as one object.
    fn changed(told: &Told) -> Value {
        Value::Object(told.req.clone())
    }

    #[test]
    fn a_part_nobody_reads_is_never_read() {
        let told = of_long(|_| Ok(Value::Null));
        assert_eq!((changed(&told), &told.res, told.reads), (json!({}), &json!({ "errors": [] }), 0));
        assert!(told.gone.is_empty() && told.instead.is_none() && told.output.is_none() && !told.no_output && told.returned.is_none() && told.errors.is_none());
        // Not even when its text is no JSON : nothing looks at it.
        let hands = Hands { parts: vec![("body", &b"{not json"[..]), ("headers", &b"]"[..])], res: br#"{"output":0}"#, output: Some(b"!"), ..Hands::default() };
        let told = told_of(&hands, |g| Ok(json!(g.req["missing"])));
        assert_eq!((changed(&told), &told.res, told.reads, told.errors), (json!({}), &json!({ "output": null }), 0, None));
    }

    #[test]
    fn parts_which_are_read_are_read_once_and_do_not_go_back() {
        let told = of_long(|g| {
            let country = g.req.auth()["authAMDB"]["country"].clone();
            let long = g.req.headers()["x-long"].as_str().map(str::len);
            Ok(json!([country, long, g.req.headers()["accept"], g.req["requestId"], g.req.auth()["authAMDB"]["name"].as_str().map(str::len)]))
        });
        assert_eq!(told.returned, Some(json!(["India", 80, "*/*", "r1", 80])));
        // auth, headers, requestId : each once, however often the code reads it.
        assert_eq!((changed(&told), told.reads), (json!({}), 3));
    }

    #[test]
    fn a_part_which_is_changed_goes_back_and_the_others_do_not() {
        let told = of_long(|g| {
            let country = g.req.auth()["authAMDB"]["country"].clone();
            let find = g.req.query()["find"].clone();
            g.req.query_mut()["find"] = json!({ "$and": [find, { "country": country }] });
            Ok(Value::Null)
        });
        let long = "x".repeat(80);
        assert_eq!(changed(&told), json!({ "query": { "find": { "$and": [{ "name": long }, { "country": "India" }] }, "limit": "5" } }));
        // auth and query when the code read them, and query once more to see that it is not what it came as.
        assert_eq!(told.reads, 3);
    }

    #[test]
    fn a_part_borrowed_to_be_changed_and_left_as_it_was_does_not_go_back() {
        let told = of_long(|g| {
            // Borrowed to change, and not changed.
            let _ = g.req.query_mut()["limit"].as_str().map(str::len);
            // Changed, and put back.
            let limit = g.req.query()["limit"].clone();
            g.req.query_mut()["limit"] = json!(99);
            g.req.query_mut()["limit"] = limit;
            // Set to what it was : another value, the same JSON.
            let auth = g.req.auth().clone();
            g.req.set_auth(auth);
            g.req["list"] = json!(["x".repeat(80), "b"]);
            Ok(Value::Null)
        });
        assert_eq!((changed(&told), &told.res), (json!({}), &json!({ "errors": [] })));
    }

    #[test]
    fn parts_are_set_without_being_read_and_added() {
        let told = of_long(|g| {
            g.req.set_headers(json!({ "only": "this" }));
            g.req.set_auth(json!({ "authAMDB": { "name": "x".repeat(80), "country": "India" } }));
            g.req["added"] = json!({ "a": "b" });
            Ok(Value::Null)
        });
        // What was set is held against what it came as : `auth` is what it was. Nothing was read before it was set.
        assert_eq!(changed(&told), json!({ "headers": { "only": "this" }, "added": { "a": "b" } }));
        assert_eq!(told.reads, 2);
        let told = of_long(|g| {
            g.req["apiUser"] = Value::Null;
            g.req["requestId"] = json!("r2");
            // A key which is not there is made by being borrowed to change, as a key of a `Value` is.
            let _ = g.req.event_data_mut();
            Ok(json!([g.req["apiUser"], g.req["requestId"], g.req.event_data()]))
        });
        assert_eq!(told.returned, Some(json!([null, "r2", null])));
        assert_eq!(changed(&told), json!({ "apiUser": null, "requestId": "r2", "eventData": null }));
    }

    #[test]
    fn the_request_is_the_value_of_json_it_is() {
        // Read as the value it is : every part is read, nothing goes back.
        let told = of_long(|g| {
            let names: Vec<&str> = g.req.as_object().map(|req| req.keys().map(String::as_str).collect()).unwrap_or_default();
            let copy = g.req.clone();
            let written = serde_json::to_string(&g.req)?;
            let again: Value = serde_json::from_str(&written)?;
            Ok(json!([names.join(","), g.req.get("requestId"), copy == g.req, again["auth"]["authAMDB"]["country"], g.req.pointer("/body/kept"), json!(g.req)["list"][1]]))
        });
        assert_eq!(told.returned, Some(json!(["body,params,query,headers,auth,apiUser,requestId,list,stopExecutionOnReturn", "r1", true, "India", true, "b"])));
        assert_eq!((changed(&told), told.reads), (json!({}), 9));
        // Changed as the value it is : what differs from what came goes back, what was taken away is named.
        let told = of_long(|g| {
            let seen = g.req.headers()["accept"].clone();
            if let Some(req) = g.req.as_object_mut() {
                req.remove("list");
                req.remove("auth");
                req.insert("extra".to_owned(), json!([1]));
            }
            g.req.headers_mut()["added"] = seen;
            Ok(json!([g.req.as_object().is_some_and(|req| req.contains_key("list")), g.req.auth()]))
        });
        let long = "x".repeat(80);
        assert_eq!(told.returned, Some(json!([false, null])));
        assert_eq!(changed(&told), json!({ "extra": [1], "headers": { "x-long": long, "accept": "*/*", "added": "*/*" } }));
        assert_eq!(told.gone, ["auth", "list"]);
    }

    #[test]
    fn a_request_read_whole_and_then_changed_by_a_key_says_what_changed() {
        let told = of_long(|g| {
            let before = g.req.to_string().len();
            g.req.body_mut()["seen"] = json!(true);
            g.req["params"]["apiPath"] = json!("test");
            Ok(json!(g.req.to_string().len() > before))
        });
        let long = "x".repeat(80);
        assert_eq!(told.returned, Some(json!(true)));
        assert_eq!(changed(&told), json!({ "body": { "text": long, "kept": true, "seen": true } }));
        assert!(told.gone.is_empty());
    }

    #[test]
    fn a_request_is_indexed_by_what_a_value_is_indexed_by() {
        let told = of_long(|g| {
            let (name, owned) = ("requestId", String::from("stopExecutionOnReturn"));
            let by_all = json!([g.req[name], g.req[&name], g.req[owned.clone()], g.req[&owned], g.req[0], g.req["params"]["apiPath"], g.req["none"]["deeper"]]);
            g.req[owned] = json!(false);
            Ok(by_all)
        });
        assert_eq!(told.returned, Some(json!(["r1", "r1", true, true, null, "test", null])));
        // requestId, stopExecutionOnReturn and params when they were read, and what was changed once more.
        assert_eq!((changed(&told), told.reads), (json!({ "stopExecutionOnReturn": false }), 4));
    }

    #[test]
    fn a_request_is_read_from_several_threads() {
        let told = of_long(|g| {
            let req = &g.req;
            let lengths: Vec<usize> = std::thread::scope(|scope| {
                let readers: Vec<_> = (0..8).map(|_| scope.spawn(|| req.body()["text"].as_str().map_or(0, str::len))).collect();
                readers.into_iter().map(|reader| reader.join().unwrap_or(0)).collect()
            });
            // One text was read, whichever thread asked first.
            Ok(json!([lengths, g.req.0.came.reads.load(std::sync::atomic::Ordering::Relaxed)]))
        });
        assert_eq!(told.returned, Some(json!([[80, 80, 80, 80, 80, 80, 80, 80], 1])));
        // The request and the answer go from thread to thread as a value does, and are caught as one is.
        fn as_a_value<T: Send + Sync + std::panic::UnwindSafe + std::panic::RefUnwindSafe>() {}
        as_a_value::<Request>();
        as_a_value::<Response>();
    }

    #[test]
    fn a_request_which_is_taken_or_replaced_says_what_is_in_its_place() {
        let told = of_long(|g| {
            let taken: Value = std::mem::take(&mut g.req).into();
            Ok(json!([taken["requestId"], g.req.body()]))
        });
        assert_eq!(told.returned, Some(json!(["r1", null])));
        assert_eq!((changed(&told), told.instead), (json!({}), Some(Value::Null)));
        let told = of_long(|g| {
            *g.req = json!(7);
            Ok(Value::Null)
        });
        assert_eq!(told.instead, Some(json!(7)));
        // What is put in its place and made an object again is the request : what came is gone.
        let told = of_long(|g| {
            *g.req = Value::Null;
            g.req["a"] = json!(1);
            Ok(Value::Null)
        });
        assert_eq!((changed(&told), told.gone.len(), told.instead), (json!({ "a": 1 }), 9, None));
        // Taken and put back, changed : exactly what was changed is said.
        let told = of_long(|g| {
            let mut mine = std::mem::take(&mut g.req);
            mine.body_mut()["seen"] = json!(true);
            let _ = mine.headers_mut();
            g.req = mine;
            Ok(Value::Null)
        });
        assert_eq!(changed(&told), json!({ "body": { "text": "x".repeat(80), "kept": true, "seen": true } }));
        assert!(told.gone.is_empty() && told.instead.is_none());
        // A copy which was made before a change, put in the place of the request : nothing changed.
        let told = of_long(|g| {
            let before = g.req.clone();
            g.req.set_body(json!("changed"));
            g.req = before;
            Ok(g.req.body()["kept"].clone())
        });
        assert_eq!((changed(&told), told.returned), (json!({}), Some(json!(true))));
    }

    #[test]
    fn a_request_which_is_no_object_is_handed_over_as_the_value_it_is() {
        // What the code before left in the place of the request : this code finds it, and leaves it.
        let told = told_of(&Hands { whole: Some(b"[1,2]"), res: b"{}", ..Hands::default() }, |g| Ok(json!([g.req[1], g.req.body(), g.req.is_array()])));
        assert_eq!((changed(&told), told.returned, told.instead), (json!({}), Some(json!([2, null, true])), Some(json!([1, 2]))));
        // Made an object again, it has the parts the code gave it.
        let told = told_of(&Hands { whole: Some(b"7"), res: b"{}", ..Hands::default() }, |g| {
            *g.req = json!({ "body": { "a": 1 } });
            g.req.set_query(json!({}));
            Ok(Value::Null)
        });
        assert_eq!((changed(&told), told.instead, told.gone.len()), (json!({ "body": { "a": 1 }, "query": {} }), None, 0));
    }

    #[test]
    fn a_part_which_can_not_be_read_is_an_error_of_the_run() {
        let hands = Hands { parts: vec![("body", &b"{not json"[..]), ("query", &b"{}"[..])], res: b"{}", ..Hands::default() };
        let told = told_of(&hands, |g| Ok(g.req.body()["a"].clone()));
        let message = told.errors.as_ref().and_then(|errors| errors[0]["message"].as_str()).unwrap_or_default().to_owned();
        assert!(message.starts_with("panic: 'body' of the request can not be read : "), "{message}");
        assert_eq!((changed(&told), told.returned), (json!({}), None));
        // A part nested deeper than `serde_json` reads is such a part ; the code which leaves it alone runs.
        let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
        let hands = Hands { parts: vec![("body", deep.as_bytes()), ("query", &br#"{"a":1}"#[..])], res: b"{}", ..Hands::default() };
        let told = told_of(&hands, |g| Ok(g.req.query()["a"].clone()));
        assert_eq!((told.returned, told.errors), (Some(json!(1)), None));
        let told = told_of(&hands, |g| Ok(json!(g.req.body().is_array())));
        assert!(told.errors.is_some_and(|errors| errors[0]["message"].as_str().is_some_and(|message| message.contains("'body' of the request can not be read : recursion limit exceeded"))));
        // Set without being read, it goes back : what it was can not be known.
        let told = told_of(&hands, |g| {
            g.req.set_body(json!({}));
            Ok(Value::Null)
        });
        assert_eq!((changed(&told), told.errors), (json!({ "body": {} }), None));
        // The request as the value it is needs every part : the code which asks for it ends, and nothing changed.
        let told = told_of(&hands, |g| {
            g.req.query_mut()["b"] = json!(2);
            Ok(json!(g.req.as_object().map(Map::len)))
        });
        assert!(told.errors.is_some());
        assert_eq!(changed(&told), json!({ "query": { "a": 1, "b": 2 } }));
    }

    fn of_rows(main: Main) -> Told {
        let rows = json!([{ "id": 1, "name": "one" }, { "id": 2, "name": "two" }]);
        told_by(&json!({ "req": { "body": {} }, "res": { "errors": [], "output": rows, "totalCount": 2 } }), main)
    }

    #[test]
    fn what_an_api_made_is_read_when_a_hook_reads_it_and_goes_back_when_it_was_touched() {
        let rows = json!([{ "id": 1, "name": "one" }, { "id": 2, "name": "two" }]);
        // Left alone : it is not read, and does not go back. It keeps its place among the members of the answer.
        let told = of_rows(|g| {
            g.res.shared_mut()["seen"] = json!(true);
            Ok(Value::Null)
        });
        assert_eq!(serde_json::to_string(&told.res).unwrap_or_default(), r#"{"errors":[],"output":null,"totalCount":2,"shared":{"seen":true}}"#);
        assert_eq!((&told.output, told.no_output, told.reads), (&None, false, 0));
        // Read and left as it is : it goes back, as every runner sends back what its code read of an answer.
        let told = of_rows(|g| {
            let count = g.res.output().as_array().map(Vec::len);
            g.res.shared_mut()["count"] = json!(count);
            Ok(Value::Null)
        });
        assert_eq!((&told.output, &told.res["shared"], told.reads), (&Some(rows.clone()), &json!({ "count": 2 }), 1));
        // Changed where it is.
        let told = of_rows(|g| {
            g.res.output_mut()[0]["name"] = json!("changed");
            if let Some(rows) = g.res.output_mut().as_array_mut() {
                rows.push(json!({ "id": 3 }));
            }
            Ok(Value::Null)
        });
        assert_eq!(told.output, Some(json!([{ "id": 1, "name": "changed" }, { "id": 2, "name": "two" }, { "id": 3 }])));
        assert_eq!(told.res, json!({ "errors": [], "output": null, "totalCount": 2 }));
        // Put anew, without being read.
        let told = of_rows(|g| {
            g.res.set_output(json!({ "rows": 0 }));
            Ok(Value::Null)
        });
        assert_eq!((&told.output, told.reads), (&Some(json!({ "rows": 0 })), 0));
        // Set to nothing : it is there, and is nothing.
        let told = of_rows(|g| {
            g.res.set_output(Value::Null);
            Ok(Value::Null)
        });
        assert_eq!((&told.output, told.no_output), (&Some(Value::Null), false));
        // Taken away.
        let told = of_rows(|g| {
            if let Some(res) = g.res.as_object_mut() {
                res.remove("output");
            }
            Ok(Value::Null)
        });
        assert_eq!((&told.output, told.no_output, &told.res), (&None, true, &json!({ "errors": [], "totalCount": 2 })));
        // Written as JSON with the answer : it was read.
        let told = of_rows(|g| {
            let long = serde_json::to_string(&g.res)?.len() > 40;
            g.res.shared_mut()["text"] = json!(long);
            Ok(Value::Null)
        });
        assert_eq!((&told.output, &told.res["shared"], told.reads), (&Some(rows), &json!({ "text": true }), 1));
        // What `main` returns is no part of the answer the code was given.
        let told = of_rows(|_| Ok(json!("mine")));
        assert_eq!((told.returned, told.output, told.reads), (Some(json!("mine")), None, 0));
    }

    #[test]
    fn an_output_which_came_in_the_answer_goes_back_as_every_member_does() {
        // A number, a text : what is no list and no object does not go by itself.
        let told = told_by(&json!({ "req": {}, "res": { "errors": [], "output": 5, "totalCount": 1 } }), |_| Ok(Value::Null));
        assert_eq!((&told.output, &told.res), (&Some(json!(5)), &json!({ "errors": [], "output": null, "totalCount": 1 })));
        // An answer without one has none, and gets the one the code sets.
        let told = told_by(&json!({ "req": {}, "res": { "errors": [] } }), |g| {
            let before = g.res.output().clone();
            g.res.set_output(json!([before]));
            Ok(Value::Null)
        });
        assert_eq!((&told.output, &told.res, told.no_output), (&Some(json!([null])), &json!({ "errors": [], "output": null }), false));
        let told = told_by(&json!({ "req": {}, "res": { "errors": [] } }), |_| Ok(Value::Null));
        assert_eq!((&told.output, &told.res, told.no_output), (&None, &json!({ "errors": [] }), false));
    }

    #[test]
    fn an_answer_which_is_replaced_is_an_empty_one_and_nothing_panics() {
        // Before : the logs were written into what was no object, outside of what catches a panic of the code, and
        // the runner ended.
        let told = of_rows(|g| {
            *g.res = json!(7);
            g.logger.log("x");
            Ok(Value::Null)
        });
        assert_eq!((&told.res, told.no_output, &told.errors), (&json!({ "logs": ["x"] }), true, &None));
        let told = of_rows(|g| {
            *g.res = json!(7);
            Ok(json!("x"))
        });
        assert_eq!((&told.res, &told.returned), (&json!({}), &Some(json!("x"))));
        // An answer taken out of `g` leaves nothing in it either.
        let told = of_rows(|g| {
            let mine: Value = std::mem::take(&mut g.res).into();
            Ok(mine["totalCount"].clone())
        });
        assert_eq!((&told.res, &told.returned, told.no_output), (&json!({}), &Some(json!(2)), true));
        // Logs which are no list are replaced by the ones which were written.
        let told = told_by(&json!({ "req": {}, "res": { "logs": "none" } }), |g| {
            g.logger.info(json!({ "a": 1 }));
            Ok(Value::Null)
        });
        assert_eq!(told.res, json!({ "logs": ["{\n    \"a\": 1\n}"] }));
    }

    #[test]
    fn a_logger_nobody_listens_to_writes_nothing() {
        let logs: Main = |g| {
            g.logger.log("a line");
            g.sys.db.get_all(GetAll::default().collection("c"))?;
            Ok(Value::Null)
        };
        let told = told_of(&Hands { res: br#"{"logs":[]}"#, quiet: true, ..Hands::default() }, logs);
        // The logs of a call are the backend's : it sends none when nobody keeps them.
        assert_eq!(told.res, json!({ "logs": ["a log", "another"] }));
        let told = told_of(&Hands { res: br#"{"logs":[]}"#, ..Hands::default() }, logs);
        assert_eq!(told.res, json!({ "logs": ["a line", "a log", "another"] }));
    }

    #[test]
    fn the_names_of_what_goes_back_keep_the_order_they_came_in() {
        // The order of a sort, of the stages of a pipeline, of the keys of an index : a part which changed goes back
        // with its names where they were, and what the code adds comes after them.
        let hands = Hands { parts: vec![("query", &br#"{"sort":{"zip":1,"age":-1,"10":1},"find":{"b":1,"a":2}}"#[..])], res: br#"{"zeta":1,"errors":[],"alpha":2}"#, ..Hands::default() };
        let told = told_of(&hands, |g| {
            g.req.query_mut()["find"]["c"] = json!(3);
            g.req.query_mut()["added"] = json!(true);
            g.res["last"] = json!(0);
            let sort: Vec<&str> = g.req.query()["sort"].as_object().map(|sort| sort.keys().map(String::as_str).collect()).unwrap_or_default();
            Ok(json!(sort.join(",")))
        });
        assert_eq!(told.returned, Some(json!("zip,age,10")));
        assert_eq!(serde_json::to_string(&told.req).unwrap_or_default(), r#"{"query":{"sort":{"zip":1,"age":-1,"10":1},"find":{"b":1,"a":2,"c":3},"added":true}}"#);
        assert_eq!(serde_json::to_string(&told.res).unwrap_or_default(), r#"{"zeta":1,"errors":[],"alpha":2,"last":0}"#);
        // The same members in another order are another part.
        let told = told_of(&hands, |g| {
            let (sort, find) = (g.req.query()["sort"].clone(), g.req.query()["find"].clone());
            g.req.set_query(json!({ "find": find, "sort": sort }));
            Ok(Value::Null)
        });
        assert_eq!(serde_json::to_string(&told.req).unwrap_or_default(), r#"{"query":{"find":{"b":1,"a":2},"sort":{"zip":1,"age":-1,"10":1}}}"#);
    }

    /// Values of every kind, some of them the same but for what `==` does not see : the order of names, `-0.0`.
    fn values(seed: u64) -> impl FnMut() -> Value {
        let mut state = seed;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        fn value(next: &mut impl FnMut() -> u64, depth: u32) -> Value {
            match next() % if depth > 2 { 7 } else { 9 } {
                0 => Value::Null,
                1 => json!(next() % 2 == 0),
                2 => json!((next() % 5) as i64 - 2),
                3 => json!([0.0, -0.0, 1.0, 1.5, 1e21][(next() % 5) as usize]),
                4 => json!(next() % 3),
                5 => Value::String(["", "a", "b\"", "é😀"][(next() % 4) as usize].to_owned()),
                6 => json!(u64::MAX - next() % 2),
                7 => Value::Array((0..next() % 4).map(|_| value(next, depth + 1)).collect()),
                _ => {
                    let mut names = vec!["a", "b", "10", "z"];
                    names.rotate_left((next() % 4) as usize);
                    Value::Object(names.into_iter().take((next() % 4) as usize).map(|name| (name.to_owned(), value(next, depth + 1))).collect())
                }
            }
        }
        move || value(&mut next, 0)
    }

    #[test]
    fn two_values_are_the_same_when_they_are_written_the_same() {
        let written = |value: &Value| serde_json::to_vec(value).unwrap_or_default();
        assert!(ffi::same(&json!({ "a": 1, "b": [1.5, "x", null] }), &json!({ "a": 1, "b": [1.5, "x", null] })));
        for (one, other) in [
            (json!({ "a": 1, "b": 2 }), json!({ "b": 2, "a": 1 })),
            (json!(0.0), json!(-0.0)),
            (json!(1), json!(1.0)),
            (json!([1, 2]), json!([1, 2, 3])),
            (json!({ "a": 1 }), json!({ "a": 1, "b": null })),
            (json!(null), json!(false)),
        ] {
            assert!(!ffi::same(&one, &other), "{one} {other}");
            assert_ne!(written(&one), written(&other));
        }
        // Whatever the values hold : the same when, and only when, the JSON of both is the same text.
        let (mut next, mut same, mut equal) = (values(0x9e37_79b9_7f4a_7c15), 0, 0);
        let all: Vec<Value> = (0..600).map(|_| next()).collect();
        for one in &all {
            for other in &all {
                assert_eq!(ffi::same(one, other), written(one) == written(other), "{one} {other}");
                same += usize::from(ffi::same(one, other));
                equal += usize::from(one == other);
            }
        }
        // (The values are of both kinds : many pairs are the same, and some are equal without being the same.)
        assert!(same > all.len() && equal > same, "{same} {equal}");
    }

    #[test]
    fn what_the_code_leaves_is_written_as_serde_writes_it_down_to_a_depth() {
        let mut next = values(0x2545_f491_4f6c_dd1d);
        for _ in 0..500 {
            let value = next();
            let mut out = Vec::new();
            assert!(written(&mut out, &value).is_ok());
            assert_eq!(out, serde_json::to_vec(&value).unwrap_or_default(), "{value}");
        }
        let nested = |depth: usize| (0..depth).fold(json!(1), |inner, at| if at % 2 == 0 { json!([inner]) } else { json!({ "a": inner }) });
        let (deepest, deeper) = (nested(ffi::DEEPEST), nested(ffi::DEEPEST + 1));
        assert!(written(&mut Vec::new(), &deepest).is_ok());
        let refused = written(&mut Vec::new(), &deeper).err().map(|error| error.to_string()).unwrap_or_default();
        assert_eq!(refused, "it is nested deeper than 510 lists and objects");
        dismantle(vec![deepest, deeper]);
    }

    #[test]
    fn what_is_nested_too_deep_to_be_written_is_the_error_of_the_run() {
        /// A value nested deeper than a function can call itself : written, compared or dropped the usual way, it
        /// would end the process.
        fn abyss() -> Value {
            (0..200_000).fold(json!(1), |inner, _| Value::Array(vec![inner]))
        }
        let said = |told: &Told| told.errors.as_ref().and_then(|errors| errors[0]["message"].as_str()).unwrap_or_default().to_owned();
        let refused = "What the code left can not be written as JSON : it is nested deeper than 510 lists and objects";
        // Returned.
        let told = of_long(|_| Ok(abyss()));
        assert_eq!((said(&told), &told.res, told.returned.is_none()), (refused.to_owned(), &json!({}), true));
        // Left in a part of the request, in the answer, in the errors.
        let told = of_long(|g| {
            g.req.body_mut()["deep"] = abyss();
            g.req["added"] = abyss();
            Ok(Value::Null)
        });
        assert_eq!((said(&told), changed(&told)), (refused.to_owned(), json!({})));
        let told = of_long(|g| {
            g.res.shared_mut()["deep"] = abyss();
            g.res.set_output(abyss());
            Ok(Value::Null)
        });
        assert_eq!(said(&told), refused);
        // (Put there as the value it is : `json!` would walk it.)
        let told = of_long(|_| Err(Errors { list: vec![Value::Object([("value".to_owned(), abyss())].into_iter().collect())] }));
        assert_eq!(said(&told), refused);
        // What is as deep as the backend reads goes through.
        let told = of_long(|g| {
            g.req.set_body((0..ffi::DEEPEST).fold(json!(1), |inner, _| Value::Array(vec![inner])));
            Ok((0..ffi::DEEPEST).fold(json!(1), |inner, _| Value::Array(vec![inner])))
        });
        assert_eq!(told.errors, None);
        assert!(told.req.contains_key("body") && told.returned.is_some());
    }

    #[test]
    fn what_was_left_is_read_record_by_record() {
        let nothing = |_: &mut Vec<u8>| Ok::<(), ()>(());
        let mut out = Vec::new();
        assert_eq!(ffi::record(&mut out, ffi::LEFT_PART, "body é", |out| { out.extend_from_slice(br#"{"a":1}"#); Ok::<(), ()>(()) }), Ok(()));
        assert_eq!(ffi::record(&mut out, ffi::LEFT_GONE, "", nothing), Ok(()));
        // A record whose text is refused leaves nothing.
        let before = out.len();
        assert_eq!(ffi::record(&mut out, ffi::LEFT_ANSWER, "x", |out| { out.extend_from_slice(b"half"); Err("refused") }), Err("refused"));
        assert_eq!(out.len(), before);
        assert_eq!(ffi::record(&mut out, ffi::LEFT_END, "", nothing), Ok(()));
        let read: Vec<(u8, &[u8], &[u8])> = ffi::records(&out).collect();
        assert_eq!(read, [(ffi::LEFT_PART, "body é".as_bytes(), &br#"{"a":1}"#[..]), (ffi::LEFT_GONE, &b""[..], &b""[..]), (ffi::LEFT_END, &b""[..], &b""[..])]);
        // What is cut short ends where it is cut : whoever reads it sees no last record.
        for cut in 0..out.len() {
            let read: Vec<u8> = ffi::records(&out[..cut]).map(|(kind, _, _)| kind).collect();
            assert!(!read.contains(&ffi::LEFT_END), "{cut}");
        }
        // Lengths which say more than there is are no record.
        let mut lies = vec![ffi::LEFT_PART];
        lies.extend_from_slice(&u32::MAX.to_le_bytes());
        lies.extend_from_slice(&u64::MAX.to_le_bytes());
        lies.extend_from_slice(b"body{}");
        assert_eq!(ffi::records(&lies).count(), 0);
    }

    #[test]
    fn bytes_are_handed_over_as_their_base64() {
        assert_eq!(bytes([0x89, 0x50, 0, 0xff]), json!({ "$am": "b", "v": "iVAA/w==" }));
        assert_eq!(bytes(b"\x89PNG\r\n\x1a\n"), json!({ "$am": "b", "v": "iVBORw0KGgo=" }));
        for (given, written) in [(&b""[..], ""), (b"a", "YQ=="), (b"ab", "YWI="), (b"abc", "YWJj"), (b"abcd", "YWJjZA==")] {
            assert_eq!(base64(given), written, "{given:?}");
        }
    }
}
