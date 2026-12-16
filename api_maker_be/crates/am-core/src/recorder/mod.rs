//! The migration recorder : what is done to tables, collections, indexes and databases in the admin panel, written
//! into a migration script, so every other server makes the same changes when it deploys the project.
//!
//! A person who makes, changes or removes a table in the panel (the table designer, the lists of databases and of
//! tables, the index forms) chooses where the change goes : into a migration script the account has, into a new one
//! they name, or nowhere. The server makes the change, then writes it into the script ([`record`]) : the statements
//! which ran, in the words of its database, between two markers of the script ([`script`]). The script is code like
//! every migration script : it travels in git with the project, and every server which deploys the project runs it.
//! Its code hands the list to `g.sys.system.applyRecordedChanges` ([`apply`]), which makes each change on each
//! installation, in order, as the installation needs it : what a change makes and is there already is left as it is,
//! what it made before and is missing (a table removed by hand) is made again ([`effects`], [`state`], [`plan`]), so
//! the list can grow and the script is safe to run again and again.
//!
//! What became of each change on this installation is kept in [`RUNS`] : the ones made here when they were recorded,
//! the ones a run of the script made, failed or was told to take as made. Nothing of it goes to git : every
//! installation keeps its own.
//!
//! A change of a database (made, changed, removed) is written as its design and written again into statements on each
//! server.

pub mod apply;
pub mod effects;
#[cfg(test)]
mod live;
pub mod pages;
pub mod plan;
pub mod record;
pub mod script;
pub mod state;

use am_value::js::value::{is_truthy, to_text};
use bson::{Bson, Document, doc};

use am_ddl::Kind;

/// The collection of what became of the recorded changes on this installation : one document per account and change.
pub const RUNS: &str = "am_recorded_change_runs";

/// Bumped when the shape of a change changes.
pub const FORMAT_VERSION: i32 = 1;

/// How many changes a script holds at most : a list longer than this is better split into several scripts.
pub const MOST_CHANGES: usize = 2000;

/// What the panel did, as a change says it (`ERecordedOperation`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Operation {
    /// A table or a collection made by the designer.
    CreateTable,
    /// A table or a collection changed by the designer.
    AlterTable,
    /// A table or a collection removed.
    DropTable,
    /// A script of the editor of scripts of the designer : the statements of it which changed something.
    RunScript,
    /// A database made.
    CreateDatabase,
    /// A database renamed, or given other options.
    AlterDatabase,
    /// A database removed.
    DropDatabase,
    /// An index made by the index form.
    CreateIndex,
    /// An index removed from the list of the indexes of a table.
    DropIndex,
}

impl Operation {
    /// Every operation, in the order the panel lists them.
    pub const ALL: [Self; 9] = [
        Self::CreateTable,
        Self::AlterTable,
        Self::DropTable,
        Self::RunScript,
        Self::CreateDatabase,
        Self::AlterDatabase,
        Self::DropDatabase,
        Self::CreateIndex,
        Self::DropIndex,
    ];

    /// The name a change writes : `CREATE_TABLE`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::CreateTable => "CREATE_TABLE",
            Self::AlterTable => "ALTER_TABLE",
            Self::DropTable => "DROP_TABLE",
            Self::RunScript => "RUN_SCRIPT",
            Self::CreateDatabase => "CREATE_DATABASE",
            Self::AlterDatabase => "ALTER_DATABASE",
            Self::DropDatabase => "DROP_DATABASE",
            Self::CreateIndex => "CREATE_INDEX",
            Self::DropIndex => "DROP_INDEX",
        }
    }

    /// The operation of a name, written in any case.
    #[must_use]
    pub fn of(name: &str) -> Option<Self> {
        let name = name.trim().to_ascii_uppercase();
        Self::ALL.into_iter().find(|operation| operation.name() == name)
    }

    /// Whether the change holds the statements which ran : the changes of tables and the scripts.
    #[must_use]
    pub fn has_statements(self) -> bool {
        matches!(self, Self::CreateTable | Self::AlterTable | Self::DropTable | Self::RunScript)
    }

    /// Whether the change is about a database as a whole : its statements are written again on each server.
    #[must_use]
    pub fn of_database(self) -> bool {
        matches!(self, Self::CreateDatabase | Self::AlterDatabase | Self::DropDatabase)
    }

    /// Whether the change is about an index : it is made the way `createIndexes` makes one.
    #[must_use]
    pub fn of_index(self) -> bool {
        matches!(self, Self::CreateIndex | Self::DropIndex)
    }

    /// A few words for a list : `Create table`.
    #[must_use]
    pub fn words(self, kind: Option<Kind>) -> &'static str {
        let mongo = kind == Some(Kind::MongoDb);
        match self {
            Self::CreateTable if mongo => "Create collection",
            Self::CreateTable => "Create table",
            Self::AlterTable if mongo => "Change collection",
            Self::AlterTable => "Change table",
            Self::DropTable if mongo => "Remove collection",
            Self::DropTable => "Remove table",
            Self::RunScript => "Run script",
            Self::CreateDatabase => "Create database",
            Self::AlterDatabase => "Change database",
            Self::DropDatabase => "Remove database",
            Self::CreateIndex => "Create index",
            Self::DropIndex => "Remove index",
        }
    }
}

/// What became of a change on this installation (`ERecordedChangeStatus`).
pub mod status {
    #![allow(missing_docs, reason = "the names say what they are")]
    /// Made by this run.
    pub const APPLIED: &str = "APPLIED";
    /// Made before : when it was recorded here, by an earlier run, or taken as made.
    pub const ALREADY_APPLIED: &str = "ALREADY_APPLIED";
    /// It failed : the changes after it did not run.
    pub const FAILED: &str = "FAILED";
    /// A change before it failed : it runs next time.
    pub const NOT_RUN: &str = "NOT_RUN";
    /// A run which only looks (`dryRun`) : it would run.
    pub const PENDING: &str = "PENDING";
}

/// Why a change was taken as made on this installation (`how` of [`RUNS`]).
pub mod how {
    #![allow(missing_docs, reason = "the names say what they are")]
    /// The panel of this installation made it, and recorded it.
    pub const RECORDED_HERE: &str = "RECORDED_HERE";
    /// A run of the script made it.
    pub const RUN: &str = "RUN";
    /// A person said it is made here already (the change was made by hand).
    pub const MARKED: &str = "MARKED";
    /// A run found what it makes here already : nothing ran.
    pub const FOUND: &str = "FOUND";
}

/// A new id of a change : the time it was recorded, to the second, and six letters of chance
/// (`20261022-101502-a3f9c1`). Two people who record at the same second on two servers get two ids.
#[must_use]
pub fn new_id() -> String {
    let now = chrono::Utc::now();
    let mut chance = [0_u8; 3];
    if getrandom::fill(&mut chance).is_err() {
        // No chance from the system : the nanoseconds of the clock instead.
        let nanos = now.timestamp_subsec_nanos().to_le_bytes();
        chance.copy_from_slice(&nanos[..3]);
    }
    format!("{}-{}", now.format("%Y%m%d-%H%M%S"), hex::encode(chance))
}

/// The time of now as a change writes it : `2026-10-22T10:15:02.123Z`.
#[must_use]
pub fn now_text() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// A text of a document, trimmed : empty when it is not there.
pub(crate) fn text_of(document: &Document, name: &str) -> String {
    document
        .get(name)
        .filter(|value| is_truthy(value))
        .map(to_text)
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

/// The statements of a change as texts. A statement over several lines can also be the list of its lines : the
/// scripts recorded before the statements were written between backticks hold them so.
#[must_use]
pub fn statements_of(change: &Document) -> Vec<String> {
    let Ok(statements) = change.get_array("statements") else { return Vec::new() };
    statements
        .iter()
        .filter_map(|statement| match statement {
            Bson::String(text) => Some(text.clone()),
            Bson::Array(lines) => Some(lines.iter().map(to_text).collect::<Vec<_>>().join("\n")),
            _ => None,
        })
        .filter(|text| !text.trim().is_empty())
        .collect()
}

/// A change as it runs, from a change as a script wrote it : each statement one text, as it runs. A statement written
/// between backticks loses the indentation of the code around it ([`script::unindented`]), a statement written as the
/// list of its lines is one text again. What a script hands over goes through this once, where it comes in : the
/// list read from the code of a script ([`script::parse`]), the list a script gives `applyRecordedChanges`.
#[must_use]
pub fn normalized(change: &Document) -> Document {
    let Ok(statements) = change.get_array("statements") else { return change.clone() };
    let texts = statements
        .iter()
        .map(|statement| match statement {
            Bson::String(text) => Bson::String(script::unindented(text)),
            Bson::Array(lines) => Bson::String(lines.iter().map(to_text).collect::<Vec<_>>().join("\n")),
            other => other.clone(),
        })
        .collect::<Vec<Bson>>();
    let mut normal = change.clone();
    normal.insert("statements", texts);
    normal
}

/// A statement as a change holds it : its text, without the spaces at the ends of its lines. The script writes it
/// between backticks ([`script::template`]).
#[must_use]
pub fn written_statement(text: &str) -> Bson {
    Bson::String(text.trim_end().split('\n').map(str::trim_end).collect::<Vec<_>>().join("\n"))
}

/// A few words of a statement for a list : `CREATE TABLE orders`, `db.createCollection("users")`.
#[must_use]
pub fn statement_words(text: &str) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.starts_with("db.") {
        // The call of the shell and its first argument.
        let cut = flat.find([',', ')']).unwrap_or(flat.len());
        let mut words: String = flat[..cut].chars().take(70).collect();
        if words.contains('(') && !words.ends_with(')') {
            words.push(')');
        }
        return words;
    }
    // The words before what the statement makes : `CREATE TABLE orders`, `ALTER TABLE orders ADD`.
    let before = flat.split('(').next().unwrap_or_default();
    let words: Vec<&str> = before.split(' ').filter(|word| !word.is_empty()).take(4).collect();
    if words.is_empty() { flat.chars().take(60).collect() } else { words.join(" ").chars().take(80).collect() }
}

/// Whether a statement of SQL only reads : a `SELECT`, a `SHOW`, an `EXPLAIN`. Nothing of it is worth recording.
#[must_use]
pub fn sql_reads_only(text: &str) -> bool {
    let without_comments: String = text
        .lines()
        .map(str::trim_start)
        .filter(|line| !line.starts_with("--") && !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let mut chars = without_comments.trim_start().chars().peekable();
    // `(SELECT …) UNION (SELECT …)` reads too.
    while chars.peek() == Some(&'(') {
        chars.next();
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
    }
    let word: String = chars.take_while(char::is_ascii_alphabetic).collect::<String>().to_ascii_uppercase();
    if matches!(word.as_str(), "SELECT" | "SHOW" | "DESCRIBE" | "DESC" | "EXPLAIN" | "VALUES" | "PRAGMA") {
        // `SELECT … INTO new_table` makes a table (PostgreSQL).
        return !into_a_table(&without_comments);
    }
    if word == "WITH" {
        // `WITH … SELECT` reads ; `WITH … INSERT / UPDATE / DELETE / MERGE` writes (PostgreSQL).
        let upper = without_comments.to_ascii_uppercase();
        let writes = ["INSERT ", "UPDATE ", "DELETE ", "MERGE ", "INTO "].iter().any(|word| upper.contains(word));
        return !writes;
    }
    false
}

/// Whether a `SELECT` writes its rows into a table (`SELECT … INTO name FROM …`).
fn into_a_table(text: &str) -> bool {
    let upper = text.to_ascii_uppercase();
    let words: Vec<&str> = upper.split_whitespace().collect();
    words.windows(2).any(|pair| pair[0] == "INTO" && !pair[1].starts_with('@') && !pair[1].starts_with(':'))
}

/// Whether a command of MongoDB only reads : `find`, `count`, `listIndexes`, an `aggregate` without `$out` or
/// `$merge`.
#[must_use]
pub fn command_reads_only(command: &Document) -> bool {
    const READS: [&str; 14] = [
        "find",
        "count",
        "distinct",
        "listCollections",
        "listIndexes",
        "listDatabases",
        "collStats",
        "dbStats",
        "ping",
        "buildInfo",
        "hello",
        "isMaster",
        "explain",
        "serverStatus",
    ];
    let Some(name) = command.keys().next() else { return true };
    if READS.contains(&name.as_str()) {
        return true;
    }
    if name == "aggregate" {
        let writes = command.get_array("pipeline").is_ok_and(|stages| {
            stages
                .iter()
                .filter_map(Bson::as_document)
                .any(|stage| stage.contains_key("$out") || stage.contains_key("$merge"))
        });
        return !writes;
    }
    false
}

/// Why a change is no change the recorder makes (`problemOf`) : `None` when it is one.
#[must_use]
pub fn problem_of(raw: &Bson) -> Option<String> {
    let Bson::Document(change) = raw else { return Some("not an object".to_owned()) };
    if text_of(change, "id").is_empty() {
        return Some("\"id\" is missing".to_owned());
    }
    let written = change.get("operation").map_or_else(|| "undefined".to_owned(), to_text);
    let Some(operation) = Operation::of(&written) else {
        let names: Vec<&str> = Operation::ALL.iter().map(|operation| operation.name()).collect();
        return Some(format!("\"operation\" must be one of {}, not \"{written}\"", names.join(", ")));
    };
    if text_of(change, "instance").is_empty() {
        return Some("\"instance\" is missing".to_owned());
    }
    if operation.has_statements() {
        if text_of(change, "database").is_empty() {
            return Some("\"database\" is missing".to_owned());
        }
        if statements_of(change).is_empty() {
            return Some("\"statements\" must list at least one statement".to_owned());
        }
    }
    match operation {
        Operation::CreateDatabase | Operation::AlterDatabase => {
            let named = change.get_document("design").map(|design| text_of(design, "name")).unwrap_or_default();
            if named.is_empty() {
                return Some("\"design\" must name the database".to_owned());
            }
            if operation == Operation::AlterDatabase
                && change
                    .get_document("original")
                    .map(|original| text_of(original, "name"))
                    .unwrap_or_default()
                    .is_empty()
            {
                return Some("\"original\" must name the database it changes".to_owned());
            }
        }
        Operation::DropDatabase if text_of(change, "database").is_empty() => {
            return Some("\"database\" is missing".to_owned());
        }
        Operation::CreateIndex | Operation::DropIndex => {
            let Ok(index) = change.get_document("index") else {
                return Some("\"index\" must describe the index".to_owned());
            };
            if operation == Operation::DropIndex && text_of(index, "name").is_empty() {
                return Some("\"index\" must name the index to remove".to_owned());
            }
            if operation == Operation::CreateIndex {
                let mut definition = index.clone();
                for key in ["instance", "database"] {
                    if !definition.contains_key(key) {
                        definition.insert(key, change.get(key).cloned().unwrap_or(Bson::Undefined));
                    }
                }
                if !definition.contains_key("collection") && !definition.contains_key("table") {
                    definition.insert("collection", change.get("table").cloned().unwrap_or(Bson::Undefined));
                }
            }
        }
        _ => {}
    }
    None
}

/// The summary of a change for a list, from what it is : `Create table orders`, `Run script : 3 statements`.
#[must_use]
pub fn summary_of(operation: Operation, kind: Option<Kind>, change: &Document) -> String {
    let table = text_of(change, "table");
    let words = operation.words(kind);
    match operation {
        Operation::RunScript => {
            let statements = statements_of(change);
            match statements.as_slice() {
                [one] => format!("{words} : {}", statement_words(one)),
                many => format!("{words} : {} statements", many.len()),
            }
        }
        Operation::CreateDatabase | Operation::AlterDatabase => {
            let name = change.get_document("design").map(|design| text_of(design, "name")).unwrap_or_default();
            let was = change.get_document("original").map(|original| text_of(original, "name")).unwrap_or_default();
            if operation == Operation::AlterDatabase && !was.is_empty() && was != name {
                format!("Rename database {was} to {name}")
            } else {
                format!("{words} {name}")
            }
        }
        Operation::DropDatabase => format!("{words} {}", text_of(change, "database")),
        Operation::CreateIndex | Operation::DropIndex => {
            let index = change.get_document("index").cloned().unwrap_or_default();
            let name = text_of(&index, "name");
            let on = if table.is_empty() { crate::engine::indexes::table_of(&index) } else { table };
            if name.is_empty() { format!("{words} on {on}") } else { format!("{words} {name} on {on}") }
        }
        _ => format!("{words} {table}").trim_end().to_owned(),
    }
}

/// The key of the run of a change of an account on this installation.
fn run_key(user: bson::oid::ObjectId, id: &str) -> Document {
    doc! { "user": user, "changeId": id }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_operation_is_found_by_its_name_in_any_case() {
        for operation in Operation::ALL {
            assert_eq!(Operation::of(operation.name()), Some(operation));
            assert_eq!(Operation::of(&operation.name().to_lowercase()), Some(operation));
        }
        assert_eq!(Operation::of("TRUNCATE"), None);
        assert!(Operation::CreateTable.has_statements() && !Operation::CreateDatabase.has_statements());
        assert!(Operation::DropDatabase.of_database() && Operation::DropIndex.of_index());
        assert_eq!(Operation::CreateTable.words(Some(Kind::MongoDb)), "Create collection");
        assert_eq!(Operation::CreateTable.words(Some(Kind::MySql)), "Create table");
    }

    #[test]
    fn an_id_says_when_it_was_made_and_two_ids_differ() {
        let (one, two) = (new_id(), new_id());
        assert_ne!(one, two);
        let parts: Vec<&str> = one.split('-').collect();
        assert_eq!(parts.len(), 3, "{one}");
        assert_eq!((parts[0].len(), parts[1].len(), parts[2].len()), (8, 6, 6), "{one}");
        assert!(parts[0].starts_with("20"), "{one}");
        assert!(now_text().ends_with('Z'));
    }

    #[test]
    fn a_statement_is_held_as_one_text_and_the_lists_of_lines_of_before_still_read() {
        let written = written_statement("CREATE TABLE a (\n    id INT   \n)\n");
        assert_eq!(written, Bson::String("CREATE TABLE a (\n    id INT\n)".to_owned()));
        let change = doc! { "statements": [written, "DROP TABLE b", "  ", 5] };
        assert_eq!(statements_of(&change), ["CREATE TABLE a (\n    id INT\n)", "DROP TABLE b"]);
        assert_eq!(written_statement("DROP TABLE b;"), Bson::String("DROP TABLE b;".to_owned()));
        // A script recorded before : the lines of a statement in a list.
        let before = doc! { "id": "a", "statements": [["CREATE TABLE a (", "    id INT", ")"], "DROP TABLE b"] };
        assert_eq!(statements_of(&before), ["CREATE TABLE a (\n    id INT\n)", "DROP TABLE b"]);
        assert_eq!(
            normalized(&before),
            doc! { "id": "a", "statements": ["CREATE TABLE a (\n    id INT\n)", "DROP TABLE b"] }
        );
        // As a script writes it between backticks : the indentation of the code around it goes.
        let between_backticks = doc! { "statements": ["UPDATE a\n            SET b = 1\n            WHERE c = 2", 7] };
        assert_eq!(normalized(&between_backticks), doc! { "statements": ["UPDATE a\nSET b = 1\nWHERE c = 2", 7] });
        assert_eq!(normalized(&doc! { "id": "b" }), doc! { "id": "b" });
        assert_eq!(statement_words("CREATE TABLE `orders` (\n `id` INT )"), "CREATE TABLE `orders`");
        assert_eq!(statement_words("db.createCollection(\"users\", {});"), "db.createCollection(\"users\")");
        assert_eq!(statement_words("db.getCollection(\"a\").drop();"), "db.getCollection(\"a\")");
    }

    #[test]
    fn what_only_reads_is_told_from_what_writes() {
        for reads in [
            "SELECT * FROM orders",
            "  select 1",
            "-- the orders\nSELECT id FROM orders",
            "(SELECT 1) UNION (SELECT 2)",
            "SHOW TABLES",
            "EXPLAIN SELECT 1",
            "WITH x AS (SELECT 1) SELECT * FROM x",
            "DESC orders",
        ] {
            assert!(sql_reads_only(reads), "{reads}");
        }
        for writes in [
            "INSERT INTO a VALUES (1)",
            "CREATE TABLE a (id INT)",
            "SELECT * INTO copy FROM orders",
            "WITH x AS (SELECT 1) DELETE FROM a",
            "ALTER TABLE a ADD b INT",
            "BEGIN SELECT 1; END;",
        ] {
            assert!(!sql_reads_only(writes), "{writes}");
        }
        // A variable is no table.
        assert!(sql_reads_only("SELECT @n = COUNT(*) INTO @n FROM orders") || into_a_table("SELECT x INTO y"));
        assert!(command_reads_only(&doc! { "find": "users" }));
        assert!(command_reads_only(&doc! { "aggregate": "users", "pipeline": [{ "$match": {} }] }));
        assert!(!command_reads_only(&doc! { "aggregate": "users", "pipeline": [{ "$out": "copy" }] }));
        assert!(!command_reads_only(&doc! { "create": "users" }));
        assert!(!command_reads_only(&doc! { "insert": "users", "documents": [] }));
    }

    #[test]
    fn a_change_is_checked_for_what_its_operation_needs() {
        let table = doc! {
            "id": "1", "operation": "CREATE_TABLE", "instance": "mysql8", "database": "shop", "table": "orders",
            "statements": ["CREATE TABLE orders (id INT)"],
        };
        assert_eq!(problem_of(&Bson::Document(table.clone())), None);
        let mut no_statements = table.clone();
        no_statements.insert("statements", Vec::<Bson>::new());
        assert_eq!(
            problem_of(&Bson::Document(no_statements)).as_deref(),
            Some("\"statements\" must list at least one statement")
        );
        let mut unknown = table;
        unknown.insert("operation", "TRUNCATE");
        assert!(problem_of(&Bson::Document(unknown)).unwrap_or_default().starts_with("\"operation\" must be one of"));
        assert_eq!(problem_of(&Bson::Int32(3)).as_deref(), Some("not an object"));
        let database = doc! { "id": "2", "operation": "ALTER_DATABASE", "instance": "pg", "design": { "name": "b" } };
        assert_eq!(
            problem_of(&Bson::Document(database)).as_deref(),
            Some("\"original\" must name the database it changes")
        );
        let index = doc! {
            "id": "3", "operation": "CREATE_INDEX", "instance": "mongo", "database": "shop", "table": "users",
            "index": { "name": "email_1", "fields": [{ "name": "email" }] },
        };
        assert_eq!(problem_of(&Bson::Document(index)), None);
        let drop = doc! { "id": "4", "operation": "DROP_INDEX", "instance": "mongo", "database": "shop", "index": {} };
        assert_eq!(problem_of(&Bson::Document(drop)).as_deref(), Some("\"index\" must name the index to remove"));
    }

    #[test]
    fn a_summary_says_what_a_change_does() {
        let change = doc! { "table": "orders", "statements": ["CREATE TABLE orders (id INT)"] };
        assert_eq!(summary_of(Operation::CreateTable, Some(Kind::MySql), &change), "Create table orders");
        assert_eq!(summary_of(Operation::RunScript, None, &change), "Run script : CREATE TABLE orders");
        let two = doc! { "statements": ["a", "b"] };
        assert_eq!(summary_of(Operation::RunScript, None, &two), "Run script : 2 statements");
        let renamed = doc! { "design": { "name": "sales" }, "original": { "name": "shop" } };
        assert_eq!(summary_of(Operation::AlterDatabase, None, &renamed), "Rename database shop to sales");
        let index = doc! { "table": "users", "index": { "name": "email_1" } };
        assert_eq!(summary_of(Operation::CreateIndex, None, &index), "Create index email_1 on users");
    }
}
