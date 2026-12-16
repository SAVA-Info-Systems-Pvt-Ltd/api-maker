//! Files sent to a custom API in a form of several parts, as the Node.js backend reads them (`fastify-multer` with
//! the fields `files`, `files1` … `files21`, `@fastify/busboy` under it) : every file is written to the folder of
//! the uploads under a name of 32 hexadecimal letters, and the API gets, for each field, the list of its files
//! (`fieldname`, `originalname`, `encoding`, `mimetype`, `destination`, `filename`, `path`, `size`). The other parts
//! are the fields of the body (`append-field` : `a[b]`, `a[]`, `a[0]`).
//!
//! A form is read while it arrives : a file goes to its place in the folder of the uploads piece by piece, and
//! nothing of it stays in memory, however long it is. What a form may be has limits ([`Limits`]) : its length, the
//! number of its files, and what its fields which are no files hold together, which is kept in memory.

use std::path::{Path, PathBuf};

use bson::{Bson, Document, doc};
use bytes::Bytes;
use futures_util::Stream;
use tokio::io::AsyncWriteExt as _;

use crate::intake::Gone;

/// The fields files may be sent in (`EFilesVariables`) : `files`, then `files1` to `files50`.
pub static FIELDS: std::sync::LazyLock<Vec<String>> = std::sync::LazyLock::new(|| {
    std::iter::once("files".to_owned()).chain((1..=50).map(|at| format!("files{at}"))).collect()
});
/// The most fields which are no files : each is a key of the body its API gets.
const MOST_FIELDS: usize = 10_000;
/// The most steps the name of a field goes down (`a[b][c]` goes down three) : no body a person writes is that deep,
/// and the fields are put together step by step, as deep as their names say. A name is as long as the form may be :
/// `a` followed by `[b]` some hundred thousand times went deeper than the stack of a thread of the server holds.
const MOST_STEPS: usize = 100;
/// The furthest place a field names in a list (`a[9]`) : the places before it which no field names hold `null`, and a
/// list has no more places than a form has fields. `a[4294967295]` took the memory of four billion of them at once,
/// and the server with it.
const MOST_PLACE: usize = MOST_FIELDS;
/// How much of a file is gathered before it is written : fewer trips to the disk than pieces which arrive.
const WRITTEN_AT_ONCE: usize = 256 * 1024;
/// What the name of a file which is being written ends with : it takes its own name once it is whole.
const PART: &str = ".part";
/// While a form arrives, the files it wrote are told this often that they are in use, and all of them once it is whole
/// when it took this long : the upkeep of a server removes the files of the folder of the uploads nothing wrote for a
/// while (`uploadedFileRemoveOlderThanThisTimeInSeconds`, 30 minutes), and a long form may take longer than that. Its
/// first files would go before its code read them.
const KEPT_FRESH_EVERY: std::time::Duration =
    if cfg!(test) { std::time::Duration::from_millis(200) } else { std::time::Duration::from_secs(60) };

/// What a form may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The most bytes of the whole form (`uploadLimit`).
    pub size: u64,
    /// The most files (`uploadMaxFiles`).
    pub files: usize,
    /// The most bytes its fields which are no files hold together, and so the longest value of one of them : they are
    /// kept in memory, as a body is (`bodyLimit`). busboy takes 1 MiB a value at most (`fieldSize`) whatever the
    /// settings of the Node.js backend say : here a text as long as a body may be is sent in a form too.
    pub fields: usize,
}

/// What a form of several parts holds.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Uploaded {
    /// The fields which are no files.
    pub body: Document,
    /// The files of each field.
    pub files: Document,
}

/// Why a form is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// A rule of multer (`MulterError`) : its message.
    Multer(&'static str),
    /// The form could not be read : the message of busboy.
    Unreadable(String),
    /// The form is longer than a form may be.
    TooLarge,
    /// The form did not arrive in the time a body has.
    TooSlow,
}

impl Refused {
    /// The envelope of the answer (`setErrorHandler` of the Node.js backend), with its status.
    #[must_use]
    pub fn envelope(&self) -> (u16, Document) {
        match self {
            Self::Multer(message) => {
                let error = doc! {
                    "code": 400,
                    "message": format!("Only '{}' field|key is supported in file uploading.", FIELDS.join(", ")),
                    "systemMessage": *message,
                };
                (
                    400,
                    doc! { "success": false, "statusCode": 400, "data": null, "errors": [error], "stackTraceErrors": [] },
                )
            }
            Self::Unreadable(message) => {
                let error = doc! { "stack": format!("Error: {message}"), "message": message };
                (
                    500,
                    doc! { "success": false, "statusCode": 500, "data": null, "errors": [error], "stackTraceErrors": [] },
                )
            }
            Self::TooLarge => crate::api::body_too_large(),
            Self::TooSlow => (408, Document::new()),
        }
    }
}

/// The files a form wrote. They are removed again unless the form was read whole : when it is refused, and when its
/// request is given up half way (its caller went away while a file arrived).
#[derive(Debug, Default)]
struct Written {
    paths: Vec<PathBuf>,
    kept: bool,
}

impl Drop for Written {
    fn drop(&mut self) {
        if !self.kept {
            for path in &self.paths {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

/// Reads a form of several parts while it arrives, the files written to `folder` piece by piece. A form which is
/// refused, or whose request is given up, leaves no file behind.
///
/// # Errors
///
/// See [`Refused`].
pub async fn read<S>(content_type: &str, body: S, folder: &Path, limits: Limits) -> Result<Uploaded, Refused>
where
    S: Stream<Item = Result<Bytes, Gone>> + Send,
{
    let mut body = std::pin::pin!(body);
    let mut written = Written::default();
    match read_into(content_type, body.as_mut(), folder, limits, &mut written).await {
        Ok(uploaded) => {
            written.kept = true;
            Ok(uploaded)
        }
        Err(refused) => {
            // Its files go first. Then what the caller still sends is taken for a moment : it reads its answer,
            // where it would find its connection ended while it still sends.
            drop(written);
            if refused != Refused::TooSlow {
                crate::body::throw_away_pieces(body).await;
            }
            Err(refused)
        }
    }
}

/// Reads a form of several parts which is in memory already (a request which came inside the encrypted channel).
///
/// # Errors
///
/// See [`Refused`].
pub async fn read_bytes(content_type: &str, bytes: Bytes, folder: &Path, limits: Limits) -> Result<Uploaded, Refused> {
    read(content_type, futures_util::stream::once(async move { Ok::<Bytes, Gone>(bytes) }), folder, limits).await
}

/// What multer says of a form it stopped reading, as the reason the form is refused.
fn refusal(error: &multer::Error) -> Refused {
    match error {
        multer::Error::StreamSizeExceeded { .. } => Refused::TooLarge,
        multer::Error::StreamReadFailed(failed) if failed.downcast_ref::<Gone>() == Some(&Gone::TooSlow) => {
            Refused::TooSlow
        }
        _ => Refused::Unreadable("Unexpected end of multipart data".to_owned()),
    }
}

async fn read_into<S>(
    content_type: &str,
    body: std::pin::Pin<&mut S>,
    folder: &Path,
    limits: Limits,
    written: &mut Written,
) -> Result<Uploaded, Refused>
where
    S: Stream<Item = Result<Bytes, Gone>> + Send,
{
    let boundary = multer::parse_boundary(content_type)
        .map_err(|_| Refused::Unreadable("Multipart: Boundary not found".to_owned()))?;
    let constraints = multer::Constraints::new().size_limit(multer::SizeLimit::new().whole_stream(limits.size));
    let mut multipart = multer::Multipart::with_constraints(body, boundary, constraints);
    let mut fields = Fields::default();
    let mut files = Document::new();
    // The folder as `path.join` writes it : without `.` and `..`.
    let folder = &normalized(folder);
    let destination = folder.display().to_string();
    let _ = tokio::fs::create_dir_all(folder).await;
    let started = tokio::time::Instant::now();
    let mut fresh = started;
    loop {
        if fresh.elapsed() >= KEPT_FRESH_EVERY {
            keep_fresh(&written.paths).await;
            fresh = tokio::time::Instant::now();
        }
        let mut field = match multipart.next_field().await {
            Ok(Some(field)) => field,
            Ok(None) => break,
            Err(error) => return Err(refusal(&error)),
        };
        // A browser writes the name of a file as it is, in UTF-8 (`filename="résumé.pdf"`) : a header of a part is read
        // as its bytes, not only when it is ASCII.
        let header =
            |name: &str| field.headers().get(name).map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned());
        // Only the parts of a form are read.
        if !header("content-disposition")
            .is_some_and(|disposition| disposition.trim_start().to_ascii_lowercase().starts_with("form-data"))
        {
            continue;
        }
        let name = field.name().unwrap_or_default().to_owned();
        let kind = header("content-type")
            .and_then(|kind| kind.split(';').next().map(|kind| kind.trim().to_ascii_lowercase()))
            .filter(|kind| !kind.is_empty())
            .unwrap_or_else(|| "text/plain".to_owned());
        let encoding = header("content-transfer-encoding")
            .map_or_else(|| "7bit".to_owned(), |encoding| encoding.to_ascii_lowercase());
        let file_name = field.file_name().map(basename);
        let is_file = kind == "application/octet-stream" || file_name.is_some();
        if !is_file {
            // A field which is no file is kept in memory : its value has a longest length, and so have all of them.
            let mut value: Vec<u8> = Vec::new();
            while let Some(piece) = field.chunk().await.map_err(|error| refusal(&error))? {
                if value.len() + piece.len() > limits.fields {
                    return Err(Refused::Multer("Field value too long"));
                }
                value.extend_from_slice(&piece);
            }
            if !fields.room_for(&name, value.len(), limits.fields) {
                return Err(Refused::Multer("Too many fields"));
            }
            fields.append(&name, Bson::String(String::from_utf8_lossy(&value).into_owned()))?;
            continue;
        }
        // A part without the name of a file is no file (`if (!filename) return fileStream.resume()`).
        let Some(original) = file_name.filter(|file_name| !file_name.is_empty()) else { continue };
        if !FIELDS.contains(&name) {
            return Err(Refused::Multer("Unexpected field"));
        }
        if written.paths.len() >= limits.files {
            return Err(Refused::Multer("Too many files"));
        }
        let mut random = [0_u8; 16];
        getrandom::fill(&mut random).map_err(|error| Refused::Unreadable(error.to_string()))?;
        let filename = hex::encode(random);
        let path = folder.join(&filename);
        // The file is written under a name of its own, and takes its name once it is whole : nothing sees it under its
        // name before. A sandbox sees the folder through a mount of its own, which keeps what it knew of a file for a
        // moment (Docker on a Mac) : a file it knew while it was written is one it reads short, as long as it was.
        let part = folder.join(format!("{filename}{PART}"));
        // The file is one of the form from here on : it goes with a form which is refused.
        written.paths.push(part.clone());
        let unwritable = |error: std::io::Error| Refused::Unreadable(error.to_string());
        let mut file = tokio::io::BufWriter::with_capacity(
            WRITTEN_AT_ONCE,
            tokio::fs::File::create(&part).await.map_err(unwritable)?,
        );
        let mut size = 0_u64;
        while let Some(piece) = field.chunk().await.map_err(|error| refusal(&error))? {
            size += piece.len() as u64;
            file.write_all(&piece).await.map_err(unwritable)?;
            if fresh.elapsed() >= KEPT_FRESH_EVERY {
                keep_fresh(&written.paths).await;
                fresh = tokio::time::Instant::now();
            }
        }
        file.flush().await.map_err(unwritable)?;
        // (Closed before it is renamed : Windows renames no file which is open.)
        drop(file.into_inner().into_std().await);
        tokio::fs::rename(&part, &path).await.map_err(unwritable)?;
        if let Some(last) = written.paths.last_mut() {
            last.clone_from(&path);
        }
        let file = doc! {
            "fieldname": &name,
            "originalname": original,
            "encoding": encoding,
            "mimetype": kind,
            "destination": &destination,
            "filename": filename,
            "path": path.display().to_string(),
            "size": i64::try_from(size).unwrap_or(i64::MAX),
        };
        match files.get_mut(&name) {
            Some(Bson::Array(listed)) => listed.push(Bson::Document(file)),
            _ => {
                files.insert(name, vec![Bson::Document(file)]);
            }
        }
    }
    // Its code reads its files from now on : they have as long as any file of the folder has, from now.
    if started.elapsed() >= KEPT_FRESH_EVERY {
        keep_fresh(&written.paths).await;
    }
    Ok(Uploaded { body: fields.into_body(), files })
}

/// Tells files of the folder of the uploads that they are in use : they were written now ([`KEPT_FRESH_EVERY`]). A
/// file which can not be told so is left as it is.
async fn keep_fresh(paths: &[PathBuf]) {
    let paths = paths.to_vec();
    let now = std::time::SystemTime::now();
    let _ = tokio::task::spawn_blocking(move || {
        for path in paths {
            let _ = std::fs::File::options().write(true).open(&path).and_then(|file| file.set_modified(now));
        }
    })
    .await;
}

/// A path without its `.` and `..` parts (`path.normalize`).
fn normalized(path: &Path) -> std::path::PathBuf {
    let mut out = std::path::PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// Where the files of a form were written.
#[must_use]
pub fn paths_of(files: &Document) -> Vec<String> {
    files
        .values()
        .filter_map(Bson::as_array)
        .flatten()
        .filter_map(|file| file.as_document().and_then(|file| file.get_str("path").ok()).map(str::to_owned))
        .collect()
}

/// The name of a file without its folders (`basename` of busboy) : `..` and `.` are no names.
fn basename(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    if name == ".." || name == "." { String::new() } else { name.to_owned() }
}

/// A step of the name of a field (`append-field`).
#[derive(Debug, Clone)]
struct Step {
    key: String,
    /// `[]` : the value is added to a list.
    append: bool,
    /// What the next step makes of this one : a list or an object.
    next_is_list: bool,
    last: bool,
}

/// `parsePath` of `append-field` : `a[b][0]`, `a[]`; a name it can not read is one key. `None` for a name which goes
/// down more than [`MOST_STEPS`] steps : it is read no further, however long it is.
fn parse_path(key: &str) -> Option<Vec<Step>> {
    let failure = || Some(vec![Step { key: key.to_owned(), append: false, next_is_list: false, last: true }]);
    let first = key.split('[').next().unwrap_or_default();
    if first.is_empty() {
        return failure();
    }
    let mut steps = vec![Step { key: first.to_owned(), append: false, next_is_list: false, last: false }];
    let mut rest = &key[first.len()..];
    while !rest.is_empty() {
        if steps.len() > MOST_STEPS {
            return None;
        }
        if rest.starts_with("[]") {
            rest = &rest[2..];
            if let Some(tail) = steps.last_mut() {
                tail.append = true;
            }
            if !rest.is_empty() {
                return failure();
            }
            continue;
        }
        let Some(inner) = rest.strip_prefix('[') else { return failure() };
        let Some(end) = inner.find(']') else { return failure() };
        let part = &inner[..end];
        if part.is_empty() {
            return failure();
        }
        let is_index = part.bytes().all(|byte| byte.is_ascii_digit());
        if let Some(tail) = steps.last_mut() {
            tail.next_is_list = is_index;
        }
        let key = if is_index {
            part.parse::<u64>().map_or_else(|_| part.to_owned(), |index| index.to_string())
        } else {
            part.to_owned()
        };
        steps.push(Step { key, append: false, next_is_list: false, last: false });
        rest = &inner[end + 1..];
    }
    if steps.len() > MOST_STEPS {
        return None;
    }
    if let Some(tail) = steps.last_mut() {
        tail.last = true;
    }
    Some(steps)
}

/// A value, while the fields are put together : a list keeps its holes.
#[derive(Debug, Clone)]
enum Slot {
    Value(Bson),
    List(Vec<Option<Slot>>),
    Object(Vec<(String, Slot)>),
}

/// The fields of a form which are no files, while they are put together (`appendField(body, key, value)` for each
/// of them) : the body of the request is made of them once, when the form is read.
#[derive(Debug)]
struct Fields {
    root: Slot,
    count: usize,
    /// The bytes of their names and their values.
    bytes: usize,
}

impl Default for Fields {
    fn default() -> Self {
        Self { root: Slot::Object(Vec::new()), count: 0, bytes: 0 }
    }
}

impl Fields {
    /// Whether one more field, with this name and a value of `length` bytes, is taken : there are no more than
    /// [`MOST_FIELDS`], and they hold no more than `most` bytes together. Counts it when it is.
    fn room_for(&mut self, name: &str, length: usize, most: usize) -> bool {
        let bytes = self.bytes.saturating_add(name.len()).saturating_add(length);
        if self.count >= MOST_FIELDS || bytes > most {
            return false;
        }
        self.count += 1;
        self.bytes = bytes;
        true
    }

    /// `appendField(body, key, value)`.
    ///
    /// # Errors
    ///
    /// A name which goes down more than [`MOST_STEPS`] steps, or names a place of a list further than [`MOST_PLACE`] :
    /// what it makes would not fit in the memory, or in the stack, of the server.
    fn append(&mut self, key: &str, value: Bson) -> Result<(), Refused> {
        let Some(steps) = parse_path(key) else { return Err(Refused::Multer("Field name too long")) };
        // A step which is followed by a list is followed by a place in it.
        let too_far = steps
            .windows(2)
            .any(|pair| pair[0].next_is_list && pair[1].key.parse::<usize>().is_ok_and(|place| place > MOST_PLACE));
        if too_far {
            return Err(Refused::Multer("Too many fields"));
        }
        put(&mut self.root, &steps, value);
        Ok(())
    }

    /// The body the fields make.
    fn into_body(self) -> Document {
        match bson_of(self.root) {
            Bson::Document(body) => body,
            _ => Document::new(),
        }
    }
}

fn bson_of(slot: Slot) -> Bson {
    match slot {
        Slot::Value(value) => value,
        Slot::List(items) => Bson::Array(items.into_iter().map(|item| item.map_or(Bson::Null, bson_of)).collect()),
        Slot::Object(entries) => {
            Bson::Document(entries.into_iter().map(|(name, slot)| (name, bson_of(slot))).collect())
        }
    }
}

/// The value of a key of an object or of a list.
fn get_mut<'a>(context: &'a mut Slot, step: &Step) -> Option<&'a mut Slot> {
    match context {
        Slot::Object(entries) => entries.iter_mut().find(|(name, _)| *name == step.key).map(|(_, slot)| slot),
        Slot::List(items) => step.key.parse::<usize>().ok().and_then(|at| items.get_mut(at)).and_then(Option::as_mut),
        Slot::Value(_) => None,
    }
}

fn set(context: &mut Slot, step: &Step, value: Slot) {
    match context {
        Slot::Object(entries) => match entries.iter_mut().find(|(name, _)| *name == step.key) {
            Some((_, slot)) => *slot = value,
            None => entries.push((step.key.clone(), value)),
        },
        Slot::List(items) => {
            if let Ok(at) = step.key.parse::<usize>() {
                if items.len() <= at {
                    items.resize(at + 1, None);
                }
                items[at] = Some(value);
            }
        }
        Slot::Value(_) => {}
    }
}

/// `setValue` and `setLastValue` of `append-field`, step by step.
fn put(context: &mut Slot, steps: &[Step], value: Bson) {
    let Some((step, rest)) = steps.split_first() else { return };
    if step.last {
        let current = get_mut(context, step).cloned();
        match current {
            None => set(
                context,
                step,
                if step.append { Slot::List(vec![Some(Slot::Value(value))]) } else { Slot::Value(value) },
            ),
            Some(Slot::List(mut items)) => {
                items.push(Some(Slot::Value(value)));
                set(context, step, Slot::List(items));
            }
            Some(Slot::Object(_)) => {
                // `setLastValue(currentValue, { key: '' }, currentValue[''], value)`
                if let Some(object) = get_mut(context, step) {
                    let empty = Step { key: String::new(), append: false, next_is_list: false, last: true };
                    put(object, std::slice::from_ref(&empty), value);
                }
            }
            Some(Slot::Value(scalar)) => {
                set(context, step, Slot::List(vec![Some(Slot::Value(scalar)), Some(Slot::Value(value))]));
            }
        }
        return;
    }
    let current = get_mut(context, step).cloned();
    let next = match current {
        None => {
            if step.next_is_list {
                Slot::List(Vec::new())
            } else {
                Slot::Object(Vec::new())
            }
        }
        Some(object @ Slot::Object(_)) => object,
        Some(Slot::List(items)) if step.next_is_list => Slot::List(items),
        Some(Slot::List(items)) => Slot::Object(
            items.into_iter().enumerate().filter_map(|(at, item)| item.map(|item| (at.to_string(), item))).collect(),
        ),
        Some(Slot::Value(scalar)) => Slot::Object(vec![(String::new(), Slot::Value(scalar))]),
    };
    set(context, step, next);
    if let Some(inner) = get_mut(context, step) {
        put(inner, rest, value);
    }
}

#[cfg(test)]
mod tests {
    use futures_util::StreamExt as _;

    use super::*;

    fn fields(pairs: &[(&str, &str)]) -> Document {
        let mut body = Fields::default();
        for (key, value) in pairs {
            body.append(key, Bson::String((*value).to_owned())).expect("a field which is taken");
        }
        body.into_body()
    }

    /// A folder of its own for the files of a test.
    fn folder(of: &str) -> PathBuf {
        std::env::temp_dir().join(format!("amrs-upload-{}-{of}", std::process::id()))
    }

    /// The files which are in a folder.
    fn files_in(folder: &Path) -> usize {
        std::fs::read_dir(folder).map_or(0, Iterator::count)
    }

    const PLENTY: Limits = Limits { size: 1 << 30, files: 1000, fields: 1 << 24 };
    const FORM: &str = "multipart/form-data; boundary=B";

    /// A part of a form which is a file, of the boundary `B`.
    fn file_part(field: &str, name: &str, content: &str) -> String {
        format!(
            "--B\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{name}\"\r\n\
             Content-Type: text/plain\r\n\r\n{content}\r\n"
        )
    }

    /// A part of a form which is a field.
    fn field_part(name: &str, value: &str) -> String {
        format!("--B\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
    }

    /// A body which arrives in pieces of `length` bytes.
    fn in_pieces(body: String, length: usize) -> impl Stream<Item = Result<Bytes, Gone>> + Send + 'static {
        let pieces: Vec<Result<Bytes, Gone>> =
            body.into_bytes().chunks(length.max(1)).map(|piece| Ok(Bytes::copy_from_slice(piece))).collect();
        futures_util::stream::iter(pieces)
    }

    #[test]
    fn fields_are_put_together_as_append_field_does() {
        assert_eq!(fields(&[("a", "1"), ("b", "2")]), doc! { "a": "1", "b": "2" });
        assert_eq!(fields(&[("a", "1"), ("a", "2"), ("a", "3")]), doc! { "a": ["1", "2", "3"] });
        assert_eq!(fields(&[("a[b]", "1"), ("a[c]", "2")]), doc! { "a": { "b": "1", "c": "2" } });
        assert_eq!(fields(&[("a[]", "1"), ("a[]", "2")]), doc! { "a": ["1", "2"] });
        assert_eq!(fields(&[("a[0]", "x"), ("a[1]", "y")]), doc! { "a": ["x", "y"] });
        assert_eq!(fields(&[("a[0][b]", "x")]), doc! { "a": [{ "b": "x" }] });
        assert_eq!(fields(&[("a", "1"), ("a[b]", "2")]), doc! { "a": { "": "1", "b": "2" } });
        assert_eq!(fields(&[("a[b", "1")]), doc! { "a[b": "1" });
        assert_eq!(fields(&[("[a]", "1")]), doc! { "[a]": "1" });
    }

    #[test]
    fn the_names_of_files_lose_their_folders() {
        assert_eq!(basename("C:\\docs\\a.txt"), "a.txt");
        assert_eq!(basename("x/y/z.png"), "z.png");
        assert_eq!(basename(".."), "");
    }

    #[tokio::test]
    async fn files_are_written_and_listed_by_their_fields() {
        let folder = folder("listed");
        let body = "--B\r\nContent-Disposition: form-data; name=\"note\"\r\n\r\nhello\r\n--B\r\nContent-Disposition: form-data; name=\"files\"; filename=\"a/b.txt\"\r\nContent-Type: text/csv\r\n\r\nx,y\r\n--B--\r\n";
        let uploaded = read_bytes(FORM, Bytes::from(body), &folder, PLENTY).await.expect("read");
        assert_eq!(uploaded.body, doc! { "note": "hello" });
        let file = uploaded.files.get_array("files").expect("files")[0].as_document().expect("a file").clone();
        assert_eq!(file.get_str("originalname").ok(), Some("b.txt"));
        assert_eq!(file.get_str("mimetype").ok(), Some("text/csv"));
        assert_eq!(file.get_str("encoding").ok(), Some("7bit"));
        assert_eq!(file.get_i64("size").ok(), Some(3));
        assert_eq!(file.get_str("filename").expect("a name").len(), 32);
        assert_eq!(std::fs::read(file.get_str("path").expect("a path")).expect("written"), b"x,y");
        let refused = "--B\r\nContent-Disposition: form-data; name=\"other\"; filename=\"c.txt\"\r\n\r\nz\r\n--B--\r\n";
        assert_eq!(
            read_bytes(FORM, Bytes::from(refused), &folder, PLENTY).await,
            Err(Refused::Multer("Unexpected field"))
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn a_file_is_written_while_it_arrives_however_its_pieces_are_cut() {
        let folder = folder("pieces");
        // A file of 3 MiB which is no text, in a form with a field before it and one after it.
        let content: String = (0..3 * 1024 * 1024).map(|at| char::from(b'a' + (at % 23) as u8)).collect();
        let form = format!(
            "{}{}{}{}--B--\r\n",
            field_part("before", "1"),
            file_part("files", "big.bin", &content),
            file_part("files7", "small.txt", "second"),
            field_part("after[]", "2"),
        );
        // In one piece, in pieces the size of the frames of a connection, and in pieces which cut every boundary.
        for length in [usize::MAX, 16 * 1024, 4096, 7] {
            let uploaded = read(FORM, in_pieces(form.clone(), length), &folder, PLENTY).await.expect("read");
            assert_eq!(uploaded.body, doc! { "before": "1", "after": ["2"] }, "pieces of {length}");
            let big = uploaded.files.get_array("files").expect("files")[0].as_document().expect("a file").clone();
            assert_eq!(big.get_i64("size").ok(), Some(3 * 1024 * 1024));
            assert_eq!(big.get_str("originalname").ok(), Some("big.bin"));
            let path = big.get_str("path").expect("a path");
            assert_eq!(std::fs::read(path).expect("written"), content.as_bytes(), "pieces of {length}");
            assert_eq!(big.get_str("destination").ok(), Some(folder.display().to_string().as_str()));
            let small = uploaded.files.get_array("files7").expect("files7")[0].as_document().expect("a file").clone();
            assert_eq!(std::fs::read(small.get_str("path").expect("a path")).expect("written"), b"second");
            assert_eq!(paths_of(&uploaded.files).len(), 2);
            for path in paths_of(&uploaded.files) {
                std::fs::remove_file(path).expect("a file of the form");
            }
        }
        assert_eq!(files_in(&folder), 0);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn a_form_which_is_refused_leaves_no_file_behind() {
        let folder = folder("refused");
        let form = |parts: &[String]| format!("{}--B--\r\n", parts.concat());
        let three = [file_part("files", "a", "1"), file_part("files1", "b", "2"), file_part("files", "c", "3")];

        // More files than a form may have : the ones which were written are removed.
        let few = Limits { files: 2, ..PLENTY };
        assert_eq!(read(FORM, in_pieces(form(&three), 64), &folder, few).await, Err(Refused::Multer("Too many files")));
        assert_eq!(files_in(&folder), 0);
        // As many as it may have are taken.
        let uploaded = read(FORM, in_pieces(form(&three[..2]), 64), &folder, few).await.expect("two files");
        assert_eq!(files_in(&folder), 2);
        for path in paths_of(&uploaded.files) {
            std::fs::remove_file(path).expect("a file of the form");
        }

        // A form which is longer than a form may be, found while its second file arrives.
        let long = form(&[file_part("files", "a", "1"), file_part("files", "b", &"x".repeat(5000))]);
        let short = Limits { size: 2000, ..PLENTY };
        assert_eq!(read(FORM, in_pieces(long.clone(), 512), &folder, short).await, Err(Refused::TooLarge));
        assert_eq!(files_in(&folder), 0);
        assert_eq!(Refused::TooLarge.envelope().0, 500);
        assert!(Refused::TooLarge.envelope().1.to_string().contains("FST_ERR_CTP_BODY_TOO_LARGE"));

        // A form which ends half way, in a file : its caller went away.
        let cut = long[..long.len() - 3000].to_owned();
        assert_eq!(
            read(FORM, in_pieces(cut, 512), &folder, PLENTY).await,
            Err(Refused::Unreadable("Unexpected end of multipart data".to_owned()))
        );
        assert_eq!(files_in(&folder), 0);

        // A form which does not arrive in the time a body has.
        let slow = in_pieces(long.clone(), 512).take(3).chain(futures_util::stream::iter([Err(Gone::TooSlow)]));
        assert_eq!(read(FORM, slow, &folder, PLENTY).await, Err(Refused::TooSlow));
        assert_eq!(files_in(&folder), 0);
        assert_eq!(Refused::TooSlow.envelope().0, 408);

        // A connection which fails while the form arrives.
        let failed = in_pieces(long.clone(), 512)
            .take(3)
            .chain(futures_util::stream::iter([Err(Gone::Failed("connection reset".to_owned()))]));
        assert_eq!(
            read(FORM, failed, &folder, PLENTY).await,
            Err(Refused::Unreadable("Unexpected end of multipart data".to_owned()))
        );
        assert_eq!(files_in(&folder), 0);

        // A file in a field files are not sent in, after a file which was written.
        let other = form(&[file_part("files", "a", "1"), file_part("other", "b", "2")]);
        assert_eq!(read(FORM, in_pieces(other, 64), &folder, PLENTY).await, Err(Refused::Multer("Unexpected field")));
        assert_eq!(files_in(&folder), 0);

        // A request which is given up while a file arrives (the future which reads it is dropped) : the same.
        let (sender, pieces) = tokio::sync::mpsc::channel::<Result<Bytes, Gone>>(4);
        let pieces =
            futures_util::stream::unfold(pieces, |mut pieces| async move { Some((pieces.recv().await?, pieces)) });
        let reading = tokio::spawn({
            let folder = folder.clone();
            async move { read(FORM, pieces, &folder, PLENTY).await }
        });
        let begun = format!(
            "{}{}",
            file_part("files", "a", "whole"),
            &file_part("files", "b", &"y".repeat(600_000))[..500_000]
        );
        sender.send(Ok(Bytes::from(begun))).await.expect("taken");
        for _ in 0..200 {
            if files_in(&folder) == 2 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(files_in(&folder), 2, "a file which is whole, and one which arrives");
        // The one which arrives has a name of its own until it is whole : nothing finds it under its name before.
        let mut names: Vec<String> = std::fs::read_dir(&folder)
            .expect("the folder")
            .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
            .collect();
        names.sort_by_key(String::len);
        assert!(names[0].len() == 32 && names[1] == format!("{}{PART}", &names[1][..32]), "{names:?}");
        reading.abort();
        let _ = reading.await;
        assert_eq!(files_in(&folder), 0);
        drop(sender);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// Bytes which are no text, and differ from one place to the next : what a file of a test is made of.
    fn bytes_of(length: usize) -> Vec<u8> {
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        (0..length)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state.to_le_bytes()[5]
            })
            .collect()
    }

    /// A form of bytes, which arrives in pieces of `length` bytes.
    fn bytes_in_pieces(body: &[u8], length: usize) -> impl Stream<Item = Result<Bytes, Gone>> + Send + 'static {
        let pieces: Vec<Result<Bytes, Gone>> =
            body.chunks(length.max(1)).map(|piece| Ok(Bytes::copy_from_slice(piece))).collect();
        futures_util::stream::iter(pieces)
    }

    /// A form with one file of these bytes in the field `files`, a field before it and one after it.
    fn form_with_file(name: &str, content: &[u8]) -> Vec<u8> {
        let mut form = field_part("before", "1").into_bytes();
        form.extend(
            format!(
                "--B\r\nContent-Disposition: form-data; name=\"files\"; filename=\"{name}\"\r\n\
                 Content-Type: application/octet-stream\r\n\r\n"
            )
            .bytes(),
        );
        form.extend_from_slice(content);
        form.extend(b"\r\n");
        form.extend(field_part("after", "2").bytes());
        form.extend(b"--B--\r\n");
        form
    }

    #[tokio::test]
    async fn a_large_file_is_written_whole_whatever_its_bytes() {
        const MIB: usize = 1 << 20;
        let folder = folder("large");
        // 40 MiB of bytes which are no text, with what looks like the boundary inside : line ends, dashes, the
        // boundary without the line end before it, another boundary, and a line end before the real one. (A client
        // picks a boundary its content does not hold : the delimiter itself, `\r\n--B`, is never in it.)
        let mut content = bytes_of(40 * MIB);
        for (at, tricky) in [
            (0, &b"\r\n--C"[..]),
            (MIB, b"\r\n--"),
            (2 * MIB + 1, b"x--B--\r\n"),
            (3 * MIB, b"\r\n\r\n-B\r\n--\r\n"),
            (content.len() - 4, b"\r\n--"),
        ] {
            content[at..at + tricky.len()].copy_from_slice(tricky);
        }
        for at in 0..content.len() - 4 {
            if &content[at..at + 5] == b"\r\n--B" {
                content[at + 4] = b'C';
            }
        }
        let form = form_with_file("big.bin", &content);
        // As long as a form may be : taken. In pieces the size of a frame of a connection, and in odd ones.
        let limits = Limits { size: form.len() as u64, ..PLENTY };
        for piece in [64 * 1024, 4096 + 17, MIB] {
            let uploaded = read(FORM, bytes_in_pieces(&form, piece), &folder, limits).await.expect("read");
            assert_eq!(uploaded.body, doc! { "before": "1", "after": "2" }, "pieces of {piece}");
            let file = uploaded.files.get_array("files").expect("files")[0].as_document().expect("a file").clone();
            assert_eq!(file.get_i64("size").ok(), Some(content.len() as i64), "pieces of {piece}");
            let path = PathBuf::from(file.get_str("path").expect("a path"));
            assert!(std::fs::read(&path).expect("written") == content, "pieces of {piece} : the file whole");
            assert_eq!(path.parent(), Some(normalized(&folder).as_path()));
            // Under its own name only, once it is whole.
            assert_eq!(files_in(&folder), 1, "pieces of {piece}");
            assert!(!folder.join(format!("{}{PART}", file.get_str("filename").expect("a name"))).exists());
            std::fs::remove_file(path).expect("a file of the form");
        }
        // One byte longer than a form may be : refused, and nothing of it is left.
        let shorter = Limits { size: form.len() as u64 - 1, ..PLENTY };
        assert_eq!(read(FORM, bytes_in_pieces(&form, 64 * 1024), &folder, shorter).await, Err(Refused::TooLarge));
        assert_eq!(files_in(&folder), 0);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn the_name_a_file_is_sent_with_never_leads_out_of_the_folder() {
        let root = folder("names");
        let folder = root.join("uploads");
        let _ = std::fs::create_dir_all(&root);
        for (sent, original) in [
            ("../../etc/passwd", "passwd"),
            ("..\\..\\windows\\win.ini", "win.ini"),
            ("/abs/path/to/a.txt", "a.txt"),
            ("C:\\Users\\me\\résumé.pdf", "résumé.pdf"),
            ("a/../../../b.txt", "b.txt"),
            ("..%2F..%2Fc.txt", "..%2F..%2Fc.txt"),
            ("name with spaces.tar.gz", "name with spaces.tar.gz"),
            // As a browser sends a name which is no ASCII : in UTF-8, as it is.
            ("你好 世界.txt", "你好 世界.txt"),
            ("../отчёт/данные.csv", "данные.csv"),
        ] {
            let form = form_with_file(sent, b"content");
            let uploaded = read(FORM, bytes_in_pieces(&form, 7), &folder, PLENTY).await.expect("read");
            let Ok(files) = uploaded.files.get_array("files") else { panic!("no file for {sent}") };
            let file = files[0].as_document().expect("a file").clone();
            assert_eq!(file.get_str("originalname").ok(), Some(original), "{sent}");
            // It is written under a name of its own, in the folder of the uploads.
            let filename = file.get_str("filename").expect("a name");
            assert!(filename.len() == 32 && filename.bytes().all(|byte| byte.is_ascii_hexdigit()), "{filename}");
            let path = PathBuf::from(file.get_str("path").expect("a path"));
            assert_eq!(path, normalized(&folder).join(filename), "{sent}");
            assert_eq!(std::fs::read(&path).expect("written"), b"content");
            std::fs::remove_file(path).expect("a file of the form");
        }
        // A name which is no name of a file : the part is no file, and nothing is written.
        for no_name in ["..", ".", "", "a/..", "x\\."] {
            let uploaded = read(FORM, bytes_in_pieces(&form_with_file(no_name, b"z"), 64), &folder, PLENTY).await;
            assert_eq!(uploaded.expect("read").files, Document::new(), "{no_name:?}");
        }
        assert_eq!(files_in(&folder), 0);
        // Nothing was written beside the folder either.
        let beside: Vec<String> = std::fs::read_dir(&root)
            .expect("the folder of the test")
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(beside, ["uploads"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn the_files_of_a_long_form_stay_in_use_until_its_code_reads_them() {
        let folder = folder("fresh");
        let first = file_part("files", "first.txt", "first");
        let form = format!("{first}{}--B--\r\n", file_part("files1", "second.txt", "second"));
        // The form stops in the head of its second part : its first file is whole.
        let (head, tail) = form.split_at(first.len() + 10);
        let (head, tail) = (head.to_owned(), tail.to_owned());
        let an_hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        let place = folder.clone();
        let arrives = futures_util::stream::unfold(0, move |step| {
            let (head, tail, place) = (head.clone(), tail.clone(), place.clone());
            async move {
                match step {
                    0 => Some((Ok(Bytes::from(head)), 1)),
                    1 => {
                        // What the upkeep of the server would see of the first file, had it been written an hour ago.
                        for entry in std::fs::read_dir(&place).expect("the folder") {
                            let path = entry.expect("an entry").path();
                            assert!(path.extension().is_none(), "the first file is whole : {}", path.display());
                            let file = std::fs::File::options().write(true).open(&path).expect("the first file");
                            file.set_modified(an_hour_ago).expect("a time");
                        }
                        // And the rest of the form takes its time.
                        tokio::time::sleep(KEPT_FRESH_EVERY * 2).await;
                        Some((Ok(Bytes::from(tail)), 2))
                    }
                    _ => None,
                }
            }
        });
        let uploaded = read(FORM, arrives, &folder, PLENTY).await.expect("read");
        let paths = paths_of(&uploaded.files);
        assert_eq!(paths.len(), 2);
        for path in &paths {
            let modified = std::fs::metadata(path).and_then(|about| about.modified()).expect("a time");
            assert!(modified > an_hour_ago + std::time::Duration::from_secs(3000), "{path} : {modified:?}");
            std::fs::remove_file(path).expect("a file of the form");
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn the_fields_of_a_form_are_read_in_utf8() {
        let folder = folder("utf8");
        let form = format!("{}{}--B--\r\n", field_part("名前", "山田 太郎"), field_part("note[é]", "ça va"));
        let uploaded = read(FORM, in_pieces(form, 5), &folder, PLENTY).await.expect("read");
        assert_eq!(uploaded.body, doc! { "名前": "山田 太郎", "note": { "é": "ça va" } });
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn as_many_files_as_a_form_may_have_are_written() {
        let folder = folder("many");
        let parts: Vec<String> =
            (0..25).map(|at| file_part(&FIELDS[at % 3], &format!("{at}.txt"), &at.to_string())).collect();
        let form = format!("{}--B--\r\n", parts.concat());
        let limits = Limits { files: 25, ..PLENTY };
        let uploaded = read(FORM, in_pieces(form.clone(), 100), &folder, limits).await.expect("read");
        assert_eq!(paths_of(&uploaded.files).len(), 25);
        // Each field lists its files in the order they came, each with what it was sent.
        let firsts = uploaded.files.get_array("files").expect("files");
        assert_eq!(firsts.len(), 9);
        for (at, file) in firsts.iter().enumerate() {
            let file = file.as_document().expect("a file");
            assert_eq!(file.get_str("originalname").ok(), Some(format!("{}.txt", at * 3).as_str()));
            let path = file.get_str("path").expect("a path");
            assert_eq!(std::fs::read_to_string(path).expect("written"), (at * 3).to_string());
        }
        for path in paths_of(&uploaded.files) {
            std::fs::remove_file(path).expect("a file of the form");
        }
        let fewer = Limits { files: 24, ..PLENTY };
        assert_eq!(read(FORM, in_pieces(form, 100), &folder, fewer).await, Err(Refused::Multer("Too many files")));
        assert_eq!(files_in(&folder), 0);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn the_fields_of_a_form_have_limits_of_their_own() {
        let folder = folder("fields");
        let form = |parts: &[String]| format!("{}--B--\r\n", parts.concat());
        // A value of a field is as long as the fields together may be (`bodyLimit`), more than the 1 MiB of busboy :
        // as long is taken, one byte more is not.
        let limits = Limits { fields: 3 * 1024 * 1024, ..PLENTY };
        let longest = "v".repeat(limits.fields - 1);
        let uploaded = read(FORM, in_pieces(form(&[field_part("a", &longest)]), 65_536), &folder, limits).await;
        assert_eq!(uploaded.expect("read").body.get_str("a").map(str::len).ok(), Some(limits.fields - 1));
        let longer = format!("{longest}vv");
        assert_eq!(
            read(FORM, in_pieces(form(&[field_part("a", &longer)]), 65_536), &folder, limits).await,
            Err(Refused::Multer("Field value too long"))
        );
        // With its name, a value as long as the limit is more than the fields may hold together.
        let as_long = format!("{longest}v");
        assert_eq!(
            read(FORM, in_pieces(form(&[field_part("a", &as_long)]), 65_536), &folder, limits).await,
            Err(Refused::Multer("Too many fields"))
        );
        // The fields are kept in memory : together they hold no more than a body which is kept in memory.
        let fields: Vec<String> = (0..10).map(|at| field_part(&format!("f{at}"), &"v".repeat(98))).collect();
        let small = Limits { fields: 1000, ..PLENTY };
        assert_eq!(read(FORM, in_pieces(form(&fields), 512), &folder, small).await.expect("read").body.len(), 10);
        let small = Limits { fields: 999, ..PLENTY };
        assert_eq!(
            read(FORM, in_pieces(form(&fields), 512), &folder, small).await,
            Err(Refused::Multer("Too many fields"))
        );
        // And there are no more of them than a body has keys for.
        let many: Vec<String> = (0..=MOST_FIELDS).map(|at| field_part(&format!("f{at}"), "")).collect();
        let most = read(FORM, in_pieces(form(&many[..MOST_FIELDS]), 65_536), &folder, PLENTY).await;
        assert_eq!(most.expect("read").body.len(), MOST_FIELDS);
        assert_eq!(
            read(FORM, in_pieces(form(&many), 65_536), &folder, PLENTY).await,
            Err(Refused::Multer("Too many fields"))
        );
        // A file after fields which are refused is not written.
        let mut with_file = fields.clone();
        with_file.insert(0, file_part("files", "a", "1"));
        assert_eq!(
            read(FORM, in_pieces(form(&with_file), 512), &folder, small).await,
            Err(Refused::Multer("Too many fields"))
        );
        assert_eq!(files_in(&folder), 0);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_list_has_no_more_places_than_a_form_has_fields() {
        // The furthest place is taken, the places before it hold `null`, as `JSON.stringify` writes the holes of a list.
        let mut body = Fields::default();
        body.append(&format!("a[{MOST_PLACE}]"), Bson::String("last".to_owned())).expect("the furthest place");
        let body = body.into_body();
        let list = body.get_array("a").expect("a list");
        assert_eq!(list.len(), MOST_PLACE + 1);
        assert_eq!((list.first(), list.last()), (Some(&Bson::Null), Some(&Bson::String("last".to_owned()))));
        // One further is refused, and so is the place a list of four billion holes took the server down with : nothing
        // is made of it.
        for far in [MOST_PLACE + 1, 4_294_967_295, usize::MAX] {
            for name in [format!("a[{far}]"), format!("a[b][{far}][c]"), format!("a[0][{far}]")] {
                let mut body = Fields::default();
                body.append("a[0]", Bson::String("first".to_owned())).expect("a field");
                assert_eq!(body.append(&name, Bson::Null), Err(Refused::Multer("Too many fields")), "{name}");
            }
        }
        // A place whose digits are more than a number holds names nothing, as before.
        assert_eq!(fields(&[("a[0]", "x"), ("a[99999999999999999999999]", "y")]), doc! { "a": ["x"] });
    }

    #[test]
    fn the_name_of_a_field_goes_down_so_many_steps_and_no_more() {
        let name = |steps: usize| format!("a{}", "[b]".repeat(steps - 1));
        let mut body = Fields::default();
        body.append(&name(MOST_STEPS), Bson::String("deep".to_owned())).expect("as deep as a field goes");
        let mut found = &Bson::Document(body.into_body());
        for _ in 0..MOST_STEPS {
            found = found.as_document().and_then(|object| object.values().next()).expect("one step down");
        }
        assert_eq!(found, &Bson::String("deep".to_owned()));
        // One step more is refused. So is a name as long as a form may be, which went deeper than the stack of a thread
        // : it is not even read to its end.
        for steps in [MOST_STEPS + 1, 300_000] {
            assert_eq!(
                Fields::default().append(&name(steps), Bson::Null),
                Err(Refused::Multer("Field name too long")),
                "{steps} steps"
            );
        }
        // A name which is no path stays one key, however many brackets it has.
        let brackets = format!("a{}", "[".repeat(MOST_STEPS * 2));
        let mut one_key = Document::new();
        one_key.insert(brackets.clone(), "1");
        assert_eq!(fields(&[(brackets.as_str(), "1")]), one_key);
    }

    #[tokio::test]
    async fn a_form_whose_fields_would_not_fit_in_the_server_is_refused_and_leaves_no_file_behind() {
        let folder = folder("unfit");
        // (A place one further than a list has : the test above refuses the four billionth after it. Taken, that one
        // fills the memory of the test until the system ends it.)
        let far = format!("a[{}]", MOST_PLACE + 1);
        let deep = format!("a{}", "[b]".repeat(200_000));
        for (name, refused) in [(far.as_str(), "Too many fields"), (deep.as_str(), "Field name too long")] {
            // A file came before the field : it goes with the form.
            let form = format!("{}{}--B--\r\n", file_part("files", "a.txt", "1"), field_part(name, "x"));
            assert_eq!(read(FORM, in_pieces(form, 4096), &folder, PLENTY).await, Err(Refused::Multer(refused)));
            assert_eq!(files_in(&folder), 0, "{refused}");
        }
        let _ = std::fs::remove_dir_all(&folder);
    }
}
