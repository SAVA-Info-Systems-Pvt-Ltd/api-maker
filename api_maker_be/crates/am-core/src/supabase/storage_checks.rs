//! What Storage takes : the bodies and queries of its requests, checked against the shapes storage-api gives them (JSON schemas
//! which Ajv reads) and refused in its words, `body/expiresIn must be >= 1`. A number or a flag may come as a text, as Ajv
//! lets it. And what it checks beside them : the types of files, their encodings, `X-Robots-Tag`.

use serde_json::{Map, Value};

use super::storage::{Result, StorageError};

/// What a value has to be.
#[derive(Debug, Clone, Copy)]
pub(super) enum Rule {
    /// `string`.
    Text,
    /// One of these texts.
    OneOf(&'static [&'static str]),
    /// `boolean`.
    Flag,
    /// `integer`, not less than this.
    Whole(i64),
    /// `integer`, from this one to that one.
    Between(i64, i64),
    /// `number`.
    Number,
    /// `integer`, not less than 0, as large as it may be : a side of a picture.
    Side,
    /// What is done to a picture (`transform`).
    Picture,
    /// A text of a pattern : the pattern as it is told, and whether a text is of it.
    Pattern(&'static str, fn(&str) -> bool),
    /// A text of so many letters at most.
    Short(usize),
    /// The size limit of a bucket : a number of bytes, or a text with its unit ; `null` for none.
    Size,
    /// A list of texts, or `null`.
    Texts,
    /// A list of texts, one to a thousand of them.
    Paths,
    /// What is deleted : names, or names with a version.
    Entries,
    /// An object with these fields.
    Within(&'static [Field]),
    /// A list of objects with these fields.
    Each(&'static [Field]),
    /// Anything : it is read where it is used.
    Any,
}

/// A field of a body.
#[derive(Debug, Clone, Copy)]
pub(super) struct Field {
    name: &'static str,
    rule: Rule,
    required: bool,
}

const fn needs(name: &'static str, rule: Rule) -> Field {
    Field { name, rule, required: true }
}

const fn may(name: &'static str, rule: Rule) -> Field {
    Field { name, rule, required: false }
}

/// A body, or a query.
#[derive(Debug, Clone, Copy)]
pub(super) struct Shape {
    fields: &'static [Field],
    /// The fields it needs, in the order Ajv looks for them.
    required: &'static [&'static str],
    /// The rules of a bucket are not set with the bucket (`not: { required: ["lifecycle_configuration"] }`).
    is_bucket: bool,
    /// One of its fields has to be there.
    one_at_least: bool,
    /// It says what is done to a picture.
    is_picture: bool,
}

const fn shape(fields: &'static [Field], required: &'static [&'static str]) -> Shape {
    Shape { fields, required, is_bucket: false, one_at_least: false, is_picture: false }
}

use Rule::{
    Any, Between, Each, Entries, Flag, Number, OneOf, Paths, Pattern, Picture, Short, Side, Size, Text, Texts, Whole,
    Within,
};

const LISTING: [&str; 3] = ["exclude", "include", "only"];

/// `POST /bucket`.
pub(super) const NEW_BUCKET: Shape = Shape {
    is_bucket: true,
    ..shape(
        &[
            needs("name", Text),
            may("id", Text),
            may("public", Flag),
            may("type", OneOf(&["STANDARD", "ANALYTICS"])),
            may("versioning_status", OneOf(&["DISABLED", "ENABLED"])),
            may("file_size_limit", Size),
            may("allowed_mime_types", Texts),
        ],
        &["name"],
    )
};
/// `PUT /bucket/{id}`.
pub(super) const BUCKET_CHANGE: Shape = Shape {
    is_bucket: true,
    one_at_least: true,
    ..shape(
        &[
            may("public", Flag),
            may("file_size_limit", Size),
            may("allowed_mime_types", Texts),
            may("versioning_status", OneOf(&["ENABLED", "SUSPENDED"])),
        ],
        &[],
    )
};
/// `GET /bucket`.
pub(super) const BUCKETS: Shape = shape(
    &[
        may("limit", Whole(1)),
        may("offset", Whole(0)),
        may("sortColumn", OneOf(&["id", "name", "created_at", "updated_at"])),
        may("sortOrder", OneOf(&["asc", "desc"])),
        may("search", Text),
    ],
    &[],
);
/// `POST /object/list/{bucket}`.
pub(super) const LIST: Shape = shape(
    &[
        needs("prefix", Text),
        may("exactMatch", Flag),
        may("limit", Whole(1)),
        may("offset", Whole(0)),
        may(
            "sortBy",
            Within(&[
                needs("column", OneOf(&["name", "updated_at", "created_at", "last_accessed_at"])),
                may("order", OneOf(&["asc", "desc"])),
            ]),
        ),
        may("search", Text),
        may("noncurrentVersions", OneOf(&LISTING)),
        may("deleteMarkers", OneOf(&LISTING)),
    ],
    &["prefix"],
);
/// `POST /object/list-v2/{bucket}`.
pub(super) const PAGES: Shape = shape(
    &[
        may("prefix", Text),
        may("exactMatch", Flag),
        may("limit", Whole(1)),
        may("cursor", Text),
        may("with_delimiter", Flag),
        may(
            "sortBy",
            Within(&[
                needs("column", OneOf(&["name", "updated_at", "created_at"])),
                may("order", OneOf(&["asc", "desc"])),
            ]),
        ),
        may("noncurrentVersions", OneOf(&LISTING)),
        may("deleteMarkers", OneOf(&LISTING)),
    ],
    &[],
);
/// `POST /object/sign/{bucket}/{name}`.
pub(super) const LINK: Shape =
    shape(&[needs("expiresIn", Whole(1)), may("transform", Picture), may("versionId", Text)], &["expiresIn"]);
/// What is done to a picture, in the order Storage reads it.
macro_rules! of_a_picture {
    ($($more:expr),*) => {
        &[
            may("height", Side),
            may("width", Side),
            may("resize", OneOf(&["cover", "contain", "fill"])),
            may("format", OneOf(&["origin", "avif", "webp"])),
            may("quality", Between(20, 100)),
            may(
                "gravity",
                OneOf(&["no", "so", "ea", "we", "noea", "nowe", "soea", "sowe", "ce", "sm", "fp"]),
            ),
            may("x_offset", Number),
            may("y_offset", Number),
            $($more),*
        ]
    };
}
const OF_A_PICTURE: &[Field] = of_a_picture!();
/// `GET /render/image/public/{bucket}/{name}`, and `/render/image/authenticated/…`.
pub(super) const PICTURE: Shape =
    Shape { is_picture: true, ..shape(of_a_picture!(may("download", Text), may("versionId", Text)), &[]) };
/// `GET /render/image/sign/{bucket}/{name}`.
pub(super) const SIGNED_PICTURE: Shape =
    Shape { is_picture: true, ..shape(of_a_picture!(needs("token", Text), may("download", Text)), &["token"]) };
/// `POST /object/sign/{bucket}`.
pub(super) const LINKS: Shape = shape(&[needs("expiresIn", Whole(1)), needs("paths", Paths)], &["expiresIn", "paths"]);
/// `POST /object/copy`.
pub(super) const COPY: Shape = shape(
    &[
        needs("bucketId", Text),
        needs("sourceKey", Text),
        may("sourceVersionId", Text),
        may("destinationBucket", Text),
        needs("destinationKey", Text),
        may("metadata", Within(&[may("cacheControl", Text), may("contentEncoding", Text), may("mimetype", Text)])),
        may("copyMetadata", Flag),
    ],
    &["sourceKey", "bucketId", "destinationKey"],
);
/// `POST /object/move`.
pub(super) const MOVE: Shape = shape(
    &[
        needs("bucketId", Text),
        needs("sourceKey", Text),
        may("sourceVersionId", Text),
        may("destinationBucket", Text),
        needs("destinationKey", Text),
    ],
    &["bucketId", "sourceKey", "destinationKey"],
);
/// `DELETE /object/{bucket}`.
pub(super) const REMOVE: Shape = shape(&[needs("prefixes", Entries)], &["prefixes"]);

/// Of the S3 protocol : `GET /`.
pub(super) const S3_BUCKETS: Shape = shape(
    &[
        may("prefix", Pattern("^[^\u{0}]*$", |text| !text.contains('\0'))),
        may("max-buckets", Between(1, 10_000)),
        may("continuation-token", Short(1024)),
        may("bucket-region", Text),
    ],
    &[],
);
/// `GET /{bucket}?list-type=2`.
pub(super) const S3_PAGES: Shape = shape(
    &[
        needs("list-type", Text),
        may("delimiter", Text),
        may("encoding-type", OneOf(&["url"])),
        may("max-keys", Whole(0)),
        may("prefix", Text),
        may("continuation-token", Text),
        may("start-after", Text),
    ],
    &["list-type"],
);
/// `GET /{bucket}`.
pub(super) const S3_LIST: Shape = shape(
    &[
        may("delimiter", Text),
        may("encoding-type", OneOf(&["url"])),
        may("max-keys", Whole(0)),
        may("prefix", Text),
        may("marker", Text),
    ],
    &[],
);
/// `GET /{bucket}?uploads`.
pub(super) const S3_UPLOADS: Shape = shape(
    &[
        may("delimiter", Text),
        may("encoding-type", OneOf(&["url"])),
        may("max-uploads", Between(1, 1000)),
        may("key-marker", Text),
        may("upload-id-marker", Text),
        may("prefix", Text),
    ],
    &[],
);
/// `GET /{bucket}/{key}?uploadId=`.
pub(super) const S3_PARTS: Shape = shape(
    &[
        needs("uploadId", Text),
        may("max-parts", Between(1, 1000)),
        may("part-number-marker", Pattern("^(0|[1-9]\\d{0,3}|10000)$", is_part_number)),
    ],
    &["uploadId"],
);
/// `PUT /{bucket}/{key}?uploadId=&partNumber=`.
pub(super) const S3_PART: Shape =
    shape(&[needs("uploadId", Text), needs("partNumber", Between(1, 10_000))], &["uploadId", "partNumber"]);
/// The body of `POST /{bucket}?delete`.
pub(super) const S3_DELETE: Shape = shape(
    &[needs(
        "Delete",
        Within(&[needs("Object", Each(&[needs("Key", Text), may("VersionId", Text)])), may("Quiet", Flag)]),
    )],
    &["Delete"],
);
/// The body of `POST /{bucket}/{key}?uploadId=`, when there is one.
pub(super) const S3_COMPLETE: Shape = shape(
    &[may(
        "CompleteMultipartUpload",
        Within(&[may("Part", Each(&[needs("PartNumber", Between(1, 10_000)), needs("ETag", Text)]))]),
    )],
    &[],
);
/// The body of `PUT /{bucket}?versioning`.
pub(super) const S3_VERSIONING: Shape = shape(&[needs("VersioningConfiguration", Any)], &["VersioningConfiguration"]);

/// Whether a text is the number of a part, or `0`, written as a number is.
fn is_part_number(text: &str) -> bool {
    text.parse::<u32>().is_ok_and(|number| number <= 10_000 && number.to_string() == text)
}

/// A request whose body or query is not what it has to be.
pub(super) fn refused(message: impl Into<String>) -> StorageError {
    StorageError::new(400, "Error", message, "InvalidRequest")
}

/// The body of a request, checked against its shape : its fields with the types they have to have. What the shape does not
/// name stays out.
///
/// # Errors
///
/// In the words of Fastify and Ajv.
pub(super) fn body(bytes: &[u8], kind: Option<&str>, shape: &Shape) -> Result<Map<String, Value>> {
    let is_json = kind.is_some_and(|kind| {
        let media = kind.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
        media == "application/json" || media.ends_with("+json")
    });
    let unread = |said: &str| Err(StorageError::new(400, "FastifyError", said, "InvalidRequest"));
    // (JSON which does not say that it is JSON is read all the same. Anything else of another type is no body.)
    let value = if !is_json {
        serde_json::from_slice(bytes).ok().filter(Value::is_object).unwrap_or(Value::Null)
    } else if bytes.is_empty() {
        return unread("Body cannot be empty when content-type is set to 'application/json'");
    } else {
        match serde_json::from_slice(bytes) {
            Ok(value) => value,
            Err(_) => return unread("Body is not valid JSON but content-type is set to 'application/json'"),
        }
    };
    checked("body", value, shape)
}

/// The query of a request, checked the same way.
///
/// # Errors
///
/// In the words of Ajv.
pub(super) fn query(query: &str, shape: &Shape) -> Result<Map<String, Value>> {
    checked("querystring", query_of(query), shape)
}

/// The query of a request, as it came.
pub(super) fn query_of(query: &str) -> Value {
    let mut read = Map::new();
    for (name, value) in am_supabase::rest::parse::pairs(query) {
        match read.get_mut(&name) {
            // A parameter which comes twice is a list.
            Some(Value::Array(values)) => values.push(Value::String(value)),
            Some(one) => *one = Value::Array(vec![one.take(), Value::String(value)]),
            None => {
                read.insert(name, Value::String(value));
            }
        }
    }
    Value::Object(read)
}

/// What came at a place of a request, checked against its shape.
///
/// # Errors
///
/// In the words of Ajv.
pub(super) fn checked(place: &str, value: Value, shape: &Shape) -> Result<Map<String, Value>> {
    let has = |name: &str| value.as_object().is_none_or(|fields| fields.contains_key(name));
    if shape.is_bucket && has("lifecycle_configuration") {
        return Err(refused(format!("{place} must NOT be valid")));
    }
    if shape.one_at_least && !shape.fields.iter().any(|field| has(field.name)) {
        let mut said: Vec<String> =
            shape.fields.iter().map(|field| format!("{place} must have required property '{}'", field.name)).collect();
        said.push(format!("{place} must match a schema in anyOf"));
        return Err(refused(said.join(", ")));
    }
    let Value::Object(given) = value else { return Err(refused(format!("{place} must be object"))) };
    if shape.is_picture {
        has_its_point(place, &given)?;
    }
    for name in given.keys().filter(|name| shape.fields.iter().all(|field| field.name != name.as_str())) {
        super::unmet::note_field(name);
    }
    of_fields(place, given, shape.fields, shape.required)
}

/// A picture which is cut around a point (`gravity: "fp"`) says where it is : a part of its width, and of its height.
fn has_its_point(place: &str, given: &Map<String, Value>) -> Result<()> {
    if given.get("gravity").and_then(Value::as_str) != Some("fp") {
        return Ok(());
    }
    let parts = ["x_offset", "y_offset"];
    if let Some(missing) = parts.iter().find(|name| !given.contains_key(**name)) {
        return Err(refused(format!("{place} must have required property '{missing}'")));
    }
    for name in parts {
        let place = format!("{place}/{name}");
        let part = of_rule(&place, given[name].clone(), Number)?.as_f64().unwrap_or_default();
        if part < 0.0 {
            return Err(refused(format!("{place} must be >= 0")));
        }
        if part > 1.0 {
            return Err(refused(format!("{place} must be <= 1")));
        }
    }
    Ok(())
}

fn of_fields(
    place: &str,
    mut given: Map<String, Value>,
    fields: &[Field],
    required: &[&str],
) -> Result<Map<String, Value>> {
    if let Some(missing) = required.iter().find(|name| !given.contains_key(**name)) {
        return Err(refused(format!("{place} must have required property '{missing}'")));
    }
    let mut read = Map::new();
    for field in fields {
        if let Some(value) = given.remove(field.name) {
            read.insert(field.name.to_owned(), of_rule(&format!("{place}/{}", field.name), value, field.rule)?);
        }
    }
    Ok(read)
}

/// A number written as JavaScript reads one, or a value it makes a number of.
fn as_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::Bool(flag) => Some(f64::from(u8::from(*flag))),
        Value::Null => Some(0.0),
        Value::String(text) if !text.is_empty() => text.trim().parse::<f64>().ok().filter(|number| number.is_finite()),
        _ => None,
    }
}

fn as_whole(value: &Value) -> Option<i64> {
    as_number(value).filter(|number| number.fract() == 0.0 && number.abs() < 9e18).map(|number| number as i64)
}

/// A text, or a value JavaScript makes a text of.
fn as_text(value: Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        Value::Null => Some(String::new()),
        _ => None,
    }
}

fn of_rule(place: &str, value: Value, rule: Rule) -> Result<Value> {
    let fault = |said: &str| refused(format!("{place} {said}"));
    match rule {
        Any => Ok(value),
        Text => as_text(value).map(Value::String).ok_or_else(|| fault("must be string")),
        OneOf(texts) => {
            let text = as_text(value).ok_or_else(|| fault("must be string"))?;
            if texts.contains(&text.as_str()) {
                Ok(Value::String(text))
            } else {
                Err(fault("must be equal to one of the allowed values"))
            }
        }
        Flag => match value {
            Value::Bool(_) => Ok(value),
            Value::Null => Ok(Value::Bool(false)),
            Value::String(text) if text == "true" || text == "false" => Ok(Value::Bool(text == "true")),
            Value::Number(number) if number.as_f64() == Some(0.0) || number.as_f64() == Some(1.0) => {
                Ok(Value::Bool(number.as_f64() == Some(1.0)))
            }
            _ => Err(fault("must be boolean")),
        },
        Whole(least) => {
            let number = as_whole(&value).ok_or_else(|| fault("must be integer"))?;
            if number >= least { Ok(Value::from(number)) } else { Err(fault(&format!("must be >= {least}"))) }
        }
        Between(least, most) => match of_rule(place, value, Whole(least))? {
            number if number.as_i64().is_some_and(|number| number > most) => Err(fault(&format!("must be <= {most}"))),
            number => Ok(number),
        },
        Number => as_number(&value).map(Value::from).ok_or_else(|| fault("must be number")),
        Side => {
            let side = as_number(&value).filter(|side| side.fract() == 0.0).ok_or_else(|| fault("must be integer"))?;
            if side >= 0.0 { Ok(Value::from(side)) } else { Err(fault("must be >= 0")) }
        }
        Picture => match value {
            Value::Object(given) => {
                has_its_point(place, &given)?;
                of_fields(place, given, OF_A_PICTURE, &[]).map(Value::Object)
            }
            _ => Err(fault("must be object")),
        },
        Pattern(pattern, is_of) => match as_text(value).ok_or_else(|| fault("must be string"))? {
            text if is_of(&text) => Ok(Value::String(text)),
            _ => Err(fault(&format!("must match pattern \"{pattern}\""))),
        },
        Short(most) => match as_text(value).ok_or_else(|| fault("must be string"))? {
            text if text.chars().count() <= most => Ok(Value::String(text)),
            _ => Err(fault(&format!("must NOT have more than {most} characters"))),
        },
        Size => size(place, value),
        Texts if value.is_null() => Ok(value),
        Texts | Paths | Entries => {
            // One value alone is a list of one.
            let values = match value {
                Value::Array(values) => values,
                Value::Object(_) => return Err(fault("must be array")),
                one => vec![one],
            };
            if !matches!(rule, Texts) && values.is_empty() {
                return Err(fault("must NOT have fewer than 1 items"));
            }
            if matches!(rule, Paths) && values.len() > 1000 {
                return Err(fault("must NOT have more than 1000 items"));
            }
            let read = values.into_iter().enumerate().map(|(at, value)| match (rule, &value) {
                (Entries, Value::Object(entry)) => {
                    let texts = entry.get("path").is_some_and(Value::is_string)
                        && entry.get("versionId").is_some_and(Value::is_string)
                        && entry.len() == 2;
                    if texts { Ok(value) } else { Err(refused(format!("{place}/{at} must match a schema in anyOf"))) }
                }
                _ => of_rule(&format!("{place}/{at}"), value, Text),
            });
            read.collect::<Result<Vec<Value>>>().map(Value::Array)
        }
        Within(fields) => match value {
            Value::Object(given) => {
                let required: Vec<&str> =
                    fields.iter().filter(|field| field.required).map(|field| field.name).collect();
                of_fields(place, given, fields, &required).map(Value::Object)
            }
            _ => Err(fault("must be object")),
        },
        Each(fields) => {
            let values = match value {
                Value::Array(values) => values,
                Value::Null | Value::Object(_) => return Err(fault("must be array")),
                one => vec![one],
            };
            let each = |(at, value)| of_rule(&format!("{place}/{at}"), value, Within(fields));
            values.into_iter().enumerate().map(each).collect::<Result<Vec<Value>>>().map(Value::Array)
        }
    }
}

/// The size limit of a bucket. What is neither a number nor a text with a unit is told all the ways it is not.
fn size(place: &str, value: Value) -> Result<Value> {
    const PATTERN: &str = r#"must match pattern "^[0-9]+(?:\.[0-9]+)?(?:[gG][bB]|[mM][bB]|[kK][bB]|[bB])$""#;
    if value.is_null() {
        return Ok(value);
    }
    let whole = as_whole(&value);
    if let Some(bytes) = whole.filter(|bytes| *bytes >= 0) {
        return Ok(Value::from(bytes));
    }
    let is_text = value.is_string();
    let text = as_text(value).unwrap_or_default();
    if bytes_of(&text).is_some() {
        return Ok(Value::String(text));
    }
    let mut said = vec![if whole.is_some() { "must be >= 0" } else { "must be integer" }];
    if whole.is_none() && is_text {
        said.push("must pass \"finite\" keyword validation");
    }
    said.extend([PATTERN, "must match a schema in anyOf"]);
    let said: Vec<String> = said.into_iter().map(|said| format!("{place} {said}")).collect();
    Err(refused(said.join(", ")))
}

/// Bytes of a size with its unit (`1MB`, `0.5kb`), as Storage reads the one of a bucket : a thousand to a step.
pub(super) fn bytes_of(text: &str) -> Option<i64> {
    let lower = text.to_ascii_lowercase();
    let (number, factor) = [("gb", 1e9), ("mb", 1e6), ("kb", 1e3), ("b", 1.0)]
        .into_iter()
        .find_map(|(unit, factor)| lower.strip_suffix(unit).map(|number| (number, factor)))?;
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let written = match number.split_once('.') {
        Some((whole, part)) => digits(whole) && digits(part),
        None => digits(number),
    };
    number.parse::<f64>().ok().filter(|_| written).map(|number| (number * factor).round() as i64)
}

/// Whether a bucket may have this name.
pub(super) fn is_bucket_name(name: &str) -> bool {
    let letter = |byte: u8| byte.is_ascii_alphanumeric() || b"_!.*'() &$=@;:+,?-".contains(&byte);
    !name.is_empty() && name.len() <= 100 && name.bytes().all(letter) && name.trim() == name
}

/// Whether a letter is one of a token of HTTP.
fn is_token_letter(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$%&'*+.^_`|~-".contains(&byte)
}

fn is_token(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(is_token_letter)
}

/// A type of a file, without its parameters and in small letters. `None` when it is none ; `image/*` is one where a bucket says
/// which types it takes.
pub(super) fn media_type(text: &str, with_wildcard: bool) -> Option<String> {
    // The parameters are parted by `;`, but for the ones in quotes.
    let mut quoted = false;
    let mut escaped = false;
    let mut parts = text.split(|letter: char| {
        if escaped {
            escaped = false;
            return false;
        }
        match letter {
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            _ => {}
        }
        letter == ';' && !quoted
    });
    let blank = |letter: char| letter == ' ' || letter == '\t';
    let (family, kind) = parts.next()?.trim_matches(blank).split_once('/')?;
    let all = with_wildcard && kind == "*";
    if !is_token(family) || !is_token(kind) || family.contains('*') || (kind.contains('*') && !all) {
        return None;
    }
    let parameters = parts.all(|parameter| {
        let parameter = parameter.trim_matches(blank);
        parameter.is_empty()
            || parameter.split_once('=').is_some_and(|(name, value)| {
                let in_quotes = value.len() >= 2 && value.starts_with('"') && value.ends_with('"');
                is_token(name) && (is_token(value) || in_quotes)
            })
    });
    parameters.then(|| format!("{}/{}", family.to_ascii_lowercase(), kind.to_ascii_lowercase()))
}

/// Whether a value is a type a request may have (`Content-Type`), as the server of Supabase's Storage reads one.
pub(super) fn is_request_type(text: &str) -> bool {
    let blank = |letter: char| letter == ' ' || letter == '\t';
    let (media, mut rest) = text.split_once(';').map_or((text, ""), |(media, rest)| (media, rest.trim()));
    let Some((family, kind)) = media.split_once('/') else { return false };
    if !is_token(family.trim_start()) || !is_token(kind.trim_end()) {
        return false;
    }
    // (Each parameter is a name and its value, or nothing : `;;`.)
    while !rest.is_empty() {
        rest = rest.trim_start_matches(blank);
        let name = rest.find(|letter: char| !letter.is_ascii() || !is_token_letter(letter as u8)).unwrap_or(rest.len());
        if name > 0 {
            let Some(value) = rest[name..].strip_prefix('=') else { return false };
            let length = if value.starts_with('"') {
                let mut escaped = false;
                let end = value.char_indices().skip(1).find(|(_, letter)| match letter {
                    _ if escaped => {
                        escaped = false;
                        false
                    }
                    '\\' => {
                        escaped = true;
                        false
                    }
                    letter => *letter == '"',
                });
                let Some((end, _)) = end else { return false };
                end + 1
            } else {
                value.find(|letter: char| !letter.is_ascii() || !is_token_letter(letter as u8)).unwrap_or(value.len())
            };
            if length == 0 {
                return false;
            }
            rest = value[length..].trim_start_matches(blank);
        }
        match rest.strip_prefix(';') {
            Some(more) => rest = more,
            None if rest.is_empty() => {}
            None => return false,
        }
    }
    true
}

/// The error of a request whose type is none.
pub(super) fn no_request_type() -> StorageError {
    StorageError::new(415, "invalid_mime_type", "Invalid Content-Type header", "InvalidMimeType")
}

/// The error of a type of a file which is not taken.
pub(super) fn no_such_type(kind: &str) -> StorageError {
    let said = format!("mime type {kind} is not supported");
    StorageError::new(415, "invalid_mime_type", said, "InvalidMimeType")
}

/// The types a bucket takes, written one way : each one once, in small letters.
///
/// # Errors
///
/// One which is none.
pub(super) fn types_of_a_bucket(types: &[Value]) -> Result<Vec<String>> {
    let mut read: Vec<String> = Vec::new();
    for kind in types.iter().filter_map(Value::as_str).filter(|kind| !kind.is_empty()) {
        let known = media_type(kind, true).filter(|_| kind.len() <= 1000).ok_or_else(|| no_such_type(kind))?;
        if !read.contains(&known) {
            read.push(known);
        }
    }
    Ok(read)
}

/// The encoding of a file (`gzip`), without the ones which say nothing.
///
/// # Errors
///
/// A text which is no list of encodings.
pub(super) fn encoding(text: &str) -> Result<Option<String>> {
    let codings: Vec<&str> = text.split(',').map(|coding| coding.trim_matches([' ', '\t'])).collect();
    if !codings.iter().all(|coding| coding.is_empty() || is_token(coding)) {
        let said = "Invalid Parameter contentEncoding";
        return Err(StorageError::new(400, "InvalidParameter", said, "InvalidParameter"));
    }
    let says = |coding: &&str| {
        !coding.is_empty() && !coding.eq_ignore_ascii_case("aws-chunked") && !coding.eq_ignore_ascii_case("identity")
    };
    let kept: Vec<&str> = codings.into_iter().filter(says).collect();
    Ok((!kept.is_empty()).then(|| kept.join(", ")))
}

/// Checks the `X-Robots-Tag` a file is served with.
///
/// # Errors
///
/// What is wrong with it.
pub(super) fn robots(value: &str) -> Result<()> {
    let refuse = |said: String| {
        Err(StorageError::new(
            400,
            "invalid_x_robots_tag",
            format!("Invalid X-Robots-Tag header: {said}"),
            "InvalidRequest",
        ))
    };
    if value.bytes().any(|byte| byte != b'\t' && (byte < 0x20 || byte == 0x7f)) {
        return refuse("X-Robots-Tag header contains invalid characters".to_owned());
    }
    if value.trim().is_empty() {
        return refuse("X-Robots-Tag header value must be a non-empty string".to_owned());
    }
    let mut rest = value.trim();
    while !rest.is_empty() {
        // The date of `unavailable_after` may have a comma in it : `Wed, 01 Jan 2031 …`.
        let dated = rest.split(',').next().is_some_and(|first| first.contains("unavailable_after:"));
        let end = if dated { end_of_date(rest) } else { rest.find(',').unwrap_or(rest.len()) };
        let rule = rest[..end].trim();
        rest = rest[end..].strip_prefix(',').unwrap_or_default().trim_start();
        if rule.is_empty() {
            return refuse("X-Robots-Tag header contains empty rule".to_owned());
        }
        if let Some(checked) = directive(rule) {
            match checked {
                Ok(()) => continue,
                Err(said) => return refuse(said),
            }
        }
        let Some((agent, of_agent)) = rule.split_once(':') else {
            return refuse(format!("Invalid X-Robots-Tag rule: \"{rule}\""));
        };
        let (agent, of_agent) = (agent.trim(), of_agent.trim());
        if agent.is_empty() || !agent.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"_.*/-".contains(&byte)) {
            return refuse(format!("Invalid X-Robots-Tag user agent: \"{agent}\""));
        }
        if of_agent.is_empty() {
            return refuse(format!("X-Robots-Tag user agent \"{agent}\" has no rules specified"));
        }
        match directive(of_agent) {
            Some(Ok(())) => {}
            Some(Err(said)) => return refuse(said),
            None => return refuse(format!("Invalid X-Robots-Tag rule: \"{of_agent}\"")),
        }
    }
    Ok(())
}

/// The rules of `X-Robots-Tag` which say it all.
const RULES: [&str; 8] =
    ["all", "noindex", "nofollow", "none", "nosnippet", "indexifembedded", "notranslate", "noimageindex"];

/// Where the rule with a date ends : at the comma before the next rule.
fn end_of_date(text: &str) -> usize {
    let next = |at: usize| {
        let rest = text[at + 1..].trim_start();
        RULES.iter().any(|rule| rest.starts_with(rule))
            || ["max-snippet", "max-image-preview", "max-video-preview", "unavailable_after"]
                .iter()
                .any(|rule| rest.starts_with(rule))
            || rest.is_empty()
    };
    text.match_indices(',').map(|(at, _)| at).find(|at| next(*at)).unwrap_or(text.len())
}

/// One rule : `None` when it is none, else what is wrong with its value.
fn directive(rule: &str) -> Option<std::result::Result<(), String>> {
    if RULES.contains(&rule) {
        return Some(Ok(()));
    }
    let (name, value) = rule.split_once(':')?;
    let value = value.trim();
    if !matches!(name, "max-snippet" | "max-image-preview" | "max-video-preview" | "unavailable_after") {
        return None;
    }
    if value.is_empty() {
        return Some(Err(format!("X-Robots-Tag rule \"{name}\" requires a value")));
    }
    let fits = match name {
        "max-image-preview" => (
            matches!(value, "none" | "standard" | "large"),
            format!("X-Robots-Tag \"max-image-preview\" value must be one of: none, standard, large, got: \"{value}\""),
        ),
        "unavailable_after" => {
            (is_date(value), format!("X-Robots-Tag \"unavailable_after\" value must be a valid date, got: \"{value}\""))
        }
        _ => (
            value.parse::<i64>().is_ok_and(|number| number >= -1) && !value.starts_with('+'),
            format!("X-Robots-Tag \"{name}\" value must be an integer >= -1, got: \"{value}\""),
        ),
    };
    Some(if fits.0 { Ok(()) } else { Err(fits.1) })
}

/// Whether a text is a date a program would read.
fn is_date(text: &str) -> bool {
    chrono::DateTime::parse_from_rfc3339(text).is_ok()
        || chrono::DateTime::parse_from_rfc2822(text).is_ok()
        || httpdate::parse_http_date(text).is_ok()
        || ["%Y-%m-%d", "%d %b %Y", "%b %d, %Y", "%Y/%m/%d", "%d %b %Y %H:%M:%S %Z", "%d %b %Y %H:%M:%S GMT"]
            .iter()
            .any(|format| {
                chrono::NaiveDate::parse_from_str(text, format).is_ok()
                    || chrono::NaiveDateTime::parse_from_str(text, format).is_ok()
            })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn read(value: Value, shape: &Shape) -> std::result::Result<Value, String> {
        checked("body", value, shape).map(Value::Object).map_err(|error| error.message)
    }

    /// As storage-api 1.112.34 said them (28 Dec 2026).
    #[test]
    fn a_body_is_refused_in_the_words_of_storage() {
        let pattern = r#"body/file_size_limit must match pattern "^[0-9]+(?:\.[0-9]+)?(?:[gG][bB]|[mM][bB]|[kK][bB]|[bB])$", body/file_size_limit must match a schema in anyOf"#;
        for (value, said) in [
            (json!({}), "body must have required property 'name'".to_owned()),
            (json!([]), "body must NOT be valid".to_owned()),
            (Value::Null, "body must NOT be valid".to_owned()),
            (json!({ "name": "a", "lifecycle_configuration": {} }), "body must NOT be valid".to_owned()),
            (json!({ "name": "a", "public": "yes" }), "body/public must be boolean".to_owned()),
            (json!({ "name": "a", "type": "x" }), "body/type must be equal to one of the allowed values".to_owned()),
            (
                json!({ "name": "a", "file_size_limit": "abc" }),
                format!(
                    "body/file_size_limit must be integer, body/file_size_limit must pass \"finite\" keyword validation, {pattern}"
                ),
            ),
            (json!({ "name": "a", "file_size_limit": -5 }), format!("body/file_size_limit must be >= 0, {pattern}")),
            (
                json!({ "name": "a", "file_size_limit": 1.5 }),
                format!("body/file_size_limit must be integer, {pattern}"),
            ),
        ] {
            assert_eq!(read(value, &NEW_BUCKET), Err(said));
        }
        assert_eq!(
            read(json!({ "name": "other" }), &BUCKET_CHANGE),
            Err("body must have required property 'public', body must have required property 'file_size_limit', body must \
                 have required property 'allowed_mime_types', body must have required property 'versioning_status', body must \
                 match a schema in anyOf"
                .to_owned())
        );
        assert_eq!(read(json!({ "expiresIn": -5 }), &LINK), Err("body/expiresIn must be >= 1".to_owned()));
        assert_eq!(read(json!({ "expiresIn": "x" }), &LINK), Err("body/expiresIn must be integer".to_owned()));
        assert_eq!(read(json!({}), &LINK), Err("body must have required property 'expiresIn'".to_owned()));
        assert_eq!(
            read(json!({ "expiresIn": 5, "paths": [] }), &LINKS),
            Err("body/paths must NOT have fewer than 1 items".to_owned())
        );
        assert_eq!(
            read(json!({ "prefix": "", "sortBy": { "column": "x" } }), &LIST),
            Err("body/sortBy/column must be equal to one of the allowed values".to_owned())
        );
        assert_eq!(read(json!({ "prefix": "", "limit": 0 }), &LIST), Err("body/limit must be >= 1".to_owned()));
        assert_eq!(query("limit=1&limit=2", &BUCKETS).unwrap_err().message, "querystring/limit must be integer");
    }

    #[test]
    fn a_number_may_come_as_a_text() {
        assert_eq!(read(json!({ "expiresIn": "60" }), &LINK), Ok(json!({ "expiresIn": 60 })));
        assert_eq!(
            read(
                json!({ "name": 5, "public": "true", "file_size_limit": true, "allowed_mime_types": "image/gif" }),
                &NEW_BUCKET
            ),
            Ok(json!({ "name": "5", "public": true, "file_size_limit": 1, "allowed_mime_types": ["image/gif"] }))
        );
        assert_eq!(read(json!({ "name": "a", "nope": 1 }), &NEW_BUCKET), Ok(json!({ "name": "a" })));
        assert_eq!(query("limit=2&search=x", &BUCKETS).unwrap()["limit"], json!(2));
    }

    /// Each one was asked of Supabase's Storage.
    #[test]
    fn a_request_has_a_type_or_none() {
        for one in [
            "text/plain",
            "text/plain;",
            "text/plain; charset=utf-8",
            "text/plain;charset=\"utf-8\"",
            "image/*",
            "*/*",
            "text/plain; a=b; c=\"d;e\"",
            "a/b; c=\"d\\\"e\"",
            "a/b;;c=d",
            "a/b ; c=d",
            "TEXT/HTML",
            "text/html ;charset=x",
            "video/mp4; codecs=\"avc1.42E01E, mp4a.40.2\"",
            "multipart/form-data; boundary=\"\"",
        ] {
            assert!(is_request_type(one), "{one}");
        }
        for none in [
            "x",
            "",
            " ",
            ";",
            "/",
            "x/",
            "/x",
            "a/b/c",
            "a/b c",
            "image/png, text/html",
            "a/b;c=d,e/f",
            "é/x",
            "a/b; c=\"d",
            "a/b; c=\"d\"e",
            "a/b; c = d",
            "x-text/html-x/y",
            "text/plain; charset",
            "text/plain; charset=",
            "multipart/form-data; boundary=",
        ] {
            assert!(!is_request_type(none), "{none}");
        }
    }

    #[test]
    fn sizes_types_and_encodings_are_read() {
        assert_eq!(bytes_of("1MB"), Some(1_000_000));
        assert_eq!(bytes_of("0.5kb"), Some(500));
        assert_eq!(bytes_of("20GB"), Some(20_000_000_000));
        assert_eq!((bytes_of("1MiB"), bytes_of(".5kb"), bytes_of("12"), bytes_of("-1b")), (None, None, None, None));
        assert_eq!(media_type("Text/Plain; charset=utf-8", false).as_deref(), Some("text/plain"));
        assert_eq!(media_type("text/plain; name=\"a;b\"", false).as_deref(), Some("text/plain"));
        assert_eq!(media_type("IMAGE/*", true).as_deref(), Some("image/*"));
        for no in ["nope", "*/*", "image/*", "a b/c", "text/plain; x y", "", "/"] {
            assert_eq!(media_type(no, false), None, "{no}");
        }
        assert_eq!(
            types_of_a_bucket(&[json!("image/png"), json!("IMAGE/*"), json!(""), json!("image/png")]).unwrap(),
            ["image/png", "image/*"]
        );
        assert_eq!(types_of_a_bucket(&[json!("*/*")]).unwrap_err().message, "mime type */* is not supported");
        assert_eq!(encoding("gzip").unwrap().as_deref(), Some("gzip"));
        assert_eq!(encoding("identity, br").unwrap().as_deref(), Some("br"));
        assert_eq!(encoding("").unwrap(), None);
        assert!(encoding("gz ip").is_err());
        assert!(
            is_bucket_name("My bucket (1)") && !is_bucket_name("x ") && !is_bucket_name("ü") && !is_bucket_name("a/b")
        );
    }

    #[test]
    fn robots_are_told_what_storage_takes() {
        for taken in [
            "noindex",
            "noindex, nofollow",
            "googlebot: noindex",
            "max-snippet: 20, max-image-preview: large",
            "unavailable_after: Wed, 01 Jan 2031 00:00:00 GMT, noindex",
            "unavailable_after: 2031-01-01",
        ] {
            assert!(robots(taken).is_ok(), "{taken}");
        }
        for (refused, said) in [
            ("nope", "Invalid X-Robots-Tag rule: \"nope\""),
            ("max-snippet: x", "X-Robots-Tag \"max-snippet\" value must be an integer >= -1, got: \"x\""),
            ("googlebot:", "X-Robots-Tag user agent \"googlebot\" has no rules specified"),
            ("noindex,,nofollow", "X-Robots-Tag header contains empty rule"),
        ] {
            assert_eq!(robots(refused).unwrap_err().message, format!("Invalid X-Robots-Tag header: {said}"));
        }
    }
}
