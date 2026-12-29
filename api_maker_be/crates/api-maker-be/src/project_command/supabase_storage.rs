//! `supabase storage ls | cp | mv | rm` and `supabase seed buckets` : the files of Storage by paths as `ss:///bucket/folder/file`, asked as
//! the service role, whether the engine runs or not.

use std::path::{Path, PathBuf};

use am_core::supabase::functions::settings::encoded;
use am_core::supabase::{Asked, Context, Reply, storage};
use serde_json::{Value, json};

use super::{Failure, Options, confirmed, context_of, err, out, runtime};

/// How many names a list gives at once.
const PAGE: usize = 100;

/// The Storage of a project.
struct Files {
    context: Context,
    rt: tokio::runtime::Runtime,
}

/// The bucket and the rest of a path : `/docs/a/b.txt` is `docs` and `a/b.txt`.
fn parts(path: &str) -> (&str, &str) {
    let path = path.trim_start_matches('/');
    path.split_once('/').unwrap_or((path, ""))
}

/// The path of `ss:///bucket/file` : `None` for a path of this machine.
fn of_storage(written: &str) -> Result<Option<String>, Failure> {
    let Some((scheme, rest)) = written.split_once("://").filter(|(scheme, _)| !scheme.contains('/')) else {
        // (`ss:/bucket` is a slip.)
        return if written.starts_with("ss:") { Err(no_url(written)) } else { Ok(None) };
    };
    match (scheme.eq_ignore_ascii_case("ss"), rest.starts_with('/')) {
        (true, true) => Ok(Some(rest.to_owned())),
        _ => Err(no_url(written)),
    }
}

fn no_url(written: &str) -> Failure {
    Failure::Usage(format!("{written} : a path of Storage is written ss:///bucket/folder/file"))
}

impl Files {
    fn of(options: &Options) -> Result<Self, Failure> {
        Ok(Self { context: context_of(&options.folder())?, rt: runtime()? })
    }

    /// Asks Storage as the service role : its answer, or its message.
    fn ask(&self, method: &str, path: &str, headers: &[(&str, &str)], body: Vec<u8>) -> Result<Reply, String> {
        let key = &self.context.keys.service_role_key;
        let mut all = vec![("authorization".to_owned(), format!("Bearer {key}")), ("apikey".to_owned(), key.clone())];
        all.extend(headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())));
        let asked = Asked {
            method: method.to_owned(),
            path: format!("/storage/v1{path}"),
            query: String::new(),
            headers: all,
            body: body.into(),
            remote: std::net::IpAddr::from([127, 0, 0, 1]),
        };
        let reply = self.rt.block_on(storage::handle(&self.context, &asked, chrono::Utc::now().timestamp()));
        if reply.status < 400 {
            return Ok(reply);
        }
        let said: Value = serde_json::from_slice(&reply.body).unwrap_or_default();
        Err(said["message"].as_str().map_or_else(|| format!("Storage answered {}", reply.status), str::to_owned))
    }

    fn ask_json(&self, method: &str, path: &str, body: &Value) -> Result<Value, String> {
        let body = if body.is_null() { Vec::new() } else { body.to_string().into_bytes() };
        let reply = self.ask(method, path, &[("content-type", "application/json")], body)?;
        serde_json::from_slice(&reply.body).map_err(|error| error.to_string())
    }

    /// What lies at a path, one step deep : files, and folders with a slash behind them. The buckets for `/`, or for a path with no
    /// slash after its bucket.
    fn names(&self, path: &str) -> Result<Vec<String>, String> {
        let (bucket, rest) = parts(path);
        if bucket.is_empty() || (rest.is_empty() && !path.ends_with('/')) {
            let buckets = self.ask_json("GET", "/bucket", &Value::Null)?;
            let names = buckets.as_array().into_iter().flatten().filter_map(|one| one["name"].as_str());
            return Ok(names.filter(|name| name.starts_with(bucket)).map(|name| format!("{name}/")).collect());
        }
        let (folder, search) = rest.rsplit_once('/').map_or(("", rest), |(folder, name)| (folder, name));
        let mut found = Vec::new();
        loop {
            let asked = json!({ "prefix": folder, "search": search, "limit": PAGE, "offset": found.len() });
            let listed = self.ask_json("POST", &format!("/object/list/{bucket}"), &asked)?;
            let listed = listed.as_array().cloned().unwrap_or_default();
            found.extend(listed.iter().map(|one| {
                let name = one["name"].as_str().unwrap_or_default();
                if one["id"].is_null() { format!("{name}/") } else { name.to_owned() }
            }));
            if listed.len() < PAGE {
                return Ok(found);
            }
        }
    }

    /// Every file at a path and below it, by its whole path ; a bucket with nothing in it as `bucket/`.
    fn all(&self, path: &str) -> Result<Vec<String>, String> {
        let base = &path[..path.rfind('/').map_or(0, |at| at + 1)];
        let mut found = Vec::new();
        let mut folders = Vec::new();
        let mut looks = |base: &str, names: Vec<String>, folders: &mut Vec<String>| {
            for name in names {
                let whole = format!("{base}{name}");
                if name.ends_with('/') { folders.push(whole) } else { found.push(whole) }
            }
        };
        looks(base, self.names(path)?, &mut folders);
        let mut empty = Vec::new();
        while let Some(folder) = folders.pop() {
            let names = self.names(&folder)?;
            if names.is_empty() && parts(&folder).1.is_empty() {
                empty.push(folder.trim_start_matches('/').to_owned());
            }
            looks(&folder, names, &mut folders);
        }
        found.extend(empty);
        Ok(found)
    }

    /// Sends a file of this machine into a bucket ; a bucket which is not there is made, as the settings say it.
    fn upload(&self, options: &Options, from: &Path, to: &str) -> Result<(), String> {
        let bytes = std::fs::read(from).map_err(|error| format!("{} : {error}", from.display()))?;
        let (bucket, key) = parts(to);
        let kind = options.get("content-type").map_or_else(|| storage::kind_of(key), str::to_owned);
        let keeps = options.get("cache-control").unwrap_or("max-age=3600");
        let path = format!("/object/{bucket}/{}", encoded(key));
        let send = || self.ask("POST", &path, &[("content-type", &kind), ("cache-control", keeps)], bytes.clone());
        let mut sent = send();
        if sent.as_ref().is_err_and(|said| said == "Bucket not found") && !key.is_empty() {
            let settings = self.context.project.buckets.iter().find(|one| one.name == bucket);
            let asked = json!({
                "id": bucket, "name": bucket, "public": settings.and_then(|one| one.public).unwrap_or(false),
                "file_size_limit": settings.and_then(|one| one.file_size_limit.clone()),
                "allowed_mime_types": settings.map(|one| one.allowed_mime_types.clone()).filter(|types| !types.is_empty()),
            });
            self.ask_json("POST", "/bucket", &asked)?;
            sent = send();
        }
        sent.map(|_| ()).map_err(|said| format!("{} => {to} : {said}", from.display()))
    }

    fn download(&self, from: &str, to: &Path) -> Result<(), String> {
        let (bucket, key) = parts(from);
        let got = self.ask("GET", &format!("/object/{bucket}/{}", encoded(key)), &[], Vec::new());
        let got = got.map_err(|said| format!("{from} : {said}"))?;
        std::fs::write(to, &got.body).map_err(|error| format!("{} : {error}", to.display()))
    }

    /// Deletes files of a bucket : the ones which were there.
    fn delete(&self, bucket: &str, keys: &[String]) -> Result<Vec<String>, String> {
        let gone = self.ask_json("DELETE", &format!("/object/{bucket}"), &json!({ "prefixes": keys }))?;
        Ok(gone.as_array().into_iter().flatten().filter_map(|one| one["name"].as_str()).map(str::to_owned).collect())
    }
}

/// `supabase storage ls [ss:///bucket/folder/] [-r]`.
pub(super) fn list(options: &Options, path: Option<&str>) -> Result<(), Failure> {
    let path = path.unwrap_or("ss:///");
    let path = of_storage(path)?.ok_or_else(|| no_url(path))?;
    let files = Files::of(options)?;
    let found = if options.flag("recursive") { files.all(&path)? } else { files.names(&path)? };
    for name in found {
        out(&format!("{name}\n"));
    }
    Ok(())
}

/// `supabase storage cp <from> <to> [-r] [--content-type=…] [--cache-control=…]` : into Storage, or out of it.
pub(super) fn copy(options: &Options, from: &str, to: &str) -> Result<(), Failure> {
    let recursive = options.flag("recursive");
    match (of_storage(from)?, of_storage(to)?) {
        (Some(from), None) => {
            let files = Files::of(options)?;
            let mut to = PathBuf::from(to);
            if !recursive {
                if to.is_dir() {
                    to.push(parts(&from).1.rsplit('/').next().unwrap_or_default());
                }
                return Ok(files.download(&from, &to)?);
            }
            if to.is_dir() {
                to.push(from.trim_end_matches('/').rsplit('/').next().unwrap_or_default());
            }
            let found = files.all(&from)?;
            if found.is_empty() {
                return Err(Failure::Check(format!("Object not found: {from}")));
            }
            for path in found {
                let below = path.strip_prefix(from.as_str()).unwrap_or_default().trim_start_matches('/');
                // (A name with `..` in it would leave the folder.)
                if below.split('/').any(|part| part == "..") {
                    return Err(Failure::Check(format!("{path} : no file of this machine can have this name")));
                }
                let to = if below.is_empty() { to.clone() } else { to.join(below) };
                err(&format!("Downloading: {path} => {}\n", to.display()));
                let folder = if path.ends_with('/') { Some(to.as_path()) } else { to.parent() };
                if let Some(folder) = folder {
                    std::fs::create_dir_all(folder).map_err(|error| format!("{} : {error}", folder.display()))?;
                }
                if !path.ends_with('/') {
                    files.download(&path, &to)?;
                }
            }
            Ok(())
        }
        (None, Some(to)) => {
            let files = Files::of(options)?;
            if !recursive {
                return Ok(files.upload(options, Path::new(from), &to)?);
            }
            upload_all(options, &files, Path::new(from), &to)
        }
        (Some(_), Some(_)) => Err(Failure::Usage("Copying between buckets is not supported".to_owned())),
        (None, None) => Err(Failure::Usage(
            "One of the two is a path of Storage (ss:///bucket/…) : `cp -r` copies between folders of this machine"
                .to_owned(),
        )),
    }
}

/// Uploads a file or a folder with everything below it. A folder goes below the path when there is one of that name already, as `cp`
/// does it.
fn upload_all(options: &Options, files: &Files, from: &Path, to: &str) -> Result<(), Failure> {
    let bare = to.trim_end_matches('/');
    let last = bare.rsplit('/').next().unwrap_or_default().to_owned();
    let there = files.names(bare)?;
    let (is_file, is_folder) = (there.contains(&last), there.contains(&format!("{last}/")));
    let name = am_core::files::canonical(from).ok();
    let name = name.as_deref().and_then(Path::file_name).map(|name| name.to_string_lossy().into_owned());
    let name = name.ok_or_else(|| format!("{} : no such file or folder", from.display()))?;
    let joined = |parts: &[&str]| {
        format!(
            "/{}",
            parts
                .iter()
                .map(|part| part.trim_matches('/'))
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join("/")
        )
    };
    if from.is_file() {
        let below = to.ends_with('/') || (is_folder && !is_file);
        let to = if below { joined(&[to, &name]) } else { to.to_owned() };
        err(&format!("Uploading: {} => {to}\n", from.display()));
        return Ok(files.upload(options, from, &to)?);
    }
    let base =
        if (is_folder || bare.is_empty()) && !from.ends_with(".") { joined(&[to, &name]) } else { to.to_owned() };
    let mut folders = vec![from.to_path_buf()];
    let mut found = Vec::new();
    while let Some(folder) = folders.pop() {
        let entries = std::fs::read_dir(&folder).map_err(|error| format!("{} : {error}", folder.display()))?;
        for entry in entries.filter_map(Result::ok) {
            let kind = entry.file_type().map_err(|error| error.to_string())?;
            if kind.is_dir() {
                folders.push(entry.path());
            } else if kind.is_file() {
                found.push(entry.path());
            }
        }
    }
    found.sort();
    for path in found {
        let below = path.strip_prefix(from).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        let to = joined(&[&base, &below]);
        err(&format!("Uploading: {} => {to}\n", path.display()));
        files.upload(options, &path, &to)?;
    }
    Ok(())
}

/// `supabase storage mv <from> <to> [-r]` : within a bucket.
pub(super) fn move_to(options: &Options, from: &str, to: &str) -> Result<(), Failure> {
    let from = of_storage(from)?.ok_or_else(|| no_url(from))?;
    let to = of_storage(to)?.ok_or_else(|| no_url(to))?;
    let ((bucket, old), (other, new)) = (parts(&from), parts(&to));
    if old.is_empty() && new.is_empty() {
        return Err(Failure::Usage("You must specify an object path".to_owned()));
    }
    if bucket != other {
        return Err(Failure::Usage("Moving between buckets is unsupported".to_owned()));
    }
    let files = Files::of(options)?;
    let moves = |old: &str, new: &str| {
        err(&format!("Moving object: /{bucket}/{old} => /{bucket}/{new}\n"));
        let asked = json!({ "bucketId": bucket, "sourceKey": old, "destinationKey": new });
        files.ask_json("POST", "/object/move", &asked)
    };
    match moves(old, new) {
        Ok(_) => err("Successfully moved\n"),
        Err(said) if options.flag("recursive") && said == "Object not found" => {
            let below = format!("{}/", from.trim_end_matches('/'));
            let found = files.all(&below)?;
            if found.is_empty() {
                return Err(Failure::Check(format!("Object not found: {from}")));
            }
            for path in found {
                let name = path.strip_prefix(&below).unwrap_or_default();
                let to = format!("{}/{name}", new.trim_end_matches('/'));
                moves(parts(&path).1, to.trim_start_matches('/'))?;
            }
        }
        Err(said) => return Err(Failure::Check(said)),
    }
    Ok(())
}

/// `supabase storage rm <file> … [-r] [--yes]`.
pub(super) fn remove(options: &Options, paths: &[&str]) -> Result<(), Failure> {
    let recursive = options.flag("recursive");
    let mut buckets: Vec<(String, Vec<String>)> = Vec::new();
    for written in paths {
        let path = of_storage(written)?.ok_or_else(|| no_url(written))?;
        let (bucket, key) = parts(&path);
        if bucket.is_empty() {
            return Err(Failure::Usage("You must specify a bucket to delete.".to_owned()));
        }
        if (key.is_empty() || key.ends_with('/')) && !recursive {
            return Err(Failure::Usage("You must specify -r flag to delete directories.".to_owned()));
        }
        match buckets.iter_mut().find(|(name, _)| name == bucket) {
            Some((_, keys)) => keys.push(key.to_owned()),
            None => buckets.push((bucket.to_owned(), vec![key.to_owned()])),
        }
    }
    if buckets.is_empty() {
        return Err(Failure::Usage("Name the files to delete : ss:///bucket/file".to_owned()));
    }
    let files = Files::of(options)?;
    for (bucket, keys) in buckets {
        if !confirmed(options, &format!("Confirm deleting files in bucket {bucket}?"), false) {
            err(&format!("Nothing was deleted in {bucket} (--yes deletes without asking).\n"));
            continue;
        }
        let whole: Vec<String> = keys.iter().filter(|key| !key.is_empty()).cloned().collect();
        let gone = if whole.is_empty() { Vec::new() } else { files.delete(&bucket, &whole)? };
        for key in keys.iter().filter(|key| !gone.contains(key)) {
            if !recursive {
                err(&format!("Object not found: {key}\n"));
                continue;
            }
            let below = if key.is_empty() { String::new() } else { format!("{}/", key.trim_end_matches('/')) };
            let found: Vec<String> = files.all(&format!("/{bucket}/{below}"))?;
            let found: Vec<String> =
                found.iter().map(|path| parts(path).1.to_owned()).filter(|key| !key.is_empty()).collect();
            if found.is_empty() && !key.is_empty() {
                return Err(Failure::Check(format!("Object not found: {bucket}/{below}")));
            }
            for some in found.chunks(PAGE) {
                err(&format!("Deleting objects: {some:?}\n"));
                files.delete(&bucket, some)?;
            }
            // The path was the bucket itself.
            if key.is_empty() {
                files.ask_json("DELETE", &format!("/bucket/{bucket}"), &Value::Null)?;
                err(&format!("Successfully deleted bucket: {bucket}\n"));
            }
        }
    }
    Ok(())
}

/// `supabase seed buckets` : the buckets of `[storage.buckets]`, with their files.
pub(super) fn seed_buckets(options: &Options) -> Result<(), Failure> {
    let context = context_of(&options.folder())?;
    for line in runtime()?.block_on(storage::seed_buckets(&context))? {
        out(&format!("{line}\n"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_of_storage_is_told_from_one_of_this_machine() {
        let read = |written: &str| of_storage(written).map_err(Failure::said);
        assert_eq!(read("ss:///files/a/b.txt"), Ok(Some("/files/a/b.txt".to_owned())));
        assert_eq!(read("SS:///files"), Ok(Some("/files".to_owned())));
        for here in ["a.txt", "./docs/a.txt", "/tmp/x", "a/b://c"] {
            assert_eq!(read(here), Ok(None), "{here}");
        }
        for slip in ["ss://files/a.txt", "ss:/files", "s3://files/a.txt", "https://x.supabase.co/a"] {
            assert!(read(slip).is_err(), "{slip}");
        }
        assert_eq!(
            (parts("/files/a/b.txt"), parts("/files"), parts("/files/")),
            (("files", "a/b.txt"), ("files", ""), ("files", ""))
        );
        assert_eq!(encoded("a b/ü#?.txt"), "a%20b/%C3%BC%23%3F.txt");
    }
}
