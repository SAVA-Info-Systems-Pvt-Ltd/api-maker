//! `npx api-maker supabase storage pull` : brings the bytes of the files of a Supabase project into this project's
//! storage (its folder, or its bucket of S3).
//!
//! The database comes over with its rows (`storage.objects`), not with the bytes : Supabase keeps them in its own
//! bucket. Each file the rows name is asked of the Supabase project's Storage API with its secret key
//! (`GET /storage/v1/object/authenticated/<bucket>/<name>`, as supabase-js asks it) and kept under the version its row
//! names : the rows are not changed, the files answer at once.
//!
//! - A file whose bytes are here already is left (`--force` brings it again).
//! - A file Supabase does not have (`404`) is said : its row has no bytes anywhere.
//! - A file whose bytes on Supabase are not the ones its row describes (another upload since the database was
//!   copied : another `ETag`, another size) is said and left. Copy the database again, then pull again.

use std::path::PathBuf;
use std::time::Duration;

use futures_util::StreamExt as _;
use serde_json::Value;

use super::Context;
use super::storage_backend::place;

/// The rows read at a time.
const PAGE: usize = 1000;
/// The longest a file may take to come.
const PATIENCE: Duration = Duration::from_secs(3600);
/// The longest error answer read.
const MOST_ERROR: usize = 64 * 1024;

/// What `storage pull` is asked to do.
#[derive(Debug, Clone)]
pub struct PullOptions {
    /// The address of the Supabase project (`https://<ref>.supabase.co`, `http://127.0.0.1:54321`).
    pub from: String,
    /// Its secret key (or its `service_role` key) : it reads every file, whatever the policies.
    pub key: String,
    /// The buckets to bring, every one when empty.
    pub buckets: Vec<String>,
    /// Bring a file again even when its bytes are here.
    pub force: bool,
    /// Say what would come, bring nothing.
    pub dry_run: bool,
    /// The files which come at a time.
    pub parallel: usize,
}

/// A file a row of `storage.objects` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// Its bucket.
    pub bucket: String,
    /// Its name.
    pub name: String,
    /// The version of its row.
    pub version: String,
    /// Its size, as its row says it.
    pub size: Option<u64>,
    /// Its `ETag`, as its row says it, without quotes.
    pub etag: Option<String>,
    /// Its type.
    pub kind: String,
}

impl Listed {
    /// `<bucket>/<name>`.
    #[must_use]
    pub fn path(&self) -> String {
        format!("{}/{}", self.bucket, self.name)
    }
}

/// What happened to one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Its bytes came : how many.
    Copied(u64),
    /// Its bytes were here.
    Kept,
    /// It would come (`--dry-run`).
    Planned,
    /// Supabase has no such file.
    Missing,
    /// Supabase's bytes are not the ones its row describes : why.
    Changed(String),
    /// It could not come : why.
    Failed(String),
}

/// What `storage pull` did.
#[derive(Debug, Clone, Default)]
pub struct PullReport {
    /// The files the rows name.
    pub listed: usize,
    /// The files which came, and their bytes.
    pub copied: usize,
    /// The bytes which came.
    pub bytes: u64,
    /// The files whose bytes were here.
    pub kept: usize,
    /// The files which would come (`--dry-run`).
    pub planned: Vec<String>,
    /// The files Supabase does not have.
    pub missing: Vec<String>,
    /// The files whose bytes on Supabase changed since the database was copied, and how.
    pub changed: Vec<(String, String)>,
    /// The files which could not come, and why.
    pub failed: Vec<(String, String)>,
}

impl PullReport {
    /// Whether every file is here now (or would be, for `--dry-run`).
    #[must_use]
    pub fn whole(&self) -> bool {
        self.missing.is_empty() && self.changed.is_empty() && self.failed.is_empty()
    }

    fn note(&mut self, listed: &Listed, outcome: Outcome) {
        match outcome {
            Outcome::Copied(bytes) => {
                self.copied += 1;
                self.bytes += bytes;
            }
            Outcome::Kept => self.kept += 1,
            Outcome::Planned => self.planned.push(listed.path()),
            Outcome::Missing => self.missing.push(listed.path()),
            Outcome::Changed(why) => self.changed.push((listed.path(), why)),
            Outcome::Failed(why) => self.failed.push((listed.path(), why)),
        }
    }
}

/// The address of a Supabase project as it is given : without a last `/`, nor the path of an API.
///
/// # Errors
///
/// An address which is none of HTTP.
pub fn source_of(from: &str) -> Result<String, String> {
    let mut from = from.trim().trim_end_matches('/').to_owned();
    for path in ["/storage/v1/s3", "/storage/v1", "/rest/v1"] {
        if let Some(stripped) = from.strip_suffix(path) {
            from = stripped.to_owned();
        }
    }
    if !(from.starts_with("https://") || from.starts_with("http://")) || from.len() <= "https://".len() {
        return Err(format!(
            "--from is the address of the Supabase project (https://<ref>.supabase.co), not \"{from}\"."
        ));
    }
    Ok(from)
}

/// What a part of a path keeps as it is : letters, digits and `-._~` (RFC 3986's unreserved), the rest encoded.
const PATH_PART: &percent_encoding::AsciiSet =
    &percent_encoding::NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');

/// The address of a file in Storage's API : each part of its name encoded.
#[must_use]
pub fn object_url(from: &str, listed: &Listed) -> String {
    let encode = |part: &str| percent_encoding::utf8_percent_encode(part, PATH_PART).to_string();
    let name: Vec<String> = listed.name.split('/').map(encode).collect();
    format!("{from}/storage/v1/object/authenticated/{}/{}", encode(&listed.bucket), name.join("/"))
}

/// The headers supabase-js sends with a key : `apikey`, and the key as the bearer of the request.
#[must_use]
pub fn headers_of(key: &str) -> Vec<(String, String)> {
    vec![("apikey".to_owned(), key.to_owned()), ("authorization".to_owned(), format!("Bearer {key}"))]
}

/// An `ETag` without its quotes and its weak mark.
fn bare(etag: &str) -> String {
    etag.trim().trim_start_matches("W/").trim_matches('"').to_owned()
}

/// The files the rows of the database name, `buckets` alone when some are given : page after page, in the order of
/// their bucket and name.
///
/// # Errors
///
/// A database which does not answer, or has no Storage.
pub async fn list(context: &Context, buckets: &[String]) -> Result<Vec<Listed>, String> {
    let mut all = Vec::new();
    let mut after: Option<(String, String)> = None;
    let wanted = buckets.join(",");
    loop {
        let (after_bucket, after_name) = after.clone().unwrap_or_default();
        let found = context
            .sql_json(
                "SELECT coalesce(json_agg(json_build_object('bucket', p.bucket_id, 'name', p.name, \
                 'version', coalesce(p.version, ''), 'size', p.metadata->>'size', 'etag', p.metadata->>'eTag', \
                 'type', coalesce(p.metadata->>'mimetype', '')) ORDER BY p.b, p.n), '[]')::text \
                 FROM (SELECT o.bucket_id, o.name, o.version, o.metadata, o.bucket_id COLLATE \"C\" AS b, \
                   o.name COLLATE \"C\" AS n FROM storage.objects o WHERE o.name IS NOT NULL \
                   AND (to_jsonb(o) ->> 'archived_at') IS NULL \
                   AND ($1::text = '' OR o.bucket_id = ANY (string_to_array($1::text, ','))) \
                   AND ($2::text IS NULL OR (o.bucket_id COLLATE \"C\", o.name COLLATE \"C\") > \
                     ($2::text COLLATE \"C\", $3::text COLLATE \"C\")) \
                   ORDER BY b, n LIMIT $4::bigint) p",
                &[
                    Some(wanted.clone()),
                    after.as_ref().map(|_| after_bucket.clone()),
                    Some(after_name.clone()),
                    Some(PAGE.to_string()),
                ],
            )
            .await
            .map_err(|error| format!("The files of Storage could not be read from the database : {error}"))?
            .unwrap_or(Value::Array(Vec::new()));
        let page: Vec<Listed> = found
            .as_array()
            .map(|rows| {
                rows.iter()
                    .map(|row| {
                        let text = |name: &str| row.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
                        Listed {
                            bucket: text("bucket"),
                            name: text("name"),
                            version: text("version"),
                            size: row.get("size").and_then(Value::as_str).and_then(|size| size.parse().ok()),
                            etag: row.get("etag").and_then(Value::as_str).map(bare).filter(|etag| !etag.is_empty()),
                            kind: text("type"),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        let full = page.len() == PAGE;
        after = page.last().map(|last| (last.bucket.clone(), last.name.clone()));
        all.extend(page);
        if !full {
            return Ok(all);
        }
    }
}

/// Brings one file : its bytes into a file of the folder of Storage, checked against its row, then kept under its
/// version.
async fn bring(context: &Context, options: &PullOptions, from: &str, listed: &Listed) -> Outcome {
    if place(&listed.bucket, &listed.name, &listed.version).is_none() {
        return Outcome::Failed("its name is no place for a file".to_owned());
    }
    if !options.force {
        match context.storage.has(&listed.bucket, &listed.name, &listed.version).await {
            Ok(true) => return Outcome::Kept,
            Ok(false) => {}
            Err(said) => return Outcome::Failed(said),
        }
    }
    if options.dry_run {
        return Outcome::Planned;
    }
    let folder = super::storage::root_of(context).join(".pull");
    if let Err(error) = tokio::fs::create_dir_all(&folder).await {
        return Outcome::Failed(format!("{} : {error}", folder.display()));
    }
    let file: PathBuf = folder.join(uuid::Uuid::new_v4().simple().to_string());
    let asked = crate::fetch::Asked {
        method: "GET".to_owned(),
        url: object_url(from, listed),
        headers: headers_of(&options.key),
        body: Vec::new(),
    };
    let came = crate::fetch::once_into(asked, PATIENCE, MOST_ERROR, &file, u64::MAX).await;
    let (answered, saved) = match came {
        Ok(found) => found,
        Err(error) => return Outcome::Failed(error.to_string()),
    };
    let Some(saved) = saved else {
        let said = String::from_utf8_lossy(&answered.body).into_owned();
        // Storage answers a missing file with 400 and `statusCode` 404 (its old answers), or 404.
        let missing = answered.status == 404 || said.contains("\"statusCode\":\"404\"") || said.contains("not_found");
        if missing {
            return Outcome::Missing;
        }
        if answered.status == 401 || answered.status == 403 || said.contains("\"statusCode\":\"403\"") {
            return Outcome::Failed(format!("Supabase refused the key ({}) : give its secret key", answered.status));
        }
        return Outcome::Failed(format!("Supabase answered {} : {}", answered.status, said.trim()));
    };
    let etag = answered.headers.iter().find(|(name, _)| name == "etag").map(|(_, value)| bare(value));
    let changed = match (&listed.etag, &etag, listed.size) {
        (Some(expected), Some(found), _) if expected != found => {
            Some(format!("its ETag on Supabase is {found}, its row says {expected}"))
        }
        (_, _, Some(size)) if size != saved => Some(format!("Supabase has {saved} bytes, its row says {size}")),
        _ => None,
    };
    if let Some(why) = changed {
        let _ = tokio::fs::remove_file(&file).await;
        return Outcome::Changed(why);
    }
    match context.storage.write_file(&listed.bucket, &listed.name, &listed.version, &file, &listed.kind).await {
        Ok(()) => Outcome::Copied(saved),
        Err(said) => {
            let _ = tokio::fs::remove_file(&file).await;
            Outcome::Failed(said)
        }
    }
}

/// Brings the files of a Supabase project : `said` is told of each one as it is done. The address may be the
/// project's own port (a local Supabase answers on 54321 while this engine is stopped) : the command refuses an engine
/// of the project which runs there ([`crate`]'s callers check it).
///
/// # Errors
///
/// An address which is none, no key, a database which does not answer.
pub async fn pull(
    context: &Context,
    options: &PullOptions,
    said: &(dyn Fn(&Listed, &Outcome) + Sync),
) -> Result<PullReport, String> {
    let from = source_of(&options.from)?;
    if options.key.trim().is_empty() {
        return Err("No key : --key, or SUPABASE_SECRET_KEY, is the secret key of the Supabase project.".to_owned());
    }
    let listed = list(context, &options.buckets).await?;
    let mut report = PullReport { listed: listed.len(), ..PullReport::default() };
    let parallel = options.parallel.clamp(1, 32);
    let mut done = futures_util::stream::iter(listed.iter())
        .map(|file| {
            let from = &from;
            async move { (file, bring(context, options, from, file).await) }
        })
        .buffer_unordered(parallel);
    while let Some((file, outcome)) = done.next().await {
        said(file, &outcome);
        report.note(file, outcome);
    }
    drop(done);
    let _ = tokio::fs::remove_dir(super::storage::root_of(context).join(".pull")).await;
    Ok(report)
}

#[cfg(test)]
#[path = "storage_pull_tests.rs"]
mod tests;
