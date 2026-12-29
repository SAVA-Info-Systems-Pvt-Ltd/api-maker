//! The images of a website made smaller (`am_images` : MozJPEG, libwebp, PNG without loss), by the program
//! `am_tools` : the server itself reads their headers only.
//!
//! - `images` ([`list`]) : the images of the website, of a folder or one file, with what their headers say (format,
//!   pixels, transparency, animation). No pixel is decoded.
//! - `compress-images` ([`compress`]) : a few images made smaller with the settings of the page, as a trial (nothing
//!   is written : what each would become is answered, and the bytes of one for the preview of the page) or for good.
//!   The page sends its images a few at a time and shows each result as it comes : a request stays short, and the
//!   person sees the sizes go down.
//!
//! An image is written again only when the result is smaller, unless asked otherwise. An image written as another
//! format gets its extension (`hero.jpg` → `hero.webp`) : the original goes (unless asked to stay), and the texts of
//! the website which name it (`/hero.jpg` in a page, `url(hero.jpg)` in a style sheet of `public/`) are changed to
//! name the new one.
//!
//! One image may instead be written as a new file (`saveAs` : `public/img/hero-800.webp`), the extension of its
//! format : the original stays as it is, no text is changed, and the new file is written smaller or not (it was
//! asked for). A path which is taken is refused : nothing is written over.
//!
//! The work takes the processor : [`permits`] images at a time in the whole process, each on a thread of its own of the
//! program `am_tools`.
//! What a trial made is kept a while ([`Kept`]) : the run for good which follows it writes it without making it
//! again.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};
use futures_util::TryStreamExt as _;

use am_images::{Chroma, Compressed, Format, Options, Target, WebpMode};
use am_value::js::value::{is_truthy, to_number};

use super::store;
use crate::app::App;
use crate::error::Thrown;

/// The most images of one request.
pub const MOST_PER_REQUEST: usize = 50;
/// The most images listed.
const MOST_LISTED: usize = 2_000;
/// The extensions of the images which are read here (the others are not listed).
const EXTENSIONS: [&str; 7] = ["jpg", "jpeg", "jfif", "png", "webp", "gif", "bmp"];
/// What a trial made is kept this long...
const KEPT_FOR: Duration = Duration::from_secs(15 * 60);
/// ... and this much of it, the oldest going first.
const KEPT_BYTES: usize = 128 << 20;

/// What the page asks for, beyond the options of `am_images`.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// How an image is made smaller.
    pub options: Options,
    /// A result which is not smaller is not written.
    pub only_smaller: bool,
    /// An image written as another format replaces its original (else both stay).
    pub replace_original: bool,
    /// The texts which name an image written as another format name the new file.
    pub update_references: bool,
}

impl Default for Settings {
    /// What the dialog of the page starts with.
    fn default() -> Self {
        Self {
            options: Options { max_width: Some(1920), max_height: Some(1920), ..Options::default() },
            only_smaller: true,
            replace_original: true,
            update_references: true,
        }
    }
}

/// A colour of the page (`#rrggbb`, `#rgb`), `None` for anything else.
fn color_of(text: &str) -> Option<[u8; 3]> {
    let hex = text.trim().strip_prefix('#')?;
    let digits: Vec<u8> = match hex.len() {
        3 => hex.chars().map(|c| c.to_digit(16).map(|d| u8::try_from(d * 17).unwrap_or(0))).collect::<Option<_>>()?,
        6 => (0..3).map(|at| u8::from_str_radix(hex.get(at * 2..at * 2 + 2)?, 16).ok()).collect::<Option<_>>()?,
        _ => return None,
    };
    Some([digits[0], digits[1], digits[2]])
}

/// The settings of a request (`options` of its body), each one missing or out of its range taken from
/// [`Settings::default`].
#[must_use]
pub fn settings_of(options: &Document) -> Settings {
    let defaults = Settings::default();
    let number = |key: &str, low: f64, high: f64| -> Option<f64> {
        let value = to_number(options.get(key)?);
        (value.is_finite()).then(|| value.round().clamp(low, high))
    };
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "rounded and clamped above")]
    let whole = |key: &str, low: f64, high: f64| number(key, low, high).map(|value| value as u32);
    let flag = |key: &str, default: bool| options.get(key).map_or(default, is_truthy);
    let text = |key: &str| options.get_str(key).ok().map(|text| text.trim().to_ascii_lowercase());
    let side = |key: &str, default: Option<u32>| match options.get(key) {
        None => default,
        Some(value) if !is_truthy(value) => None,
        Some(_) => whole(key, 16.0, f64::from(am_images::MOST_SIDE)),
    };
    let resize = flag("resize", true);
    let base = &defaults.options;
    let options = Options {
        max_width: if resize { side("maxWidth", base.max_width) } else { None },
        max_height: if resize { side("maxHeight", base.max_height) } else { None },
        quality: whole("quality", 1.0, 100.0).and_then(|value| u8::try_from(value).ok()).unwrap_or(base.quality),
        target: match text("format").as_deref() {
            Some("webp") => Target::Webp,
            Some("jpeg" | "jpg") => Target::Jpeg,
            Some("png") => Target::Png,
            _ => Target::Keep,
        },
        webp: match text("webpMode").as_deref() {
            Some("lossy") => WebpMode::Lossy,
            Some("lossless") => WebpMode::Lossless,
            _ => WebpMode::Auto,
        },
        effort: whole("effort", 0.0, 6.0).and_then(|value| u8::try_from(value).ok()).unwrap_or(base.effort),
        progressive: flag("progressive", base.progressive),
        chroma: match text("chroma").as_deref() {
            Some("422" | "4:2:2") => Chroma::Half,
            Some("444" | "4:4:4") => Chroma::Full,
            _ => Chroma::Quarter,
        },
        keep_icc: flag("keepIcc", base.keep_icc),
        reduce_colors: flag("reduceColors", base.reduce_colors),
        background: text("background").as_deref().and_then(color_of).unwrap_or(base.background),
        // The images of a website keep their proportions inside the box, as they always did.
        resize: am_images::Resize::Fit,
        ..base.clone()
    };
    Settings {
        options,
        only_smaller: flag("onlySmaller", defaults.only_smaller),
        replace_original: flag("replaceOriginal", defaults.replace_original),
        update_references: flag("updateReferences", defaults.update_references),
    }
}

/// Whether a path names an image read here, by its extension.
#[must_use]
pub fn is_image(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').is_some_and(|(_, extension)| EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str()))
}

/// The path of an image written as another format : its extension changed, the one it has kept when it already
/// says the format (`photo.jpeg` stays `photo.jpeg` as JPEG).
#[must_use]
pub fn path_as(path: &str, format: Format) -> String {
    if Format::of_extension(path) == format {
        return path.to_owned();
    }
    let at = path.rfind('/').map_or(0, |slash| slash + 1);
    let stem = match path[at..].rfind('.') {
        Some(dot) if dot > 0 => &path[..at + dot],
        _ => path,
    };
    format!("{stem}.{}", format.extension())
}

/// The path of a new file an image is written as : the extension of the format, put in place of the extension of an
/// image the name has (`hero-small.png` → `hero-small.webp`), added to a name without one (`hero.small` →
/// `hero.small.webp`).
#[must_use]
pub fn new_path_as(path: &str, format: Format) -> String {
    if is_image(path) { path_as(path, format) } else { format!("{path}.{}", format.extension()) }
}

// ── The images of a website ────────────────────────────────────────────────────────────────────────────────────────

/// The images of a website below `folder` (a folder, a file, or the whole website for `""`), by their paths, with
/// what their headers say : `{ images: [{ path, size, format, width, height, hasAlpha, animated, lossless }], total }`.
/// An image whose header can not be read says why (`error`).
///
/// # Errors
///
/// What MongoDB throws.
pub async fn list(app: &App, website: ObjectId, folder: &str, recursive: bool) -> Result<Bson, Thrown> {
    let folder = folder.trim().trim_matches('/').to_owned();
    let collection = app.meta.database().collection::<Document>(store::FILES);
    let filter = doc! { "website": website, "encoding": "base64" };
    let projection = doc! { "path": 1, "size": 1, "content": 1, "encoding": 1, "updatedAt": 1 };
    let mut cursor = collection
        .find(filter)
        .projection(projection)
        .sort(doc! { "path": 1 })
        .await
        .map_err(crate::engine::mongo::exception)?;
    let mut files = Vec::new();
    let mut total = 0_usize;
    while let Some(file) = cursor.try_next().await.map_err(crate::engine::mongo::exception)? {
        let Ok(path) = file.get_str("path") else { continue };
        if !is_image(path) || !below(path, &folder, recursive) {
            continue;
        }
        total += 1;
        if files.len() < MOST_LISTED {
            files.push(file);
        }
    }
    let described = tokio::task::spawn_blocking(move || files.iter().map(described).collect::<Vec<_>>())
        .await
        .map_err(|error| Thrown::exception(format!("The images could not be read : {error}")))?;
    Ok(Bson::Document(doc! { "images": described, "total": i64::try_from(total).unwrap_or(i64::MAX) }))
}

/// Whether a file is the folder asked for (a file asked for alone), or in it (in a folder of it with `recursive`).
fn below(path: &str, folder: &str, recursive: bool) -> bool {
    if folder.is_empty() {
        return recursive || !path.contains('/');
    }
    if path == folder {
        return true;
    }
    let Some(rest) = path.strip_prefix(folder).and_then(|rest| rest.strip_prefix('/')) else { return false };
    recursive || !rest.contains('/')
}

/// What the list says of one image.
fn described(file: &Document) -> Bson {
    let path = file.get_str("path").unwrap_or_default();
    let bytes = store::content_of(file);
    let mut out = doc! {
        "path": path,
        "size": i64::try_from(bytes.len()).unwrap_or(i64::MAX),
        "updatedAt": file.get("updatedAt").cloned().unwrap_or(Bson::Null),
    };
    match am_images::info(&bytes) {
        Ok(info) => {
            out.insert("format", info.format.name());
            out.insert("width", i64::from(info.width));
            out.insert("height", i64::from(info.height));
            out.insert("hasAlpha", info.has_alpha);
            out.insert("animated", info.animated);
            out.insert("lossless", info.lossless);
        }
        Err(error) => {
            out.insert("format", Format::of(&bytes).name());
            out.insert("error", sentence(&error.to_string()));
        }
    }
    Bson::Document(out)
}

/// A message as the page shows it : a capital, a full stop.
fn sentence(text: &str) -> String {
    let mut characters = text.chars();
    let Some(first) = characters.next() else { return String::new() };
    let mut out: String = first.to_uppercase().chain(characters).collect();
    if !out.ends_with('.') {
        out.push('.');
    }
    out
}

// ── What a trial made, kept ────────────────────────────────────────────────────────────────────────────────────────

/// The results of the last trials, by the hash of the file and the options : the oldest go first.
#[derive(Debug)]
pub(crate) struct Kept {
    entries: VecDeque<(String, Instant, Arc<Compressed>)>,
    bytes: usize,
    most_bytes: usize,
    keep_for: Duration,
}

impl Kept {
    pub(crate) const fn new(most_bytes: usize, keep_for: Duration) -> Self {
        Self { entries: VecDeque::new(), bytes: 0, most_bytes, keep_for }
    }

    fn forget_old(&mut self, now: Instant) {
        while let Some((_, at, made)) = self.entries.front() {
            if now.duration_since(*at) < self.keep_for && self.bytes <= self.most_bytes {
                break;
            }
            self.bytes -= made.bytes.len();
            self.entries.pop_front();
        }
    }

    pub(crate) fn get(&mut self, key: &str, now: Instant) -> Option<Arc<Compressed>> {
        self.forget_old(now);
        self.entries.iter().find(|(known, _, _)| known == key).map(|(_, _, made)| Arc::clone(made))
    }

    pub(crate) fn put(&mut self, key: String, made: Arc<Compressed>, now: Instant) {
        if made.bytes.len() > self.most_bytes {
            return;
        }
        self.entries.retain(|(known, _, _)| *known != key);
        self.bytes = self.entries.iter().map(|(_, _, made)| made.bytes.len()).sum::<usize>() + made.bytes.len();
        self.entries.push_back((key, now, made));
        self.forget_old(now);
    }
}

static KEPT: LazyLock<parking_lot::Mutex<Kept>> =
    LazyLock::new(|| parking_lot::Mutex::new(Kept::new(KEPT_BYTES, KEPT_FOR)));

/// How many images are made smaller at the same time in the process : half of the processors, from 1 to 8. The API
/// requests keep the rest.
#[must_use]
pub fn permits() -> usize {
    std::thread::available_parallelism().map_or(2, |count| count.get() / 2).clamp(1, 8)
}

static PERMITS: LazyLock<tokio::sync::Semaphore> = LazyLock::new(|| tokio::sync::Semaphore::new(permits()));

/// One write of images of a website at a time : two requests which change the same texts would lose a change.
static WRITING: LazyLock<parking_lot::Mutex<HashMap<ObjectId, Arc<tokio::sync::Mutex<()>>>>> =
    LazyLock::new(|| parking_lot::Mutex::new(HashMap::new()));

fn writing(website: ObjectId) -> Arc<tokio::sync::Mutex<()>> {
    Arc::clone(WRITING.lock().entry(website).or_default())
}

// ── Making images smaller ──────────────────────────────────────────────────────────────────────────────────────────

/// What became of one image.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Status {
    /// Smaller : written, or what a trial says it would be.
    Compressed,
    /// Not smaller with these settings : left as it is.
    Kept,
    /// Not made smaller : an animation, a format which is not read or not written.
    Skipped,
    /// Broken, or not there.
    Failed,
}

impl Status {
    const fn name(&self) -> &'static str {
        match self {
            Self::Compressed => "compressed",
            Self::Kept => "kept",
            Self::Skipped => "skipped",
            Self::Failed => "failed",
        }
    }
}

/// One image of a request, made smaller (or not).
struct Made {
    path: String,
    status: Status,
    reason: Option<String>,
    before: usize,
    format: Option<Format>,
    result: Option<Arc<Compressed>>,
    cached: bool,
}

impl Made {
    fn not(path: &str, status: Status, reason: impl Into<String>, before: usize, format: Option<Format>) -> Self {
        Self { path: path.to_owned(), status, reason: Some(reason.into()), before, format, result: None, cached: false }
    }
}

/// Why an image is not made smaller, as the page says it.
fn why_not(error: &am_images::Error) -> (Status, String) {
    match error {
        am_images::Error::Animated => {
            (Status::Skipped, "Animated : made smaller, it would lose its animation. It is left as it is.".to_owned())
        }
        am_images::Error::Unsupported(format) => {
            (Status::Skipped, format!("{} images are not made smaller here.", format.name()))
        }
        am_images::Error::NotWritten(format) => (
            Status::Skipped,
            format!("{} is not written again as {0} : choose WebP, PNG or JPEG as the format.", format.name()),
        ),
        other => (Status::Failed, sentence(&other.to_string())),
    }
}

/// Reads an image and makes it smaller, on a thread of its own when a permit is free (or takes what a trial kept).
async fn make(app: &App, website: ObjectId, path: &str, options: &Options) -> Made {
    let file = match store::file_of(app, website, path).await {
        Ok(Some(file)) => file,
        Ok(None) => return Made::not(path, Status::Failed, "The website has no such file.", 0, None),
        Err(thrown) => {
            return Made::not(path, Status::Failed, crate::system::indexes::said(&thrown), 0, None);
        }
    };
    let bytes = store::content_of(&file);
    let format = Format::of(&bytes);
    if file.get_str("encoding").ok() != Some("base64") || !format.is_read() {
        return Made::not(
            path,
            Status::Skipped,
            format!("{} : not an image made smaller here.", format.name()),
            bytes.len(),
            Some(format),
        );
    }
    let hash = file.get_str("hash").map_or_else(|_| am_crypto::hash::sha256_hex(&bytes), str::to_owned);
    let key = format!("{hash}|{options:?}");
    if let Some(made) = KEPT.lock().get(&key, Instant::now()) {
        return Made {
            path: path.to_owned(),
            status: Status::Compressed,
            reason: None,
            before: bytes.len(),
            format: Some(format),
            result: Some(made),
            cached: true,
        };
    }
    let Ok(_permit) = PERMITS.acquire().await else {
        return Made::not(path, Status::Failed, "The server is stopping.", bytes.len(), Some(format));
    };
    let before = bytes.len();
    // Made smaller by the program `am_tools`, which has the encoders : the server reads headers only.
    let done = crate::tools::tools().compress(bytes, options).await;
    match done {
        Ok(Ok(compressed)) => {
            let made = Arc::new(compressed);
            KEPT.lock().put(key, Arc::clone(&made), Instant::now());
            Made {
                path: path.to_owned(),
                status: Status::Compressed,
                reason: None,
                before,
                format: Some(format),
                result: Some(made),
                cached: false,
            }
        }
        Ok(Err(error)) => {
            let (status, reason) = why_not(&error);
            Made::not(path, status, reason, before, Some(format))
        }
        Err(unavailable) => Made::not(
            path,
            Status::Failed,
            format!("The image could not be made smaller : {unavailable}"),
            before,
            Some(format),
        ),
    }
}

/// What the page asked : the images, the settings, a trial or not, the bytes of the result of one image.
#[derive(Debug, Clone)]
pub struct Asked {
    /// The paths of the images.
    pub paths: Vec<String>,
    /// How they are made smaller.
    pub settings: Settings,
    /// Nothing is written.
    pub trial: bool,
    /// The bytes of the result are answered (one image).
    pub preview: bool,
    /// The path of a new file the result is written as (one image), its extension made the one of its format : the
    /// original stays as it is.
    pub save_as: Option<String>,
}

/// What a body asks for.
///
/// # Errors
///
/// No path, too many, a preview or a new file of more than one image, a new file whose path is no path or the one of
/// the image.
pub fn asked_of(body: &Document) -> Result<Asked, Thrown> {
    let paths: Vec<String> = match body.get("paths") {
        Some(Bson::Array(paths)) => paths
            .iter()
            .filter_map(Bson::as_str)
            .map(|path| path.trim().to_owned())
            .filter(|path| !path.is_empty())
            .collect(),
        _ => Vec::new(),
    };
    if paths.is_empty() {
        return Err(Thrown::bad_request("Name the images : `paths` is a list of their paths."));
    }
    if paths.len() > MOST_PER_REQUEST {
        return Err(Thrown::bad_request(format!(
            "{MOST_PER_REQUEST} images a request at most : send them a few at a time."
        )));
    }
    let preview = body.get("preview").is_some_and(is_truthy);
    if preview && paths.len() > 1 {
        return Err(Thrown::bad_request("The preview is of one image."));
    }
    let save_as = body.get_str("saveAs").ok().map(str::trim).filter(|path| !path.is_empty()).map(str::to_owned);
    if let Some(save_as) = &save_as {
        if paths.len() > 1 {
            return Err(Thrown::bad_request("A new file is made of one image."));
        }
        if let Some(problem) = store::path_problem(save_as) {
            return Err(Thrown::bad_request(problem));
        }
        if *save_as == paths[0] {
            return Err(Thrown::bad_request("Name the new file : this is the path of the image."));
        }
    }
    let empty = Document::new();
    let settings = settings_of(body.get_document("options").unwrap_or(&empty));
    Ok(Asked { paths, settings, trial: body.get("dryRun").is_some_and(is_truthy), preview, save_as })
}

/// Makes images of a website smaller, as a trial or for good : `{ results: [...], references: [{ path, count }],
/// removed }`. Each result says what became of an image : `compressed`, `kept` (not smaller), `skipped` (an
/// animation, a format which is not read) or `failed`, with the sizes and the pixels before and after. With `saveAs`
/// the result is a new file (`newPath`), `skipped` when its path is taken.
///
/// # Errors
///
/// What MongoDB throws while writing.
pub async fn compress(app: &App, website: &Document, asked: &Asked) -> Result<Bson, Thrown> {
    let id = website.get_object_id("_id").map_err(|_| Thrown::exception("A website without an id."))?;
    let owner = website.get_object_id("user").map_err(|_| Thrown::exception("A website without an account."))?;
    let options = &asked.settings.options;
    let made = futures_util::future::join_all(asked.paths.iter().map(|path| make(app, id, path, options))).await;

    let guard = writing(id);
    let _writing = guard.lock().await;
    let mut taken: HashSet<String> = HashSet::new();
    let mut moves: Vec<(String, String)> = Vec::new();
    let mut removed = 0_i64;
    let mut results = Vec::with_capacity(made.len());
    for mut one in made {
        let mut new_path = one.path.clone();
        let mut written = false;
        if let (Status::Compressed, Some(result), Some(save_as)) = (&one.status, &one.result, &asked.save_as) {
            // A new file : the original and the texts stay as they are.
            new_path = new_path_as(save_as, result.format);
            if new_path == one.path {
                one.status = Status::Skipped;
                one.reason = Some(format!(
                    "As {} the new file would be the image itself : name another file.",
                    result.format.name()
                ));
                new_path = one.path.clone();
            } else if store::file_of(app, id, &new_path).await?.is_some() {
                one.status = Status::Skipped;
                one.reason = Some(format!("{new_path} is there already : choose another name."));
                new_path = one.path.clone();
            } else if !asked.trial {
                store::put_file(app, owner, id, &new_path, &result.bytes).await?;
                written = true;
            }
        } else if let (Status::Compressed, Some(result)) = (&one.status, &one.result) {
            new_path = path_as(&one.path, result.format);
            let smaller = result.bytes.len() < one.before;
            let moved = new_path != one.path;
            if asked.settings.only_smaller && !smaller {
                one.status = Status::Kept;
                one.reason = Some(if moved {
                    format!("As {} it would not be smaller : it stays as it is.", result.format.name())
                } else {
                    "Already as small as these settings make it : it stays as it is.".to_owned()
                });
                new_path = one.path.clone();
            } else if moved && (taken.contains(&new_path) || store::file_of(app, id, &new_path).await?.is_some()) {
                one.status = Status::Skipped;
                one.reason = Some(format!("{new_path} is there already : rename one of them first."));
                new_path = one.path.clone();
            } else if !asked.trial {
                store::put_file(app, owner, id, &new_path, &result.bytes).await?;
                written = true;
                if moved {
                    if asked.settings.replace_original {
                        removed += i64::try_from(store::remove_files(app, id, &one.path).await?).unwrap_or(0);
                    }
                    moves.push((one.path.clone(), new_path.clone()));
                }
            }
            taken.insert(new_path.clone());
        }
        results.push(Bson::Document(result_of(&one, &new_path, written, asked.preview)));
    }
    let references = if !asked.trial && asked.settings.update_references && !moves.is_empty() {
        rewrite_references(app, owner, id, &moves).await?
    } else {
        Vec::new()
    };
    let wrote = results
        .iter()
        .any(|result| result.as_document().is_some_and(|result| result.get_bool("written").unwrap_or(false)));
    if wrote {
        store::written(app).await;
    }
    Ok(Bson::Document(doc! { "results": results, "references": references, "removed": removed }))
}

/// What the page reads of one image.
fn result_of(one: &Made, new_path: &str, written: bool, preview: bool) -> Document {
    let before = i64::try_from(one.before).unwrap_or(i64::MAX);
    let mut out = doc! {
        "path": one.path.as_str(),
        "newPath": new_path,
        "status": one.status.name(),
        "reason": one.reason.clone().map_or(Bson::Null, Bson::String),
        "before": before,
        "after": before,
        "saved": 0_i64,
        "format": one.format.map_or(Bson::Null, |format| Bson::String(format.name().to_owned())),
        "written": written,
        "cached": one.cached,
    };
    let Some(result) = &one.result else { return out };
    out.insert("width", i64::from(result.before.width));
    out.insert("height", i64::from(result.before.height));
    if one.status != Status::Compressed {
        return out;
    }
    let after = i64::try_from(result.bytes.len()).unwrap_or(i64::MAX);
    out.insert("after", after);
    out.insert("saved", before - after);
    out.insert("newFormat", result.format.name());
    out.insert("newWidth", i64::from(result.width));
    out.insert("newHeight", i64::from(result.height));
    out.insert("lossless", result.lossless);
    out.insert("resized", result.resized);
    out.insert("turned", result.turned);
    out.insert("metadataRemoved", result.metadata_removed);
    if preview {
        out.insert("preview", am_value::base64::encode(&result.bytes));
        out.insert("mime", result.format.mime());
    }
    out
}

// ── The texts which name an image which moved ──────────────────────────────────────────────────────────────────────

/// Whether a character continues a path or a word : a name next to it is part of something longer.
fn continues(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '-' | '/' | '%' | '~' | '@' | '+')
}

/// `text` with every `from` which stands alone (no part of a longer path or word) replaced by `to`, and how many.
/// A dot after it ends a sentence (`see /a.png.`) unless a letter follows it (`/a.png.bak` is another file).
fn replace_alone(text: &str, from: &str, to: &str) -> (String, usize) {
    if from.is_empty() || !text.contains(from) {
        return (text.to_owned(), 0);
    }
    let mut out = String::with_capacity(text.len());
    let mut count = 0;
    let mut last = 0;
    for (at, _) in text.match_indices(from) {
        if at < last {
            continue;
        }
        let before = text[..at].chars().next_back();
        let rest = &text[at + from.len()..];
        let mut after = rest.chars();
        let next = after.next();
        let alone_before = before.is_none_or(|character| !continues(character) && character != '.');
        let alone_after = match next {
            None => true,
            Some('.') => after.next().is_none_or(|character| !character.is_alphanumeric()),
            Some(character) => !continues(character),
        };
        if alone_before && alone_after {
            out.push_str(&text[last..at]);
            out.push_str(to);
            last = at + from.len();
            count += 1;
        }
    }
    out.push_str(&text[last..]);
    (out, count)
}

/// The path from a folder to a file, both paths of the website (`../img/a.png` from `public/css`).
fn relative(from_folder: &str, to: &str) -> String {
    let from: Vec<&str> = from_folder.split('/').filter(|part| !part.is_empty()).collect();
    let to_parts: Vec<&str> = to.split('/').collect();
    let common = from.iter().zip(&to_parts).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<&str> = vec![".."; from.len() - common];
    parts.extend(&to_parts[common..]);
    parts.join("/")
}

/// The names of a moved file a text may hold, with the names of the new file : its path in the website
/// (`public/img/a.png`), its address (`/img/a.png`, for a file of `public/`), and for a text of `public/` (a style
/// sheet, a script sent as it is) its path from the folder of the text (`../img/a.png`, `img/a.png`).
fn names_of(text_path: &str, from: &str, to: &str) -> Vec<(String, String)> {
    let mut names = vec![(from.to_owned(), to.to_owned())];
    let public = am_ssr::routes::PUBLIC;
    if let (Some(old), Some(new)) = (from.strip_prefix(public), to.strip_prefix(public)) {
        let (old, new) = (old.trim_start_matches('/'), new.trim_start_matches('/'));
        names.push((format!("/{old}"), format!("/{new}")));
        if text_path.starts_with(public) {
            let folder = text_path.rsplit_once('/').map_or("", |(folder, _)| folder);
            let (old, new) = (relative(folder, from), relative(folder, to));
            if !names.iter().any(|(known, _)| *known == old) {
                names.push((old, new));
            }
        }
    }
    names
}

/// A text with every name of the moved files changed : the new text and how many names changed.
#[must_use]
pub fn rewritten(text_path: &str, text: &str, moves: &[(String, String)]) -> (String, usize) {
    let mut out = text.to_owned();
    let mut count = 0;
    for (from, to) in moves {
        for (old, new) in names_of(text_path, from, to) {
            let (changed, found) = replace_alone(&out, &old, &new);
            if found > 0 {
                out = changed;
                count += found;
            }
        }
    }
    (out, count)
}

/// Changes the texts of a website which name the moved images : `[{ path, count }]` of the texts written.
async fn rewrite_references(
    app: &App,
    owner: ObjectId,
    website: ObjectId,
    moves: &[(String, String)],
) -> Result<Vec<Bson>, Thrown> {
    let texts = store::files_of(app, website, Some(doc! { "path": 1, "content": 1, "encoding": 1 })).await?;
    let mut changed: BTreeMap<String, usize> = BTreeMap::new();
    for file in &texts {
        let (Ok(path), Ok("utf8"), Ok(content)) =
            (file.get_str("path"), file.get_str("encoding"), file.get_str("content"))
        else {
            continue;
        };
        let (text, count) = rewritten(path, content, moves);
        if count > 0 {
            store::put_file(app, owner, website, path, text.as_bytes()).await?;
            changed.insert(path.to_owned(), count);
        }
    }
    Ok(changed
        .into_iter()
        .map(|(path, count)| Bson::Document(doc! { "path": path, "count": i64::try_from(count).unwrap_or(i64::MAX) }))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_of_the_page_are_read_with_their_defaults() {
        let settings = settings_of(&Document::new());
        assert_eq!(settings, Settings::default());
        assert_eq!((settings.options.max_width, settings.options.max_height), (Some(1920), Some(1920)));
        assert_eq!((settings.options.quality, settings.options.target), (80, Target::Keep));
        assert!(settings.only_smaller && settings.replace_original && settings.update_references);
        let asked = settings_of(&doc! {
            "maxWidth": 1280, "maxHeight": 0, "quality": 140, "format": "WebP", "webpMode": "lossless", "effort": 9,
            "progressive": false, "chroma": "444", "keepIcc": false, "reduceColors": true, "background": "#0f0",
            "onlySmaller": false, "replaceOriginal": false, "updateReferences": false,
        });
        let options = &asked.options;
        assert_eq!((options.max_width, options.max_height), (Some(1280), None), "0 is no limit");
        assert_eq!((options.quality, options.effort), (100, 6), "clamped");
        assert_eq!((options.target, options.webp, options.chroma), (Target::Webp, WebpMode::Lossless, Chroma::Full));
        assert!(!options.progressive && !options.keep_icc && options.reduce_colors);
        assert_eq!(options.background, [0, 255, 0]);
        assert!(!asked.only_smaller && !asked.replace_original && !asked.update_references);
        let no_resize = settings_of(&doc! { "resize": false, "maxWidth": 800 });
        assert_eq!((no_resize.options.max_width, no_resize.options.max_height), (None, None));
        let tiny = settings_of(&doc! { "maxWidth": 3, "quality": "55", "format": "jpg", "background": "nope" });
        assert_eq!(tiny.options.max_width, Some(16));
        assert_eq!((tiny.options.quality, tiny.options.target), (55, Target::Jpeg));
        assert_eq!(tiny.options.background, [255, 255, 255]);
        assert_eq!(color_of("#1a2B3c"), Some([0x1a, 0x2b, 0x3c]));
        assert_eq!(color_of("#abcd"), None);
    }

    #[test]
    fn images_are_named_by_their_extensions_and_moved_to_their_new_ones() {
        assert!(is_image("public/img/Hero.JPG") && is_image("a.webp") && is_image("x/y.gif"));
        assert!(!is_image("public/logo.svg") && !is_image("pages/index.tsx") && !is_image("png"));
        assert_eq!(path_as("public/img/hero.jpg", Format::Webp), "public/img/hero.webp");
        assert_eq!(path_as("public/img/hero.jpeg", Format::Jpeg), "public/img/hero.jpeg", "it says JPEG already");
        assert_eq!(path_as("public/img/HERO.PNG", Format::Png), "public/img/HERO.PNG");
        assert_eq!(path_as("public/v1.2/shot.png", Format::Jpeg), "public/v1.2/shot.jpg");
        assert_eq!(path_as("public/noextension", Format::Webp), "public/noextension.webp");
        assert_eq!(path_as("public/.hidden", Format::Webp), "public/.hidden.webp");
        // A new file gets the extension of its format, in place of the one of an image, after any other.
        assert_eq!(new_path_as("public/img/hero-800.png", Format::Webp), "public/img/hero-800.webp");
        assert_eq!(new_path_as("public/img/hero-800.jpeg", Format::Jpeg), "public/img/hero-800.jpeg");
        assert_eq!(new_path_as("public/img/hero-800", Format::Jpeg), "public/img/hero-800.jpg");
        assert_eq!(new_path_as("public/img/hero.v2", Format::Png), "public/img/hero.v2.png");
    }

    #[test]
    fn a_folder_holds_its_images_and_the_ones_of_its_folders_when_asked() {
        assert!(below("public/a.png", "", true) && below("a.png", "", false) && !below("public/a.png", "", false));
        assert!(below("public/a.png", "public", false) && below("public/img/a.png", "public", true));
        assert!(!below("public/img/a.png", "public", false));
        assert!(!below("public2/a.png", "public", true), "another folder");
        assert!(below("public/a.png", "public/a.png", false), "one file");
    }

    #[test]
    fn a_name_is_changed_where_it_stands_alone() {
        let text = "<img src={asset('/img/hero.jpg')} /> url(\"/img/hero.jpg?v=2\") /img/hero.jpg#top /img/hero.jpg.";
        let (out, count) = replace_alone(text, "/img/hero.jpg", "/img/hero.webp");
        assert_eq!(count, 4);
        assert_eq!(
            out,
            "<img src={asset('/img/hero.webp')} /> url(\"/img/hero.webp?v=2\") /img/hero.webp#top /img/hero.webp."
        );
        for kept in [
            "/img/hero.jpg.bak",
            "/x/img/hero.jpg",
            "public/img/hero.jpg",
            "/img/hero.jpgx",
            "/img/hero.jpg-2",
            "/img/hero.jpg/x",
        ] {
            assert_eq!(replace_alone(kept, "/img/hero.jpg", "/img/hero.webp"), (kept.to_owned(), 0), "{kept}");
        }
        assert_eq!(replace_alone("", "/a.png", "/a.webp").1, 0);
        assert_eq!(replace_alone("/a.png/a.png", "/a.png", "/b.png").1, 0, "a part of a longer path");
        assert_eq!(replace_alone("é/a.png", "/a.png", "/b.png").1, 0, "a letter before it");
        assert_eq!(replace_alone("(/a.png)", "/a.png", "/b.png"), ("(/b.png)".to_owned(), 1));
    }

    #[test]
    fn the_texts_which_name_a_moved_image_name_the_new_one() {
        assert_eq!(relative("public/css", "public/img/a.png"), "../img/a.png");
        assert_eq!(relative("public", "public/img/a.png"), "img/a.png");
        assert_eq!(relative("", "public/a.png"), "public/a.png");
        let moves = vec![("public/img/hero.jpg".to_owned(), "public/img/hero.webp".to_owned())];
        // A page names it by its address.
        let page = "export default () => <img src={asset('/img/hero.jpg')} alt=\"\" />;";
        assert_eq!(
            rewritten("pages/index.tsx", page, &moves),
            ("export default () => <img src={asset('/img/hero.webp')} alt=\"\" />;".to_owned(), 1)
        );
        // Data names it too.
        let data = "[{\"image\": \"/img/hero.jpg\"}, {\"image\": \"/img/hero.jpg.old\"}]";
        assert_eq!(rewritten("data/products.json", data, &moves).1, 1);
        // A style sheet of public/ names it from its own folder.
        let style = ".a { background: url(../img/hero.jpg) } .b { background: url('/img/hero.jpg') }";
        let (out, count) = rewritten("public/css/site.css", style, &moves);
        assert_eq!(count, 2);
        assert_eq!(out, ".a { background: url(../img/hero.webp) } .b { background: url('/img/hero.webp') }");
        let beside = rewritten("public/site.css", "body { background: url(img/hero.jpg) }", &moves);
        assert_eq!(beside, ("body { background: url(img/hero.webp) }".to_owned(), 1));
        // A page does not name files of public/ from its folder : `img/hero.jpg` there is something else.
        assert_eq!(rewritten("pages/a.tsx", "const x = 'img/hero.jpg';", &moves).1, 0);
        // The path in the website, as code which reads the file names it.
        assert_eq!(rewritten("lib/a.ts", "read('public/img/hero.jpg')", &moves).1, 1);
        // Two images in one text.
        let two = vec![
            ("public/a.png".to_owned(), "public/a.webp".to_owned()),
            ("public/b.jpg".to_owned(), "public/b.webp".to_owned()),
        ];
        assert_eq!(
            rewritten("pages/x.tsx", "'/a.png' '/b.jpg' '/c.png'", &two),
            ("'/a.webp' '/b.webp' '/c.png'".to_owned(), 2)
        );
    }

    #[test]
    fn what_a_trial_made_is_kept_a_while_and_up_to_a_size() {
        let made = |size: usize| {
            Arc::new(Compressed {
                bytes: vec![0; size],
                format: Format::Webp,
                width: 1,
                height: 1,
                before: am_images::Info {
                    format: Format::Png,
                    width: 1,
                    height: 1,
                    has_alpha: false,
                    animated: false,
                    lossless: true,
                },
                lossless: false,
                turned: false,
                resized: false,
                metadata_removed: false,
            })
        };
        let start = Instant::now();
        let mut kept = Kept::new(100, Duration::from_secs(60));
        kept.put("a".to_owned(), made(40), start);
        kept.put("b".to_owned(), made(40), start);
        assert!(kept.get("a", start).is_some() && kept.get("b", start).is_some());
        kept.put("c".to_owned(), made(40), start);
        assert!(kept.get("a", start).is_none(), "the oldest went for the room");
        assert!(kept.get("b", start).is_some() && kept.get("c", start).is_some());
        kept.put("c".to_owned(), made(10), start);
        assert_eq!(kept.get("c", start).map(|made| made.bytes.len()), Some(10), "the newer result of a key");
        assert_eq!(kept.bytes, 50);
        assert!(kept.get("b", start + Duration::from_secs(61)).is_none(), "too old");
        assert_eq!(kept.bytes, 0);
        kept.put("huge".to_owned(), made(101), start);
        assert!(kept.get("huge", start).is_none(), "larger than everything kept");
        assert!(permits() >= 1 && permits() <= 8);
    }

    #[test]
    fn a_request_names_its_images() {
        let said = |body: Document| match asked_of(&body) {
            Err(Thrown::Errors(errors)) => errors[0].get_str("message").unwrap_or_default().to_owned(),
            other => panic!("{other:?}"),
        };
        assert!(said(doc! {}).contains("paths"));
        assert!(said(doc! { "paths": [" "] }).contains("paths"));
        let many: Vec<Bson> = (0..=MOST_PER_REQUEST).map(|at| Bson::String(format!("public/{at}.png"))).collect();
        assert!(said(doc! { "paths": many }).contains("at most"));
        assert!(said(doc! { "paths": ["a.png", "b.png"], "preview": true }).contains("one image"));
        let asked = asked_of(
            &doc! { "paths": ["public/a.png"], "dryRun": true, "preview": true, "options": { "quality": 60 } },
        )
        .expect("asked");
        assert!(asked.trial && asked.preview);
        assert_eq!(asked.settings.options.quality, 60);
        assert_eq!(asked.paths, ["public/a.png"]);
        assert_eq!(asked.save_as, None);
        // A new file : of one image, a path of the website, not the one of the image.
        assert!(said(doc! { "paths": ["a.png", "b.png"], "saveAs": "c.png" }).contains("one image"));
        assert!(said(doc! { "paths": ["public/a.png"], "saveAs": "/public/b.png" }).contains("relative"));
        assert!(said(doc! { "paths": ["public/a.png"], "saveAs": "public/../b.png" }).contains("`..`"));
        assert!(said(doc! { "paths": ["public/a.png"], "saveAs": " public/a.png " }).contains("Name the new file"));
        let asked = asked_of(&doc! { "paths": ["public/a.png"], "saveAs": " public/a-small.webp " }).expect("asked");
        assert_eq!(asked.save_as.as_deref(), Some("public/a-small.webp"));
        let blank = asked_of(&doc! { "paths": ["public/a.png", "public/b.png"], "saveAs": "  " }).expect("asked");
        assert_eq!(blank.save_as, None, "an empty name is no new file");
    }

    #[test]
    fn the_page_reads_why_an_image_was_not_made_smaller() {
        assert_eq!(why_not(&am_images::Error::Animated).0, Status::Skipped);
        let (status, reason) = why_not(&am_images::Error::NotWritten(Format::Gif));
        assert_eq!(status, Status::Skipped);
        assert!(reason.starts_with("GIF is not written again as GIF"), "{reason}");
        let (status, reason) = why_not(&am_images::Error::Decode("bad huffman".to_owned()));
        assert_eq!((status, reason.as_str()), (Status::Failed, "The image can not be read : bad huffman."));
        assert_eq!(sentence("a"), "A.");
        assert_eq!(sentence(""), "");
    }
}
