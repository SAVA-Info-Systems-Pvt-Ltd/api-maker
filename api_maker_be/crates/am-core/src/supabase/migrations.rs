//! The migrations of a project : its files, the history its database keeps of them (`supabase_migrations.schema_migrations`), and
//! running the ones the database has not run, as Supabase's command line does.

use std::path::{Path, PathBuf};

use am_supabase::ident::array_literal;
use am_supabase::import::sql;
use serde::Deserialize;

use super::{Context, importer};
use crate::engine::postgres::{Failed, Transaction};

/// What PostgreSQL answers a statement which stands in no transaction (`CREATE INDEX CONCURRENTLY`, `VACUUM`, `ALTER SYSTEM`).
const IN_NO_TRANSACTION: &str = "25001";

/// A file of a migration : `<version>_<name>.sql`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migration {
    /// Its version, in digits.
    pub version: String,
    /// The rest of its name.
    pub name: String,
    /// Where it is.
    pub path: PathBuf,
}

impl Migration {
    fn of(path: PathBuf) -> Self {
        let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
        let (version, name) = stem.split_once('_').unwrap_or((stem.as_str(), ""));
        Self { version: version.to_owned(), name: name.to_owned(), path }
    }

    /// The name of its file.
    #[must_use]
    pub fn file(&self) -> String {
        self.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
    }

    fn text(&self) -> Result<String, String> {
        std::fs::read_to_string(&self.path).map_err(|error| format!("{} : {error}", self.path.display()))
    }
}

/// A migration a database ran, as its history says.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Applied {
    /// Its version.
    pub version: String,
    /// Its name : `None` for one an old command line noted.
    pub name: Option<String>,
    /// Its statements, with the comments before them.
    pub statements: Option<Vec<String>>,
}

/// The files of a project beside the history of a database.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Compared {
    /// The ones the database has not run, in the order of their versions.
    pub pending: Vec<Migration>,
    /// The ones of them which come before one the database ran.
    pub earlier: Vec<Migration>,
    /// The versions the database ran which have no file.
    pub without_file: Vec<String>,
}

/// The migrations of a project folder ([`importer::migration_files`]), in the order of their versions.
#[must_use]
pub fn files(folder: &Path) -> Vec<Migration> {
    importer::migration_files(folder).into_iter().map(Migration::of).collect()
}

/// Puts the files of a project beside the versions a database ran.
#[must_use]
pub fn compare(files: Vec<Migration>, applied: &[String]) -> Compared {
    let last = applied.iter().max();
    let without_file = applied.iter().filter(|version| files.iter().all(|file| file.version != **version));
    let mut without_file: Vec<String> = without_file.cloned().collect();
    without_file.sort();
    let pending: Vec<Migration> = files.into_iter().filter(|file| !applied.contains(&file.version)).collect();
    let earlier = pending.iter().filter(|file| last.is_some_and(|last| file.version < *last)).cloned().collect();
    Compared { pending, earlier, without_file }
}

/// What the database of a project ran. A database with no history ran none.
///
/// # Errors
///
/// When the database can not be read.
pub async fn history(context: &Context) -> Result<Vec<Applied>, String> {
    let there = "SELECT to_regclass('supabase_migrations.schema_migrations') IS NOT NULL";
    let there = context.sql_json(&format!("SELECT to_json(({there}))::text"), &[]).await;
    if there.map_err(|error| error.to_string())? != Some(true.into()) {
        return Ok(Vec::new());
    }
    // (`to_jsonb` : a history of an old command line has the version alone.)
    let sql = "SELECT coalesce(json_agg(to_jsonb(ran) ORDER BY ran.version), '[]')::text FROM supabase_migrations.schema_migrations AS ran";
    let read = context.sql_json(sql, &[]).await.map_err(|error| error.to_string())?.unwrap_or_default();
    serde_json::from_value(read).map_err(|error| format!("supabase_migrations.schema_migrations : {error}"))
}

/// The versions the database of a project ran.
///
/// # Errors
///
/// As [`history`].
pub async fn applied(context: &Context) -> Result<Vec<String>, String> {
    Ok(history(context).await?.into_iter().map(|ran| ran.version).collect())
}

/// Makes the table of the history when the database has none, with the columns today's command line writes.
async fn make_history(context: &Context) -> Result<(), String> {
    let columns = "SELECT to_json(count(*))::text FROM pg_attribute WHERE attrelid = to_regclass('supabase_migrations.schema_migrations') \
                   AND attname IN ('version', 'statements', 'name') AND NOT attisdropped";
    if context.sql_json(columns, &[]).await.map_err(|error| error.to_string())? == Some(3.into()) {
        return Ok(());
    }
    for statement in [
        "CREATE SCHEMA IF NOT EXISTS supabase_migrations",
        "CREATE TABLE IF NOT EXISTS supabase_migrations.schema_migrations (version text NOT NULL PRIMARY KEY)",
        "ALTER TABLE supabase_migrations.schema_migrations ADD COLUMN IF NOT EXISTS statements text[]",
        "ALTER TABLE supabase_migrations.schema_migrations ADD COLUMN IF NOT EXISTS name text",
    ] {
        context.sql(statement, &[]).await.map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// What notes a migration in the history : a version which is there already gets the name and the statements of today.
const NOTES: &str = "INSERT INTO supabase_migrations.schema_migrations (version, statements, name) VALUES ($1::text, $2::text[], $3::text) \
                     ON CONFLICT (version) DO UPDATE SET statements = EXCLUDED.statements, name = EXCLUDED.name";

/// The values of [`NOTES`].
fn noted(migration: &Migration, text: &str) -> Vec<Option<String>> {
    let statements = sql::kept(text);
    let statements = array_literal(statements.iter().map(|statement| Some(statement.as_str())));
    vec![Some(migration.version.clone()), Some(statements), Some(migration.name.clone())]
}

/// Runs migrations on the database of a project, in the order given, each in a transaction of its own with its line of the history.
/// Each is said to `begins` before it runs.
///
/// # Errors
///
/// The first which failed (the ones before it stay applied).
pub async fn apply(
    context: &Context,
    migrations: &[Migration],
    mut begins: impl FnMut(&Migration),
) -> Result<(), String> {
    if migrations.is_empty() {
        return Ok(());
    }
    make_history(context).await?;
    for migration in migrations {
        begins(migration);
        let text = migration.text()?;
        let statements = sql::split(&text);
        let mut steps: Vec<(&str, Vec<Option<String>>)> =
            statements.iter().map(|statement| (statement.text.as_str(), Vec::new())).collect();
        steps.push((NOTES, noted(migration, &text)));
        run(context, &steps, &migration.file()).await?;
    }
    Ok(())
}

/// Writes the history right without running anything (`supabase migration repair`) : the versions are noted as applied, with the
/// statements of their files, or taken out of it. No version : the whole history becomes what the files are.
///
/// # Errors
///
/// When a version is no number or has no file, or the database refuses.
pub async fn repair(context: &Context, versions: &[String], are_applied: bool) -> Result<(), String> {
    if let Some(wrong) = versions.iter().find(|version| version.parse::<u64>().is_err()) {
        return Err(format!("failed to parse {wrong}: invalid version number"));
    }
    make_history(context).await?;
    let files = files(&context.folder);
    let mut steps: Vec<(&str, Vec<Option<String>>)> = Vec::new();
    if versions.is_empty() {
        steps.push(("TRUNCATE supabase_migrations.schema_migrations", Vec::new()));
    }
    if are_applied {
        let named: Vec<&Migration> = if versions.is_empty() {
            files.iter().collect()
        } else {
            let file = |version: &String| {
                let found = files.iter().find(|file| file.version == *version);
                found.ok_or_else(|| format!("supabase/migrations/{version}_*.sql : no such file"))
            };
            versions.iter().map(file).collect::<Result<_, _>>()?
        };
        for migration in named {
            steps.push((NOTES, noted(migration, &migration.text()?)));
        }
    } else if !versions.is_empty() {
        let versions = array_literal(versions.iter().map(|version| Some(version.as_str())));
        steps.push((
            "DELETE FROM supabase_migrations.schema_migrations WHERE version = ANY($1::text[])",
            vec![Some(versions)],
        ));
    }
    run(context, &steps, "the history of the migrations").await
}

/// The file a migration of the history was (`supabase migration fetch`) : its name, and its text.
#[must_use]
pub fn written_again(ran: &Applied) -> (String, String) {
    let statements = ran.statements.as_deref().unwrap_or_default();
    let text = if statements.is_empty() { String::new() } else { format!("{};\n", statements.join(";\n")) };
    (format!("{}_{}.sql", ran.version, ran.name.as_deref().unwrap_or_default()), text)
}

/// Runs the statements of a script, each with its values, as Supabase's command line runs a file : in one transaction. One which
/// stands in no transaction (PostgreSQL says so : `create index concurrently`, `vacuum`) runs between two of them, on the same connection,
/// what comes before it committed.
///
/// # Errors
///
/// The first which failed, with its place : what its transaction did before it is taken back.
pub(super) async fn run(context: &Context, steps: &[(&str, Vec<Option<String>>)], what: &str) -> Result<(), String> {
    if steps.is_empty() {
        return Ok(());
    }
    let pool = context.pool().map_err(|error| error.message)?;
    let mut script = Transaction::open(pool, "BEGIN").await.map_err(|thrown| format!("{thrown:?}"))?;
    script.is_a_script();
    let steps: Vec<(&str, &[Option<String>])> = steps.iter().map(|(sql, values)| (*sql, values.as_slice())).collect();
    let mut from = 0;
    // The next one which stands in no transaction : known once the server refused it.
    let mut alone: Option<usize> = None;
    let ran = loop {
        let to = alone.unwrap_or(steps.len());
        if to > from {
            match script.run(&steps[from..to], true).await {
                Ok(_) => {}
                Err(Failed::Statement(place, error))
                    if error.code == IN_NO_TRANSACTION && alone.is_none() && from + place < to =>
                {
                    alone = Some(from + place);
                    continue;
                }
                Err(failed) => break Err((from, failed)),
            }
        }
        let Some(at) = alone.take() else { break Ok(()) };
        if let Err(failed) = script.run_alone(steps[at].0).await {
            break Err((at, failed));
        }
        from = at + 1;
    };
    let ended = script.commit().await;
    // (A script whose only transaction was taken back changed nothing.)
    if !matches!(ran, Err((0, Failed::Statement(..)))) {
        super::kept_answers::changed(context).await;
    }
    let said = |(from, failed): (usize, Failed)| match failed {
        Failed::Statement(place, error) => {
            format!("statement {} of {what} : {} ({})", from + place + 1, error.message, error.code)
        }
        Failed::Other(thrown) => format!("{what} : {thrown:?}"),
    };
    ran.map_err(said)?;
    ended.map_err(|failed| said((steps.len(), failed)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(version: &str, name: &str) -> Migration {
        Migration::of(PathBuf::from(format!("/app/supabase/migrations/{version}_{name}.sql")))
    }

    #[test]
    fn files_are_put_beside_the_history() {
        let files = vec![file("1", "one"), file("2", "two_words"), file("3", "three"), file("4", "four")];
        assert_eq!((files[1].name.as_str(), files[1].file().as_str()), ("two_words", "2_two_words.sql"));
        let versions = |found: &[Migration]| found.iter().map(|one| one.version.clone()).collect::<Vec<_>>();
        let of = |applied: &[&str]| {
            let applied: Vec<String> = applied.iter().map(|version| (*version).to_owned()).collect();
            let found = compare(files.clone(), &applied);
            (versions(&found.pending), versions(&found.earlier), found.without_file)
        };
        let some = |versions: &[&str]| versions.iter().map(|version| (*version).to_owned()).collect::<Vec<_>>();
        assert_eq!(of(&[]), (some(&["1", "2", "3", "4"]), vec![], vec![]));
        assert_eq!(of(&["1", "2", "3", "4"]), (vec![], vec![], vec![]));
        assert_eq!(of(&["1", "3"]), (some(&["2", "4"]), some(&["2"]), vec![]));
        assert_eq!(of(&["9", "1", "0"]), (some(&["2", "3", "4"]), some(&["2", "3", "4"]), some(&["0", "9"])));
    }

    #[test]
    fn a_file_is_written_again_from_the_history() {
        let ran = |statements: Option<&[&str]>| Applied {
            version: "20260101000000".to_owned(),
            name: Some("one".to_owned()),
            statements: statements.map(|all| all.iter().map(|text| (*text).to_owned()).collect()),
        };
        let text = "-- one\ncreate table a (id int);\nselect 1;\n";
        let kept = sql::kept(text);
        let kept: Vec<&str> = kept.iter().map(String::as_str).collect();
        assert_eq!(
            written_again(&ran(Some(&kept))),
            ("20260101000000_one.sql".to_owned(), text.to_owned()),
            "the file as it was"
        );
        assert_eq!(written_again(&ran(Some(&[]))).1, "");
        assert_eq!(written_again(&Applied { name: None, ..ran(None) }).0, "20260101000000_.sql");
    }
}
