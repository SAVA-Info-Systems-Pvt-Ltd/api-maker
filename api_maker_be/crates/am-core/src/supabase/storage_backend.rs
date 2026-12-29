//! Where the bytes of Storage are kept : a folder of this machine (`[storage] backend = "folder"`, the default), or a
//! bucket of S3 or of a store which speaks its language (`backend = "s3"`, with `[storage.s3]`) : Amazon S3,
//! Cloudflare R2, Backblaze B2, Wasabi, DigitalOcean Spaces, MinIO, the bucket of a self-hosted Supabase.
//!
//! One file (or object) per version, at `<bucket>/<name>/<version>`, as Storage keeps them : the version of the row of
//! `storage.objects` names the bytes. `[storage.s3] prefix` puts the objects below a folder of the bucket : Storage
//! keeps its own at `<tenant id>/<bucket>/<name>/<version>`, so a self-hosted Supabase's bucket is read as it is with
//! `prefix = "<tenant id>/"`, and nothing is copied. A row without a version (an old Supabase) names
//! `<bucket>/<name>`.
//!
//! The project's folder (`[storage] folder`, else `api_maker/data/storage`) stays for what is no file of a bucket :
//! uploads in progress (TUS, S3 in parts) and the images made by transformations.

use std::path::{Path, PathBuf};

use am_supabase::config::Project;
use serde_json::{Value, json};
use sha2::Digest as _;
use tokio_util::sync::CancellationToken;

use crate::s3::{Bucket, Holder, S3Error, UploadOptions};

/// The largest object read in one request : a larger one comes into a file of the folder first.
const READ_WHOLE: u64 = 16 * 1024 * 1024;
/// The most objects a bucket which is deleted may hold in S3.
const MOST_LISTED: usize = 1_000_000;

/// Why bytes could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unread {
    /// No file or object for that version.
    Missing,
    /// The store, the disk, or the way failed.
    Failed(String),
}

/// A bucket of S3 the bytes go to.
#[derive(Debug)]
pub struct S3Place {
    /// Where the bucket is, and its keys.
    pub bucket: Bucket,
    /// A folder of the bucket the objects are below : empty, or ending with `/`.
    pub prefix: String,
    /// The driver of the requests : made at the first one.
    holder: Holder,
}

/// Where the bytes of Storage are kept.
#[derive(Debug)]
pub enum Backend {
    /// A folder : `<folder>/<bucket>/<name>/<version>`.
    Folder(PathBuf),
    /// A bucket of S3 : `<prefix><bucket>/<name>/<version>`.
    S3(Box<S3Place>),
}

/// The place of a version of an object, below the folder or the prefix : `<bucket>/<name>/<version>`
/// (`<bucket>/<name>` for no version). `None` when a part could climb out of its place, or is none. A name may end with a `/`
/// (`photos/`, a folder some clients make), as in Storage.
#[must_use]
pub fn place(bucket: &str, name: &str, version: &str) -> Option<String> {
    let unsafe_part = |part: &str| {
        part.trim_matches('/').is_empty()
            || part.split('/').any(|piece| piece == ".." || piece == ".")
            || part.chars().any(char::is_control)
    };
    if unsafe_part(bucket) || unsafe_part(name) || bucket.contains('/') {
        return None;
    }
    if version.is_empty() {
        return Some(format!("{bucket}/{name}"));
    }
    if version.contains('/') || version == "." || version == ".." {
        return None;
    }
    Some(format!("{bucket}/{name}/{version}"))
}

/// The longest name of a file or a folder of a file system, in bytes.
const LONGEST: usize = 255;

/// The path of a place below a folder. A piece of a name which is longer than file systems take (Supabase keeps its files in a
/// bucket, where a whole name may have 1024 bytes) is kept by its beginning and its hash.
fn below(folder: &Path, at: &str) -> PathBuf {
    if at.split('/').all(|piece| piece.len() <= LONGEST) {
        return folder.join(at);
    }
    let mut path = folder.to_path_buf();
    for piece in at.split('/') {
        if piece.len() <= LONGEST {
            path.push(piece);
        } else {
            let hash = hex::encode(sha2::Sha256::digest(piece.as_bytes()));
            let most = LONGEST - hash.len() - 1;
            let end = (0..=most).rev().find(|end| piece.is_char_boundary(*end)).unwrap_or(0);
            path.push(format!("{}~{hash}", &piece[..end]));
        }
    }
    path
}

/// A text setting of `[storage.s3]`, empty ones none.
fn s3_text(project: &Project, key: &str) -> Option<String> {
    project.text(&format!("storage.s3.{key}")).map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned)
}

impl Backend {
    /// The backend the settings name : `[storage] backend` (`"folder"`, the default, or `"s3"` with `[storage.s3]`).
    /// `folder` is where the project keeps its own files of Storage.
    ///
    /// # Errors
    ///
    /// A backend of another name, or settings of S3 which name no bucket or no keys.
    pub fn of(project: &Project, folder: &Path) -> Result<Self, String> {
        let kind = project.text("storage.backend").map(|kind| kind.trim().to_ascii_lowercase());
        match kind.as_deref() {
            None | Some("" | "folder" | "file" | "local") => Ok(Self::Folder(folder.to_path_buf())),
            Some("s3") => {
                let missing = |key: &str, what: &str| format!("[storage.s3] {key} is missing : {what}.");
                let name =
                    s3_text(project, "bucket").ok_or_else(|| missing("bucket", "the bucket the files are kept in"))?;
                let region = s3_text(project, "region").unwrap_or_else(|| "us-east-1".to_owned());
                let endpoint = s3_text(project, "endpoint")
                    .unwrap_or_else(|| format!("https://s3.{region}.amazonaws.com"))
                    .trim_end_matches('/')
                    .to_owned();
                if !(endpoint.starts_with("https://") || endpoint.starts_with("http://")) {
                    return Err(format!("[storage.s3] endpoint begins with https:// or http:// : \"{endpoint}\"."));
                }
                let access_key = s3_text(project, "access_key_id")
                    .ok_or_else(|| missing("access_key_id", "the access key of the bucket, as \"env(NAME)\""))?;
                let secret_key = s3_text(project, "secret_access_key")
                    .ok_or_else(|| missing("secret_access_key", "its secret, as \"env(NAME)\""))?;
                let session_token = s3_text(project, "session_token");
                let mut prefix = s3_text(project, "prefix").unwrap_or_default().trim_matches('/').to_owned();
                if !prefix.is_empty() {
                    if prefix.split('/').any(|piece| piece == ".." || piece == "." || piece.is_empty()) {
                        return Err(format!("[storage.s3] prefix is a folder of the bucket : \"{prefix}\"."));
                    }
                    prefix.push('/');
                }
                let path_style = project.flag("storage.s3.force_path_style").unwrap_or(false);
                let bucket = Bucket {
                    endpoint,
                    region,
                    name,
                    path_style,
                    keys: crate::s3::sign::Keys { access_key, secret_key, session_token },
                };
                Ok(Self::S3(Box::new(S3Place { bucket, prefix, holder: Holder::default() })))
            }
            Some(other) => Err(format!("[storage] backend is \"folder\" or \"s3\", not \"{other}\".")),
        }
    }

    /// What the backend is, for the panel and `doctor` : never a key.
    #[must_use]
    pub fn describe(&self) -> Value {
        match self {
            Self::Folder(folder) => json!({ "kind": "folder", "folder": folder.to_string_lossy() }),
            Self::S3(s3) => json!({
                "kind": "s3",
                "bucket": s3.bucket.name,
                "endpoint": s3.bucket.endpoint,
                "region": s3.bucket.region,
                "prefix": s3.prefix,
                "pathStyle": s3.bucket.path_style,
            }),
        }
    }

    /// The bytes of a version.
    ///
    /// # Errors
    ///
    /// [`Unread::Missing`] when there are none, else what failed.
    pub async fn read(&self, bucket: &str, name: &str, version: &str) -> Result<Vec<u8>, Unread> {
        let at = place(bucket, name, version).ok_or(Unread::Missing)?;
        match self {
            Self::Folder(folder) => tokio::fs::read(below(folder, &at)).await.map_err(|error| match error.kind() {
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory => Unread::Missing,
                _ if below(folder, &at).is_dir() => Unread::Missing,
                _ => Unread::Failed(error.to_string()),
            }),
            Self::S3(s3) => s3.read(&at).await,
        }
    }

    /// Some of the bytes of a version, from the first of the two to the second one : the rest is not read.
    ///
    /// # Errors
    ///
    /// [`Unread::Missing`] when there are none, else what failed : a file which ends before its part does, too.
    pub async fn read_part(
        &self,
        bucket: &str,
        name: &str,
        version: &str,
        (first, last): (u64, u64),
    ) -> Result<Vec<u8>, Unread> {
        let at = place(bucket, name, version).ok_or(Unread::Missing)?;
        let wanted = usize::try_from(last - first + 1).map_err(|error| Unread::Failed(error.to_string()))?;
        let part = match self {
            Self::Folder(folder) => {
                use tokio::io::{AsyncReadExt as _, AsyncSeekExt as _};
                let failed = |error: std::io::Error| match error.kind() {
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory => Unread::Missing,
                    _ => Unread::Failed(error.to_string()),
                };
                let mut file = tokio::fs::File::open(below(folder, &at)).await.map_err(failed)?;
                file.seek(std::io::SeekFrom::Start(first)).await.map_err(failed)?;
                let mut part = Vec::with_capacity(wanted);
                file.take(last - first + 1).read_to_end(&mut part).await.map_err(failed)?;
                part
            }
            Self::S3(s3) => s3.read_part(&at, first, last).await?,
        };
        if part.len() == wanted { Ok(part) } else { Err(Unread::Failed(format!("{at} is shorter than its row says"))) }
    }

    /// Whether the bytes of a version are kept.
    ///
    /// # Errors
    ///
    /// The store could not be asked.
    pub async fn has(&self, bucket: &str, name: &str, version: &str) -> Result<bool, String> {
        let Some(at) = place(bucket, name, version) else { return Ok(false) };
        match self {
            Self::Folder(folder) => {
                Ok(tokio::fs::metadata(below(folder, &at)).await.is_ok_and(|found| found.is_file()))
            }
            Self::S3(s3) => {
                let driver = s3.driver()?;
                s3.bucket.head(&driver, &s3.key(&at)).await.map(|found| found.is_some()).map_err(|error| said(&error))
            }
        }
    }

    /// Keeps the bytes of a version.
    ///
    /// # Errors
    ///
    /// A name which is no place, the disk or the store refused them.
    pub async fn write(&self, bucket: &str, name: &str, version: &str, bytes: &[u8], kind: &str) -> Result<(), String> {
        let at = place(bucket, name, version).ok_or_else(|| "The object name is invalid".to_owned())?;
        match self {
            Self::Folder(folder) => {
                let file = below(folder, &at);
                if let Some(parent) = file.parent() {
                    tokio::fs::create_dir_all(parent).await.map_err(|error| error.to_string())?;
                }
                tokio::fs::write(&file, bytes).await.map_err(|error| error.to_string())
            }
            Self::S3(s3) => {
                let driver = s3.driver()?;
                s3.bucket
                    .put(&driver, &s3.key(&at), bytes.to_vec(), content_type(kind))
                    .await
                    .map(|_| ())
                    .map_err(|error| said(&error))
            }
        }
    }

    /// Keeps the bytes of a file of this machine as a version : the file is moved into the folder, or sent to the
    /// bucket (in parts when it is large) and removed.
    ///
    /// # Errors
    ///
    /// A name which is no place, the disk or the store refused it.
    pub async fn write_file(
        &self,
        bucket: &str,
        name: &str,
        version: &str,
        file: &Path,
        kind: &str,
    ) -> Result<(), String> {
        let at = place(bucket, name, version).ok_or_else(|| "The object name is invalid".to_owned())?;
        match self {
            Self::Folder(folder) => {
                let target = below(folder, &at);
                if let Some(parent) = target.parent() {
                    tokio::fs::create_dir_all(parent).await.map_err(|error| error.to_string())?;
                }
                if tokio::fs::rename(file, &target).await.is_err() {
                    // Another disk : copied, then removed.
                    tokio::fs::copy(file, &target).await.map_err(|error| error.to_string())?;
                    let _ = tokio::fs::remove_file(file).await;
                }
                Ok(())
            }
            Self::S3(s3) => {
                let driver = s3.driver()?;
                let options = UploadOptions { headers: content_type(kind), ..UploadOptions::default() };
                let sent = s3
                    .bucket
                    .upload_file(&driver, &s3.key(&at), file, &options, &|_, _| {}, &CancellationToken::new())
                    .await
                    .map(|_| ())
                    .map_err(|error| said(&error));
                let _ = tokio::fs::remove_file(file).await;
                sent
            }
        }
    }

    /// Removes the bytes of a version : bytes which are not there are no error.
    ///
    /// # Errors
    ///
    /// The disk or the store refused it.
    pub async fn remove(&self, bucket: &str, name: &str, version: &str) -> Result<(), String> {
        let Some(at) = place(bucket, name, version) else { return Ok(()) };
        match self {
            Self::Folder(folder) => match tokio::fs::remove_file(below(folder, &at)).await {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(error.to_string()),
            },
            Self::S3(s3) => {
                let driver = s3.driver()?;
                s3.bucket.delete(&driver, &s3.key(&at)).await.map_err(|error| said(&error))
            }
        }
    }

    /// Copies the bytes of a version to another place.
    ///
    /// # Errors
    ///
    /// No bytes at `from`, or the disk or the store refused the copy.
    pub async fn copy(&self, from: (&str, &str, &str), to: (&str, &str, &str), kind: &str) -> Result<(), Unread> {
        let source = place(from.0, from.1, from.2).ok_or(Unread::Missing)?;
        let target = place(to.0, to.1, to.2).ok_or_else(|| Unread::Failed("The object name is invalid".to_owned()))?;
        match self {
            Self::Folder(folder) => {
                let (source, target) = (below(folder, &source), below(folder, &target));
                if !source.is_file() {
                    return Err(Unread::Missing);
                }
                if let Some(parent) = target.parent() {
                    tokio::fs::create_dir_all(parent).await.map_err(|error| Unread::Failed(error.to_string()))?;
                }
                tokio::fs::copy(source, target).await.map(|_| ()).map_err(|error| Unread::Failed(error.to_string()))
            }
            Self::S3(_) => {
                let bytes = self.read(from.0, from.1, from.2).await?;
                self.write(to.0, to.1, to.2, &bytes, kind).await.map_err(Unread::Failed)
            }
        }
    }

    /// Moves the bytes of a version to another place.
    ///
    /// # Errors
    ///
    /// No bytes at `from`, or the disk or the store refused the move.
    pub async fn rename(&self, from: (&str, &str, &str), to: (&str, &str, &str), kind: &str) -> Result<(), Unread> {
        match self {
            Self::Folder(folder) => {
                let source = place(from.0, from.1, from.2).ok_or(Unread::Missing)?;
                let target =
                    place(to.0, to.1, to.2).ok_or_else(|| Unread::Failed("The object name is invalid".to_owned()))?;
                let (source, target) = (below(folder, &source), below(folder, &target));
                if !source.is_file() {
                    return Err(Unread::Missing);
                }
                if let Some(parent) = target.parent() {
                    tokio::fs::create_dir_all(parent).await.map_err(|error| Unread::Failed(error.to_string()))?;
                }
                tokio::fs::rename(source, target).await.map_err(|error| Unread::Failed(error.to_string()))
            }
            Self::S3(_) => {
                self.copy(from, to, kind).await?;
                self.remove(from.0, from.1, from.2).await.map_err(Unread::Failed)
            }
        }
    }

    /// Removes every version of every object of a bucket.
    ///
    /// # Errors
    ///
    /// The disk or the store refused it.
    pub async fn remove_bucket(&self, bucket: &str) -> Result<(), String> {
        if bucket.is_empty() || bucket.contains('/') || bucket == "." || bucket == ".." {
            return Ok(());
        }
        match self {
            Self::Folder(folder) => match tokio::fs::remove_dir_all(folder.join(bucket)).await {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(error.to_string()),
            },
            Self::S3(s3) => {
                let driver = s3.driver()?;
                let listed = s3
                    .bucket
                    .list_all(&driver, &s3.key(&format!("{bucket}/")), MOST_LISTED)
                    .await
                    .map_err(|error| said(&error))?;
                for object in listed {
                    s3.bucket.delete(&driver, &object.key).await.map_err(|error| said(&error))?;
                }
                Ok(())
            }
        }
    }

    /// Whether the bytes can be kept : the folder can be made, the bucket answers to its keys.
    ///
    /// # Errors
    ///
    /// What is wrong, in words.
    pub async fn check(&self) -> Result<(), String> {
        match self {
            Self::Folder(folder) => tokio::fs::create_dir_all(folder)
                .await
                .map_err(|error| format!("The folder {} can not be made : {error}", folder.display())),
            Self::S3(s3) => {
                let driver = s3.driver()?;
                s3.bucket
                    .check(&driver)
                    .await
                    .map_err(|error| format!("The bucket {} at {} : {error}", s3.bucket.name, s3.bucket.endpoint))
            }
        }
    }
}

/// The header of the type of an object, when there is one.
fn content_type(kind: &str) -> Vec<(String, String)> {
    let kind = kind.trim();
    if kind.is_empty() { Vec::new() } else { vec![("content-type".to_owned(), kind.to_owned())] }
}

/// An error of S3 in words.
fn said(error: &S3Error) -> String {
    error.to_string()
}

impl S3Place {
    /// The key of a place in the bucket.
    fn key(&self, at: &str) -> String {
        format!("{}{at}", self.prefix)
    }

    fn driver(&self) -> Result<std::sync::Arc<crate::s3::Driver>, String> {
        self.holder.driver().map_err(|error| said(&error))
    }

    /// Some of the bytes of an object, a window after the other.
    async fn read_part(&self, at: &str, first: u64, last: u64) -> Result<Vec<u8>, Unread> {
        let driver = self.driver().map_err(Unread::Failed)?;
        let key = self.key(at);
        let mut part = Vec::new();
        let mut from = first;
        while from <= last {
            let to = last.min(from + READ_WHOLE - 1);
            match self.bucket.get_part(&driver, &key, from, to).await {
                Ok(bytes) => part.extend_from_slice(&bytes),
                Err(error) if error.status == 404 => return Err(Unread::Missing),
                Err(error) => return Err(Unread::Failed(said(&error))),
            }
            from = to + 1;
        }
        Ok(part)
    }

    /// The bytes of an object : in one request when it is small, else in windows through a file of the temporary
    /// folder.
    async fn read(&self, at: &str) -> Result<Vec<u8>, Unread> {
        let driver = self.driver().map_err(Unread::Failed)?;
        let key = self.key(at);
        let head = self.bucket.head(&driver, &key).await.map_err(|error| Unread::Failed(said(&error)))?;
        let Some(head) = head else { return Err(Unread::Missing) };
        if head.size <= READ_WHOLE {
            return match self.bucket.get_bytes(&driver, &key, usize::try_from(READ_WHOLE).unwrap_or(usize::MAX)).await {
                Ok(bytes) => Ok(bytes),
                Err(error) if error.status == 404 => Err(Unread::Missing),
                Err(error) => Err(Unread::Failed(said(&error))),
            };
        }
        let file = std::env::temp_dir().join(format!("am-storage-{}", uuid::Uuid::new_v4().simple()));
        let came = self.bucket.download(&driver, &key, &file, &|_, _| {}, &CancellationToken::new()).await;
        let bytes = match came {
            Ok(_) => tokio::fs::read(&file).await.map_err(|error| Unread::Failed(error.to_string())),
            Err(error) if error.status == 404 => Err(Unread::Missing),
            Err(error) => Err(Unread::Failed(said(&error))),
        };
        let _ = tokio::fs::remove_file(&file).await;
        bytes
    }
}

#[cfg(test)]
#[path = "storage_backend_tests.rs"]
mod tests;
