//! The statements which make a database, with what each kind of database is told about a new one.
//!
//! - MySQL and MariaDB : its character set and its collation.
//! - PostgreSQL : its owner, the database it is copied from (`TEMPLATE`), its encoding and its locale.
//! - MongoDB : a database is there once it holds a collection : the first one is made with it.
//!
//! A database there is is read back from the server ([`queries`], [`design_of`]) into the design it was made with, and
//! changed into a new one ([`alter`]) : renamed where its kind renames databases (MySQL and MariaDB move its tables
//! into a new one, MongoDB its collections), given other options where its kind changes them. [`drop`] removes it.

use bson::{Bson, Document};

use bson::doc;

use crate::alter::{Altered, Change};
use crate::existing::{Query, Read, Rows};
use crate::names::{quote, text};
use crate::{Generated, Issue, Kind, has_errors, mongo, names};

/// A database to make.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Database {
    /// Its name.
    pub name: String,
    /// Nothing is made, and nothing fails, when there is one of its name already. `None` : as the kind of database
    /// did it before there were options (MySQL, yes).
    pub if_not_exists: Option<bool>,
    /// The character set of its texts (MySQL).
    pub charset: Option<String>,
    /// The collation of its texts (MySQL).
    pub collation: Option<String>,
    /// The encoding of its texts (PostgreSQL).
    pub encoding: Option<String>,
    /// The database it is a copy of (PostgreSQL).
    pub template: Option<String>,
    /// The role it belongs to (PostgreSQL).
    pub owner: Option<String>,
    /// The locale of its texts (PostgreSQL).
    pub locale: Option<String>,
    /// The collection it is made with (MongoDB).
    pub first_collection: Option<String>,
}

/// Reads a database from its object (`{ name, ifNotExists, charset, collation, encoding, template, owner, locale,
/// firstCollection }`).
#[must_use]
pub fn read(design: &Document) -> (Database, Vec<Issue>) {
    let mut issues = Vec::new();
    let mut text_of = |key: &str| match design.get(key) {
        None | Some(Bson::Null | Bson::Undefined) => None,
        Some(Bson::String(value)) => Some(value.trim().to_owned()).filter(|value| !value.is_empty()),
        Some(_) => {
            issues.push(Issue::error(key, "has to be a text."));
            None
        }
    };
    let name = text_of("name").unwrap_or_default();
    let charset = text_of("charset");
    let collation = text_of("collation");
    let encoding = text_of("encoding");
    let template = text_of("template");
    let owner = text_of("owner");
    let locale = text_of("locale");
    let first_collection = text_of("firstCollection");
    let if_not_exists = match design.get("ifNotExists") {
        None | Some(Bson::Null | Bson::Undefined) => None,
        Some(Bson::Boolean(flag)) => Some(*flag),
        Some(_) => {
            issues.push(Issue::error("ifNotExists", "has to be true or false."));
            None
        }
    };
    let database =
        Database { name, if_not_exists, charset, collation, encoding, template, owner, locale, first_collection };
    (database, issues)
}

/// Whether a value is one word : letters, digits and `_`.
fn is_word(value: &str) -> bool {
    value.chars().all(|character| character.is_ascii_alphanumeric() || character == '_')
}

/// What the database would refuse in a design of a database.
#[must_use]
pub fn check(kind: Kind, database: &Database) -> Vec<Issue> {
    let mut issues = Vec::new();
    match kind {
        Kind::MongoDb => {
            if database.name.is_empty() {
                issues.push(Issue::error("name", "The database needs a name."));
            } else if let Some(wrong) = database.name.chars().find(|character| "/\\. \"$*<>:|?\0".contains(*character))
            {
                issues.push(Issue::error("name", format!("A database of MongoDB can not have `{wrong}` in its name.")));
            } else if database.name.len() > 63 {
                issues.push(Issue::error("name", "The name of a database of MongoDB is 63 bytes at most."));
            }
            if let Some(first) = &database.first_collection
                && let Some(problem) = names::problem(kind, "The first collection", first)
            {
                issues.push(Issue::error("firstCollection", problem));
            }
        }
        _ => {
            if let Some(problem) = names::problem(kind, "The database", &database.name) {
                issues.push(Issue::error("name", problem));
            }
        }
    }
    let only = |issues: &mut Vec<Issue>, key: &str, set: bool, allowed: bool, who: &str| {
        if set && !allowed {
            issues.push(Issue::error(key, format!("Only {who} take this option.")));
        }
    };
    let postgresql = kind == Kind::PostgreSql;
    only(&mut issues, "charset", database.charset.is_some(), kind.is_mysql(), "MySQL and MariaDB");
    only(&mut issues, "collation", database.collation.is_some(), kind.is_mysql(), "MySQL and MariaDB");
    for (key, value) in [
        ("encoding", &database.encoding),
        ("template", &database.template),
        ("owner", &database.owner),
        ("locale", &database.locale),
    ] {
        only(&mut issues, key, value.is_some(), postgresql, "PostgreSQL databases");
    }
    only(
        &mut issues,
        "firstCollection",
        database.first_collection.is_some(),
        kind == Kind::MongoDb,
        "MongoDB databases",
    );
    for (key, value) in
        [("charset", &database.charset), ("collation", &database.collation), ("encoding", &database.encoding)]
    {
        if value.as_deref().is_some_and(|value| !is_word(value)) {
            issues.push(Issue::error(key, "It is named by one word : letters, digits and _."));
        }
    }
    if let Some(locale) = &database.locale
        && !locale
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '.' | '-' | '@'))
    {
        issues.push(Issue::error("locale", "A locale is written like en_US.UTF-8."));
    }
    for (key, value, what) in
        [("owner", &database.owner, "The owner"), ("template", &database.template, "The template")]
    {
        if let Some(value) = value
            && let Some(problem) = names::problem(kind, what, value)
        {
            issues.push(Issue::error(key, problem));
        }
    }
    if database.if_not_exists == Some(true) && postgresql {
        issues.push(Issue::error(
            "ifNotExists",
            "PostgreSQL makes a database only when there is none of its name : it says so.",
        ));
    }
    issues
}

/// The statements which make the database. MongoDB has no statements : its database is made with its first collection
/// ([`first_collection`]).
#[must_use]
pub fn statements(kind: Kind, database: &Database) -> Vec<String> {
    let name = quote(kind, &database.name);
    let if_not_exists = database.if_not_exists.unwrap_or(kind.is_mysql());
    match kind {
        Kind::MySql | Kind::MariaDb => {
            let mut statement = format!("CREATE DATABASE {}{name}", if if_not_exists { "IF NOT EXISTS " } else { "" });
            if let Some(charset) = &database.charset {
                statement.push_str(&format!(" CHARACTER SET {charset}"));
            }
            if let Some(collation) = &database.collation {
                statement.push_str(&format!(" COLLATE {collation}"));
            }
            vec![statement]
        }
        Kind::PostgreSql => {
            let mut statement = format!("CREATE DATABASE {name}");
            if let Some(owner) = &database.owner {
                statement.push_str(&format!(" OWNER {}", quote(kind, owner)));
            }
            if let Some(template) = &database.template {
                statement.push_str(&format!(" TEMPLATE {}", quote(kind, template)));
            }
            if let Some(encoding) = &database.encoding {
                statement.push_str(&format!(" ENCODING {}", text(kind, encoding)));
            }
            if let Some(locale) = &database.locale {
                statement.push_str(&format!(" LOCALE {}", text(kind, locale)));
            }
            vec![statement]
        }
        Kind::MongoDb => Vec::new(),
    }
}

/// The collection a database of MongoDB is made with : the one of the design, else `default`.
#[must_use]
pub fn first_collection<'a>(database: &'a Database, default: &'a str) -> &'a str {
    database.first_collection.as_deref().unwrap_or(default)
}

/// What a design of a database makes : its statements and its script, or what is wrong with it. `first` is the
/// collection a database of MongoDB is made with when the design names none.
#[must_use]
pub fn generate(kind: Kind, design: &Document, first: &str) -> Generated {
    let (database, mut issues) = read(design);
    issues.extend(check(kind, &database));
    if has_errors(&issues) {
        return Generated { issues, ..Generated::default() };
    }
    if kind == Kind::MongoDb {
        let collection = first_collection(&database, first);
        let script = format!(
            "use {}\ndb.createCollection({});\n",
            database.name,
            serde_json::to_string(collection).unwrap_or_default()
        );
        return Generated { statements: Vec::new(), script, issues };
    }
    let statements = statements(kind, &database);
    let script = crate::sql::script(&statements);
    Generated { statements, script, issues }
}

// ── A database there is ───────────────────────────────────────────────────────────────────────────────────────────

/// The statements which read what a server says of a database : MongoDB says nothing a design holds.
#[must_use]
pub fn queries(kind: Kind, name: &str) -> Vec<Query> {
    let named = text(kind, name);
    let sql = match kind {
        Kind::MySql | Kind::MariaDb => format!(
            "SELECT DEFAULT_CHARACTER_SET_NAME AS charset, DEFAULT_COLLATION_NAME AS collation \
             FROM information_schema.SCHEMATA WHERE SCHEMA_NAME = {named}"
        ),
        Kind::PostgreSql => format!(
            "SELECT pg_get_userbyid(d.datdba) AS owner, pg_encoding_to_char(d.encoding) AS encoding, \
             d.datcollate AS locale FROM pg_database d WHERE d.datname = {named}"
        ),
        Kind::MongoDb => return Vec::new(),
    };
    vec![Query { name: "database", sql }]
}

/// The design of a database there is, from the rows of its [`queries`] : what it was made with, and its name as
/// `originalName`.
#[must_use]
pub fn design_of(kind: Kind, name: &str, rows: &Rows) -> Read {
    let row = rows.get("database").and_then(|rows| rows.first());
    if kind != Kind::MongoDb && row.is_none() {
        return Read { found: false, design: Document::new(), notes: Vec::new() };
    }
    let mut design = doc! { "name": name, "originalName": name };
    let value = |key: &str| {
        row.and_then(|row| {
            row.iter().find(|(column, _)| column.eq_ignore_ascii_case(key)).and_then(|(_, value)| value.as_str())
        })
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
    };
    let keys: &[&str] = match kind {
        Kind::MySql | Kind::MariaDb => &["charset", "collation"],
        Kind::PostgreSql => &["owner", "encoding", "locale"],
        Kind::MongoDb => &[],
    };
    for key in keys {
        if let Some(value) = value(key) {
            design.insert(*key, value);
        }
    }
    Read { found: true, design, notes: Vec::new() }
}

/// A change of a database, for the person.
fn change(action: &'static str, name: &str, detail: impl Into<String>, path: &str, risky: bool) -> Change {
    Change { what: "database", action, name: name.to_owned(), detail: detail.into(), path: path.to_owned(), risky }
}

/// The statements which change a database from its design `old` into `new`, what they change, or what its kind of
/// database can not change. `tables` are the tables of the database : MySQL, MariaDB and MongoDB rename a database by
/// moving them into a new one.
#[must_use]
pub fn alter(kind: Kind, old: &Document, new: &Document, tables: &[String]) -> Altered {
    let (before, _) = read(old);
    let (after, mut issues) = read(new);
    issues.extend(check(kind, &after));
    issues.retain(|issue| issue.path != "ifNotExists");
    let renamed = before.name != after.name;
    let mut statements: Vec<String> = Vec::new();
    let mut commands: Vec<Document> = Vec::new();
    let mut changes = Vec::new();
    let (name, new_name) = (quote(kind, &before.name), quote(kind, &after.name));
    let differs = |left: &Option<String>, right: &Option<String>| right.is_some() && left != right;
    match kind {
        Kind::MySql | Kind::MariaDb => {
            let charset = differs(&before.charset, &after.charset);
            let collation = differs(&before.collation, &after.collation);
            if renamed {
                // A database of MySQL is renamed by moving its tables into a new one.
                let made = Database { if_not_exists: Some(false), ..after.clone() };
                statements.extend(self::statements(kind, &made));
                for table in tables {
                    statements.push(format!(
                        "RENAME TABLE {name}.{} TO {new_name}.{}",
                        quote(kind, table),
                        quote(kind, table)
                    ));
                }
                statements.push(format!("DROP DATABASE {name}"));
                changes.push(change(
                    "rename",
                    &after.name,
                    format!("was {} : {} tables move", before.name, tables.len()),
                    "name",
                    true,
                ));
                issues.push(Issue::warning(
                    "name",
                    format!(
                        "{} renames no database : a new one is made, the tables move into it, and {} is removed. Views, procedures, triggers and the rights given on {} do not move.",
                        kind.label(),
                        before.name,
                        before.name
                    ),
                ));
            } else if charset || collation {
                let mut statement = format!("ALTER DATABASE {name}");
                if let Some(charset) = &after.charset {
                    statement.push_str(&format!(" CHARACTER SET {charset}"));
                }
                if let Some(collation) = &after.collation {
                    statement.push_str(&format!(" COLLATE {collation}"));
                }
                statements.push(statement);
                changes.push(change("change", &after.name, "character set and collation", "collation", false));
                issues.push(Issue::warning(
                    "collation",
                    "The tables there are keep their character set and collation : the new ones are for the tables made after.",
                ));
            }
        }
        Kind::PostgreSql => {
            if renamed {
                statements.push(format!("ALTER DATABASE {name} RENAME TO {new_name}"));
                changes.push(change("rename", &after.name, format!("was {}", before.name), "name", true));
                issues.push(Issue::warning(
                    "name",
                    "PostgreSQL renames a database nobody is connected to : the connections of the instance to it are closed first.",
                ));
            }
            if differs(&before.owner, &after.owner) {
                let owner = after.owner.clone().unwrap_or_default();
                statements.push(format!("ALTER DATABASE {new_name} OWNER TO {}", quote(kind, &owner)));
                changes.push(change("change", &after.name, format!("owner {owner}"), "owner", false));
            }
            for (key, was, now) in [
                ("encoding", &before.encoding, &after.encoding),
                ("locale", &before.locale, &after.locale),
                ("template", &None, &after.template),
            ] {
                if differs(was, now) {
                    issues.push(Issue::error(key, "PostgreSQL keeps this as the database was made with it."));
                }
            }
        }
        Kind::MongoDb => {
            if renamed {
                for table in tables {
                    commands.push(doc! {
                        "renameCollection": format!("{}.{table}", before.name),
                        "to": format!("{}.{table}", after.name),
                        "dropTarget": false,
                    });
                }
                changes.push(change(
                    "rename",
                    &after.name,
                    format!("was {} : {} collections move", before.name, tables.len()),
                    "name",
                    true,
                ));
                issues.push(Issue::warning(
                    "name",
                    format!("MongoDB renames no database : each collection moves into {}, and {} goes once it is empty. Views and users of the database do not move.", after.name, before.name),
                ));
            }
        }
    }
    if has_errors(&issues) {
        return Altered { generated: Generated { issues, ..Generated::default() }, changes };
    }
    if kind == Kind::MongoDb {
        let script = mongo::script(&commands);
        return Altered {
            generated: Generated { statements: commands.iter().map(mongo::shell).collect(), script, issues },
            changes,
        };
    }
    let script = crate::sql::script(&statements);
    Altered { generated: Generated { statements, script, issues }, changes }
}

/// The statements which remove a database. `force` closes the connections to it first (PostgreSQL). PostgreSQL ends the other sessions of the database before
/// `DROP DATABASE` rather than `WITH (FORCE)`, which only PostgreSQL 13 and later know : the statements, recorded
/// migrations among them, run on every version. The script of MongoDB says `use` of the database first, as `mongosh`
/// takes it : it is read with [`mongo::parse_in`] in that database.
#[must_use]
pub fn drop(kind: Kind, name: &str, force: bool) -> Generated {
    let mut issues = Vec::new();
    if name.trim().is_empty() {
        issues.push(Issue::error("name", "Name the database to remove."));
        return Generated { issues, ..Generated::default() };
    }
    let quoted = quote(kind, name);
    let statements = match kind {
        Kind::MySql | Kind::MariaDb => vec![format!("DROP DATABASE {quoted}")],
        Kind::PostgreSql if force => vec![
            format!(
                "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = {} AND pid <> pg_backend_pid()",
                text(kind, name)
            ),
            format!("DROP DATABASE {quoted}"),
        ],
        Kind::PostgreSql => vec![format!("DROP DATABASE {quoted}")],
        Kind::MongoDb => {
            let command = doc! { "dropDatabase": 1 };
            return Generated {
                statements: vec![mongo::shell(&command)],
                script: format!("use {name}\n{}", mongo::script(&[command])),
                issues,
            };
        }
    };
    let script = crate::sql::script(&statements);
    Generated { statements, script, issues }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script_of(kind: Kind, design: &Document) -> String {
        let made = generate(kind, design, "first");
        assert!(!has_errors(&made.issues), "{:?}", made.issues);
        made.script
    }

    fn errors(kind: Kind, design: &Document) -> Vec<String> {
        generate(kind, design, "first").issues.into_iter().filter(Issue::is_error).map(|issue| issue.path).collect()
    }

    #[test]
    fn each_database_is_made_with_its_own_options() {
        assert_eq!(script_of(Kind::MySql, &doc! { "name": "shop" }), "CREATE DATABASE IF NOT EXISTS `shop`;\n");
        assert_eq!(
            script_of(
                Kind::MariaDb,
                &doc! { "name": "shop", "ifNotExists": false, "charset": "utf8mb4", "collation": "utf8mb4_unicode_ci" }
            ),
            "CREATE DATABASE `shop` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;\n"
        );
        assert_eq!(
            script_of(
                Kind::PostgreSql,
                &doc! { "name": "Shop", "owner": "app", "template": "template0", "encoding": "UTF8", "locale": "en_US.UTF-8" }
            ),
            "CREATE DATABASE \"Shop\" OWNER app TEMPLATE template0 ENCODING 'UTF8' LOCALE 'en_US.UTF-8';\n"
        );
        assert_eq!(script_of(Kind::MongoDb, &doc! { "name": "shop" }), "use shop\ndb.createCollection(\"first\");\n");
        assert_eq!(
            script_of(Kind::MongoDb, &doc! { "name": "shop", "firstCollection": "users" }),
            "use shop\ndb.createCollection(\"users\");\n"
        );
    }

    #[test]
    fn what_a_database_would_refuse_is_said_at_its_field() {
        assert_eq!(errors(Kind::MySql, &doc! { "name": "" }), ["name"]);
        assert_eq!(errors(Kind::MySql, &doc! { "name": "a", "charset": "utf 8", "owner": "x" }), ["owner", "charset"]);
        assert_eq!(
            errors(Kind::PostgreSql, &doc! { "name": "a", "ifNotExists": true, "collation": "C" }),
            ["collation", "ifNotExists"]
        );
        assert_eq!(errors(Kind::PostgreSql, &doc! { "name": "a", "locale": "en US", "owner": "" }), ["locale"]);
        assert_eq!(errors(Kind::MongoDb, &doc! { "name": "a.b" }), ["name"]);
        assert_eq!(errors(Kind::MongoDb, &doc! { "name": "x".repeat(64) }), ["name"]);
        assert_eq!(errors(Kind::MongoDb, &doc! { "name": "a", "firstCollection": "system.x" }), ["firstCollection"]);
        assert_eq!(errors(Kind::MySql, &doc! { "name": "a", "firstCollection": "c" }), ["firstCollection"]);
        assert_eq!(errors(Kind::MySql, &doc! { "name": 5, "ifNotExists": "yes" }), ["name", "ifNotExists", "name"]);
    }

    #[test]
    fn a_database_there_is_is_read_back_with_its_options() {
        let rows: Rows = [("database".to_owned(), vec![doc! { "CHARSET": "utf8mb4", "collation": "utf8mb4_bin" }])]
            .into_iter()
            .collect();
        let read = design_of(Kind::MySql, "shop", &rows);
        assert!(read.found);
        assert_eq!(
            read.design,
            doc! { "name": "shop", "originalName": "shop", "charset": "utf8mb4", "collation": "utf8mb4_bin" }
        );
        assert!(!design_of(Kind::PostgreSql, "x", &Rows::new()).found);
        assert!(queries(Kind::PostgreSql, "a'b")[0].sql.contains("'a''b'"));
    }

    #[test]
    fn a_database_is_changed_the_way_its_kind_changes_one() {
        let old =
            doc! { "name": "shop", "originalName": "shop", "charset": "latin1", "collation": "latin1_swedish_ci" };
        let new = doc! { "name": "shop", "charset": "utf8mb4", "collation": "utf8mb4_bin" };
        let altered = alter(Kind::MySql, &old, &new, &[]);
        assert_eq!(altered.generated.statements, ["ALTER DATABASE `shop` CHARACTER SET utf8mb4 COLLATE utf8mb4_bin"]);
        let moved =
            alter(Kind::MySql, &old, &doc! { "name": "store", "charset": "latin1" }, &["a".to_owned(), "b".to_owned()]);
        assert_eq!(
            moved.generated.statements,
            [
                "CREATE DATABASE `store` CHARACTER SET latin1",
                "RENAME TABLE `shop`.`a` TO `store`.`a`",
                "RENAME TABLE `shop`.`b` TO `store`.`b`",
                "DROP DATABASE `shop`",
            ]
        );
        assert!(moved.changes[0].risky);
        let pg = alter(
            Kind::PostgreSql,
            &doc! { "name": "shop", "owner": "a", "encoding": "UTF8" },
            &doc! { "name": "Store", "owner": "b", "encoding": "UTF8" },
            &[],
        );
        assert_eq!(
            pg.generated.statements,
            ["ALTER DATABASE shop RENAME TO \"Store\"", "ALTER DATABASE \"Store\" OWNER TO b"]
        );
        let refused = alter(
            Kind::PostgreSql,
            &doc! { "name": "shop", "encoding": "UTF8" },
            &doc! { "name": "shop", "encoding": "LATIN1" },
            &[],
        );
        assert!(has_errors(&refused.generated.issues));
        let mongo = alter(Kind::MongoDb, &doc! { "name": "a" }, &doc! { "name": "b" }, &["users".to_owned()]);
        assert!(mongo.generated.statements[0].starts_with("db.adminCommand("), "{:?}", mongo.generated.statements);
        assert!(alter(Kind::MySql, &old, &old, &[]).generated.statements.is_empty());
    }

    #[test]
    fn a_database_is_removed_the_way_its_kind_removes_one() {
        assert_eq!(
            drop(Kind::PostgreSql, "shop", true).statements,
            [
                "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = 'shop' AND pid <> pg_backend_pid()",
                "DROP DATABASE shop"
            ]
        );
        assert!(drop(Kind::PostgreSql, "it's", true).statements[0].contains("datname = 'it''s'"));
        assert_eq!(drop(Kind::MongoDb, "shop", false).script, "use shop\ndb.runCommand({ \"dropDatabase\": 1 });\n");
        assert!(has_errors(&drop(Kind::MySql, "", false).issues));
    }

    /// The statements of a script as the server runs them : the commands of MongoDB read from it in `database`, the
    /// statements of the others split out of it.
    fn read_back(kind: Kind, database: &str, made: &Generated) -> Vec<String> {
        if kind == Kind::MongoDb {
            return mongo::parse_in(&made.script, database)
                .unwrap_or_else(|problem| panic!("{kind:?} : {problem}\n{}", made.script))
                .into_iter()
                .map(|statement| statement.command.to_string())
                .collect();
        }
        crate::script::split(kind, &made.script).into_iter().map(|statement| statement.text).collect()
    }

    /// The statements one by one, as the server runs them.
    fn one_by_one(kind: Kind, made: &Generated) -> Vec<String> {
        if kind == Kind::MongoDb {
            return made
                .statements
                .iter()
                .flat_map(|text| mongo::parse(text).unwrap_or_else(|problem| panic!("{problem}\n{text}")))
                .map(|statement| statement.command.to_string())
                .collect();
        }
        made.statements.clone()
    }

    /// The script of a database removed, made or renamed runs as it is, in the database it runs in, and runs what its
    /// statements say : the panel shows the script and runs it (a MongoDB script says `use` of its database first).
    #[test]
    fn the_script_of_a_database_runs_as_it_is_where_it_runs() {
        for kind in Kind::ALL {
            for name in ["shop", "my-shop", "it's", "Shop2026", "boutique_é"] {
                for force in [false, true] {
                    let made = drop(kind, name, force);
                    assert!(made.issues.is_empty(), "{kind:?} {name} : {:?}", made.issues);
                    assert!(!made.statements.is_empty(), "{kind:?} {name}");
                    let read = read_back(kind, name, &made);
                    assert_eq!(read, one_by_one(kind, &made), "{kind:?} {name} force {force}\n{}", made.script);
                }
            }
        }
        assert_eq!(read_back(Kind::MongoDb, "shop", &drop(Kind::MongoDb, "shop", true)), [r#"{ "dropDatabase": 1 }"#]);
        // A script of MongoDB runs in its own database only.
        assert!(mongo::parse_in(&drop(Kind::MongoDb, "shop", false).script, "other").is_err());
        // The database made : MongoDB makes it with its first collection, in it.
        let made = generate(Kind::MongoDb, &doc! { "name": "shop" }, "first");
        assert_eq!(read_back(Kind::MongoDb, "shop", &made), [r#"{ "create": "first" }"#]);
        for kind in Kind::ALL.into_iter().filter(|kind| *kind != Kind::MongoDb) {
            let made = generate(kind, &doc! { "name": "shop" }, "first");
            assert_eq!(read_back(kind, "", &made).len(), made.statements.len(), "{kind:?}\n{}", made.script);
        }
        // The database renamed.
        for kind in Kind::ALL {
            let renamed = alter(kind, &doc! { "name": "shop" }, &doc! { "name": "store" }, &["users".to_owned()]);
            assert!(!has_errors(&renamed.generated.issues), "{kind:?} : {:?}", renamed.generated.issues);
            let made = &renamed.generated;
            assert_eq!(read_back(kind, "shop", made), one_by_one(kind, made), "{kind:?}\n{}", made.script);
        }
    }
}
