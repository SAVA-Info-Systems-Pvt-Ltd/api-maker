//! `POST /object/list-v2/{bucket}` (`listV2` of supabase-js) : the files of a bucket page by page, all of a prefix or one level
//! deep (`with_delimiter`), from the cursor the last page gave. The lists of the S3 protocol are the same pages. And one file by its
//! whole name (`exactMatch`).
//!
//! A cursor is storage-api's : lines of `letter:value` in Base64, which hold where the page ended and how it was sorted.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Map, Value, json};

use super::keys::Caller;
use super::storage::{Result, StorageError, as_caller, js_time, json_of, like_literal, ok};
use super::{Context, Reply};

/// The most files of a page.
const MOST: i64 = 1000;

/// Which versions of the files a listing shows (`noncurrentVersions`, `deleteMarkers`) : the ones there are now, unless it says
/// something else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Shown {
    noncurrent: String,
    markers: String,
}

impl Shown {
    pub(super) fn of(body: &Map<String, Value>) -> Self {
        let mode = |name: &str| body.get(name).and_then(Value::as_str).unwrap_or("exclude").to_owned();
        Self { noncurrent: mode("noncurrentVersions"), markers: mode("deleteMarkers") }
    }

    /// The versions there are now, and nothing else.
    pub(super) fn is_plain(&self) -> bool {
        self.noncurrent == "exclude" && self.markers == "exclude"
    }

    /// As the functions of the database take them.
    pub(super) fn values(&self) -> [Option<String>; 2] {
        [Some(self.noncurrent.clone()), Some(self.markers.clone())]
    }

    fn conditions(&self) -> String {
        let of = |mode: &str, without: &str, only: &str| match mode {
            "exclude" => format!(" AND {without}"),
            "only" => format!(" AND {only}"),
            _ => String::new(),
        };
        let markers = of(&self.markers, "NOT is_delete_marker", "is_delete_marker");
        of(&self.noncurrent, "archived_at IS NULL", "archived_at IS NOT NULL") + &markers
    }
}

/// Where a page begins, and how it is sorted.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Cursor {
    start_after: String,
    order: String,
    column: String,
    /// The time of the last file, when the files are sorted by one.
    after: String,
    noncurrent: String,
    markers: String,
    exact: String,
}

fn no_cursor() -> StorageError {
    invalid("Invalid Parameter continuation token".to_owned())
}

fn invalid(said: String) -> StorageError {
    StorageError::new(400, "InvalidParameter", said, "InvalidParameter")
}

impl Cursor {
    fn start() -> Self {
        let text = str::to_owned;
        Self {
            start_after: String::new(),
            order: text("asc"),
            column: text("name"),
            after: String::new(),
            noncurrent: text("exclude"),
            markers: text("exclude"),
            exact: text("false"),
        }
    }

    fn read(token: &str) -> Result<Self> {
        let bytes = STANDARD.decode(token).map_err(|_| no_cursor())?;
        let mut cursor = Self::start();
        for line in String::from_utf8_lossy(&bytes).split('\n') {
            let (letter, value) = line.split_once(':').ok_or_else(no_cursor)?;
            let one_of =
                |values: &[&str]| if values.contains(&value) { Ok(value.to_owned()) } else { Err(no_cursor()) };
            match letter {
                "l" => value.clone_into(&mut cursor.start_after),
                "o" => cursor.order = one_of(&["asc", "desc"])?,
                "c" => cursor.column = one_of(&["name", "created_at", "updated_at"])?,
                "a" => value.clone_into(&mut cursor.after),
                "n" => cursor.noncurrent = one_of(&["exclude", "include", "only"])?,
                "d" => cursor.markers = one_of(&["exclude", "include", "only"])?,
                "e" => cursor.exact = one_of(&["true", "false"])?,
                // (Where a page of versions ended : there are none of them to go on with.)
                "v" | "r" => {}
                _ => return Err(no_cursor()),
            }
        }
        Ok(cursor)
    }

    /// The cursor of a page of the S3 protocol, whose files are sorted by their names alone.
    fn read_of_s3(token: &str) -> Result<Self> {
        let cursor = Self::read(token)?;
        if cursor == (Self { start_after: cursor.start_after.clone(), ..Self::start() }) {
            Ok(cursor)
        } else {
            Err(no_cursor())
        }
    }

    fn written(&self) -> String {
        let lines: Vec<String> = [
            ("l", &self.start_after, ""),
            ("o", &self.order, "asc"),
            ("c", &self.column, "name"),
            ("a", &self.after, ""),
            ("n", &self.noncurrent, "exclude"),
            ("d", &self.markers, "exclude"),
            ("e", &self.exact, "false"),
        ]
        .into_iter()
        .filter(|(_, value, default)| value != default)
        .map(|(letter, value, _)| format!("{letter}:{value}"))
        .collect();
        STANDARD.encode(lines.join("\n"))
    }
}

/// A value a page has to keep to once the first one was asked with it.
fn kept(name: &str, cursor: Option<&String>, asked: Option<&str>, default: &str) -> Result<String> {
    match (cursor, asked) {
        (Some(stored), Some(asked)) if stored != asked => Err(invalid(format!(
            "{name} must match the value used to obtain this continuation token (expected \"{stored}\")"
        ))),
        (Some(stored), _) => Ok(stored.clone()),
        (None, asked) => Ok(asked.unwrap_or(default).to_owned()),
    }
}

/// The JSON of a file of a listing, of the row `s`.
fn file_json(with_key: bool) -> String {
    let [updated, made, read] = ["s.updated_at", "s.created_at", "s.last_accessed_at"].map(js_time);
    let times = format!("'updated_at', {updated}, 'created_at', {made}, 'last_accessed_at', {read}");
    // (Each listing of Storage has its own order of the same fields.)
    let first = if with_key {
        format!("'key', s.key, 'name', s.name, 'id', s.id, {times}, 'metadata', s.metadata")
    } else {
        format!("'id', s.id, 'name', s.name, 'metadata', s.metadata, {times}")
    };
    format!(
        "json_build_object({first}, 'version', s.version, 'archived_at', s.archived_at, \
         'is_delete_marker', s.is_delete_marker, 'is_versioned', s.is_versioned)"
    )
}

/// The files of a bucket under a condition, as rows of a listing. The columns of versions are NULL where Storage's schema is older
/// than them : a name the inner statement has no column for is looked for in what stands before it.
fn files(condition: &str, order: &str, limit: &str) -> String {
    format!(
        "SELECT coalesce(json_agg({}), '[]')::text FROM (SELECT file.* FROM (SELECT NULL::timestamptz AS archived_at, \
         false AS is_delete_marker, false AS is_versioned) AS no_versions, LATERAL (SELECT o.id, o.name, o.metadata, o.updated_at, \
         o.created_at, o.last_accessed_at, o.version, archived_at, is_delete_marker, is_versioned FROM storage.objects o \
         WHERE o.bucket_id = $1::text{condition} ORDER BY {order} {limit}) AS file) s",
        file_json(false)
    )
}

/// The one file of a name (`exactMatch` of `POST /object/list/{bucket}`).
pub(super) async fn exact(
    context: &Context,
    caller: &Caller,
    bucket: &str,
    name: &str,
    body: &Map<String, Value>,
) -> Result<Reply> {
    let number = |name: &str, default: i64| body.get(name).and_then(Value::as_i64).unwrap_or(default);
    let search = body.get("search").and_then(Value::as_str).filter(|search| !search.is_empty());
    let condition = format!(
        " AND o.name COLLATE \"C\" = $2::text AND ($3::text IS NULL OR o.name ILIKE $3::text){}",
        Shown::of(body).conditions()
    );
    let sql = files(&condition, "o.name", "LIMIT $4::bigint OFFSET $5::bigint");
    let values = vec![
        Some(bucket.to_owned()),
        Some(name.to_owned()),
        search.map(|search| format!("%{}%", like_literal(search))),
        Some(number("limit", 100).min(MOST).to_string()),
        Some(number("offset", 0).to_string()),
    ];
    let rows = as_caller(context, caller, &[(&sql, values)]).await?;
    Ok(ok(&json_of(&rows[0]).unwrap_or_else(|| json!([]))))
}

/// What a page is asked for.
struct Page<'a> {
    prefix: &'a str,
    /// One level deep : what a folder ends with.
    delimiter: Option<&'a str>,
    /// One more than the page holds : whether there is another one.
    limit: i64,
    /// Where it begins : nothing for the first one.
    from: Option<Cursor>,
    /// Whether that is where another page ended.
    goes_on: bool,
    order: String,
    column: String,
    shown: Shown,
    exact: bool,
}

/// The files of a page, all of the prefix.
async fn all_of(context: &Context, caller: &Caller, bucket: &str, page: &Page<'_>) -> Result<Vec<Value>> {
    let mut condition = page.shown.conditions();
    let mut values = vec![Some(bucket.to_owned()), Some(page.limit.to_string())];
    let more = |condition: &mut String, values: &mut Vec<Option<String>>, text: &str, value: String| {
        values.push(Some(value));
        condition.push_str(&text.replace("$?", &format!("${}::text", values.len())));
    };
    let by_time = (page.column != "name").then(|| {
        format!(
            "coalesce(date_trunc('milliseconds', o.{}), 'epoch'::timestamptz)",
            am_supabase::ident::quote(&page.column)
        )
    });
    let operator = if page.order == "desc" { "<" } else { ">" };
    if page.exact {
        let name = page.from.as_ref().map_or(page.prefix, |from| from.start_after.as_str());
        more(&mut condition, &mut values, " AND o.name COLLATE \"C\" = $?", name.to_owned());
    } else if !page.prefix.is_empty() {
        let prefix = format!("{}%", like_literal(page.prefix));
        more(&mut condition, &mut values, " AND o.name COLLATE \"C\" LIKE $?", prefix);
    }
    if let Some(from) = &page.from {
        match &by_time {
            Some(time) => {
                let begins = format!(
                    " AND ROW({time}, o.name COLLATE \"C\") {operator} ROW(date_trunc('milliseconds', \
                     coalesce(nullif($?, '')::timestamptz, 'epoch'::timestamptz)), "
                );
                more(&mut condition, &mut values, &begins, from.after.clone());
                more(&mut condition, &mut values, "$?)", from.start_after.clone());
            }
            None => {
                let begins = format!(" AND o.name COLLATE \"C\" {operator} $?");
                more(&mut condition, &mut values, &begins, from.start_after.clone());
            }
        }
    }
    let direction = if page.order == "desc" { "DESC" } else { "ASC" };
    let by_time = by_time.map_or_else(String::new, |time| format!("{time} {direction}, "));
    let sql = files(&condition, &format!("{by_time}o.name COLLATE \"C\" {direction}"), "LIMIT $2::bigint");
    let rows = as_caller(context, caller, &[(&sql, values)]).await?;
    Ok(json_of(&rows[0]).and_then(|rows| rows.as_array().cloned()).unwrap_or_default())
}

/// The files and folders of a page one level deep : by Storage's function `storage.search_v2` of the database.
async fn one_level(context: &Context, caller: &Caller, bucket: &str, page: &Page<'_>) -> Result<Vec<Value>> {
    let from = page.from.clone().unwrap_or_else(Cursor::start);
    let mut values = vec![
        Some(page.prefix.to_owned()),
        Some(bucket.to_owned()),
        Some(page.limit.to_string()),
        Some(page.prefix.split('/').count().to_string()),
        Some(from.start_after),
        Some(page.order.clone()),
        Some(page.column.clone()),
        Some(from.after).filter(|after| !after.is_empty()),
    ];
    let of = |more: &str, versions: &str| {
        format!(
            "SELECT coalesce(json_agg({}), '[]')::text FROM (SELECT found.*{versions} FROM storage.search_v2($1::text, $2::text, \
             $3::integer, $4::integer, $5::text, $6::text, $7::text, $8::text{more}) found) s",
            file_json(true)
        )
    };
    let eight = values.clone();
    values.extend(page.shown.values());
    values.push(Some(page.goes_on.to_string()));
    let sql = of(", $9::text, $10::text, NULL::timestamptz, ''::text, $11::boolean", "");
    let rows = match as_caller(context, caller, &[(&sql, values)]).await {
        // A schema of Storage which is older than versions.
        Err(error) if error.message.contains("search_v2") && page.shown.is_plain() => {
            let none = ", NULL::text AS version, NULL::timestamptz AS archived_at, false AS is_delete_marker, false AS is_versioned";
            as_caller(context, caller, &[(&of("", none), eight)]).await?
        }
        rows => rows?,
    };
    Ok(json_of(&rows[0]).and_then(|rows| rows.as_array().cloned()).unwrap_or_default())
}

/// The files and folders of a page one level deep, the folders ending with anything but a `/` : by Storage's function
/// `storage.list_objects_with_delimiter`.
async fn one_level_by(
    context: &Context,
    caller: &Caller,
    bucket: &str,
    page: &Page<'_>,
    delimiter: &str,
) -> Result<Vec<Value>> {
    let from = page.from.as_ref().map(|from| from.start_after.clone()).unwrap_or_default();
    let (after, token) = if page.goes_on { (String::new(), from) } else { (from, String::new()) };
    let six = vec![
        Some(bucket.to_owned()),
        Some(page.prefix.to_owned()),
        Some(delimiter.to_owned()),
        Some(page.limit.to_string()),
        Some(after),
        Some(token),
    ];
    let of = |more: &str, versions: &str| {
        format!(
            "SELECT coalesce(json_agg({}), '[]')::text FROM (SELECT found.*{versions} FROM storage.list_objects_with_delimiter($1::text, \
             $2::text, $3::text, $4::integer, $5::text, $6::text{more}) found) s",
            file_json(false)
        )
    };
    let sql = of(", 'asc', 'exclude', 'exclude', NULL::timestamptz, ''", "");
    let rows = match as_caller(context, caller, &[(&sql, six.clone())]).await {
        // A schema of Storage which is older than versions.
        Err(error) if error.message.contains("list_objects_with_delimiter") => {
            let none = ", NULL::text AS version, NULL::timestamptz AS archived_at, false AS is_delete_marker, false AS is_versioned";
            as_caller(context, caller, &[(&of("", none), six)]).await?
        }
        rows => rows?,
    };
    Ok(json_of(&rows[0]).and_then(|rows| rows.as_array().cloned()).unwrap_or_default())
}

/// What a page holds.
#[derive(Debug, Default)]
pub(super) struct Found {
    /// The folders, each with its end.
    pub(super) folders: Vec<Value>,
    /// The files.
    pub(super) files: Vec<Value>,
    /// The cursor of the next page and the name this one ends with, when there is another one.
    pub(super) next: Option<(String, String)>,
}

/// Reads a page.
async fn found_of(context: &Context, caller: &Caller, bucket: &str, page: &Page<'_>) -> Result<Found> {
    let mut found = match page.delimiter {
        Some("/") => one_level(context, caller, bucket, page).await?,
        Some(delimiter) => one_level_by(context, caller, bucket, page, delimiter).await?,
        None => all_of(context, caller, bucket, page).await?,
    };
    if let Some(delimiter) = page.delimiter {
        found = folded(found, page.prefix, delimiter, bucket);
    }
    let whole = usize::try_from(page.limit - 1).unwrap_or(usize::MAX);
    let more = found.len() > whole;
    found.truncate(whole);
    let next = found.last().filter(|_| more).map(|last| {
        let name = last["name"].as_str().unwrap_or_default().to_owned();
        let after = if page.column == "name" { "" } else { last[page.column.as_str()].as_str().unwrap_or_default() };
        let next = Cursor {
            start_after: name.clone(),
            order: page.order.clone(),
            column: page.column.clone(),
            after: after.to_owned(),
            noncurrent: page.shown.noncurrent.clone(),
            markers: page.shown.markers.clone(),
            exact: page.exact.to_string(),
        };
        (next.written(), name)
    });
    let (mut folders, files): (Vec<Value>, Vec<Value>) = found.into_iter().partition(|entry| entry["id"].is_null());
    if let Some(delimiter) = page.delimiter {
        for folder in &mut folders {
            let name = folder["name"].as_str().unwrap_or_default();
            if !name.ends_with(delimiter) {
                folder["name"] = json!(format!("{name}{delimiter}"));
            }
        }
    }
    Ok(Found { folders, files, next })
}

/// A page of a list of the S3 protocol : the files of a prefix after a name, or from the token of the page before it.
///
/// # Errors
///
/// A token which is none.
pub(super) async fn of_s3(
    context: &Context,
    caller: &Caller,
    bucket: &str,
    (prefix, delimiter): (&str, Option<&str>),
    (after, token): (Option<&str>, Option<&str>),
    limit: i64,
) -> Result<Found> {
    let token = token.filter(|token| !token.is_empty()).map(Cursor::read_of_s3).transpose()?;
    if limit == 0 {
        return Ok(Found::default());
    }
    let goes_on = token.is_some();
    let after = after.filter(|after| !after.is_empty());
    let from = token.or_else(|| after.map(|after| Cursor { start_after: after.to_owned(), ..Cursor::start() }));
    let page = Page {
        prefix,
        delimiter: delimiter.filter(|delimiter| !delimiter.is_empty()),
        limit: limit + 1,
        from,
        goes_on,
        order: "asc".to_owned(),
        column: "name".to_owned(),
        shown: Shown::of(&Map::new()),
        exact: false,
    };
    found_of(context, caller, bucket, &page).await
}

/// `POST /object/list-v2/{bucket}`.
///
/// # Errors
///
/// A cursor which is none, or was given for another listing.
pub(super) async fn list(context: &Context, caller: &Caller, bucket: &str, body: &Map<String, Value>) -> Result<Reply> {
    let text = |name: &str| body.get(name).and_then(Value::as_str);
    let sort = |name: &str| body.get("sortBy").and_then(|sort| sort.get(name)).and_then(Value::as_str);
    let from = text("cursor").filter(|cursor| !cursor.is_empty()).map(Cursor::read).transpose()?;
    let limit = body.get("limit").and_then(Value::as_i64).unwrap_or(MOST).min(MOST);
    let prefix = text("prefix").unwrap_or_default();
    let stored = |of: fn(&Cursor) -> &String| from.as_ref().map(of);
    let exact = body.get("exactMatch").and_then(Value::as_bool).map(|exact| exact.to_string());
    let shown = Shown {
        noncurrent: kept("noncurrentVersions", stored(|from| &from.noncurrent), text("noncurrentVersions"), "exclude")?,
        markers: kept("deleteMarkers", stored(|from| &from.markers), text("deleteMarkers"), "exclude")?,
    };
    let exact = kept("exactMatch", stored(|from| &from.exact), exact.as_deref(), "false")? == "true";
    let delimited = body.get("with_delimiter").and_then(Value::as_bool).unwrap_or(false);
    let page = Page {
        prefix,
        delimiter: (delimited && !exact).then_some("/"),
        limit: limit + 1,
        goes_on: from.is_some(),
        order: stored(|from| &from.order).cloned().unwrap_or_else(|| sort("order").unwrap_or("asc").to_owned()),
        column: stored(|from| &from.column).cloned().unwrap_or_else(|| sort("column").unwrap_or("name").to_owned()),
        from,
        shown,
        exact,
    };
    let found = found_of(context, caller, bucket, &page).await?;
    let mut answer = json!({ "hasNext": found.next.is_some() });
    if let Some((cursor, name)) = found.next {
        answer["nextCursor"] = json!(cursor);
        answer["nextCursorKey"] = json!(name);
    }
    answer["folders"] = Value::Array(found.folders);
    answer["objects"] = Value::Array(found.files);
    Ok(ok(&answer))
}

/// What is in a folder below the prefix becomes the folder, once.
fn folded(found: Vec<Value>, prefix: &str, delimiter: &str, bucket: &str) -> Vec<Value> {
    let mut last = String::new();
    let mut shown = Vec::with_capacity(found.len());
    for entry in found {
        let name = entry["name"].as_str().unwrap_or_default();
        let end = name.get(prefix.len()..).and_then(|rest| rest.find(delimiter));
        let Some(end) = end.map(|end| prefix.len() + end + delimiter.len()) else {
            shown.push(entry);
            continue;
        };
        if name[..end] == last {
            continue;
        }
        name[..end].clone_into(&mut last);
        shown.push(json!({
            "id": null,
            "name": last,
            "bucket_id": bucket,
            "updated_at": entry["updated_at"],
            "created_at": entry["created_at"],
            "last_accessed_at": entry["last_accessed_at"],
        }));
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cursor_is_written_as_storage_writes_it() {
        let mut cursor = Cursor { start_after: "a/b.txt".to_owned(), ..Cursor::start() };
        assert_eq!(cursor.written(), STANDARD.encode("l:a/b.txt"));
        cursor.order = "desc".to_owned();
        cursor.column = "updated_at".to_owned();
        cursor.after = "2026-12-28T10:00:00.000Z".to_owned();
        assert_eq!(cursor.written(), STANDARD.encode("l:a/b.txt\no:desc\nc:updated_at\na:2026-12-28T10:00:00.000Z"));
        assert_eq!(Cursor::read(&cursor.written()), Ok(cursor));
        for wrong in ["x", "eA==", &STANDARD.encode("z:1"), &STANDARD.encode("o:up")] {
            assert_eq!(Cursor::read(wrong).unwrap_err().message, "Invalid Parameter continuation token", "{wrong}");
        }
    }

    #[test]
    fn the_s3_protocol_takes_the_cursors_it_gives() {
        for (cursor, taken) in
            [("l:a", true), ("l:a\no:asc", true), ("l:a\no:desc", false), ("l:a\nc:created_at", false), ("x", false)]
        {
            assert_eq!(Cursor::read_of_s3(&STANDARD.encode(cursor)).is_ok(), taken, "{cursor}");
        }
    }

    #[test]
    fn a_page_goes_on_as_it_began() {
        let stored = "only".to_owned();
        assert_eq!(kept("deleteMarkers", Some(&stored), None, "exclude").as_deref(), Ok("only"));
        assert_eq!(kept("deleteMarkers", None, None, "exclude").as_deref(), Ok("exclude"));
        assert_eq!(
            kept("deleteMarkers", Some(&stored), Some("include"), "exclude").unwrap_err().message,
            "deleteMarkers must match the value used to obtain this continuation token (expected \"only\")"
        );
    }

    #[test]
    fn what_is_below_a_folder_is_the_folder() {
        let entry = |name: &str| json!({ "id": "1", "name": name, "updated_at": null, "created_at": null, "last_accessed_at": null });
        let shown = folded(vec![entry("p/a.txt"), entry("p/f/1"), entry("p/f/2"), entry("p/g/1")], "p/", "/", "b");
        let names: Vec<&str> = shown.iter().filter_map(|entry| entry["name"].as_str()).collect();
        assert_eq!(names, ["p/a.txt", "p/f/", "p/g/"]);
        assert!(shown[1]["id"].is_null() && shown[1]["bucket_id"] == "b");
    }
}
