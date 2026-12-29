//! Pictures which Storage makes smaller (`/render/image`) : `width`, `height`, `resize`, `quality`, `format`, `gravity`. What is
//! checked, what an answer says and what a browser keeps of it are Storage's own ; the picture is made as imgproxy makes it, which
//! Storage asks. It is made once : it is kept beside the files, until the file goes or nobody asked for it for a month.
//!
//! Different from imgproxy : what is asked for as AVIF is given as WebP, an SVG is given as an SVG whatever is asked for, a picture is
//! not cut by what is in it (`gravity: "sm"` is the middle), and HEIC, AVIF, TIFF and ICO are not read.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, SystemTime};

use am_images::{Gravity, Options, Resize, Target};
use base64::Engine as _;
use bytes::Bytes;
use serde_json::{Map, Value};

use super::keys::Caller;
use super::storage::{
    Result, Scope, StorageError, checked_token, disposition, find_object, invalid_key, no_route, of_version,
    public_bucket, read_bytes, root_of,
};
use super::storage_checks as checks;
use super::storage_serve::{cache_of_a_link, expires_of, http_time, is_among, with_directive};
use super::{Asked, Context, Reply};

/// The largest side of a picture which is made.
const MOST_SIDE: f64 = 2000.0;
/// How long a picture is kept nobody asks for.
const KEPT_FOR: Duration = Duration::from_secs(30 * 24 * 3600);
/// The most bytes of pictures which are kept : the ones nobody asked for go first.
const MOST_KEPT: u64 = 2 << 30;

/// Whether the settings turn the pictures on (`[storage.image_transformation] enabled`).
pub(super) fn is_on(context: &Context) -> bool {
    context.project.flag("storage.image_transformation.enabled").unwrap_or(false)
}

/// Whose picture it is.
pub(super) enum Source<'a> {
    /// A file of a public bucket.
    Public,
    /// A link whose token says the file, and what is done to it.
    Signed,
    /// As the caller : the policies decide.
    Caller(&'a Result<Caller>),
}

/// What is done to a picture.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Transform {
    width: Option<f64>,
    height: Option<f64>,
    resize: Option<String>,
    format: Option<String>,
    quality: Option<i64>,
    gravity: Option<String>,
    x_offset: Option<f64>,
    y_offset: Option<f64>,
}

impl Transform {
    /// From the options of a request, which were checked.
    pub(super) fn of_options(given: &Map<String, Value>) -> Self {
        let text = |name: &str| given.get(name).and_then(Value::as_str).map(str::to_owned);
        let number = |name: &str| given.get(name).and_then(Value::as_f64);
        Self {
            width: number("width"),
            height: number("height"),
            resize: text("resize"),
            format: text("format"),
            quality: given.get("quality").and_then(Value::as_i64),
            gravity: text("gravity"),
            x_offset: number("x_offset"),
            y_offset: number("y_offset"),
        }
    }

    /// From the text the token of a link carries : `height:100,width:200,resize:cover,gravity:no:0:5`.
    fn of_text(text: &str) -> Self {
        let mut read = Self::default();
        for said in text.split(',') {
            let mut parts = said.split(':');
            let name = parts.next().unwrap_or_default();
            let Some(value) = parts.next().filter(|value| !value.is_empty()) else { continue };
            let number = |text: &str| text.parse::<f64>().ok().filter(|number| number.is_finite());
            match name {
                "height" => read.height = number(value),
                "width" => read.width = number(value),
                "resize" => read.resize = Some(value.to_owned()),
                "format" => read.format = Some(value.to_owned()),
                "quality" => read.quality = value.parse().ok(),
                "gravity" => {
                    read.gravity = Some(value.to_owned());
                    read.x_offset = parts.next().and_then(number);
                    read.y_offset = parts.next().and_then(number);
                }
                _ => {}
            }
        }
        read
    }

    /// The format which is asked for, as a token says it beside the rest.
    pub(super) fn format(&self) -> Option<&str> {
        self.format.as_deref()
    }

    /// The box, no larger than the largest one : one which has two sides keeps its proportions.
    fn sides(&self) -> (Option<f64>, Option<f64>) {
        let side = |side: Option<f64>| side.filter(|side| *side > 0.0);
        let near = |side: f64| side.clamp(1.0, MOST_SIDE);
        match (side(self.width), side(self.height)) {
            (Some(width), Some(height)) if self.resize.as_deref() != Some("contain") => {
                if width <= MOST_SIDE && height <= MOST_SIDE {
                    (Some(width), Some(height))
                } else if width >= height {
                    (Some(MOST_SIDE), Some(near((MOST_SIDE * (height / width) + 0.5).floor())))
                } else {
                    (Some(near((MOST_SIDE * (width / height) + 0.5).floor())), Some(MOST_SIDE))
                }
            }
            (width, height) => (width.map(near), height.map(near)),
        }
    }

    /// What is done, in the words Storage says it with : in the header `x-transformations`, and in the token of a link (`of_a_link`).
    pub(super) fn steps(&self, of_a_link: bool) -> Vec<String> {
        let (width, height) = self.sides();
        let mut steps = Vec::new();
        steps.extend(height.map(|height| format!("height:{height}")));
        steps.extend(width.map(|width| format!("width:{width}")));
        if of_a_link && !steps.is_empty() {
            steps.push(format!("resize:{}", self.resize.as_deref().unwrap_or("undefined")));
        } else if !steps.is_empty() {
            let how = match self.resize.as_deref() {
                _ if steps.len() == 1 => "fit",
                Some("contain") => "fit",
                Some("fill") => "force",
                _ => "fill",
            };
            steps.push(format!("resizing_type:{how}"));
        }
        steps.extend(self.quality.map(|quality| format!("quality:{quality}")));
        steps.extend(self.format().filter(|format| *format != "origin").map(|format| format!("format:{format}")));
        match (self.gravity.as_deref(), self.x_offset, self.y_offset) {
            (None, ..) => {}
            (Some("sm"), ..) => steps.push("gravity:sm".to_owned()),
            (Some(gravity), None, None) => steps.push(format!("gravity:{gravity}")),
            (Some(gravity), x, y) => {
                steps.push(format!("gravity:{gravity}:{}:{}", x.unwrap_or(0.0), y.unwrap_or(0.0)));
            }
        }
        steps
    }

    /// What the maker of pictures is told, for whoever takes `accept`.
    fn options(&self, accept: &str) -> Options {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole number from 1 to 2000")]
        let whole = |side: f64| side as u32;
        let (width, height) = self.sides();
        let is_webp = match self.format() {
            None => accept.contains("image/webp"),
            Some(format) => format != "origin",
        };
        let gravity = match self.gravity.as_deref() {
            Some("no") => Gravity::North,
            Some("so") => Gravity::South,
            Some("ea") => Gravity::East,
            Some("we") => Gravity::West,
            Some("noea") => Gravity::NorthEast,
            Some("nowe") => Gravity::NorthWest,
            Some("soea") => Gravity::SouthEast,
            Some("sowe") => Gravity::SouthWest,
            Some("fp") => Gravity::Point,
            _ => Gravity::Center,
        };
        let has_offset = self.gravity.as_deref().is_some_and(|gravity| gravity != "sm");
        let offset = |offset: Option<f64>| offset.filter(|_| has_offset).unwrap_or(0.0);
        Options {
            max_width: width.map(whole),
            max_height: height.map(whole),
            quality: self.quality.and_then(|quality| u8::try_from(quality).ok()).unwrap_or(80),
            resize: match self.resize.as_deref() {
                Some("contain") => Resize::Fit,
                Some("fill") => Resize::Fill,
                _ => Resize::Cover,
            },
            target: if is_webp { Target::Webp } else { Target::Keep },
            gravity,
            offset: (offset(self.x_offset), offset(self.y_offset)),
            for_browsers: true,
            ..Options::default()
        }
    }
}

/// The `ETag` of a picture : the one of its file, with what was done to it and which formats whoever asks takes.
fn tag_of(etag: &str, steps: &[String], formats: &str) -> Option<String> {
    use sha1::Digest as _;
    let etag = etag.trim();
    let etag = etag.strip_prefix("W/").unwrap_or(etag);
    let bare = etag.strip_prefix('"').and_then(|etag| etag.strip_suffix('"')).unwrap_or(etag);
    if bare.is_empty() {
        return None;
    }
    // (The last part is what a Storage is given to say that its pictures are made anew : nothing.)
    let said: Vec<&str> = steps.iter().map(String::as_str).chain([formats, ""]).collect();
    let digest = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha1::Sha1::digest(said.join("\0")));
    Some(format!("W/\"{bare}-{}\"", &digest[..16]))
}

/// `GET /render/image/{public|authenticated|sign}/{bucket}/{name}` : a picture, made as the query or the token of the link says.
///
/// # Errors
///
/// As Storage refuses : an option which is none, a file which is not there or is no picture, a condition which does not hold.
pub(super) async fn render(
    context: &Context,
    asked: &Asked,
    source: Source<'_>,
    rest: &str,
    now: i64,
) -> Result<Reply> {
    let shape = if matches!(source, Source::Signed) { &checks::SIGNED_PICTURE } else { &checks::PICTURE };
    let query = checks::query(&asked.query, shape)?;
    let place = percent_encoding::percent_decode_str(rest).decode_utf8_lossy().into_owned();
    let Some((bucket, name)) = place.split_once('/') else {
        return Ok(no_route(asked, asked.path.strip_prefix("/storage/v1").unwrap_or(&asked.path)));
    };
    if name.is_empty() {
        return Err(invalid_key(""));
    }
    let mut expires = None;
    let (served, transform) = match source {
        Source::Public => {
            let served = of_version(asked, find_object(context, None, bucket, name).await?)?;
            public_bucket(context, bucket).await?;
            (served, Transform::of_options(&query))
        }
        Source::Caller(caller) => {
            let caller = caller.as_ref().map_err(Clone::clone)?;
            let served = of_version(asked, find_object(context, Some(caller), bucket, name).await?)?;
            (served, Transform::of_options(&query))
        }
        Source::Signed => {
            let claims = checked_token(context, asked, Scope::Download, &format!("{bucket}/{name}"), now)?;
            let served = find_object(context, None, bucket, name).await?;
            if claims.get("versionId").and_then(Value::as_str).is_some_and(|version| version != served.version) {
                return Err(StorageError::not_found());
            }
            expires = Some(expires_of(&claims));
            let mut transform =
                Transform::of_text(claims.get("transformations").and_then(Value::as_str).unwrap_or_default());
            if claims.get("format").and_then(Value::as_str) == Some("origin") {
                transform.format = Some("origin".to_owned());
            }
            (served, transform)
        }
    };
    let text = |key: &str| served.metadata.get(key).and_then(Value::as_str).unwrap_or_default();
    if checks::encoding(text("contentEncoding")).is_ok_and(|encoding| encoding.is_some()) {
        let said = "Cannot transform a content-encoded object";
        return Err(StorageError::new(400, "InvalidRequest", said, "InvalidRequest"));
    }
    let accept = asked.header("accept").unwrap_or_default();
    let follows_accept = transform.format() != Some("origin");
    let formats: String = if follows_accept {
        [("image/avif", 'a'), ("image/webp", 'w'), ("image/jxl", 'j')]
            .iter()
            .filter(|(kind, _)| accept.contains(kind))
            .map(|(_, letter)| *letter)
            .collect()
    } else {
        "o".to_owned()
    };
    let steps = transform.steps(false);
    let etag = tag_of(text("eTag"), &steps, &formats);
    let modified = chrono::DateTime::parse_from_rfc3339(text("lastModified")).ok().map(|time| time.timestamp());
    let holds = match asked.header("if-match") {
        Some(wanted) => wanted.trim() == "*",
        None => {
            let since = asked.header("if-unmodified-since").and_then(http_time);
            modified.zip(since).is_none_or(|(modified, since)| modified <= since)
        }
    };
    if !holds {
        return Err(StorageError::of_http(412, "PreconditionFailed", "PreconditionFailed", "PreconditionFailed"));
    }
    let known = asked.header("if-none-match").filter(|known| !known.is_empty());
    let has_it = known.zip(etag.as_deref()).is_some_and(|(known, etag)| is_among(known, etag, false));
    // (Whoever has any version of it is told whether there is a picture at all.)
    let made = if has_it {
        None
    } else {
        Some(made(context, (bucket, name, &served.version), &transform.options(accept)).await?)
    };
    let made = made.filter(|_| known.is_none_or(|known| known.trim() != "*"));

    let robots =
        Some(text("xRobotsTag")).filter(|tag| !tag.is_empty() && checks::robots(tag).is_ok()).unwrap_or("none");
    let mut headers =
        vec![("accept-ranges".to_owned(), "bytes".to_owned()), ("x-robots-tag".to_owned(), robots.to_owned())];
    let mut say = |name: &str, value: String| headers.push((name.to_owned(), value));
    if let Some((_, kind)) = &made {
        say("content-type", (*kind).to_owned());
    }
    if let Some(etag) = etag {
        say("etag", etag);
    }
    let cache = Some(text("cacheControl")).filter(|cache| !cache.is_empty()).unwrap_or("no-cache");
    match expires {
        Some(expires) => {
            say("expires", expires);
            if let Some(cache) = cache_of_a_link(cache) {
                say("cache-control", cache.to_owned());
            }
        }
        None if known.is_some() && made.is_some() => {
            say("cache-control", with_directive(cache, "stale-while-revalidate=30"));
        }
        None => say("cache-control", cache.to_owned()),
    }
    if follows_accept {
        say("vary", "Accept".to_owned());
    }
    if !steps.is_empty() {
        say("x-transformations", steps.join(","));
    }
    for (name, value) in disposition(asked) {
        say(name, value);
    }
    let Some((bytes, _)) = made else { return Ok(Reply { status: 304, headers, body: Bytes::new() }) };
    if asked.method == "HEAD" {
        headers.push(("content-length".to_owned(), bytes.len().to_string()));
        return Ok(Reply { status: 200, headers, body: Bytes::new() });
    }
    Ok(Reply { status: 200, headers, body: Bytes::from(bytes) })
}

/// Where the pictures are kept, and the folder of the ones made of one version of a file.
fn folder_of(context: &Context, (bucket, name, version): (&str, &str, &str)) -> (PathBuf, PathBuf) {
    let all = root_of(context).join(".render");
    let own = all.join(crate::s3::sign::sha256_hex(format!("{bucket}/{name}/{version}").as_bytes()));
    (all, own)
}

/// A picture made of a file, and its type : the one which is kept, or a new one.
async fn made(context: &Context, file: (&str, &str, &str), options: &Options) -> Result<(Vec<u8>, &'static str)> {
    let (all, own) = folder_of(context, file);
    let said = serde_json::to_string(options).unwrap_or_default();
    let kept = own.join(crate::s3::sign::sha256_hex(said.as_bytes()));
    if let Ok(bytes) = tokio::fs::read(&kept).await {
        let kind = am_images::Format::of(&bytes).mime();
        tokio::task::spawn_blocking(move || was_asked_for(&kept));
        return Ok((bytes, kind));
    }
    let (bucket, name, version) = file;
    let original = read_bytes(context, bucket, name, version).await?;
    if am_images::Format::of(&original) == am_images::Format::Svg {
        let cleaned = super::storage_svg::cleaned(&String::from_utf8_lossy(&original));
        return Ok((cleaned.into_bytes(), am_images::Format::Svg.mime()));
    }
    let made = crate::tools::tools().compress(original, options).await;
    let made = made.map_err(|unavailable| StorageError::unexpected(unavailable.0))?.map_err(|error| {
        tracing::debug!(bucket, name, %error, "Storage : a picture was not made");
        let said = match &error {
            am_images::Error::Encode(_) => {
                return StorageError::of_http(500, "InternalError", "Internal error", "InternalError");
            }
            error if error.is_too_large() => "The source image resolution is too large to process",
            _ => "The source image is invalid or unsupported for rendering",
        };
        StorageError::new(400, "InvalidRequest", said, "InvalidRequest")
    })?;
    if tokio::fs::create_dir_all(&own).await.is_ok() && tokio::fs::write(&kept, &made.bytes).await.is_ok() {
        tokio::task::spawn_blocking(move || tidy_now_and_then(&all));
    }
    Ok((made.bytes, made.format.mime()))
}

/// Removes the pictures made of a version of a file which went.
pub(super) async fn forget(context: &Context, bucket: &str, name: &str, version: &str) {
    if is_on(context) {
        let (_, own) = folder_of(context, (bucket, name, version));
        let _ = tokio::fs::remove_dir_all(own).await;
    }
}

/// Notes that a picture was asked for, once a day.
fn was_asked_for(file: &Path) {
    let age = std::fs::metadata(file).and_then(|facts| facts.modified()).ok().and_then(|time| time.elapsed().ok());
    if age.is_some_and(|age| age > Duration::from_secs(24 * 3600))
        && let Ok(file) = std::fs::File::options().append(true).open(file)
    {
        let _ = file.set_modified(SystemTime::now());
    }
}

/// [`tidy`], at most once in ten minutes.
fn tidy_now_and_then(all: &Path) {
    static LAST: AtomicI64 = AtomicI64::new(0);
    let now = chrono::Utc::now().timestamp();
    let last = LAST.load(Ordering::Relaxed);
    if now - last > 600 && LAST.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
        tidy(all, KEPT_FOR, MOST_KEPT);
    }
}

/// Removes the pictures nobody asked for longer than `kept_for`, then the older ones until the rest has no more than `most` bytes.
fn tidy(all: &Path, kept_for: Duration, most: u64) {
    let within = |folder: &Path| std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
    let mut files = Vec::new();
    for entry in within(all) {
        // (The ones of an older engine stand beside the folders.)
        let own = if entry.is_dir() { within(&entry).collect() } else { vec![entry] };
        for file in own {
            if let Ok(facts) = std::fs::metadata(&file) {
                files.push((facts.modified().unwrap_or(SystemTime::UNIX_EPOCH), facts.len(), file));
            }
        }
    }
    files.sort_unstable_by_key(|(asked_for, ..)| std::cmp::Reverse(*asked_for));
    let mut bytes = 0;
    for (asked_for, length, file) in files {
        bytes += length;
        if bytes > most || asked_for.elapsed().is_ok_and(|age| age > kept_for) {
            let _ = std::fs::remove_file(&file);
            // (A folder goes with its last picture.)
            if let Some(folder) = file.parent().filter(|folder| *folder != all) {
                let _ = std::fs::remove_dir(folder);
            }
        }
    }
}

/// The transformations a link is signed with, and the format it says beside them : none for a link to the file as it is.
pub(super) fn of_a_link(context: &Context, body: &Map<String, Value>) -> (Option<String>, Option<String>) {
    let Some(options) = body.get("transform").and_then(Value::as_object).filter(|_| is_on(context)) else {
        return (None, None);
    };
    let transform = Transform::of_options(options);
    let steps = transform.steps(true).join(",");
    (Some(steps).filter(|steps| !steps.is_empty()), transform.format().map(str::to_owned))
}

#[cfg(test)]
#[path = "storage_render_tests.rs"]
mod tests;
