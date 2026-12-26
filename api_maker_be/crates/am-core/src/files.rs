//! Files as the answer of an API (`SandboxUtils.downloadFilesFromSandbox`).
//!
//! Code of an account answers with a file by naming it in what it returns : `__am__downloadFilePath` for one
//! file which goes out as it is, `__am__downloadFileOrFolderPaths` for files and folders which go out as one zip
//! file. The names are places in the folder of the uploads, the one folder the code and the backend share : a
//! sandbox has it as `uploads` in the folder its code works in. What went out is removed, and so is what the
//! code names in `__am__cleanupFileOrFolderPaths`.
//!
//! Every account has a folder of its own there (`uploads/<the id of the account>`, [`own_folder`]) : the only one its
//! sandboxes see, and the only one the server looks in for their code. The folder around them is the server's : what is
//! on its way in (the files of a form before they are handed to an account, the packages and the pieces the admin panel
//! sends), and the files of code which runs on the machine of the server (`runOnNativeProcess`), which sees the whole
//! machine anyway.
//!
//! Nothing outside the folder of the uploads is read or removed : a name which leads out of it (`..`, a link)
//! is refused, and the folder itself is never removed. The Node.js backend follows such names. The code of an account
//! writes to its folder at any moment, also while the server reads there : see [`beneath`].

mod beneath;

use std::ffi::OsStr;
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

use self::beneath::{About, Folder, Lost, Thing};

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

/// The folder of an account in the folder of the uploads of its server ([`folder_of`]) : what its sandboxes see as the
/// folder of the uploads.
#[must_use]
pub fn own_folder(uploads: &Path, account: bson::oid::ObjectId) -> PathBuf {
    uploads.join(account.to_hex())
}

/// Whether a name in the folder of the uploads is the one of the folder of an account ([`own_folder`]).
fn is_of_an_account(name: &OsStr) -> bool {
    name.to_str().is_some_and(|name| bson::oid::ObjectId::parse_str(name).is_ok())
}

/// Whether a file of the folder of the uploads has the name a form gave it : 32 hexadecimal letters nobody can guess.
fn is_of_a_form(name: &str) -> bool {
    name.len() == 32 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Hands the files a form sent to the account whose code reads them : they go from the folder every form is written to
/// into the folder of the account (`own`), under the names they have. `files` are the files as the form was read, by
/// their fields, never what a body says of files : their `destination` and their `path` are the new places then.
///
/// # Errors
///
/// A file which can not be moved.
pub async fn hand_over(files: &mut bson::Document, own: &Path) -> io::Result<()> {
    let lists = files.iter_mut().filter_map(|(_, list)| list.as_array_mut());
    let uploaded: Vec<&mut bson::Document> = lists.flatten().filter_map(Bson::as_document_mut).collect();
    for file in uploaded {
        let Ok(from) = file.get_str("path").map(PathBuf::from) else { continue };
        let Some(name) = from.file_name() else { continue };
        let to = own.join(name);
        // The upkeep removes the folder of an account which has had nothing in it for a while : made again, it is there.
        let mut tries = 0;
        loop {
            tokio::fs::create_dir_all(own).await?;
            match tokio::fs::rename(&from, &to).await {
                Err(error) if error.kind() == io::ErrorKind::NotFound && tries < 3 => tries += 1,
                moved => break moved?,
            }
        }
        file.insert("path", to.display().to_string());
        file.insert("destination", own.display().to_string());
    }
    Ok(())
}

/// The files a form sent, for code which runs on the machine of the server : they are where such code looks for them, in
/// the folder of the uploads of the server, also when other code of the request runs in a sandbox and they are in the
/// folder of the account (`own`), or are named as that sandbox names them. They stay there under the same names.
///
/// Whose body it is may have named any file : only names a form gives are looked for, and only in the folder of the
/// account. Gives what moved : each new place with the one it had, for the way back.
pub(crate) fn for_the_machine(req: &mut bson::Document, uploads: &Path, own: &Path) -> Vec<(String, String)> {
    if !carries_uploads(req) {
        return Vec::new();
    }
    let (Ok(from), Ok(into)) = (Folder::of(own), Folder::of(uploads)) else { return Vec::new() };
    let folders =
        [own.display().to_string(), format!("{}/{FOLDER}", am_sandbox::agent::WORK), format!("/usr/src/app/{FOLDER}")];
    let moved = std::cell::RefCell::new(Vec::new());
    move_uploaded(req, |path| {
        // The `path` of a file, and its `destination`, the folder it is in.
        let inside = folders.iter().find_map(|folder| path.strip_prefix(folder.as_str()))?;
        let now = match inside.strip_prefix(['/', '\\']) {
            Some(name) if is_of_a_form(name) => {
                from.link(OsStr::new(name), &into).ok()?;
                uploads.join(name).display().to_string()
            }
            None if inside.is_empty() => uploads.display().to_string(),
            _ => return None,
        };
        moved.borrow_mut().push((now.clone(), path.to_owned()));
        Some(now)
    });
    moved.into_inner()
}

/// Removes the files of the folder of the uploads which nothing wrote to for `older_than`, and the folders they leave
/// empty. The folder of an account ([`own_folder`]) which `in_use` says has sandboxes stays : they see that very folder,
/// and not another one which is made in its place.
pub(crate) fn sweep(uploads: &Path, older_than: Duration, now: SystemTime, in_use: &dyn Fn(&str) -> bool) {
    let Ok(folder) = Folder::of(uploads) else { return };
    folder.sweep(older_than, now, &|name| is_of_an_account(name) && name.to_str().is_some_and(in_use));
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

/// A file of the folder of the uploads, open to be read.
#[derive(Debug)]
pub(crate) struct Found {
    file: std::fs::File,
    /// How long it is, as it was opened.
    pub(crate) length: u64,
    /// Its name in the folder it is in.
    pub(crate) name: String,
    /// Where it is, as the path from the folder of the uploads.
    path: PathBuf,
}

impl Found {
    /// The bytes of the file, as far as it went when it was opened.
    pub(crate) async fn read(self) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::with_capacity(usize::try_from(self.length).unwrap_or(0));
        tokio::fs::File::from_std(self.file).take(self.length).read_to_end(&mut bytes).await?;
        Ok(bytes)
    }
}

/// Does `work` in a folder of the uploads, where waiting for the disk keeps no request from being answered.
async fn in_folder<T: Send + 'static>(folder: &Path, work: impl FnOnce(Folder) -> T + Send + 'static) -> io::Result<T> {
    let folder = folder.to_path_buf();
    tokio::task::spawn_blocking(move || Folder::of(&folder).map(work)).await.map_err(io::Error::other)?
}

/// The file a call of another server sends, by the place it names in the folder of the uploads : open, with no link on
/// the way which leads out of the folder.
///
/// # Errors
///
/// A place which is not in the folder, a file which is not there, a folder.
pub(crate) async fn to_read(uploads: &Path, named: &str) -> Outcome<Found> {
    let path = named_below(uploads, named).ok_or_else(|| not_inside(named))?;
    let missing = || Thrown::bad_request(format!("The file '{named}' is not in the folder of the uploads."));
    let place = path.clone();
    match in_folder(uploads, move |folder| folder.at(&place)).await.map_err(|_| missing())? {
        Ok(Thing::File(file, About { length, .. })) => {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            Ok(Found { file, length, name, path })
        }
        Ok(Thing::Folder(..)) => Err(Thrown::bad_request(format!("'{named}' is no file."))),
        Ok(Thing::Link(..)) | Err(Lost::Said(_)) => Err(missing()),
        Err(Lost::Outside) => Err(not_inside(named)),
    }
}

/// Where a call of another server writes the file it downloads, by the place it names in the folder of the uploads :
/// the folders on the way are made, and no link on the way leads out of the folder. Gives the place as the path from
/// the folder of the uploads.
///
/// # Errors
///
/// A place which is not in the folder, and folders which can not be made.
pub(crate) async fn to_write(uploads: &Path, named: &str) -> Outcome<PathBuf> {
    let path = named_below(uploads, named).ok_or_else(|| not_inside(named))?;
    tokio::fs::create_dir_all(uploads).await.map_err(failed)?;
    let place = path.clone();
    in_folder(uploads, move |folder| folder.takes(&place))
        .await
        .map_err(failed)?
        .map_err(|lost| no_place(lost, named))?;
    Ok(path)
}

/// Puts a file the server wrote directly in the folder of the uploads (`written`, its name there) into the place a call
/// names ([`to_write`]). Gives how long it is.
///
/// # Errors
///
/// As of [`to_write`], and a file which is not there any more.
pub(crate) async fn put(uploads: &Path, written: &str, path: &Path) -> Outcome<u64> {
    let (written, place) = (written.to_owned(), path.to_path_buf());
    let put = in_folder(uploads, move |folder| {
        let length = match folder.thing(OsStr::new(&written))? {
            Some(Thing::File(_, about)) => about.length,
            _ => return Err(Lost::from(io::Error::from(io::ErrorKind::NotFound))),
        };
        folder.place(&written, &place).map(|()| length)
    });
    let named = path.to_string_lossy();
    put.await.map_err(not_written)?.map_err(|lost| match lost {
        Lost::Said(error) if error.kind() != io::ErrorKind::AlreadyExists => not_written(error),
        lost => no_place(lost, &named),
    })
}

/// Writes a new file directly in the folder of the uploads.
///
/// # Errors
///
/// A file which can not be written : something has that name already, for one.
pub(crate) async fn write_new(uploads: &Path, name: String, bytes: Vec<u8>) -> Outcome<()> {
    let written = in_folder(uploads, move |folder| folder.new_file(&name)?.write_all(&bytes));
    written.await.map_err(not_written)?.map_err(not_written)
}

fn not_written(error: impl std::fmt::Display) -> Thrown {
    Thrown::exception(format!("The file which was downloaded could not be written : {error}"))
}

/// Why a file can not be put in a place a call names.
fn no_place(lost: Lost, named: &str) -> Thrown {
    match lost {
        Lost::Outside => not_inside(named),
        Lost::Said(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            Thrown::bad_request(format!("'{named}' is no file."))
        }
        Lost::Said(error) => failed(error),
    }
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
        let made =
            made.and_then(|(root, path)| path.strip_prefix(&root).map(|path| (root.clone(), path.to_path_buf())).ok());
        Ok(Self { name, file, after: After(made.into_iter().collect()), kind: None })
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
        let Found { file, path, .. } = to_read(uploads, place).await?;
        let carried: String =
            name.chars()
                .map(|letter| {
                    if header_bytes(letter.encode_utf8(&mut [0; 4])).is_some() && letter != '"' { letter } else { '_' }
                })
                .collect();
        let name = header_name(if carried.is_empty() { "download" } else { &carried })?;
        let file = tokio::fs::File::from_std(file);
        let kind = header_bytes(kind.trim()).filter(|kind| !kind.is_empty());
        Ok(Self { name, file, after: After(vec![(uploads.to_path_buf(), path)]), kind })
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

/// What is removed once a file went out : folders of the uploads, each with a place in it.
#[derive(Debug)]
struct After(Vec<(PathBuf, PathBuf)>);

impl Drop for After {
    fn drop(&mut self) {
        let places = std::mem::take(&mut self.0);
        if places.is_empty() {
            return;
        }
        let remove_all = move || {
            for (folder, place) in &places {
                remove(folder, place);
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

/// Removes a file or a folder of a folder of the uploads, when it is there. Never the folder of the uploads itself, and
/// nothing a link leads to outside of it.
fn remove(folder: &Path, place: &Path) {
    let removed = Folder::of(folder).map_err(Lost::from).and_then(|folder| folder.remove(place));
    match removed {
        Err(lost) if !lost.is_nothing() => {
            tracing::debug!(place = %place.display(), ?lost, "what an API answered with could not be removed");
        }
        _ => {}
    }
}

/// The places code names, in each of the folders of the uploads it worked with.
fn in_each<'a>(folders: &[PathBuf], named: impl Iterator<Item = &'a str>) -> Vec<(PathBuf, PathBuf)> {
    let places: Vec<PathBuf> = named.filter_map(|named| below(without_folder(named))).collect();
    folders.iter().flat_map(|folder| places.iter().map(move |place| (folder.clone(), place.clone()))).collect()
}

/// Opens what the code asked for : the file itself, or the zip file made of the files and the folders it
/// names. `None` when the one file it names is not there : the answer is then what the code returned.
///
/// `folders` : the folders of the uploads the code worked with, each name looked for in the first of them which has it.
/// The one of its account for code of a sandbox, and never another one.
///
/// # Errors
///
/// A place which is not in the folder of the uploads, a folder where a file is asked for, a name no header can
/// carry, and what reading and writing files can fail with.
pub async fn open(folders: &[PathBuf], wanted: Wanted) -> Outcome<Option<Sending>> {
    let Wanted { what, name, cleanup } = wanted;
    // What is removed once it went out, first what the code names itself : in each of the folders.
    let mut places = in_each(folders, cleanup.iter().map(String::as_str));
    match what {
        What::File(named) => {
            let path = below(&named).ok_or_else(|| outside(&named))?;
            let mut found = None;
            for folder in folders {
                let place = path.clone();
                match in_folder(folder, move |folder| folder.at(&place)).await {
                    Ok(Ok(Thing::File(file, _))) => {
                        found = Some((folder.clone(), file));
                        break;
                    }
                    Ok(Ok(Thing::Folder(..))) => {
                        return Err(Thrown::exception("EISDIR: illegal operation on a directory, read"));
                    }
                    Ok(Err(Lost::Outside)) => return Err(outside(&named)),
                    Ok(Ok(Thing::Link(..)) | Err(Lost::Said(_))) | Err(_) => {}
                }
            }
            let Some((folder, file)) = found else { return Ok(None) };
            let name = name.unwrap_or_else(|| path.file_name().unwrap_or_default().to_string_lossy().into_owned());
            let name = header_name(&name)?;
            places.push((folder, path));
            Ok(Some(Sending { name, file: tokio::fs::File::from_std(file), after: After(places), kind: None }))
        }
        What::Zip(entries) => {
            let name = name.unwrap_or_else(|| {
                let now = am_value::js::date::iso_string(crate::instance::now_millis()).unwrap_or_default();
                format!("downloads-{now}.zip")
            });
            let name = header_name(&name)?;
            let Some(first) = folders.first() else { return Ok(None) };
            tokio::fs::create_dir_all(first).await.map_err(failed)?;
            places.extend(in_each(folders, entries.iter().map(|entry| entry.source.as_str())));
            let folders = folders.to_vec();
            let making = tokio::task::spawn_blocking(move || {
                // (A folder which is not there has nothing in it.)
                let folders: Vec<Folder> = folders.iter().filter_map(|folder| Folder::of(folder).ok()).collect();
                zipped(&folders, &entries)
            });
            // Nothing goes out when it could not be made : what the code made stays then.
            let file = making.await.map_err(failed)??;
            Ok(Some(Sending { name, file: tokio::fs::File::from_std(file), after: After(places), kind: None }))
        }
    }
}

fn header_name(name: &str) -> Outcome<Vec<u8>> {
    header_bytes(name).ok_or_else(|| Thrown::exception("Invalid character in header content [\"content-filename\"]"))
}

/// The zip file of what `entries` name in `folders`, ready to be read : a file without a name, which is gone once it is
/// closed. It is made in the first of the folders. What is not there is left out.
fn zipped(folders: &[Folder], entries: &[Entry]) -> Outcome<std::fs::File> {
    let Some(first) = folders.first() else { return Err(Thrown::exception("The folder of the uploads is gone.")) };
    let name = format!("{}.zip", uuid::Uuid::new_v4());
    let file = first.new_file(&name).map_err(failed)?;
    // The code which waits for its answer sees the folder : a file without a name is nobody's but the server's. (Windows
    // removes no file which is open : there it goes with the files which are old.)
    let _ = first.remove(Path::new(&name));
    let mut archive = ZipWriter::new(io::BufWriter::new(file));
    for entry in entries {
        let path = below(&entry.source).ok_or_else(|| outside(&entry.source))?;
        for folder in folders {
            match folder.at(&path) {
                Ok(Thing::Folder(folder, _)) => add_folder(&mut archive, &folder, &entry.destination, &name, 0)?,
                Ok(Thing::File(file, about)) => {
                    // A file which is named by itself has the time it goes in the zip file, as a file anyone reads.
                    let options = options_of(SystemTime::now(), PLAIN_FILE, about.length);
                    add_file(&mut archive, file, &entry.destination, options)?;
                }
                Err(Lost::Outside) => return Err(outside(&entry.source)),
                Ok(Thing::Link(..)) | Err(Lost::Said(_)) => continue,
            }
            break;
        }
    }
    let mut file = archive.finish().map_err(failed)?.into_inner().map_err(failed)?;
    file.rewind().map_err(failed)?;
    Ok(file)
}

/// How many folders in one another go in a zip file.
const MOST_FOLDERS: usize = 100;

/// Adds what is in a folder under `prefix` : the files, the folders with what is in them, and the links as the
/// links they are. The zip file which is being written (`skip`, its name) is no part of it.
fn add_folder<W: Write + Seek>(
    archive: &mut ZipWriter<W>,
    folder: &Folder,
    prefix: &str,
    skip: &str,
    depth: usize,
) -> Outcome<()> {
    if depth > MOST_FOLDERS {
        return Err(Thrown::exception(format!("A zip file takes {MOST_FOLDERS} folders in one another, and no more.")));
    }
    for name in folder.names().map_err(failed)? {
        if name == skip {
            continue;
        }
        // (What went away meanwhile is left out.)
        let Ok(Some(thing)) = folder.thing(&name) else { continue };
        let name = format!("{prefix}/{}", name.to_string_lossy());
        let options = |about: &About| options_of(about.modified, about.rights, about.length);
        match thing {
            Thing::Folder(folder, about) => {
                let options = options(&about).compression_method(CompressionMethod::Stored);
                archive.add_directory(entry_name(&name)?, options).map_err(failed)?;
                add_folder(archive, &folder, &name, skip, depth + 1)?;
            }
            Thing::File(file, about) => add_file(archive, file, &name, options(&about))?,
            Thing::Link(to, about) => {
                archive.add_symlink(entry_name(&name)?, to.to_string_lossy(), options(&about)).map_err(failed)?;
            }
        }
    }
    Ok(())
}

fn add_file<W: Write + Seek>(
    archive: &mut ZipWriter<W>,
    mut file: std::fs::File,
    name: &str,
    options: SimpleFileOptions,
) -> Outcome<()> {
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

    /// What code which worked with one folder of the uploads asked for.
    async fn opened(uploads: &Path, wanted: Wanted) -> Outcome<Option<Sending>> {
        open(&[uploads.to_path_buf()], wanted).await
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

    /// The files of a form as it was read : `(field, name, text)`, written to the folder every form is written to.
    fn sent_files(uploads: &Path, files: &[(&str, &str, &str)]) -> bson::Document {
        std::fs::create_dir_all(uploads).expect("the folder");
        let mut sent = bson::Document::new();
        for (field, name, text) in files {
            let mut file = uploaded(&uploads.display().to_string(), field, name);
            let filename = format!("{:032x}", name.bytes().fold(7_u64, |sum, byte| sum * 31 + u64::from(byte)));
            std::fs::write(uploads.join(&filename), text).expect("a file");
            let of_file = file.as_document_mut().expect("a file");
            of_file.insert("path", uploads.join(&filename).display().to_string());
            of_file.insert("filename", filename);
            match sent.get_mut(*field) {
                Some(Bson::Array(list)) => list.push(file),
                _ => {
                    sent.insert(*field, vec![file]);
                }
            }
        }
        sent
    }

    fn account(letter: char) -> bson::oid::ObjectId {
        bson::oid::ObjectId::parse_str(letter.to_string().repeat(24)).expect("an id")
    }

    #[tokio::test]
    async fn the_files_of_a_form_are_handed_to_the_account_whose_code_reads_them() {
        let folder = tempfile::tempdir().expect("a folder");
        let uploads = folder_of(folder.path());
        let mut sent =
            sent_files(&uploads, &[("files", "a.txt", "one"), ("files", "b.txt", "two"), ("files7", "c", "3")]);
        // Something which is no list of files is left as it is.
        sent.insert("note", "text");
        let before = sent.clone();
        let own = own_folder(&uploads, account('a'));
        assert_eq!(own, uploads.join("aaaaaaaaaaaaaaaaaaaaaaaa"));

        hand_over(&mut sent, &own).await.expect("handed over");
        for (field, at, text) in [("files", 0, "one"), ("files", 1, "two"), ("files7", 0, "3")] {
            let file =
                |of: &bson::Document| of.get_array(field).expect("files")[at].as_document().expect("a file").clone();
            let (was, now) = (file(&before), file(&sent));
            let name = was.get_str("filename").expect("a name");
            assert_eq!(now.get_str("path").ok(), Some(own.join(name).display().to_string().as_str()));
            assert_eq!(now.get_str("destination").ok(), Some(own.display().to_string().as_str()));
            assert_eq!(std::fs::read_to_string(own.join(name)).expect("the file"), text);
            assert!(!uploads.join(name).exists(), "it is in one place");
            // Nothing else of a file changes.
            let rest = |file: &bson::Document| {
                let mut file = file.clone();
                file.remove("path");
                file.remove("destination");
                file
            };
            assert_eq!(rest(&was), rest(&now));
        }
        assert_eq!(sent.get("note"), before.get("note"));
        // A file which is gone can not be handed over.
        let mut gone = before.clone();
        assert!(hand_over(&mut gone, &own).await.is_err());
        // No files : nothing to do.
        hand_over(&mut bson::Document::new(), &own).await.expect("nothing to do");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn code_on_the_machine_of_the_server_finds_the_files_of_a_form_where_it_looks_for_them() {
        let folder = tempfile::tempdir().expect("a folder");
        let uploads = folder_of(folder.path());
        let mut sent = sent_files(&uploads, &[("files", "a.txt", "one")]);
        let own = own_folder(&uploads, account('a'));
        hand_over(&mut sent, &own).await.expect("handed over");
        let name = sent.get_array("files").expect("files")[0].as_document().expect("a file").get_str("filename");
        let name = name.expect("a name").to_owned();
        let of_account = doc! { "body": { "files": sent.get("files").cloned().expect("files"), "note": "x" } };
        // As the code of a sandbox has them, which hands them on to an API on the machine of the server.
        let mut of_sandbox = of_account.clone();
        let here = own.display().to_string();
        move_uploaded(&mut of_sandbox, |path| {
            path.strip_prefix(&here).map(|rest| format!("/opt/am/work/uploads{rest}"))
        });
        for request in [&of_account, &of_sandbox] {
            let mut moved = request.clone();
            let places = for_the_machine(&mut moved, &uploads, &own);
            let file = moved.get_document("body").expect("a body").get_array("files").expect("files")[0].clone();
            let file = file.as_document().expect("a file");
            assert_eq!(file.get_str("path").ok(), Some(uploads.join(&name).display().to_string().as_str()));
            assert_eq!(file.get_str("destination").ok(), Some(uploads.display().to_string().as_str()));
            assert_eq!(std::fs::read_to_string(uploads.join(&name)).expect("the file"), "one");
            assert_eq!(std::fs::read_to_string(own.join(&name)).expect("the file"), "one", "it stays where it was");
            // The way back is where each was before.
            move_uploaded(&mut moved, |path| {
                places.iter().find(|(now, _)| now == path).map(|(_, before)| before.clone())
            });
            assert_eq!(&moved, request);
        }

        // What a body says of files by itself is nothing the account does not have : no other name, no other folder.
        let other = own_folder(&uploads, account('b'));
        std::fs::create_dir_all(&other).expect("a folder");
        let secret = "0123456789abcdef0123456789abcdef";
        std::fs::write(other.join(secret), "secret").expect("a file");
        std::fs::write(own.join("report.pdf"), "own").expect("a file");
        std::os::unix::fs::symlink(other.join(secret), own.join("fedcba9876543210fedcba9876543210")).expect("a link");
        for path in [
            own.join("report.pdf").display().to_string(),
            own.join(secret).display().to_string(),
            own.join("fedcba9876543210fedcba9876543210").display().to_string(),
            other.join(secret).display().to_string(),
            format!("{}/../{}/{secret}", own.display(), account('b').to_hex()),
            "/etc/passwd".to_owned(),
            format!("{}x/{secret}", own.display()),
        ] {
            let mut forged = doc! { "body": { "files": [{ "path": path.clone() }] } };
            let before = forged.clone();
            assert!(for_the_machine(&mut forged, &uploads, &own).is_empty(), "{path}");
            assert_eq!(forged, before, "{path}");
        }
        assert!(!uploads.join(secret).exists() && !uploads.join("report.pdf").exists());
        // Without files nothing is looked for.
        assert!(for_the_machine(&mut doc! { "body": { "note": "x" } }, &uploads, &own).is_empty());
    }

    #[test]
    fn the_folder_of_an_account_in_use_stays_when_it_is_empty() {
        let folder = tempfile::tempdir().expect("a folder");
        let uploads = folder_of(folder.path());
        let (used, idle) = (own_folder(&uploads, account('a')), own_folder(&uploads, account('b')));
        for folder in [&used, &idle, &uploads.join("job")] {
            std::fs::create_dir_all(folder).expect("a folder");
            std::fs::write(folder.join("old.txt"), "old").expect("a file");
        }
        std::fs::write(uploads.join("old.zip"), "old").expect("a file");
        let later = SystemTime::now() + Duration::from_secs(3600);
        sweep(&uploads, Duration::from_secs(1800), later, &|name| name == account('a').to_hex() || name == "job");
        assert!(used.is_dir() && std::fs::read_dir(&used).expect("the folder").count() == 0);
        // The one of an account without sandboxes goes, and so does a folder which is of no account.
        let left: Vec<_> = std::fs::read_dir(&uploads).expect("the folder").filter_map(Result::ok).collect();
        assert_eq!(left.len(), 1, "{left:?}");
        // No folder of the uploads : nothing to do.
        sweep(&folder.path().join("none"), Duration::from_secs(1800), later, &|_| true);
    }

    #[tokio::test]
    async fn an_answer_is_looked_for_in_the_folders_the_code_worked_with() {
        let folder = tempfile::tempdir().expect("a folder");
        let uploads = folder_of(folder.path());
        let (own, other) = (own_folder(&uploads, account('a')), own_folder(&uploads, account('b')));
        for (folder, text) in [(&own, "own"), (&uploads, "of the server"), (&other, "of another")] {
            std::fs::create_dir_all(folder.join("both")).expect("a folder");
            std::fs::write(folder.join("report.txt"), text).expect("a file");
            std::fs::write(folder.join("both/1.txt"), text).expect("a file");
        }
        std::fs::write(uploads.join("server.txt"), "of the server").expect("a file");
        let one = |named: &str| Wanted::of(&bson!({ FILE: named })).expect("no error").expect("a file");
        let account_only = [own.clone()];
        let both = [own.clone(), uploads.clone()];

        // Code of a sandbox answers with a file of its account, and with no other one, however it names it.
        let sending = open(&account_only, one("report.txt")).await.expect("opened").expect("there");
        assert_eq!(bytes_of(sending).await, b"own");
        until(|| !own.join("report.txt").exists()).await;
        assert!(open(&account_only, one("server.txt")).await.expect("no error").is_none());
        for named in [format!("../{}/report.txt", account('b').to_hex()), "../report.txt".to_owned()] {
            assert!(open(&account_only, one(&named)).await.is_err(), "{named}");
        }
        // Of code at both places, the first folder which has the file gives it, and only that file goes.
        let sending = open(&both, one("report.txt")).await.expect("opened").expect("there");
        assert_eq!(bytes_of(sending).await, b"of the server");
        until(|| !uploads.join("report.txt").exists()).await;

        // A zip file of what each of them has.
        let wanted =
            Wanted::of(&bson!({ PATHS: ["both", "server.txt", "none.txt"] })).expect("no error").expect("a zip");
        let sending = open(&both, wanted).await.expect("opened").expect("made");
        let entries = entries_of(&bytes_of(sending).await);
        let read: Vec<(&str, &str)> =
            entries.iter().map(|(name, text)| (name.as_str(), std::str::from_utf8(text).expect("a text"))).collect();
        assert_eq!(read, [("both/1.txt", "own"), ("server.txt", "of the server")]);
        until(|| !own.join("both").exists() && !uploads.join("server.txt").exists()).await;
        assert_eq!(std::fs::read(other.join("report.txt")).expect("kept"), b"of another");
        assert!(other.join("both/1.txt").exists());
        // No folder at all : no answer.
        assert!(open(&[], one("report.txt")).await.expect("no error").is_none());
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
        let sending =
            opened(&uploads, wanted.expect("no error").expect("a file")).await.expect("opened").expect("there");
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
        let place = to_write(&uploads, "uploads/new/deep/file.bin").await.expect("a place");
        assert_eq!(place, PathBuf::from("new/deep/file.bin"));
        assert!(uploads.join("new/deep").is_dir() && !uploads.join("new/deep/file.bin").exists());
        // A file which is there gives way, a folder does not.
        std::fs::write(uploads.join("new/deep/file.bin"), "old").expect("a file");
        assert!(to_write(&uploads, "new/deep/file.bin").await.is_ok());
        write_new(&uploads, "on-its-way.part".to_owned(), b"newer".to_vec()).await.expect("written");
        assert_eq!(put(&uploads, "on-its-way.part", &place).await.expect("in its place"), 5);
        assert_eq!(std::fs::read(uploads.join("new/deep/file.bin")).expect("the file"), b"newer");
        assert!(!uploads.join("on-its-way.part").exists());
        let Err(Thrown::Errors(errors)) = to_write(&uploads, "new/deep").await else { panic!("a folder is no file") };
        assert_eq!(errors[0], doc! { "code": 400, "message": "'new/deep' is no file." });
        let Err(Thrown::Errors(errors)) = to_write(&uploads, "../out.bin").await else { panic!("outside") };
        assert_eq!(errors[0], doc! { "code": 400, "message": "'../out.bin' is not in the folder of the uploads." });
        // To read : the file, and only a file.
        let found = to_read(&uploads, "new/deep/file.bin").await.expect("the file");
        assert_eq!((found.name.as_str(), found.length), ("file.bin", 5));
        assert_eq!(found.read().await.expect("read"), b"newer");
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
        assert!(opened(&uploads, wanted()).await.expect("no error").is_none());
        std::fs::create_dir_all(&uploads).expect("the folder");
        std::fs::write(uploads.join("kept.txt"), "kept").expect("a file");
        assert!(opened(&uploads, wanted()).await.expect("no error").is_none());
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
        let sending =
            opened(&uploads, wanted.expect("no error").expect("a file")).await.expect("opened").expect("there");
        assert_eq!(sending.headers()[0].1, b"report.pdf");
        drop(sending);
        // A file nobody waits for any more is removed as one which went out.
        until(|| !uploads.join("docs/1234_report.pdf").exists()).await;

        // Without a name of its own the file goes by its own.
        std::fs::write(uploads.join("docs/1234_report.pdf"), "pdf").expect("a file");
        let wanted = Wanted::of(&bson!({ FILE: "docs/1234_report.pdf" }));
        let sending =
            opened(&uploads, wanted.expect("no error").expect("a file")).await.expect("opened").expect("there");
        assert_eq!(sending.headers()[0].1, b"1234_report.pdf");

        // A name no header carries : nothing goes out, and the file stays.
        std::fs::write(uploads.join("kept.txt"), "kept").expect("a file");
        let wanted = Wanted::of(&bson!({ FILE: "kept.txt", NAME: "ગુજરાતી.txt" }));
        let refused = opened(&uploads, wanted.expect("no error").expect("a file")).await.expect_err("refused");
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
            let refused = message_of(opened(&uploads, wanted).await.expect_err("refused"));
            assert_eq!(refused, format!("'{named}' is not in the folder of the uploads."));
            let wanted = Wanted::of(&bson!({ PATHS: [named] })).expect("no error").expect("a zip file");
            let refused = message_of(opened(&uploads, wanted).await.expect_err("refused"));
            assert_eq!(refused, format!("'{named}' is not in the folder of the uploads."));
        }
        // A folder is no file.
        let wanted = Wanted::of(&bson!({ FILE: "docs" })).expect("no error").expect("a file");
        let refused = message_of(opened(&uploads, wanted).await.expect_err("refused"));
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
            let refused = message_of(opened(&uploads, wanted).await.expect_err("refused"));
            assert_eq!(refused, format!("'{named}' is not in the folder of the uploads."));
        }
        let wanted = Wanted::of(&bson!({ PATHS: ["way-out"] })).expect("no error").expect("a zip file");
        assert!(opened(&uploads, wanted).await.is_err());

        // What is removed afterwards : the link, never what it leads to.
        let cleanup = bson!(["way-out/secret.txt", "way-out", "link.txt"]);
        let wanted = Wanted::of(&bson!({ PATHS: ["docs"], NAME: "docs.zip", CLEANUP: cleanup }));
        let sending =
            opened(&uploads, wanted.expect("no error").expect("a zip file")).await.expect("opened").expect("made");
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
            opened(&uploads, wanted.expect("no error").expect("a zip file")).await.expect("opened").expect("made");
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
        let sending = opened(&uploads, wanted).await.expect("opened").expect("made");
        let name = String::from_utf8(sending.headers()[0].1.clone()).expect("a text");
        assert!(name.starts_with("downloads-20") && name.ends_with("Z.zip"), "{name}");
        assert_eq!(name.len(), "downloads-2026-10-04T13:58:45.123Z.zip".len());
        assert!(entries_of(&bytes_of(sending).await).is_empty());
        until(|| std::fs::read_dir(&uploads).is_ok_and(|left| left.count() == 0)).await;

        // The whole folder : the zip file which is written is no part of itself, and the folder stays.
        std::fs::write(uploads.join("a.txt"), "a").expect("a file");
        let wanted = Wanted::of(&doc! { PATHS: [{ "fsSource": "", "archiveDestination": "all" }] }.into());
        let sending =
            opened(&uploads, wanted.expect("no error").expect("a zip file")).await.expect("opened").expect("made");
        let names: Vec<String> = entries_of(&bytes_of(sending).await).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["all/a.txt"]);
        until(|| std::fs::read_dir(&uploads).is_ok_and(|left| left.count() == 1)).await;
        assert!(uploads.join("a.txt").exists());
    }
}
