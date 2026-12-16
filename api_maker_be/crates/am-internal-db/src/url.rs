//! The URLs of stores :
//!
//! - `mongodb://user:pass@host:27017/api_maker?replicaSet=rs0`, `mongodb+srv://…` : MongoDB, the database of the path ;
//! - `sqlite:data/api_maker.db` (relative to the folder of API Maker, `--appRoot`), `sqlite:/root/api_maker_data/api_maker.db`
//!   (absolute), `sqlite://…` (the same), `sqlite::memory:` (in memory, for tests).
//!
//! Any other scheme (`postgres://`, `mysql://`…) is refused with a clear message : never a store by surprise.

use std::path::{Path, PathBuf};

use crate::{Error, Result};

/// Where a URL points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A MongoDB connection string.
    MongoDb(String),
    /// An embedded store.
    Sqlite(SqliteLocation),
}

/// Where an embedded store keeps its data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SqliteLocation {
    /// In a file.
    File(PathBuf),
    /// In memory, as long as the store lives (tests).
    Memory,
}

/// Reads a URL of a store.
///
/// # Errors
///
/// An empty URL, an unknown scheme, a `sqlite:` URL without a file.
pub fn parse(url: &str, app_root: Option<&Path>) -> Result<Target> {
    let url = url.trim();
    if url.is_empty() {
        return Err(Error::url(
            "No store of API Maker's data is set : set am__dataStore (sqlite:data/api_maker.db or mongodb://…) or am__mongo_db_connection.",
        ));
    }
    if url.starts_with("mongodb://") || url.starts_with("mongodb+srv://") {
        return Ok(Target::MongoDb(url.to_owned()));
    }
    if let Some(rest) = url.strip_prefix("sqlite:") {
        let rest = rest.strip_prefix("//").unwrap_or(rest);
        if rest == ":memory:" || rest == "memory" {
            return Ok(Target::Sqlite(SqliteLocation::Memory));
        }
        // A verbatim path of Windows (`\\?\C:\…`) holds a `?` which starts no query.
        let (verbatim, rest) = rest.strip_prefix(r"\\?\").map_or(("", rest), |after| (r"\\?\", after));
        let path = format!("{verbatim}{}", rest.split_once('?').map_or(rest, |(path, _)| path));
        let path = path.as_str();
        if path.is_empty() {
            return Err(Error::url("A sqlite: store needs the path of its file, like sqlite:data/api_maker.db"));
        }
        let path = PathBuf::from(path);
        let path = if path.is_absolute() {
            path
        } else {
            match app_root {
                Some(root) => root.join(path),
                None => std::env::current_dir().map(|folder| folder.join(&path)).unwrap_or(path),
            }
        };
        return Ok(Target::Sqlite(SqliteLocation::File(path)));
    }
    let scheme = url.split_once("://").map_or(url, |(scheme, _)| scheme);
    Err(Error::url(format!(
        "API Maker can not keep its data in '{scheme}' : the store must be sqlite:<file> (embedded) or mongodb://… (MongoDB)."
    )))
}

/// A URL with its password replaced by `***`, for logs and messages.
#[must_use]
pub fn without_password(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else { return url.to_owned() };
    let Some((credentials, after)) = rest.split_once('@') else { return url.to_owned() };
    match credentials.split_once(':') {
        Some((user, _)) => format!("{scheme}://{user}:***@{after}"),
        None => url.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_mark_of_a_verbatim_path_of_windows_starts_no_query() {
        // What `canonicalize` gives on Windows. Elsewhere such a path is relative : it is still one file.
        for (url, file) in [
            (r"sqlite:\\?\C:\app\data\api_maker.db", r"\\?\C:\app\data\api_maker.db"),
            (r"sqlite:\\?\C:\app\x.db?mode=rwc", r"\\?\C:\app\x.db"),
        ] {
            let Ok(Target::Sqlite(SqliteLocation::File(found))) = parse(url, None) else { panic!("{url} : no file") };
            assert!(found.to_string_lossy().ends_with(file), "{url} : {}", found.display());
        }
    }

    #[test]
    fn urls_of_stores() {
        let root = Path::new("/srv/api_maker");
        assert_eq!(
            parse("mongodb://h:27017/db", Some(root)).expect("a url"),
            Target::MongoDb("mongodb://h:27017/db".into())
        );
        assert!(matches!(parse("mongodb+srv://cluster/db", None), Ok(Target::MongoDb(_))));
        assert_eq!(
            parse("sqlite:data/api_maker.db", Some(root)).expect("a url"),
            Target::Sqlite(SqliteLocation::File(PathBuf::from("/srv/api_maker/data/api_maker.db")))
        );
        assert_eq!(
            parse("sqlite:/root/api_maker_data/api_maker.db", Some(root)).expect("a url"),
            Target::Sqlite(SqliteLocation::File(PathBuf::from("/root/api_maker_data/api_maker.db")))
        );
        assert_eq!(
            parse("sqlite:///root/x.db", Some(root)).expect("a url"),
            Target::Sqlite(SqliteLocation::File(PathBuf::from("/root/x.db")))
        );
        assert_eq!(parse("sqlite::memory:", None).expect("a url"), Target::Sqlite(SqliteLocation::Memory));
        assert!(parse("", None).expect_err("empty").to_string().contains("am__dataStore"));
        assert!(parse("postgres://h/db", None).expect_err("refused").to_string().contains("'postgres'"));
        assert!(parse("sqlite:", None).is_err());
    }

    #[test]
    fn a_password_is_never_shown() {
        assert_eq!(without_password("mongodb://admin:secret@h:27017/db"), "mongodb://admin:***@h:27017/db");
        assert_eq!(without_password("mongodb://h:27017/db"), "mongodb://h:27017/db");
        assert_eq!(without_password("sqlite:data/x.db"), "sqlite:data/x.db");
    }
}
