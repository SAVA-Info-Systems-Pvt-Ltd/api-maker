//! What the database is told of a request of Storage, as Storage tells it : the role and the claims of who asks, and what is asked
//! for. The policies of a project may ask for all of it : `storage.operation()` (`storage.object.list`), the headers, the method and the
//! path of the request (`current_setting('request.headers', true)`).

use am_supabase::rest::schema::Taken;

use super::keys::Caller;
use super::storage::{Result, StorageError};
use super::{Asked, Context};

/// What a request asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Told {
    operation: &'static str,
    method: String,
    path: String,
    headers: String,
    /// Its token : the one of a user, or the one Supabase's gateway makes of a key.
    token: String,
}

tokio::task_local! {
    static TOLD: Told;
}

/// The answer to a request, whose statements are told of it.
pub(super) async fn of<T>(context: &Context, asked: &Asked, answer: impl Future<Output = T>) -> T {
    let path = asked.path.strip_prefix("/storage/v1").unwrap_or(&asked.path);
    let query = if asked.query.is_empty() { String::new() } else { format!("?{}", asked.query) };
    let forwarded = asked.forwarded("/storage/v1/");
    let authorization = context.keys.authorization_of(asked);
    let headers: Vec<(&str, &str)> = asked
        .headers
        .iter()
        .filter(|(name, _)| name != "authorization")
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .chain(forwarded.iter().map(|(name, value)| (*name, value.as_str())))
        .chain(authorization.as_deref().map(|value| ("authorization", value)))
        .collect();
    let token = authorization.as_deref().and_then(|value| value.strip_prefix("Bearer ")).unwrap_or_default();
    let told = Told {
        operation: operation_of(asked, path),
        method: asked.method.clone(),
        path: format!("{path}{query}"),
        headers: super::json_object(headers),
        token: token.to_owned(),
    };
    TOLD.scope(told, answer).await
}

/// Storage's name of what a request asks for.
fn operation_of(asked: &Asked, path: &str) -> &'static str {
    let method = asked.method.as_str();
    let path = path.trim_end_matches('/');
    if let Some(rest) = path.strip_prefix("/s3") {
        return operation_of_s3(asked, method, rest.trim_start_matches('/'));
    }
    if let Some(rest) = path.strip_prefix("/upload/resumable") {
        let signed = rest == "/sign" || rest.starts_with("/sign/");
        return match (method, signed) {
            ("POST", false) => "storage.tus.upload.create",
            ("POST", true) => "storage.tus.upload.create_signed",
            ("PUT" | "PATCH", false) => "storage.tus.upload.part",
            ("PUT" | "PATCH", true) => "storage.tus.upload.part_signed",
            ("HEAD", false) => "storage.tus.upload.get",
            ("HEAD", true) => "storage.tus.upload.get_signed",
            ("DELETE", false) => "storage.tus.upload.delete",
            ("DELETE", true) => "storage.tus.upload.delete_signed",
            (_, false) => "storage.tus.options",
            (_, true) => "storage.tus.options_signed",
        };
    }
    if let Some(rest) = path.strip_prefix("/bucket") {
        return match (method, rest.rsplit_once('/').map(|(before, last)| (before.is_empty(), last))) {
            ("POST", None) => "storage.bucket.create",
            (_, None) => "storage.bucket.list",
            ("POST", Some((false, "empty"))) => "storage.bucket.empty",
            ("GET" | "HEAD", Some((false, "lifecycle"))) => "storage.bucket.get_lifecycle",
            ("PUT", Some((false, "lifecycle"))) => "storage.bucket.put_lifecycle",
            ("DELETE", Some((false, "lifecycle"))) => "storage.bucket.delete_lifecycle",
            ("PUT", Some(_)) => "storage.bucket.update",
            ("DELETE", Some(_)) => "storage.bucket.delete",
            _ => "storage.bucket.get",
        };
    }
    for (prefix, operation) in [
        ("/render/image/authenticated/", "storage.render.image_authenticated"),
        ("/render/image/public/", "storage.render.image_public"),
        ("/render/image/sign/", "storage.render.image_sign"),
    ] {
        if path.starts_with(prefix) {
            return operation;
        }
    }
    let Some(rest) = path.strip_prefix("/object/") else { return "" };
    let (first, after) = rest.split_once('/').unwrap_or((rest, ""));
    match (method, first) {
        ("POST", "copy") if after.is_empty() => "storage.object.copy",
        ("POST", "move") if after.is_empty() => "storage.object.move",
        ("POST", "list") => "storage.object.list",
        ("POST", "list-v2") => "storage.object.list_v2",
        ("POST", "upload") if after.starts_with("sign/") => "storage.object.sign_upload_url",
        ("PUT", "upload") if after.starts_with("sign/") => "storage.object.upload_signed",
        ("POST", "sign") if after.contains('/') => "storage.object.sign",
        ("POST", "sign") => "storage.object.sign_many",
        ("GET" | "HEAD", "sign") => "storage.object.get_signed",
        ("GET", "public") => "storage.object.get_public",
        ("HEAD", "public") => "storage.object.info_public",
        ("GET", "info") if after.starts_with("public/") => "storage.object.info_public",
        // (Two of Storage's older names, which it keeps.)
        ("GET", "info") => "object.get_authenticated_info",
        ("HEAD", _) => "object.head_authenticated_info",
        ("GET", _) => "storage.object.get_authenticated",
        ("POST", _) => "storage.object.upload",
        ("PUT", _) => "storage.object.upload_update",
        ("DELETE", _) if after.is_empty() => "storage.object.delete_many",
        ("DELETE", _) => "storage.object.delete",
        _ => "",
    }
}

fn operation_of_s3(asked: &Asked, method: &str, path: &str) -> &'static str {
    let has = |name: &str| {
        asked.query.split('&').any(|pair| pair.split('=').next().is_some_and(|found| found.eq_ignore_ascii_case(name)))
    };
    let (bucket, key) = path.split_once('/').unwrap_or((path, ""));
    match (method, bucket.is_empty(), key.is_empty()) {
        (_, true, _) => "storage.s3.bucket.list",
        ("GET", _, true) if has("uploads") => "storage.s3.upload.list_multipart",
        ("GET", _, true) if has("location") => "storage.s3.bucket.get_location",
        ("GET", _, true) if has("versioning") => "storage.s3.bucket.get_versioning",
        ("PUT", _, true) if has("versioning") => "storage.s3.bucket.put_versioning",
        ("GET", _, true) if has("lifecycle") => "storage.s3.bucket.get_lifecycle",
        ("PUT", _, true) if has("lifecycle") => "storage.s3.bucket.put_lifecycle",
        ("DELETE", _, true) if has("lifecycle") => "storage.s3.bucket.delete_lifecycle",
        ("GET", _, true) => "storage.s3.object.list",
        ("HEAD", _, true) => "storage.s3.bucket.head",
        ("PUT", _, true) => "storage.s3.bucket.create",
        ("DELETE", _, true) => "storage.s3.bucket.delete",
        ("POST", _, true) if has("delete") => "storage.s3.object.delete_many",
        ("POST", _, false) if has("uploads") => "storage.s3.upload.create_multipart",
        ("POST", _, false) if has("uploadId") => "storage.s3.upload.complete_multipart",
        ("PUT", _, false) if has("uploadId") && asked.header("x-amz-copy-source").is_some() => {
            "storage.s3.upload.part_copy"
        }
        ("PUT", _, false) if has("uploadId") => "storage.s3.upload.part",
        ("DELETE", _, false) if has("uploadId") => "storage.s3.upload.abort_multipart",
        ("GET", _, false) if has("uploadId") => "storage.s3.upload.list_parts",
        ("GET", _, false) if has("tagging") => "storage.s3.object.get_tagging",
        ("GET", _, false) if has("attributes") => "storage.s3.object.get_attributes",
        ("GET", _, false) => "storage.s3.object.get",
        ("HEAD", _, false) => "storage.s3.object.info",
        ("PUT", _, false) if asked.header("x-amz-copy-source").is_some() => "storage.s3.object.copy",
        ("DELETE", _, false) => "storage.s3.object.delete",
        // (A file which is sent whole, or by a form.)
        _ => "storage.s3.upload",
    }
}

/// Every setting of a request, the role first. (`OFFSET 1` : they are set, and not sent back.)
const SETTINGS: &str = "SELECT pg_catalog.set_config('role', $1, true), pg_catalog.set_config('request.jwt.claim.role', $1, true), \
     pg_catalog.set_config('request.jwt', $2, true), pg_catalog.set_config('request.jwt.claim.sub', $3, true), \
     pg_catalog.set_config('request.jwt.claims', $4, true), pg_catalog.set_config('request.headers', $5, true), \
     pg_catalog.set_config('request.method', $6, true), pg_catalog.set_config('request.path', $7, true), \
     pg_catalog.set_config('storage.operation', $8, true), pg_catalog.set_config('storage.allow_delete_query', 'true', true) OFFSET 1";

/// The first statement of a transaction which runs as a caller, and its values.
///
/// # Errors
///
/// A role no request may run as : the connection of the engine may become others than Storage's own may (`postgres`, whom no
/// policy stops), so it is asked for here.
pub(super) async fn settings(context: &Context, caller: &Caller) -> Result<(&'static str, Vec<Option<String>>)> {
    let role = if caller.role.is_empty() { "anon" } else { caller.role.as_str() };
    // (To PostgreSQL that is the user of the connection.)
    if role == "none" {
        return Err(StorageError::of_http(403, "Unauthorized", "Invalid role", "AccessDenied"));
    }
    match super::rest::taken(context, role).await {
        Taken::Allowed => {}
        Taken::Refused => {
            let said = format!("permission denied to set role \"{role}\"");
            return Err(StorageError::new(403, "Unauthorized", said, "AccessDenied"));
        }
        Taken::Unknown => return Err(StorageError::of_the_database("22023")),
    }
    let told = TOLD.try_with(Clone::clone).ok();
    let of = |field: fn(&Told) -> &str| told.as_ref().map_or("", field).to_owned();
    // (A request of S3 is signed, and carries no token of the project's own server.)
    let token = match of(|told| &told.token) {
        token if !token.is_empty() => token,
        _ if role == "service_role" => context.keys.service_role_key.clone(),
        _ => caller.user_token.clone().unwrap_or_default(),
    };
    let values = [
        role.to_owned(),
        token,
        caller.user_id().unwrap_or_default().to_owned(),
        caller.claims_text(),
        told.as_ref().map_or_else(|| "{}".to_owned(), |told| told.headers.clone()),
        of(|told| &told.method),
        of(|told| &told.path),
        of(|told| told.operation),
    ];
    Ok((SETTINGS, values.into_iter().map(Some).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nothing() -> Asked {
        Asked {
            method: String::new(),
            path: String::new(),
            query: String::new(),
            headers: Vec::new(),
            body: bytes::Bytes::new(),
            remote: std::net::Ipv4Addr::LOCALHOST.into(),
        }
    }

    #[test]
    fn a_request_has_the_name_storage_gives_it() {
        let copy = [("x-amz-copy-source".to_owned(), "b/a".to_owned())];
        for (method, path, named) in [
            ("GET", "/bucket", "storage.bucket.list"),
            ("POST", "/bucket/", "storage.bucket.create"),
            ("GET", "/bucket/b", "storage.bucket.get"),
            ("PUT", "/bucket/b", "storage.bucket.update"),
            ("DELETE", "/bucket/b", "storage.bucket.delete"),
            ("POST", "/bucket/b/empty", "storage.bucket.empty"),
            ("GET", "/bucket/b/lifecycle", "storage.bucket.get_lifecycle"),
            ("POST", "/object/b/a.txt", "storage.object.upload"),
            ("PUT", "/object/b/f/a.txt", "storage.object.upload_update"),
            ("GET", "/object/b/a.txt", "storage.object.get_authenticated"),
            ("GET", "/object/authenticated/b/a.txt", "storage.object.get_authenticated"),
            ("HEAD", "/object/b/a.txt", "object.head_authenticated_info"),
            ("GET", "/object/info/b/a.txt", "object.get_authenticated_info"),
            ("GET", "/object/info/public/b/a.txt", "storage.object.info_public"),
            ("GET", "/object/public/b/a.txt", "storage.object.get_public"),
            ("DELETE", "/object/b", "storage.object.delete_many"),
            ("DELETE", "/object/b/a.txt", "storage.object.delete"),
            ("POST", "/object/list/b", "storage.object.list"),
            ("POST", "/object/list-v2/b", "storage.object.list_v2"),
            ("POST", "/object/copy", "storage.object.copy"),
            ("POST", "/object/move", "storage.object.move"),
            ("POST", "/object/sign/b/a.txt", "storage.object.sign"),
            ("POST", "/object/sign/b", "storage.object.sign_many"),
            ("POST", "/object/upload/sign/b/a.txt", "storage.object.sign_upload_url"),
            ("PUT", "/object/upload/sign/b/a.txt", "storage.object.upload_signed"),
            ("POST", "/upload/resumable", "storage.tus.upload.create"),
            ("PATCH", "/upload/resumable/x", "storage.tus.upload.part"),
            ("POST", "/upload/resumable/sign", "storage.tus.upload.create_signed"),
            ("GET", "/render/image/authenticated/b/a.png", "storage.render.image_authenticated"),
            ("GET", "/s3/", "storage.s3.bucket.list"),
            ("GET", "/s3/b?list-type=2&prefix=a", "storage.s3.object.list"),
            ("GET", "/s3/b?versioning", "storage.s3.bucket.get_versioning"),
            ("PUT", "/s3/b/a.txt", "storage.s3.upload"),
            ("PUT", "/s3/b/a.txt?uploadId=x&partNumber=1", "storage.s3.upload.part"),
            ("POST", "/s3/b/a.txt?uploads=", "storage.s3.upload.create_multipart"),
            ("POST", "/s3/b?delete=", "storage.s3.object.delete_many"),
            ("HEAD", "/s3/b/f/a.txt", "storage.s3.object.info"),
            ("GET", "/status", ""),
        ] {
            let (path, query) = path.split_once('?').unwrap_or((path, ""));
            let asked = Asked { method: method.to_owned(), query: query.to_owned(), ..nothing() };
            assert_eq!(operation_of(&asked, path), named, "{method} {path}?{query}");
        }
        let asked = Asked { method: "PUT".to_owned(), headers: copy.to_vec(), ..nothing() };
        assert_eq!(operation_of(&asked, "/s3/b/c.txt"), "storage.s3.object.copy");
    }
}
