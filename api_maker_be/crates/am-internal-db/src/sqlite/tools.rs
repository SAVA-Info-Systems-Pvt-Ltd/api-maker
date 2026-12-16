//! The tools of an embedded store : its online backup, its checks, its compaction, the mark of a move, its format.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use rusqlite::types::Value;
use rusqlite::{Connection, OpenFlags};
use sha2::Digest as _;

pub use super::engine::Checked;
use super::schema::{self, sql_error};
use super::{SqliteBackend, in_write, quick_check, run_pragma};
use crate::{Error, Result};

/// A backup of an embedded store : one file, which opens as a store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    /// The file of the copy.
    pub file: PathBuf,
    /// Its size, in bytes.
    pub bytes: u64,
    /// The SHA-256 of the file, in hex.
    pub sha256: String,
}

/// The size of a file, and its SHA-256 in hex.
///
/// # Errors
///
/// A file which can not be read.
pub fn hash_file(path: &Path) -> Result<(u64, String)> {
    let mut file = std::fs::File::open(path)
        .map_err(|error| Error::store(format!("{} can not be read : {error}", path.display())))?;
    let mut hasher = sha2::Sha256::new();
    let mut buffer = vec![0_u8; 1 << 20];
    let mut bytes = 0_u64;
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| Error::store(format!("{} can not be read : {error}", path.display())))?;
        if read == 0 {
            break;
        }
        bytes += u64::try_from(read).unwrap_or(0);
        hasher.update(&buffer[..read]);
    }
    Ok((bytes, hex::encode(hasher.finalize())))
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn file_size(path: &Path) -> u64 {
    let wal = with_suffix(path, "-wal");
    [path, wal.as_path()].iter().filter_map(|path| std::fs::metadata(path).ok()).map(|metadata| metadata.len()).sum()
}

/// The format of the file of an embedded store, read without opening it as a store : `None` when the file is no
/// store of API Maker.
///
/// # Errors
///
/// A file which can not be read.
pub fn file_format(path: &Path) -> Result<Option<i64>> {
    let connection =
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
            .map_err(|error| super::open_error(path, error))?;
    let ours: i64 = connection
        .query_row("SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name = 'am_store_info'", [], |row| {
            row.get(0)
        })
        .map_err(|error| super::open_error(path, error))?;
    if ours == 0 {
        return Ok(None);
    }
    Ok(match schema::info_value(&connection, "format")? {
        Some(Value::Integer(format)) => Some(format),
        _ => None,
    })
}

impl SqliteBackend {
    /// Copies the store into one file while it runs : SQLite's online backup in one step (one snapshot, which writes
    /// never restart), the copy checked, then named. A file which is there already is never overwritten.
    pub(crate) async fn backup(&self, to: &Path) -> Result<Backup> {
        if to.exists() {
            return Err(Error::store(format!("{} is there already : a backup never overwrites a file", to.display())));
        }
        if let Some(folder) = to.parent().filter(|folder| !folder.as_os_str().is_empty()) {
            std::fs::create_dir_all(folder)
                .map_err(|error| Error::store(format!("the folder {} can not be made : {error}", folder.display())))?;
        }
        let target = to.to_path_buf();
        let partial = with_suffix(to, ".partial");
        self.on_reader(false, move |conn| {
            let _ = std::fs::remove_file(&partial);
            let copied = (|| {
                let mut copy = Connection::open(&partial).map_err(sql_error)?;
                {
                    let backup = rusqlite::backup::Backup::new(&conn.sql, &mut copy).map_err(sql_error)?;
                    match backup.step(-1).map_err(sql_error)? {
                        rusqlite::backup::StepResult::Done => {}
                        other => return Err(Error::store(format!("the backup stopped : {other:?}"))),
                    }
                }
                // One file, with no WAL beside it.
                copy.query_row("PRAGMA journal_mode = DELETE", [], |_| Ok(())).map_err(sql_error)?;
                let problems = quick_check(&copy, "PRAGMA quick_check(10)")?;
                if !problems.is_empty() {
                    return Err(Error::store(format!("the copy is damaged : {}", problems.join(" ; "))));
                }
                Ok(())
            })();
            if let Err(error) = copied {
                let _ = std::fs::remove_file(&partial);
                return Err(error);
            }
            std::fs::rename(&partial, &target)
                .map_err(|error| Error::store(format!("the copy could not be named {} : {error}", target.display())))?;
            let (bytes, sha256) = hash_file(&target)?;
            Ok(Backup { file: target, bytes, sha256 })
        })
        .await
    }

    /// SQLite's `integrity_check`, then every document against its `_id` and every key of an index against the
    /// documents.
    pub(crate) async fn check(&self) -> Result<Checked> {
        self.on_reader(true, |conn| {
            let integrity = quick_check(&conn.sql, "PRAGMA integrity_check(100)")?;
            let mut checked = super::engine::check(conn)?;
            checked.problems.splice(0..0, integrity);
            Ok(checked)
        })
        .await
    }

    /// SQLite's `VACUUM` : the file gets back the space of removed documents. The sizes before and after.
    pub(crate) async fn compact(&self) -> Result<(u64, u64)> {
        let path = self.path().to_path_buf();
        self.on_writer(move |conn| {
            let before = file_size(&path);
            conn.sql.execute_batch("VACUUM").map_err(sql_error)?;
            run_pragma(&conn.sql, "PRAGMA wal_checkpoint(TRUNCATE)")?;
            conn.forget_catalog();
            Ok((before, file_size(&path)))
        })
        .await
    }

    /// Marks the store as moved to another one (`None` removes the mark) : a server started on it stops and says
    /// where the data went. The URL is kept without its password.
    pub(crate) async fn mark_moved(&self, to: Option<String>) -> Result<()> {
        self.on_writer(move |conn| {
            in_write(conn, |conn| match &to {
                Some(to) => schema::set_info(&conn.sql, "movedTo", &Value::Text(crate::url::without_password(to))),
                None => conn
                    .sql
                    .execute("DELETE FROM am_store_info WHERE key = 'movedTo'", [])
                    .map(|_| ())
                    .map_err(sql_error),
            })
        })
        .await
    }
}
