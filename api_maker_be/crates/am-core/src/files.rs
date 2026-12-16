//! Files as the answer of an API (`SandboxUtils.downloadFilesFromSandbox`).
//!
//! Code of an account answers with a file by naming it in what it returns : `__am__downloadFilePath` for one
//! file which goes out as it is, `__am__downloadFileOrFolderPaths` for files and folders which go out as one zip
//! file. The names are places in the folder of the uploads, the one folder the code and the backend share : a
//! sandbox has it as `uploads` in the folder its code works in. What went out is removed, and so is what the
//! code names in `__am__cleanupFileOrFolderPaths`.
//!
//! Nothing outside the folder of the uploads is read or removed : a name which leads out of it (`..`, a link)
//! is refused, and the folder itself is never removed. The Node.js backend follows such names.

use std::io::{self, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use am_value::js::value::{is_truthy, to_text, type_of};
use bson::Bson;
use bytes::{Bytes, BytesMut};
use futures_util::Stream;
use tokio::io::AsyncReadExt as _;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::error::{Outcome, Thrown};

/// The folder of the files the APIs take and give, in the folder the backend runs in.
pub const FOLDER: &str = "uploads";
/// What code returns to answer with one file : its place in the folder of the uploads.
const FILE: &str = "__am__downloadFilePath";
/// What code returns to answer with a zip file : the files and the folders which go in it.
const PATHS: &str = "__am__downloadFileOrFolderPaths";
/// The name the one who receives the file saves it under.
const NAME: &str = "__am__downloadFolderFileName";
/// What is removed once the file went out, besides what went out.
const CLEANUP: &str = "__am__cleanupFileOrFolderPaths";
/// A file goes out in pieces of this many bytes.
const PIECE: usize = 64 * 1024;
/// The rights of a file in a zip file which was named by itself (`archiver` : `0644`).
const PLAIN_FILE: u32 = 0o644;
/// What went out is removed this long after it went out, as the Node.js backend waits. A sandbox sees the
/// folder through a mount which remembers its files for a moment : code which writes a file again right after
/// it was removed fails there, and a caller who asks twice in a row does just that.
const LINGER: Duration = if cfg!(test) { Duration::from_millis(20) } else { Duration::from_secs(1) };

/// The folder of the uploads of a backend which runs in `app_root`, as a whole path : a folder named from where the
/// backend was started (`--appRoot=.`) is a folder Docker can not bind into a sandbox, and the path of a file a form
/// sent leads nowhere for a runner which works in another folder.
#[must_use]
pub fn folder_of(app_root: &Path) -> PathBuf {
    let folder = app_root.join(FOLDER);
    std::path::absolute(&folder).unwrap_or(folder)
}

/// Whether a field of a body holds files a form sent (`EFilesVariables` : `files`, `files1` … `files50`).
fn holds_files(field: &str) -> bool {
    field.strip_prefix("files").is_some_and(|rest| rest.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Moves the files a form sent with a request (`req.body.files`, `files1` … : `{ fieldname, originalname, destination,
/// filename, path, size, … }`, as multer lists them) to where code finds them : `moved` gives the new place of a path,
/// and `None` for a path which stays. The `destination` and the `path` of each file move ; nothing else of the request
/// does. Gives whether anything moved.
///
/// A file is written to the folder of the uploads of this machine before its code runs. A runner of this machine
/// finds it there ; a sandbox which sees that folder elsewhere (a container : `/opt/am/work/uploads`) is told where it
/// sees it ([`am_sandbox::Sandboxes::seen_at`]), and what it leaves in the request comes back as the path of this
/// machine ([`am_sandbox::Sandboxes::of_this_machine`]).
pub fn move_uploaded(req: &mut bson::Document, moved: impl Fn(&str) -> Option<String>) -> bool {
    let Some(Bson::Document(body)) = req.get_mut("body") else { return false };
    let mut any = false;
    for (field, list) in body.iter_mut() {
        if !holds_files(field) {
            continue;
        }
        let files: Vec<&mut bson::Document> = match list {
            Bson::Array(list) => list.iter_mut().filter_map(Bson::as_document_mut).collect(),
            Bson::Document(one) => vec![one],
            _ => continue,
        };
        for file in files {
            for key in ["destination", "path"] {
                let place = match file.get(key) {
                    Some(Bson::String(place)) => moved(place),
                    _ => None,
                };
                if let Some(place) = place {
                    file.insert(key, place);
                    any = true;
                }
            }
        }
    }
    any
}

/// Whether a request carries files a form sent (`req.body.files`, `files1` …, as [`move_uploaded`] finds them) : they
/// are in the folder of the uploads of this machine.
#[must_use]
pub fn carries_uploads(req: &bson::Document) -> bool {
    let Ok(body) = req.get_document("body") else { return false };
    body.iter().any(|(field, list)| {
        holds_files(field)
            && match list {
                Bson::Array(list) => list.iter().any(|file| matches!(file, Bson::Document(_))),
                Bson::Document(_) => true,
                _ => false,
            }
    })
}

/// What code asks for when it answers with files (`IDownloadResponse`).
#[derive(Debug, Clone, PartialEq)]
pub struct Wanted {
    what: What,
    /// The name to save the file under, when the code names one.
    name: Option<String>,
    /// What else is removed afterwards, as the code names it.
    cleanup: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
enum What {
    /// One file, as it is.
    File(String),
    /// Files and folders, as one zip file.
    Zip(Vec<Entry>),
}

/// A file or a folder which goes in a zip file.
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    /// Where it is, in the folder of the uploads.
    source: String,
    /// The name it has in the zip file.
    destination: String,
}

impl Entry {
    fn of(value: &Bson) -> Outcome<Self> {
        match value {
            Bson::String(path) => Ok(Self { source: path.clone(), destination: path.clone() }),
            Bson::Null => Err(Thrown::exception("Cannot read properties of null (reading 'fsSource')")),
            Bson::Document(named) => {
                let source = match named.get("fsSource") {
                    Some(Bson::String(source)) => source.clone(),
                    other => return Err(no_path(other.unwrap_or(&Bson::Undefined))),
                };
                // Without a name of its own in the zip file it goes by the name it has in the folder.
                let destination = match named.get("archiveDestination") {
                    Some(Bson::String(destination)) if !destination.is_empty() => destination.clone(),
                    _ => source.clone(),
                };
                Ok(Self { source, destination })
            }
            _ => Err(no_path(&Bson::Undefined)),
        }
    }
}

impl Wanted {
    /// What the code returned, when it asks for files : `None` for every other answer.
    ///
    /// # Errors
    ///
    /// A place which is no text : the error Node.js has for it.
    pub fn of(output: &Bson) -> Outcome<Option<Self>> {
        let Bson::Document(object) = output else { return Ok(None) };
        let asked = |name: &str| object.get(name).filter(|value| is_truthy(value));
        let what = if let Some(paths) = asked(PATHS) {
            let list = match paths {
                Bson::Array(list) => list.as_slice(),
                one => std::slice::from_ref(one),
            };
            What::Zip(list.iter().map(Entry::of).collect::<Outcome<Vec<Entry>>>()?)
        } else if let Some(path) = asked(FILE) {
            match path {
                Bson::String(path) => What::File(path.clone()),
                other => return Err(no_path(other)),
            }
        } else {
            return Ok(None);
        };
        let cleanup = match object.get(CLEANUP) {
            Some(Bson::String(one)) if !one.is_empty() => vec![one.clone()],
            Some(Bson::Array(list)) => list.iter().filter_map(Bson::as_str).map(str::to_owned).collect(),
            _ => Vec::new(),
        };
        Ok(Some(Self { what, name: asked(NAME).map(to_text), cleanup }))
    }
}

/// The error of Node.js for a place which is no text (`path.join`).
fn no_path(given: &Bson) -> Thrown {
    let received = match given {
        Bson::Null => "null".to_owned(),
        Bson::Undefined => "undefined".to_owned(),
        Bson::Document(_) => "an instance of Object".to_owned(),
        Bson::Array(_) => "an instance of Array".to_owned(),
        Bson::DateTime(_) => "an instance of Date".to_owned(),
        other => format!("type {} ({})", type_of(other), to_text(other)),
    };
    Thrown::exception(format!("The \"path\" argument must be of type string. Received {received}"))
}

fn outside(named: &str) -> Thrown {
    Thrown::exception(format!("'{named}' is not in the folder of the uploads."))
}

fn failed(error: impl std::fmt::Display) -> Thrown {
    Thrown::exception(error.to_string())
}

/// Where a place the code names is below the folder of the uploads (`path.join(uploads, named)`), as the path
/// from that folder. `None` for a place which is not in the folder.
fn below(named: &str) -> Option<PathBuf> {
    let mut parts: Vec<&str> = Vec::new();
    for part in named.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.iter().collect())
}

/// A place the code names without the folder of the uploads it starts with
/// (`getFileOrFolderNameWithoutUploadsDirectory`).
fn without_folder(named: &str) -> &str {
    named.strip_prefix(FOLDER).or_else(|| named.strip_prefix("/uploads")).unwrap_or(named)
}

/// A place in the folder of the uploads as a call of another server names it (`callExternalApi`), as the path from
/// that folder : `reports/a.pdf`, the same with `uploads/` in front (how the code of a sandbox reads the file), or
/// the whole path of a file of the folder (the `path` of a file a form sent) : as this machine has it, or as a sandbox
/// sees it (`/opt/am/work/uploads/…`, and `/usr/src/app/uploads/…` where the Node.js backend had it). The code of a
/// sandbox whose calls this server answers names its files so. `None` for a place which is not in the folder, and for
/// the folder itself.
#[must_use]
pub(crate) fn named_below(uploads: &Path, named: &str) -> Option<PathBuf> {
    let named = named.replace('\\', "/");
    let whole = uploads.to_string_lossy().replace('\\', "/");
    let inside = [
        format!("{}/", whole.trim_end_matches('/')),
        format!("{}/{FOLDER}/", am_sandbox::agent::WORK),
        format!("/usr/src/app/{FOLDER}/"),
        format!("{FOLDER}/"),
        format!("/{FOLDER}/"),
    ]
    .iter()
    .find_map(|start| named.strip_prefix(start.as_str()).map(str::to_owned));
    let named = inside.unwrap_or(named);
    // A path which starts at the root of the machine is no place of the folder.
    if named.starts_with('/') {
        return None;
    }
    below(&named).filter(|path| !path.as_os_str().is_empty())
}

/// A place a call names is the call's own mistake when it is not in the folder : a bad request, where a place code
/// returns for its answer is an error of that code ([`outside`]).
fn not_inside(named: &str) -> Thrown {
    Thrown::bad_request(format!("'{named}' is not in the folder of the uploads."))
}

/// The file a call of another server sends, by the place it names in the folder of the uploads : where it is, with
/// no link on the way which leads out of the folder.
///
/// # Errors
///
/// A place which is not in the folder, a file which is not there, a folder.
pub(crate) async fn to_read(uploads: &Path, named: &str) -> Outcome<PathBuf> {
    let relative = named_below(uploads, named).ok_or_else(|| not_inside(named))?;
    let missing = || Thrown::bad_request(format!("The file '{named}' is not in the folder of the uploads."));
    let root = tokio::fs::canonicalize(uploads).await.map_err(|_| missing())?;
    let real = tokio::fs::canonicalize(root.join(relative)).await.map_err(|_| missing())?;
    if !real.starts_with(&root) {
        return Err(not_inside(named));
    }
    if !tokio::fs::metadata(&real).await.map_err(failed)?.is_file() {
        return Err(Thrown::bad_request(format!("'{named}' is no file.")));
    }
    Ok(real)
}

/// Where a call of another server writes the file it downloads, by the place it names in the folder of the uploads :
/// the folders on the way are made, and no link on the way leads out of the folder. Gives the folder of the uploads
/// without links in its path, and the place as the path from it.
///
/// # Errors
///
/// A place which is not in the folder, and folders which can not be made.
pub(crate) async fn to_write(uploads: &Path, named: &str) -> Outcome<(PathBuf, PathBuf)> {
    let relative = named_below(uploads, named).ok_or_else(|| not_inside(named))?;
    tokio::fs::create_dir_all(uploads).await.map_err(failed)?;
    let root = tokio::fs::canonicalize(uploads).await.map_err(failed)?;
    if let Some(folder) = relative.parent().filter(|folder| !folder.as_os_str().is_empty()) {
        tokio::fs::create_dir_all(root.join(folder)).await.map_err(failed)?;
        let real = tokio::fs::canonicalize(root.join(folder)).await.map_err(failed)?;
        if !real.starts_with(&root) {
            return Err(not_inside(named));
        }
    }
    // A link under the name of the file itself would be written through.
    if let Ok(found) = tokio::fs::symlink_metadata(root.join(&relative)).await
        && !found.is_file()
    {
        return Err(Thrown::bad_request(format!("'{named}' is no file.")));
    }
    Ok((root, relative))
}

/// A file which goes out as the answer of a request. What it leaves behind is removed once it went out, or
/// once nobody waits for it any more.
#[derive(Debug)]
pub struct Sending {
    name: Vec<u8>,
    file: tokio::fs::File,
    after: After,
    /// What the file is (`Content-Type`), when that is known : bytes of no known kind else.
    kind: Option<Vec<u8>>,
}

impl Sending {
    /// A file of this machine sent as it is, under a name. `made` : the file was made for the answer, in the folder
    /// (`root`, without links in its path) : it is removed once it went out.
    ///
    /// # Errors
    ///
    /// A name no header can carry.
    pub fn of_file(name: &str, file: tokio::fs::File, made: Option<(PathBuf, PathBuf)>) -> Outcome<Self> {
        let name = header_name(name)?;
        let after = match made {
            Some((root, path)) => After { root, paths: vec![path] },
            None => After { root: PathBuf::new(), paths: Vec::new() },
        };
        Ok(Self { name, file, after, kind: None })
    }

    /// A file a call of another server downloaded for the caller of the request itself (`callExternalApi` with
    /// `download`, asked over HTTP) : the file goes out under the name and as the kind the other server gave it,
    /// and is removed once it went out. `place` is where it is in the folder of the uploads. A letter of the name
    /// no header can carry goes out as `_`.
    ///
    /// # Errors
    ///
    /// A place which is not in the folder of the uploads, and a file which is not there.
    pub(crate) async fn of_download(uploads: &Path, place: &str, name: &str, kind: &str) -> Outcome<Self> {
        let found = to_read(uploads, place).await?;
        let root = tokio::fs::canonicalize(uploads).await.map_err(failed)?;
        let carried: String =
            name.chars()
                .map(|letter| {
                    if header_bytes(letter.encode_utf8(&mut [0; 4])).is_some() && letter != '"' { letter } else { '_' }
                })
                .collect();
        let name = header_name(if carried.is_empty() { "download" } else { &carried })?;
        let file = tokio::fs::File::open(&found).await.map_err(failed)?;
        let kind = header_bytes(kind.trim()).filter(|kind| !kind.is_empty());
        Ok(Self { name, file, after: After { root, paths: vec![found] }, kind })
    }

    /// The headers of the answer : the name to save the file under, and that the body is the bytes of the
    /// file. The values are bytes, a letter of the name each, as Node.js writes headers.
    #[must_use]
    pub fn headers(&self) -> Vec<(&'static str, Vec<u8>)> {
        let mut disposition = b"attachment; filename=\"".to_vec();
        disposition.extend_from_slice(&self.name);
        disposition.push(b'"');
        vec![
            ("content-filename", self.name.clone()),
            ("content-disposition", disposition),
            ("content-type", self.kind.clone().unwrap_or_else(|| b"application/octet-stream".to_vec())),
        ]
    }

    /// The bytes of the file, piece by piece.
    pub fn into_pieces(self) -> impl Stream<Item = io::Result<Bytes>> + Send + 'static {
        let Self { file, after, .. } = self;
        futures_util::stream::unfold(Some((file, after)), |state| async move {
            let (mut file, after) = state?;
            let mut piece = BytesMut::with_capacity(PIECE);
            match file.read_buf(&mut piece).await {
                Ok(0) => None,
                Ok(_) => Some((Ok(piece.freeze()), Some((file, after)))),
                Err(error) => Some((Err(error), None)),
            }
        })
    }
}

/// The name of a file as the value of a header : a byte per letter. `None` for a name a header can not carry
/// (`checkInvalidHeaderChar`).
fn header_bytes(name: &str) -> Option<Vec<u8>> {
    name.chars()
        .map(|letter| {
            u8::try_from(u32::from(letter)).ok().filter(|byte| *byte == b'\t' || (*byte >= 0x20 && *byte != 0x7f))
        })
        .collect()
}

/// What is removed once a file went out : places in the folder of the uploads.
#[derive(Debug)]
struct After {
    /// The folder of the uploads, without links in its path.
    root: PathBuf,
    paths: Vec<PathBuf>,
}

impl Drop for After {
    fn drop(&mut self) {
        let root = std::mem::take(&mut self.root);
        let paths = std::mem::take(&mut self.paths);
        if paths.is_empty() {
            return;
        }
        let remove_all = move || {
            for path in &paths {
                remove(&root, path);
            }
        };
        // Removing waits for the disk : not on a thread which answers requests, when there is another.
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => drop(runtime.spawn(async move {
                tokio::time::sleep(LINGER).await;
                if let Err(error) = tokio::task::spawn_blocking(remove_all).await {
                    tracing::debug!(%error, "what an API answered with was not removed");
                }
            })),
            Err(_) => remove_all(),
        }
    }
}

/// Removes a file or a folder of the folder of the uploads, when it is there. Never the folder of the uploads
/// itself, and nothing a link leads to outside of it.
fn remove(root: &Path, path: &Path) {
    if path == root {
        return;
    }
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else { return };
    let Ok(parent) = std::fs::canonicalize(parent) else { return };
    if !parent.starts_with(root) {
        return;
    }
    let path = parent.join(name);
    let removed = match std::fs::symlink_metadata(&path) {
        Ok(found) if found.is_dir() => std::fs::remove_dir_all(&path),
        Ok(_) => std::fs::remove_file(&path),
        Err(_) => return,
    };
    if let Err(error) = removed {
        tracing::debug!(path = %path.display(), %error, "what an API answered with could not be removed");
    }
}

/// Opens what the code asked for : the file itself, or the zip file made of the files and the folders it
/// names. `None` when the one file it names is not there : the answer is then what the code returned.
///
/// # Errors
///
/// A place which is not in the folder of the uploads, a folder where a file is asked for, a name no header can
/// carry, and what reading and writing files can fail with.
pub async fn open(uploads: &Path, wanted: Wanted) -> Outcome<Option<Sending>> {
    let Wanted { what, name, cleanup } = wanted;
    match what {
        What::File(named) => {
            let relative = below(&named).ok_or_else(|| outside(&named))?;
            let Ok(root) = tokio::fs::canonicalize(uploads).await else { return Ok(None) };
            let path = root.join(relative);
            let Ok(real) = tokio::fs::canonicalize(&path).await else { return Ok(None) };
            if !real.starts_with(&root) {
                return Err(outside(&named));
            }
            if tokio::fs::metadata(&real).await.map_err(failed)?.is_dir() {
                return Err(Thrown::exception("EISDIR: illegal operation on a directory, read"));
            }
            let name = name.unwrap_or_else(|| path.file_name().unwrap_or_default().to_string_lossy().into_owned());
            let name = header_name(&name)?;
            let file = tokio::fs::File::open(&real).await.map_err(failed)?;
            let mut paths = vec![path];
            paths.extend(cleanup.iter().filter_map(|named| below(without_folder(named))).map(|path| root.join(path)));
            Ok(Some(Sending { name, file, after: After { root, paths }, kind: None }))
        }
        What::Zip(entries) => {
            let name = name.unwrap_or_else(|| {
                let now = am_value::js::date::iso_string(crate::instance::now_millis()).unwrap_or_default();
                format!("downloads-{now}.zip")
            });
            let name = header_name(&name)?;
            tokio::fs::create_dir_all(uploads).await.map_err(failed)?;
            let root = tokio::fs::canonicalize(uploads).await.map_err(failed)?;
            let target = root.join(format!("{}.zip", uuid::Uuid::new_v4()));
            // What is removed afterwards : the zip file, what the code names, and what went in the zip file.
            let mut paths = vec![target.clone()];
            let sources = entries.iter().map(|entry| entry.source.as_str());
            let named = cleanup.iter().map(String::as_str).chain(sources);
            paths.extend(named.filter_map(|named| below(without_folder(named))).map(|path| root.join(path)));

            let making = {
                let (root, target) = (root.clone(), target.clone());
                tokio::task::spawn_blocking(move || zip_into(&root, &target, &entries))
            };
            let made = match making.await {
                Ok(made) => made,
                Err(error) => Err(failed(error)),
            };
            let file = match made {
                Ok(()) => tokio::fs::File::open(&target).await.map_err(failed),
                Err(thrown) => Err(thrown),
            };
            match file {
                Ok(file) => Ok(Some(Sending { name, file, after: After { root, paths }, kind: None })),
                Err(thrown) => {
                    // Nothing goes out : what the code made stays, the zip file which was begun does not.
                    let _ = tokio::fs::remove_file(&target).await;
                    Err(thrown)
                }
            }
        }
    }
}

fn header_name(name: &str) -> Outcome<Vec<u8>> {
    header_bytes(name).ok_or_else(|| Thrown::exception("Invalid character in header content [\"content-filename\"]"))
}

/// Writes the zip file `target` of what `entries` name in the folder `root`. What is not there is left out.
fn zip_into(root: &Path, target: &Path, entries: &[Entry]) -> Outcome<()> {
    let file = std::fs::File::create(target).map_err(failed)?;
    let mut archive = ZipWriter::new(io::BufWriter::new(file));
    for entry in entries {
        let relative = below(&entry.source).ok_or_else(|| outside(&entry.source))?;
        let Ok(real) = std::fs::canonicalize(root.join(relative)) else { continue };
        if !real.starts_with(root) {
            return Err(outside(&entry.source));
        }
        let Ok(found) = std::fs::metadata(&real) else { continue };
        if found.is_dir() {
            add_folder(&mut archive, &real, &entry.destination, target)?;
        } else if found.is_file() {
            // A file which is named by itself has the time it goes in the zip file, as a file anyone reads.
            let options = options_of(SystemTime::now(), PLAIN_FILE, found.len());
            add_file(&mut archive, &real, &entry.destination, options)?;
        }
    }
    archive.finish().map_err(failed)?.flush().map_err(failed)
}

/// Adds what is in a folder under `prefix` : the files, the folders with what is in them, and the links as the
/// links they are. The zip file which is being written is no part of it.
fn add_folder<W: Write + Seek>(archive: &mut ZipWriter<W>, folder: &Path, prefix: &str, skip: &Path) -> Outcome<()> {
    let mut children: Vec<std::fs::DirEntry> =
        std::fs::read_dir(folder).map_err(failed)?.collect::<io::Result<_>>().map_err(failed)?;
    children.sort_by_key(std::fs::DirEntry::file_name);
    for child in children {
        let path = child.path();
        if path == skip {
            continue;
        }
        let Ok(found) = std::fs::symlink_metadata(&path) else { continue };
        let name = format!("{prefix}/{}", child.file_name().to_string_lossy());
        let modified = found.modified().unwrap_or_else(|_| SystemTime::now());
        let options = options_of(modified, rights_of(&found), found.len());
        if found.is_dir() {
            let options = options.compression_method(CompressionMethod::Stored);
            archive.add_directory(entry_name(&name)?, options).map_err(failed)?;
            add_folder(archive, &path, &name, skip)?;
        } else if found.is_file() {
            add_file(archive, &path, &name, options)?;
        } else if found.file_type().is_symlink() {
            let to = std::fs::read_link(&path).map_err(failed)?;
            archive.add_symlink(entry_name(&name)?, to.to_string_lossy(), options).map_err(failed)?;
        }
    }
    Ok(())
}

fn add_file<W: Write + Seek>(
    archive: &mut ZipWriter<W>,
    path: &Path,
    name: &str,
    options: SimpleFileOptions,
) -> Outcome<()> {
    let mut file = std::fs::File::open(path).map_err(failed)?;
    archive.start_file(entry_name(name)?, options).map_err(failed)?;
    io::copy(&mut file, archive).map_err(failed)?;
    Ok(())
}

/// How an entry is written : compressed as far as it goes (`zlib: { level: 9 }`), with its time and its rights.
fn options_of(modified: SystemTime, rights: u32, length: u64) -> SimpleFileOptions {
    SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(9))
        .last_modified_time(stamp_of(modified))
        .unix_permissions(rights)
        .large_file(length >= u64::from(u32::MAX))
}

/// A moment as a zip file has it, in UTC (`dateToDos`). What a zip file has no way to say is its first moment.
fn stamp_of(moment: SystemTime) -> zip::DateTime {
    use chrono::{Datelike as _, Timelike as _};

    let moment: chrono::DateTime<chrono::Utc> = moment.into();
    let small = |part: u32| u8::try_from(part).unwrap_or_default();
    u16::try_from(moment.year())
        .ok()
        .and_then(|year| {
            let (month, day) = (small(moment.month()), small(moment.day()));
            let (hour, minute, second) = (small(moment.hour()), small(moment.minute()), small(moment.second()));
            zip::DateTime::from_date_and_time(year, month, day, hour, minute, second).ok()
        })
        .unwrap_or_default()
}

#[cfg(unix)]
fn rights_of(found: &std::fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt as _;

    found.permissions().mode() & 0o7777
}

#[cfg(not(unix))]
fn rights_of(found: &std::fs::Metadata) -> u32 {
    if found.is_dir() { 0o755 } else { PLAIN_FILE }
}

/// The name of an entry as `archiver` cleans it (`sanitizePath`) : `/` between its parts whatever was written
/// there, without a drive in front and without a way out of the archive at its start.
///
/// # Errors
///
/// A name of which nothing is left.
fn entry_name(name: &str) -> Outcome<String> {
    let mut clean = String::with_capacity(name.len());
    for letter in name.chars() {
        if letter == '/' || letter == '\\' {
            if !clean.ends_with('/') {
                clean.push('/');
            }
        } else {
            clean.push(letter);
        }
    }
    let mut rest = clean.as_str();
    // A drive or a scheme in front (`^\w+:`).
    let word = rest.find(|letter: char| !(letter.is_ascii_alphanumeric() || letter == '_')).unwrap_or(rest.len());
    if word > 0 && rest[word..].starts_with(':') {
        rest = &rest[word + 1..];
    }
    // Ways out of the archive and the root in front (`^(\.\.\/|\/)+`).
    while let Some(shorter) = rest.strip_prefix("../").or_else(|| rest.strip_prefix('/')) {
        rest = shorter;
    }
    if rest.is_empty() {
        return Err(Thrown::exception("entry name must be a non-empty string value"));
    }
    Ok(rest.to_owned())
}

/// `std::fs::canonicalize`, with the path as Windows' own programs write it : `C:\app` rather than `\\?\C:\app`, and
/// `\\server\share` rather than `\\?\UNC\server\share` ([`plain`]). The engine passes the paths of a project in its settings
/// and shows them in its messages, where a `?` reads as the start of a query (`sqlite:<file>`) and `\\?\` puzzles people.
/// Elsewhere than on Windows, `canonicalize` as it is.
///
/// # Errors
///
/// When the path is not there.
pub fn canonical(path: &Path) -> std::io::Result<PathBuf> {
    std::fs::canonicalize(path).map(plain)
}

/// A path of `canonicalize` without its `\\?\` on Windows ([`canonical`]) ; elsewhere the same path.
#[must_use]
pub fn plain(path: PathBuf) -> PathBuf {
    if !cfg!(windows) {
        return path;
    }
    match path.to_str().and_then(plain_windows) {
        Some(simpler) => PathBuf::from(simpler),
        None => path,
    }
}

/// The plain form of a verbatim path of Windows : a drive (`\\?\C:\x`) or a share (`\\?\UNC\server\share`). `None`
/// for any other path, and for one of 260 characters or more, which Windows reads only in its verbatim form.
fn plain_windows(text: &str) -> Option<String> {
    let simpler = if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{share}")
    } else {
        let rest = text.strip_prefix(r"\\?\")?;
        let bytes = rest.as_bytes();
        if bytes.len() < 2 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' {
            return None;
        }
        rest.to_owned()
    };
    (simpler.len() < 260).then_some(simpler)
}

#[cfg(test)]
mod canonical_tests {
    use super::plain_windows;

    #[test]
    fn a_verbatim_path_of_windows_is_written_as_windows_writes_it() {
        assert_eq!(plain_windows(r"\\?\C:\work\my-app").as_deref(), Some(r"C:\work\my-app"));
        assert_eq!(plain_windows(r"\\?\d:\").as_deref(), Some(r"d:\"));
        assert_eq!(plain_windows(r"\\?\UNC\server\share\app").as_deref(), Some(r"\\server\share\app"));
        // Not a drive nor a share, not verbatim, too long : left as it is.
        assert_eq!(plain_windows(r"\\?\Volume{0e1f}\app"), None);
        assert_eq!(plain_windows(r"C:\work"), None);
        assert_eq!(plain_windows("/srv/my-app"), None);
        let long = format!(r"\\?\C:\{}", "a".repeat(258));
        assert_eq!(plain_windows(&long), None);
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;

    use bson::{bson, doc};
    use futures_util::TryStreamExt as _;

    use super::*;
    use crate::error::Exception;

    fn message_of(thrown: Thrown) -> String {
        match thrown {
            Thrown::Exception(exception) => {
                let Exception { message, .. } = *exception;
                message
            }
            other => panic!("an exception was expected : {other:?}"),
        }
    }

    async fn bytes_of(sending: Sending) -> Vec<u8> {
        let pieces: Vec<Bytes> = sending.into_pieces().try_collect().await.expect("the file is read");
        pieces.concat()
    }

    /// The removal of what went out runs on another thread : waits until `gone` holds.
    async fn until(gone: impl Fn() -> bool) {
        for _ in 0..500 {
            if gone() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("what went out was not removed");
    }

    fn entries_of(zip_file: &[u8]) -> Vec<(String, Vec<u8>)> {
        let mut archive = zip::ZipArchive::new(io::Cursor::new(zip_file)).expect("a zip file");
        (0..archive.len())
            .map(|at| {
                let mut entry = archive.by_index(at).expect("an entry");
                let mut content = Vec::new();
                entry.read_to_end(&mut content).expect("the entry is read");
                (entry.name().expect("a name").into_owned(), content)
            })
            .collect()
    }

    #[test]
    fn only_an_object_which_names_files_asks_for_files() {
        for output in [
            Bson::Undefined,
            Bson::Null,
            bson!("small.jpg"),
            bson!(["small.jpg"]),
            bson!({ "data": 1 }),
            bson!({ FILE: "" }),
            bson!({ PATHS: "", FILE: null, NAME: "x.zip" }),
        ] {
            assert_eq!(Wanted::of(&output).expect("no error"), None, "{output:?}");
        }
        let wanted = Wanted::of(&bson!({ FILE: "small.jpg" })).expect("no error").expect("a file");
        assert_eq!(wanted, Wanted { what: What::File("small.jpg".to_owned()), name: None, cleanup: Vec::new() });
    }

    #[test]
    fn what_goes_in_a_zip_file_is_named_as_a_text_a_list_or_objects() {
        let entry =
            |source: &str, destination: &str| Entry { source: source.to_owned(), destination: destination.to_owned() };
        let wanted = Wanted::of(&bson!({ PATHS: "docs", FILE: "ignored.txt", NAME: 5, CLEANUP: "tmp" }));
        let wanted = wanted.expect("no error").expect("a zip file");
        assert_eq!(wanted.what, What::Zip(vec![entry("docs", "docs")]));
        assert_eq!(wanted.name.as_deref(), Some("5"));
        assert_eq!(wanted.cleanup, ["tmp"]);

        let wanted = Wanted::of(&bson!({
            PATHS: ["docs", { "fsSource": "a.txt", "archiveDestination": "in/b.txt" }, { "fsSource": "c.txt" }],
            CLEANUP: ["one", 2, "three"],
        }));
        let wanted = wanted.expect("no error").expect("a zip file");
        let expected = vec![entry("docs", "docs"), entry("a.txt", "in/b.txt"), entry("c.txt", "c.txt")];
        assert_eq!(wanted.what, What::Zip(expected));
        assert_eq!(wanted.cleanup, ["one", "three"]);

        // An empty list is a zip file without entries.
        let wanted = Wanted::of(&bson!({ PATHS: [] })).expect("no error").expect("a zip file");
        assert_eq!(wanted.what, What::Zip(Vec::new()));
    }

    #[test]
    fn a_place_which_is_no_text_is_refused_as_node_refuses_it() {
        let refused = |output: Bson| message_of(Wanted::of(&output).expect_err("refused"));
        let path = "The \"path\" argument must be of type string. Received";
        assert_eq!(refused(bson!({ FILE: 5 })), format!("{path} type number (5)"));
        assert_eq!(refused(bson!({ FILE: true })), format!("{path} type boolean (true)"));
        assert_eq!(refused(bson!({ FILE: { "a": 1 } })), format!("{path} an instance of Object"));
        assert_eq!(refused(bson!({ FILE: ["a"] })), format!("{path} an instance of Array"));
        assert_eq!(refused(bson!({ PATHS: [7] })), format!("{path} undefined"));
        assert_eq!(refused(bson!({ PATHS: [{ "archiveDestination": "a" }] })), format!("{path} undefined"));
        assert_eq!(refused(bson!({ PATHS: [{ "fsSource": 3 }] })), format!("{path} type number (3)"));
        assert_eq!(refused(bson!({ PATHS: [null] })), "Cannot read properties of null (reading 'fsSource')");
    }

    #[test]
    fn a_place_is_joined_to_the_folder_and_never_leaves_it() {
        let path = |named: &str| below(named).map(|path| path.to_string_lossy().into_owned());
        assert_eq!(path("small.jpg").as_deref(), Some("small.jpg"));
        assert_eq!(path("/docs//a/./b.txt").as_deref(), Some("docs/a/b.txt"));
        assert_eq!(path("docs/../a.txt").as_deref(), Some("a.txt"));
        assert_eq!(path("").as_deref(), Some(""));
        assert_eq!(path("docs/..").as_deref(), Some(""));
        assert_eq!(path(".."), None);
        assert_eq!(path("../uploads/a.txt"), None);
        assert_eq!(path("docs/../../etc/passwd"), None);
        // Only `/` parts a path.
        assert_eq!(path("a\\..\\b").as_deref(), Some("a\\..\\b"));
    }

    #[test]
    fn the_folder_of_the_uploads_is_a_whole_path() {
        assert_eq!(folder_of(Path::new("/srv/app")), PathBuf::from("/srv/app/uploads"));
        // A backend started with a folder named from where it was started : the folder of its uploads is a whole path
        // all the same, which Docker binds into a sandbox and any runner finds.
        let here = std::env::current_dir().expect("a folder");
        assert_eq!(folder_of(Path::new(".")), here.join("uploads"));
        assert_eq!(folder_of(Path::new("app")), here.join("app").join("uploads"));
        assert!(folder_of(Path::new("")).is_absolute());
    }

    /// A file of a form as multer lists it, in the folder of the uploads `folder`.
    fn uploaded(folder: &str, field: &str, name: &str) -> Bson {
        let filename = format!("{:032x}", name.len());
        bson!({
            "fieldname": field, "originalname": name, "encoding": "7bit", "mimetype": "text/plain",
            "destination": folder, "filename": filename.clone(), "path": format!("{folder}/{filename}"), "size": 3_i64,
        })
    }

    #[test]
    fn the_files_of_a_form_move_to_where_the_code_finds_them() {
        let (here, there) = ("/srv/app/uploads", "/opt/am/work/uploads");
        let to_there = |path: &str| path.strip_prefix(here).map(|rest| format!("{there}{rest}"));
        let to_here = |path: &str| path.strip_prefix(there).map(|rest| format!("{here}{rest}"));
        let request = doc! {
            "body": {
                "files": [uploaded(here, "files", "a.txt"), uploaded(here, "files", "b.csv")],
                "files7": [uploaded(here, "files7", "c.png")],
                // A field of the form which is no file, and fields which only look like ones.
                "note": "/srv/app/uploads/kept.txt",
                "filesX": [{ "path": "/srv/app/uploads/x" }],
                "profile": { "path": "/srv/app/uploads/y", "destination": here },
                // One file alone (multer lists them, code may set one).
                "files2": uploaded(here, "files2", "d.pdf"),
            },
            "query": { "path": "/srv/app/uploads/z" },
            "headers": {},
        };
        let mut moved = request.clone();
        assert!(move_uploaded(&mut moved, to_there));
        let body = moved.get_document("body").expect("a body");
        for (field, at) in [("files", 0), ("files", 1), ("files7", 0)] {
            let file = body.get_array(field).expect("files")[at].as_document().expect("a file");
            let filename = file.get_str("filename").expect("a name");
            assert_eq!(file.get_str("path").ok(), Some(format!("{there}/{filename}").as_str()), "{field} {at}");
            assert_eq!(file.get_str("destination").ok(), Some(there), "{field} {at}");
            // Nothing else of a file moves.
            let mut rest = file.clone();
            let mut was = request.get_document("body").expect("a body").get_array(field).expect("files")[at]
                .as_document()
                .expect("a file")
                .clone();
            for key in ["path", "destination"] {
                rest.remove(key);
                was.remove(key);
            }
            assert_eq!(rest, was, "{field} {at}");
        }
        assert_eq!(body.get_document("files2").expect("a file").get_str("destination").ok(), Some(there));
        // Nothing else of the request moves.
        let original = request.get_document("body").expect("a body");
        for kept in ["note", "filesX", "profile"] {
            assert_eq!(body.get(kept), original.get(kept), "{kept}");
        }
        assert_eq!(moved.get("query"), request.get("query"));
        // The way back gives the request it started from ; a second way back moves nothing.
        assert!(move_uploaded(&mut moved, to_here));
        assert_eq!(moved, request);
        assert!(!move_uploaded(&mut moved, to_here));
        // A path which stays, a request without a body or with a body which is no object : nothing moves.
        assert!(!move_uploaded(&mut moved.clone(), |_| None));
        for mut nothing in [
            doc! {},
            doc! { "body": "text" },
            doc! { "body": { "files": "x" } },
            doc! { "body": { "files": [1, "a"] } },
        ] {
            let before = nothing.clone();
            assert!(!move_uploaded(&mut nothing, to_there));
            assert_eq!(nothing, before);
        }
    }

    #[test]
    fn the_folder_of_the_uploads_is_cut_from_the_start_of_a_place() {
        assert_eq!(without_folder("uploads/a.txt"), "/a.txt");
        assert_eq!(without_folder("/uploads/a.txt"), "/a.txt");
        assert_eq!(without_folder("uploads"), "");
        assert_eq!(without_folder("uploadsX"), "X");
        assert_eq!(without_folder("docs/uploads/a.txt"), "docs/uploads/a.txt");
    }

    #[test]
    fn the_name_of_an_entry_is_cleaned_as_archiver_cleans_it() {
        let name = |given: &str| entry_name(given).expect("a name");
        assert_eq!(name("docs/a.txt"), "docs/a.txt");
        assert_eq!(name("docs//sub\\a.txt"), "docs/sub/a.txt");
        assert_eq!(name("/docs/a.txt"), "docs/a.txt");
        assert_eq!(name("../../docs/a.txt"), "docs/a.txt");
        assert_eq!(name("C:\\docs\\a.txt"), "docs/a.txt");
        assert_eq!(name("docs/../a.txt"), "docs/../a.txt");
        assert_eq!(name("docs/"), "docs/");
        assert_eq!(name("a:b"), "b");
        assert_eq!(name(":b"), ":b");
        for nothing in ["", "/", "../", "//..//"] {
            let refused = message_of(entry_name(nothing).expect_err("refused"));
            assert_eq!(refused, "entry name must be a non-empty string value", "{nothing:?}");
        }
    }

    #[test]
    fn a_name_goes_in_a_header_a_byte_per_letter() {
        assert_eq!(header_bytes("small.jpg"), Some(b"small.jpg".to_vec()));
        assert_eq!(header_bytes("résumé.pdf"), Some(vec![b'r', 0xe9, b's', b'u', b'm', 0xe9, b'.', b'p', b'd', b'f']));
        assert_eq!(header_bytes("a\tb"), Some(b"a\tb".to_vec()));
        assert_eq!(header_bytes("line\nbreak"), None);
        assert_eq!(header_bytes("del\u{7f}"), None);
        assert_eq!(header_bytes("ગુજરાતી.pdf"), None);
    }

    #[test]
    fn a_moment_is_written_as_a_zip_file_has_it() {
        let at = |seconds: u64| stamp_of(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(seconds));
        // 2026-10-04T13:58:45Z : a zip file counts the seconds in twos.
        let stamp = at(1_791_122_325);
        assert_eq!(
            (stamp.year(), stamp.month(), stamp.day(), stamp.hour(), stamp.minute(), stamp.second()),
            (2026, 10, 4, 13, 58, 44)
        );
        // Before the first moment of a zip file.
        assert_eq!(at(0), zip::DateTime::default());
    }

    #[tokio::test]
    async fn a_file_goes_out_as_it_is_and_is_removed() {
        let folder = tempfile::tempdir().expect("a folder");
        let uploads = folder_of(folder.path());
        std::fs::create_dir_all(uploads.join("temp")).expect("folders");
        let content: Vec<u8> = (0..200_000_u32).flat_map(u32::to_le_bytes).collect();
        std::fs::write(uploads.join("small.bin"), &content).expect("a file");
        std::fs::write(uploads.join("temp/a.txt"), "a").expect("a file");
        std::fs::write(uploads.join("kept.txt"), "kept").expect("a file");

        let wanted = Wanted::of(&bson!({ FILE: "small.bin", CLEANUP: ["uploads/temp", "..", "", "../kept.txt"] }));
        let sending = open(&uploads, wanted.expect("no error").expect("a file")).await.expect("opened").expect("there");
        let headers = sending.headers();
        assert_eq!(headers[0], ("content-filename", b"small.bin".to_vec()));
        assert_eq!(headers[1], ("content-disposition", b"attachment; filename=\"small.bin\"".to_vec()));
        assert_eq!(headers[2], ("content-type", b"application/octet-stream".to_vec()));
        assert_eq!(bytes_of(sending).await, content);

        until(|| !uploads.join("small.bin").exists() && !uploads.join("temp").exists()).await;
        // The folder itself and what is beside it stay.
        assert!(uploads.is_dir());
        assert_eq!(std::fs::read(uploads.join("kept.txt")).expect("kept"), b"kept");
    }

    #[tokio::test]
    async fn a_file_which_was_downloaded_goes_out_under_its_name_and_as_what_it_is() {
        let folder = tempfile::tempdir().expect("a folder");
        let uploads = folder_of(folder.path());
        std::fs::create_dir_all(uploads.join("reports")).expect("folders");
        std::fs::write(uploads.join("reports/a.pdf"), b"%PDF-1.7").expect("a file");
        std::fs::write(uploads.join("kept.txt"), "kept").expect("a file");

        // A letter no header can carry, and the quote which would end the name, go out as `_`.
        let sending = Sending::of_download(
            &uploads,
            "reports/a.pdf",
            "na\u{ef}ve \u{4e16}\u{754c} \"q\".pdf",
            " application/pdf ",
        )
        .await
        .expect("the file");
        let headers = sending.headers();
        assert_eq!(headers[0], ("content-filename", b"na\xefve __ _q_.pdf".to_vec()));
        assert_eq!(headers[1], ("content-disposition", b"attachment; filename=\"na\xefve __ _q_.pdf\"".to_vec()));
        assert_eq!(headers[2], ("content-type", b"application/pdf".to_vec()));
        assert_eq!(bytes_of(sending).await, b"%PDF-1.7");
        // What went out is removed : the folder it was in and what is beside it stay.
        until(|| !uploads.join("reports/a.pdf").exists()).await;
        assert!(uploads.join("reports").is_dir());
        assert_eq!(std::fs::read(uploads.join("kept.txt")).expect("kept"), b"kept");

        // A file whose kind is not known, or can not be said in a header, is bytes ; one without a name is `download`.
        for kind in ["", "   ", "text/\u{4e16}"] {
            std::fs::write(uploads.join("b.bin"), b"b").expect("a file");
            let sending = Sending::of_download(&uploads, "uploads/b.bin", "", kind).await.expect("the file");
            let headers = sending.headers();
            assert_eq!(headers[0], ("content-filename", b"download".to_vec()), "{kind:?}");
            assert_eq!(headers[2], ("content-type", b"application/octet-stream".to_vec()), "{kind:?}");
            drop(sending);
            until(|| !uploads.join("b.bin").exists()).await;
        }
        // Nothing outside the folder of the uploads goes out, and nothing which is not there.
        std::fs::write(folder.path().join("secret.txt"), "secret").expect("a file");
        for place in ["../secret.txt", "/etc/passwd", "missing.pdf", "reports", ""] {
            let refused = Sending::of_download(&uploads, place, "x", "text/plain").await;
            assert!(matches!(refused, Err(Thrown::Errors(_))), "{place} : {refused:?}");
        }
        assert!(folder.path().join("secret.txt").exists());
    }

    #[tokio::test]
    async fn a_place_a_call_names_is_a_place_of_the_folder_of_the_uploads() {
        let folder = tempfile::tempdir().expect("a folder");
        let uploads = folder_of(folder.path());
        let whole = |relative: &str| format!("{}/{relative}", uploads.display());
        // However the place is written : from the folder, with the folder in front, as the whole path of the file.
        for named in [
            "reports/a.pdf",
            "uploads/reports/a.pdf",
            "/uploads/reports/a.pdf",
            "./reports/x/../a.pdf",
            "reports//a.pdf",
            "reports\\a.pdf",
            &whole("reports/a.pdf"),
            // As the code of a sandbox has the path of a file a form sent : where its sandbox sees the folder.
            "/opt/am/work/uploads/reports/a.pdf",
            "/usr/src/app/uploads/reports/a.pdf",
        ] {
            assert_eq!(named_below(&uploads, named), Some(PathBuf::from("reports/a.pdf")), "{named}");
        }
        for named in [
            "",
            ".",
            "uploads/",
            "..",
            "../a.pdf",
            "reports/../../a.pdf",
            "/etc/passwd",
            "/reports/a.pdf",
            &whole(""),
            &whole("../a.pdf"),
            "/opt/am/work/uploads/",
            "/opt/am/work/uploads/../.env",
            "/opt/am/work/a.pdf",
            "/opt/am/work/uploadsX/a.pdf",
        ] {
            assert_eq!(named_below(&uploads, named), None, "{named}");
        }
        // To write : the folders on the way are made, and the place is given from the folder of the uploads.
        let (root, relative) = to_write(&uploads, "uploads/new/deep/file.bin").await.expect("a place");
        assert_eq!(
            (root.clone(), relative),
            (uploads.canonicalize().expect("the folder"), PathBuf::from("new/deep/file.bin"))
        );
        assert!(root.join("new/deep").is_dir() && !root.join("new/deep/file.bin").exists());
        // A file which is there gives way, a folder does not.
        std::fs::write(root.join("new/deep/file.bin"), "old").expect("a file");
        assert!(to_write(&uploads, "new/deep/file.bin").await.is_ok());
        let Err(Thrown::Errors(errors)) = to_write(&uploads, "new/deep").await else { panic!("a folder is no file") };
        assert_eq!(errors[0], doc! { "code": 400, "message": "'new/deep' is no file." });
        let Err(Thrown::Errors(errors)) = to_write(&uploads, "../out.bin").await else { panic!("outside") };
        assert_eq!(errors[0], doc! { "code": 400, "message": "'../out.bin' is not in the folder of the uploads." });
        // To read : the file as it is on this machine, and only a file.
        assert_eq!(to_read(&uploads, "new/deep/file.bin").await.expect("the file"), root.join("new/deep/file.bin"));
        let Err(Thrown::Errors(errors)) = to_read(&uploads, "new/none.bin").await else { panic!("not there") };
        assert_eq!(
            errors[0],
            doc! { "code": 400, "message": "The file 'new/none.bin' is not in the folder of the uploads." }
        );
        let Err(Thrown::Errors(errors)) = to_read(&uploads, "new").await else { panic!("a folder") };
        assert_eq!(errors[0], doc! { "code": 400, "message": "'new' is no file." });
    }

    #[tokio::test]
    async fn a_file_which_is_not_there_is_no_answer() {
        let folder = tempfile::tempdir().expect("a folder");
        let uploads = folder_of(folder.path());
        let wanted =
            || Wanted::of(&bson!({ FILE: "missing.txt", CLEANUP: "kept.txt" })).expect("no error").expect("a file");
        // Without the folder of the uploads, and with it.
        assert!(open(&uploads, wanted()).await.expect("no error").is_none());
        std::fs::create_dir_all(&uploads).expect("the folder");
        std::fs::write(uploads.join("kept.txt"), "kept").expect("a file");
        assert!(open(&uploads, wanted()).await.expect("no error").is_none());
        // Nothing went out : nothing is removed.
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(uploads.join("kept.txt").exists());
    }

    #[tokio::test]
    async fn the_name_the_code_gives_is_the_name_of_the_answer() {
        let folder = tempfile::tempdir().expect("a folder");
        let uploads = folder_of(folder.path());
        std::fs::create_dir_all(uploads.join("docs")).expect("folders");
        std::fs::write(uploads.join("docs/1234_report.pdf"), "pdf").expect("a file");

        let wanted = Wanted::of(&bson!({ FILE: "docs/1234_report.pdf", NAME: "report.pdf" }));
        let sending = open(&uploads, wanted.expect("no error").expect("a file")).await.expect("opened").expect("there");
        assert_eq!(sending.headers()[0].1, b"report.pdf");
        drop(sending);
        // A file nobody waits for any more is removed as one which went out.
        until(|| !uploads.join("docs/1234_report.pdf").exists()).await;

        // Without a name of its own the file goes by its own.
        std::fs::write(uploads.join("docs/1234_report.pdf"), "pdf").expect("a file");
        let wanted = Wanted::of(&bson!({ FILE: "docs/1234_report.pdf" }));
        let sending = open(&uploads, wanted.expect("no error").expect("a file")).await.expect("opened").expect("there");
        assert_eq!(sending.headers()[0].1, b"1234_report.pdf");

        // A name no header carries : nothing goes out, and the file stays.
        std::fs::write(uploads.join("kept.txt"), "kept").expect("a file");
        let wanted = Wanted::of(&bson!({ FILE: "kept.txt", NAME: "ગુજરાતી.txt" }));
        let refused = open(&uploads, wanted.expect("no error").expect("a file")).await.expect_err("refused");
        assert_eq!(message_of(refused), "Invalid character in header content [\"content-filename\"]");
        assert!(uploads.join("kept.txt").exists());
    }

    #[tokio::test]
    async fn what_is_not_in_the_folder_of_the_uploads_is_refused() {
        let folder = tempfile::tempdir().expect("a folder");
        let uploads = folder_of(folder.path());
        std::fs::create_dir_all(uploads.join("docs")).expect("folders");
        std::fs::write(folder.path().join("secret.txt"), "secret").expect("a file");

        for named in ["../secret.txt", "docs/../../secret.txt"] {
            let wanted = Wanted::of(&bson!({ FILE: named })).expect("no error").expect("a file");
            let refused = message_of(open(&uploads, wanted).await.expect_err("refused"));
            assert_eq!(refused, format!("'{named}' is not in the folder of the uploads."));
            let wanted = Wanted::of(&bson!({ PATHS: [named] })).expect("no error").expect("a zip file");
            let refused = message_of(open(&uploads, wanted).await.expect_err("refused"));
            assert_eq!(refused, format!("'{named}' is not in the folder of the uploads."));
        }
        // A folder is no file.
        let wanted = Wanted::of(&bson!({ FILE: "docs" })).expect("no error").expect("a file");
        let refused = message_of(open(&uploads, wanted).await.expect_err("refused"));
        assert_eq!(refused, "EISDIR: illegal operation on a directory, read");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(uploads.join("docs").is_dir());
        assert_eq!(std::fs::read(folder.path().join("secret.txt")).expect("kept"), b"secret");
        // No zip file which was begun is left.
        let left: Vec<_> = std::fs::read_dir(&uploads).expect("the folder").filter_map(Result::ok).collect();
        assert_eq!(left.len(), 1, "{left:?}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_link_out_of_the_folder_is_not_followed() {
        let folder = tempfile::tempdir().expect("a folder");
        let uploads = folder_of(folder.path());
        let outside_folder = folder.path().join("outside");
        std::fs::create_dir_all(uploads.join("docs")).expect("folders");
        std::fs::create_dir_all(&outside_folder).expect("folders");
        std::fs::write(outside_folder.join("secret.txt"), "secret").expect("a file");
        std::os::unix::fs::symlink(outside_folder.join("secret.txt"), uploads.join("link.txt")).expect("a link");
        std::os::unix::fs::symlink(&outside_folder, uploads.join("way-out")).expect("a link");
        std::os::unix::fs::symlink("a.txt", uploads.join("docs/inner-link")).expect("a link");
        std::fs::write(uploads.join("docs/a.txt"), "a").expect("a file");

        // As the one file, and as a part of a zip file.
        for named in ["link.txt", "way-out/secret.txt"] {
            let wanted = Wanted::of(&bson!({ FILE: named })).expect("no error").expect("a file");
            let refused = message_of(open(&uploads, wanted).await.expect_err("refused"));
            assert_eq!(refused, format!("'{named}' is not in the folder of the uploads."));
        }
        let wanted = Wanted::of(&bson!({ PATHS: ["way-out"] })).expect("no error").expect("a zip file");
        assert!(open(&uploads, wanted).await.is_err());

        // What is removed afterwards : the link, never what it leads to.
        let cleanup = bson!(["way-out/secret.txt", "way-out", "link.txt"]);
        let wanted = Wanted::of(&bson!({ PATHS: ["docs"], NAME: "docs.zip", CLEANUP: cleanup }));
        let sending =
            open(&uploads, wanted.expect("no error").expect("a zip file")).await.expect("opened").expect("made");
        let names: Vec<String> = entries_of(&bytes_of(sending).await).into_iter().map(|(name, _)| name).collect();
        // A link in a folder goes in the zip file as the link it is.
        assert_eq!(names, ["docs/a.txt", "docs/inner-link"]);
        until(|| {
            !uploads.join("way-out").exists() && !uploads.join("link.txt").exists() && !uploads.join("docs").exists()
        })
        .await;
        assert_eq!(std::fs::read(outside_folder.join("secret.txt")).expect("kept"), b"secret");
    }

    #[tokio::test]
    async fn files_and_folders_go_out_as_one_zip_file() {
        let folder = tempfile::tempdir().expect("a folder");
        let uploads = folder_of(folder.path());
        std::fs::create_dir_all(uploads.join("some-docs/deep/empty")).expect("folders");
        std::fs::write(uploads.join("some-docs/small.jpg"), [0xff, 0xd8, 0xff]).expect("a file");
        std::fs::write(uploads.join("some-docs/two.txt"), "two").expect("a file");
        std::fs::write(uploads.join("some-docs/deep/three.txt"), "three ".repeat(5000)).expect("a file");
        std::fs::write(uploads.join("DirectFile.txt"), "direct").expect("a file");
        std::fs::write(uploads.join("renamed.txt"), "renamed").expect("a file");
        std::fs::write(uploads.join("kept.txt"), "kept").expect("a file");

        let wanted = Wanted::of(&bson!({
            PATHS: [
                "some-docs",
                "DirectFile.txt",
                "missing.txt",
                { "fsSource": "renamed.txt", "archiveDestination": "/in//here.txt" },
            ],
            NAME: "HelloWork.zip",
        }));
        let sending =
            open(&uploads, wanted.expect("no error").expect("a zip file")).await.expect("opened").expect("made");
        assert_eq!(sending.headers()[1].1, b"attachment; filename=\"HelloWork.zip\"");
        let zip_file = bytes_of(sending).await;
        let entries = entries_of(&zip_file);
        let names: Vec<&str> = entries.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                "some-docs/deep/",
                "some-docs/deep/empty/",
                "some-docs/deep/three.txt",
                "some-docs/small.jpg",
                "some-docs/two.txt",
                "DirectFile.txt",
                "in/here.txt",
            ]
        );
        assert_eq!(entries[2].1, "three ".repeat(5000).into_bytes());
        assert_eq!(entries[3].1, [0xff, 0xd8, 0xff]);
        assert_eq!(entries[5].1, b"direct");
        assert_eq!(entries[6].1, b"renamed");
        // What repeats is written smaller than it is.
        assert!(zip_file.len() < 5000, "{}", zip_file.len());

        // What went in the zip file is removed, with the zip file itself.
        until(|| std::fs::read_dir(&uploads).is_ok_and(|left| left.count() == 1)).await;
        assert_eq!(std::fs::read(uploads.join("kept.txt")).expect("kept"), b"kept");
    }

    #[tokio::test]
    async fn a_zip_file_has_a_name_of_its_own_and_can_be_empty() {
        let folder = tempfile::tempdir().expect("a folder");
        let uploads = folder_of(folder.path());
        // The folder of the uploads is made for the zip file.
        let wanted = Wanted::of(&bson!({ PATHS: [] })).expect("no error").expect("a zip file");
        let sending = open(&uploads, wanted).await.expect("opened").expect("made");
        let name = String::from_utf8(sending.headers()[0].1.clone()).expect("a text");
        assert!(name.starts_with("downloads-20") && name.ends_with("Z.zip"), "{name}");
        assert_eq!(name.len(), "downloads-2026-10-04T13:58:45.123Z.zip".len());
        assert!(entries_of(&bytes_of(sending).await).is_empty());
        until(|| std::fs::read_dir(&uploads).is_ok_and(|left| left.count() == 0)).await;

        // The whole folder : the zip file which is written is no part of itself, and the folder stays.
        std::fs::write(uploads.join("a.txt"), "a").expect("a file");
        let wanted = Wanted::of(&doc! { PATHS: [{ "fsSource": "", "archiveDestination": "all" }] }.into());
        let sending =
            open(&uploads, wanted.expect("no error").expect("a zip file")).await.expect("opened").expect("made");
        let names: Vec<String> = entries_of(&bytes_of(sending).await).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["all/a.txt"]);
        until(|| std::fs::read_dir(&uploads).is_ok_and(|left| left.count() == 1)).await;
        assert!(uploads.join("a.txt").exists());
    }
}
