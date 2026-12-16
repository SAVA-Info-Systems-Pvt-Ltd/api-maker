//! What the designer of the panel is told about a kind of database : its types, what its tables can have, the words
//! it offers as suggestions, and the script an editor starts with.

use bson::{Bson, Document, doc};

use crate::design::{index_methods, key_actions};
use crate::types::{self, DataType, Group};
use crate::{Kind, examples, names};

/// The expressions a default of a column is often made of, offered as suggestions.
#[must_use]
pub fn default_expressions(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::MySql => {
            &["CURRENT_TIMESTAMP", "CURRENT_TIMESTAMP(6)", "(UUID())", "(CURRENT_DATE)", "(UUID_TO_BIN(UUID()))"]
        }
        Kind::MariaDb => &["CURRENT_TIMESTAMP", "CURRENT_TIMESTAMP(6)", "UUID()", "CURDATE()"],
        Kind::PostgreSql => &[
            "now()",
            "CURRENT_TIMESTAMP",
            "CURRENT_DATE",
            "gen_random_uuid()",
            "clock_timestamp()",
            "'{}'::jsonb",
            "CURRENT_USER",
        ],
        Kind::MongoDb => &[],
    }
}

/// The storage engines, character sets and collations offered as suggestions : a person may type others.
fn suggestions(kind: Kind) -> Document {
    let engines: &[&str] = match kind {
        Kind::MySql => &["InnoDB", "MyISAM", "MEMORY", "ARCHIVE", "CSV"],
        Kind::MariaDb => &["InnoDB", "Aria", "MyISAM", "MEMORY", "ARCHIVE", "CSV"],
        _ => &[],
    };
    let charsets: &[&str] =
        if kind.is_mysql() { &["utf8mb4", "utf8mb3", "latin1", "ascii", "binary", "utf16", "utf32"] } else { &[] };
    let collations: &[&str] = match kind {
        Kind::MySql => {
            &["utf8mb4_0900_ai_ci", "utf8mb4_0900_as_cs", "utf8mb4_unicode_ci", "utf8mb4_general_ci", "utf8mb4_bin"]
        }
        Kind::MariaDb => &["utf8mb4_uca1400_ai_ci", "utf8mb4_unicode_ci", "utf8mb4_general_ci", "utf8mb4_bin"],
        Kind::PostgreSql => &["C", "POSIX", "en_US", "und-x-icu"],
        Kind::MongoDb => &["simple", "en", "fr", "de", "es", "hi", "zh"],
    };
    doc! { "engines": engines, "charsets": charsets, "collations": collations }
}

/// What a table of the kind can have : the panel shows the fields of what it can.
fn features(kind: Kind) -> Document {
    let sql = kind.is_sql();
    let mysql = kind.is_mysql();
    doc! {
        "primaryKey": sql,
        "autoIncrement": sql,
        "identityAlways": matches!(kind, Kind::PostgreSql),
        "identityIncrement": sql && !mysql,
        "unsigned": mysql,
        "arrays": kind == Kind::PostgreSql,
        "defaults": sql,
        "onUpdateCurrentTimestamp": mysql,
        "computed": sql,
        "computedStored": matches!(kind, Kind::MySql | Kind::MariaDb | Kind::PostgreSql),
        "checks": sql,
        "foreignKeys": sql,
        "onUpdateActions": sql,
        "comments": true,
        "charset": mysql,
        "collation": kind != Kind::MongoDb,
        "partialIndexes": matches!(kind, Kind::PostgreSql),
        "indexPrefix": mysql,
        "engine": mysql,
        "tablespace": matches!(kind, Kind::PostgreSql),
        "unlogged": kind == Kind::PostgreSql,
        "ifNotExists": sql,
        "primaryKeyName": sql && !mysql,
        "fieldLimits": kind == Kind::MongoDb,
        "collectionOptions": kind == Kind::MongoDb,
        "transactions": kind.transactional_ddl(),
    }
}

/// What a new database of the kind can be told (`database.rs`).
fn database_options(kind: Kind) -> Vec<&'static str> {
    match kind {
        Kind::MySql | Kind::MariaDb => vec!["ifNotExists", "charset", "collation"],
        Kind::PostgreSql => vec!["owner", "template", "encoding", "locale"],
        Kind::MongoDb => vec!["firstCollection"],
    }
}

/// The language of the editor of scripts (Monaco).
fn language(kind: Kind) -> &'static str {
    match kind {
        Kind::MySql | Kind::MariaDb => "mysql",
        Kind::PostgreSql => "pgsql",
        Kind::MongoDb => "javascript",
    }
}

/// Everything the designer is told about a kind of database.
#[must_use]
pub fn of(kind: Kind) -> Document {
    let (longest, in_bytes) = names::longest(kind);
    let groups: Vec<Document> =
        Group::ALL.iter().map(|group| doc! { "name": group.name(), "label": group.label() }).collect();
    doc! {
        "kind": kind.name(),
        "label": kind.label(),
        "sql": kind.is_sql(),
        "types": types::of(kind).iter().map(DataType::to_document).collect::<Vec<Document>>(),
        "groups": groups,
        "aliases": types::aliases(kind),
        "indexMethods": index_methods(kind),
        "onDelete": key_actions(kind),
        "onUpdate": key_actions(kind),
        "defaultExpressions": default_expressions(kind),
        "suggestions": suggestions(kind),
        "features": features(kind),
        "databaseOptions": database_options(kind),
        "longestName": i64::try_from(longest).unwrap_or(i64::MAX),
        "nameInBytes": in_bytes,
        "defaultSchema": kind.default_schema().map_or(Bson::Null, Bson::from),
        "language": language(kind),
        "example": examples::of(kind),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_tells_the_designer_what_it_has() {
        for kind in Kind::ALL {
            let meta = of(kind);
            assert_eq!(meta.get_str("kind").ok(), Some(kind.name()));
            assert_eq!(meta.get_array("types").map(Vec::len).ok(), Some(types::of(kind).len()));
            assert_eq!(meta.get_array("groups").map(Vec::len).ok(), Some(Group::ALL.len()));
            assert!(meta.get_str("example").is_ok_and(|example| !example.is_empty()));
            let features = meta.get_document("features").expect("features");
            assert_eq!(features.get_bool("foreignKeys").ok(), Some(kind.is_sql()));
            assert_eq!(features.get_bool("transactions").ok(), Some(kind.transactional_ddl()));
            for expression in default_expressions(kind) {
                assert!(!expression.contains(';'), "{expression}");
            }
        }
        assert_eq!(of(Kind::PostgreSql).get_str("defaultSchema").ok(), Some("public"));
        assert_eq!(of(Kind::MySql).get("defaultSchema"), Some(&Bson::Null));
        assert_eq!(of(Kind::MongoDb).get_str("language").ok(), Some("javascript"));
        let mysql = of(Kind::MySql);
        let engines = mysql.get_document("suggestions").and_then(|found| found.get_array("engines")).expect("engines");
        assert_eq!(engines.first(), Some(&Bson::from("InnoDB")));
        assert_eq!(of(Kind::PostgreSql).get_array("databaseOptions").map(Vec::len).ok(), Some(4));
        assert_eq!(
            of(Kind::MongoDb).get_document("features").and_then(|found| found.get_bool("primaryKey")).ok(),
            Some(false)
        );
    }
}
