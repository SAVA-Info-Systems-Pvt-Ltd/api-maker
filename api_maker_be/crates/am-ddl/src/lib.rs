//! The tables and the databases a person designs in the admin panel, as the statements which make them on each kind
//! of database, and the scripts a person writes, split into the statements they hold.
//!
//! - [`types`] : the types a column can have on each kind of database, with what each type takes (a length, a
//!   precision and a scale, the values of an `ENUM`), for the designer of the panel to offer.
//! - [`design`] : a table as the panel describes it, read from its object and checked. Every mistake is an [`Issue`]
//!   at the place of the design it is about (`columns[2].length`), so the panel shows it next to its field.
//! - [`sql`] and [`mongo`] : the statements of a design which holds no error, and the script they make.
//! - [`database`] : the statements which make a database, with its options, change it and remove it.
//! - [`existing`] : a table a database has already, read from its catalog into a design the panel edits.
//! - [`alter`] : the statements which change a table into its new design, with what each change costs.
//! - [`script`] : a script split into its statements the way the client of each database splits it (`;`,
//!   `DELIMITER`), each with the line it starts on.
//! - [`sync`] : a table and the schema API Maker keeps of it : the column a property of a schema asks for.
//! - [`meta`] : what the designer of the panel is told about a kind of database, with an [`examples`] script.
//!
//! Nothing here connects to a database : the engine of an instance runs the statements.

pub mod alter;
pub mod database;
pub mod design;
pub mod examples;
pub mod existing;
pub mod meta;
pub mod mongo;
pub mod names;
pub mod script;
pub mod sql;
pub mod sync;
pub mod types;

use bson::{Document, doc};

/// A kind of database an instance can be (`EInstanceType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// `MONGO_DB`
    MongoDb,
    /// `MYSQL_DB`
    MySql,
    /// `MARIA_DB`
    MariaDb,
    /// `POSTGRE_SQL_DB`
    PostgreSql,
}

impl Kind {
    /// Every kind.
    pub const ALL: [Self; 4] = [Self::MongoDb, Self::MySql, Self::MariaDb, Self::PostgreSql];

    /// The kind of an instance whose `type` is `name`.
    #[must_use]
    pub fn of(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The name an instance of this kind carries as its `type`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::MongoDb => "MONGO_DB",
            Self::MySql => "MYSQL_DB",
            Self::MariaDb => "MARIA_DB",
            Self::PostgreSql => "POSTGRE_SQL_DB",
        }
    }

    /// The name people know the database by.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::MongoDb => "MongoDB",
            Self::MySql => "MySQL",
            Self::MariaDb => "MariaDB",
            Self::PostgreSql => "PostgreSQL",
        }
    }

    /// Whether the database is asked in SQL.
    #[must_use]
    pub fn is_sql(self) -> bool {
        self != Self::MongoDb
    }

    /// MySQL or MariaDB : they write their tables the same way.
    #[must_use]
    pub fn is_mysql(self) -> bool {
        matches!(self, Self::MySql | Self::MariaDb)
    }

    /// Whether a transaction holds statements which make or change tables : a script then runs whole or not at all.
    /// MySQL and MariaDB commit every such statement by itself.
    #[must_use]
    pub fn transactional_ddl(self) -> bool {
        matches!(self, Self::PostgreSql)
    }

    /// The schema a table is in when the design names none. `None` for a database without schemas.
    #[must_use]
    pub fn default_schema(self) -> Option<&'static str> {
        match self {
            Self::PostgreSql => Some("public"),
            _ => None,
        }
    }
}

/// How bad an [`Issue`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Nothing is made while it is there.
    Error,
    /// What is made works, but maybe not as the person thinks.
    Warning,
}

/// Something wrong with a design or a script, at the place it is about : `columns[2].length`, `name`, or nothing
/// for the whole of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// How bad it is.
    pub level: Level,
    /// Where it is, as a path of the object of the design.
    pub path: String,
    /// What is wrong, in words for the person.
    pub message: String,
}

impl Issue {
    /// An error at `path`.
    #[must_use]
    pub fn error(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self { level: Level::Error, path: path.into(), message: message.into() }
    }

    /// A warning at `path`.
    #[must_use]
    pub fn warning(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self { level: Level::Warning, path: path.into(), message: message.into() }
    }

    /// Whether it is an error.
    #[must_use]
    pub fn is_error(&self) -> bool {
        self.level == Level::Error
    }

    /// The issue as the panel is given it : `{ level, path, message }`.
    #[must_use]
    pub fn to_document(&self) -> Document {
        let level = match self.level {
            Level::Error => "error",
            Level::Warning => "warning",
        };
        doc! { "level": level, "path": &self.path, "message": &self.message }
    }
}

/// Whether one of the issues is an error.
#[must_use]
pub fn has_errors(issues: &[Issue]) -> bool {
    issues.iter().any(Issue::is_error)
}

/// What a design makes : its statements, the script they are written as, and what is wrong with the design. A
/// design with an error makes no statements.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Generated {
    /// The statements, each as it is sent to the database.
    pub statements: Vec<String>,
    /// The statements as one script a person reads, and runs as it is.
    pub script: String,
    /// What is wrong with the design.
    pub issues: Vec<Issue>,
}

impl Generated {
    /// What the panel is given : `{ script, statements, issues, valid }`.
    #[must_use]
    pub fn to_document(&self) -> Document {
        doc! {
            "script": &self.script,
            "statements": self.statements.clone(),
            "issues": self.issues.iter().map(Issue::to_document).collect::<Vec<_>>(),
            "valid": !has_errors(&self.issues),
        }
    }
}

/// The statements which make the table of a design on a database of this kind (`design` as the panel sends it).
#[must_use]
pub fn table(kind: Kind, design: &Document) -> Generated {
    let (read, mut issues) = design::read(kind, design);
    issues.extend(design::check(kind, &read));
    if has_errors(&issues) {
        return Generated { issues, ..Generated::default() };
    }
    let (statements, script) = if kind == Kind::MongoDb {
        let commands = mongo::commands(&read);
        (commands.iter().map(mongo::shell).collect(), mongo::script(&commands))
    } else {
        let statements = sql::statements(kind, &read);
        let script = sql::script(&statements);
        (statements, script)
    };
    Generated { statements, script, issues }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_found_by_the_type_of_its_instance() {
        for kind in Kind::ALL {
            assert_eq!(Kind::of(kind.name()), Some(kind));
        }
        assert_eq!(Kind::of("SQLITE_DB"), None);
        assert_eq!(Kind::of(""), None);
        assert!(Kind::MySql.is_mysql() && Kind::MariaDb.is_mysql() && !Kind::PostgreSql.is_mysql());
        assert!(!Kind::MongoDb.is_sql() && Kind::PostgreSql.is_sql());
        assert_eq!(Kind::PostgreSql.default_schema(), Some("public"));
        assert_eq!(Kind::MySql.default_schema(), None);
        let transactional: Vec<Kind> = Kind::ALL.into_iter().filter(|kind| kind.transactional_ddl()).collect();
        assert_eq!(transactional, [Kind::PostgreSql]);
        assert_eq!(Kind::PostgreSql.label(), "PostgreSQL");
    }

    #[test]
    fn an_issue_says_where_it_is_and_how_bad() {
        let error = Issue::error("columns[0].name", "A column needs a name.");
        let warning = Issue::warning("", "Nothing is indexed.");
        assert!(error.is_error() && !warning.is_error());
        assert!(has_errors(&[warning.clone(), error.clone()]));
        assert!(!has_errors(std::slice::from_ref(&warning)));
        assert_eq!(
            error.to_document(),
            doc! { "level": "error", "path": "columns[0].name", "message": "A column needs a name." }
        );
        assert_eq!(warning.to_document().get_str("level").ok(), Some("warning"));
    }

    #[test]
    fn a_design_with_an_error_makes_nothing() {
        let made = table(Kind::MySql, &doc! { "name": "", "columns": [] });
        assert!(made.statements.is_empty() && made.script.is_empty());
        assert!(has_errors(&made.issues));
        let answer = made.to_document();
        assert_eq!(answer.get_bool("valid").ok(), Some(false));
    }

    #[test]
    fn a_design_makes_its_statements_and_its_script() {
        let design = doc! { "name": "shops", "columns": [{ "name": "id", "type": "INT", "primaryKey": true }] };
        let made = table(Kind::MySql, &design);
        assert!(!has_errors(&made.issues), "{:?}", made.issues);
        assert_eq!(made.statements.len(), 1);
        assert!(made.script.starts_with("CREATE TABLE `shops`"), "{}", made.script);
        assert_eq!(made.to_document().get_bool("valid").ok(), Some(true));

        let made = table(Kind::MongoDb, &doc! { "name": "shops", "columns": [] });
        assert!(!has_errors(&made.issues), "{:?}", made.issues);
        assert_eq!(made.statements, [r#"db.createCollection("shops");"#]);
        assert_eq!(made.script, "db.createCollection(\"shops\");\n");
    }
}
