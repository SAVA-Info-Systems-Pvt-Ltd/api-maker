//! Names and texts as a statement writes them, and what a database takes as a name.
//!
//! A name is written so that the table gets the name the person typed, letter for letter :
//!
//! - MySQL and MariaDB between `` ` ``, always : what their own tools write, and their names are compared without
//!   the case of their letters anyway.
//! - PostgreSQL keeps a name in small letters when it is not quoted : a name is quoted only when it would be read
//!   otherwise (`Orders`, a word of SQL, a name with a space). `orders` stays as it is, and the statement reads as
//!   people write it.

use crate::Kind;

/// The words PostgreSQL does not take as a name without quotes (the `reserved` ones of its list of key words).
const POSTGRESQL_RESERVED: &[&str] = &[
    "all",
    "analyse",
    "analyze",
    "and",
    "any",
    "array",
    "as",
    "asc",
    "asymmetric",
    "authorization",
    "binary",
    "both",
    "case",
    "cast",
    "check",
    "collate",
    "collation",
    "column",
    "concurrently",
    "constraint",
    "create",
    "cross",
    "current_catalog",
    "current_date",
    "current_role",
    "current_schema",
    "current_time",
    "current_timestamp",
    "current_user",
    "default",
    "deferrable",
    "desc",
    "distinct",
    "do",
    "else",
    "end",
    "except",
    "false",
    "fetch",
    "for",
    "foreign",
    "freeze",
    "from",
    "full",
    "grant",
    "group",
    "having",
    "ilike",
    "in",
    "initially",
    "inner",
    "intersect",
    "into",
    "is",
    "isnull",
    "join",
    "lateral",
    "leading",
    "left",
    "like",
    "limit",
    "localtime",
    "localtimestamp",
    "natural",
    "not",
    "notnull",
    "null",
    "offset",
    "on",
    "only",
    "or",
    "order",
    "outer",
    "overlaps",
    "placing",
    "primary",
    "references",
    "returning",
    "right",
    "select",
    "session_user",
    "similar",
    "some",
    "symmetric",
    "system_user",
    "table",
    "tablesample",
    "then",
    "to",
    "trailing",
    "true",
    "union",
    "unique",
    "user",
    "using",
    "variadic",
    "verbose",
    "when",
    "where",
    "window",
    "with",
];

/// A name as a statement of this kind of database writes it, so that it names what the person typed.
#[must_use]
pub fn quote(kind: Kind, name: &str) -> String {
    match kind {
        Kind::MySql | Kind::MariaDb => format!("`{}`", name.replace('`', "``")),
        Kind::PostgreSql if is_plain_postgresql(name) => name.to_owned(),
        Kind::PostgreSql | Kind::MongoDb => double_quoted(name),
    }
}

/// A name between `"`, every `"` twice.
#[must_use]
pub fn double_quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Whether PostgreSQL reads a name without quotes as itself : small letters, digits and `_`, not starting with a
/// digit, and no reserved word.
fn is_plain_postgresql(name: &str) -> bool {
    let mut characters = name.chars();
    characters.next().is_some_and(|first| first.is_ascii_lowercase() || first == '_')
        && characters.all(|character| character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_')
        && !POSTGRESQL_RESERVED.contains(&name)
}

/// A table named with its schema when it has one.
#[must_use]
pub fn qualified(kind: Kind, schema: Option<&str>, name: &str) -> String {
    match schema.filter(|schema| !schema.is_empty()) {
        Some(schema) => format!("{}.{}", quote(kind, schema), quote(kind, name)),
        None => quote(kind, name),
    }
}

/// A text as a statement writes it : between `'`, every `'` twice. MySQL and MariaDB read a `\` as the start of an
/// escape, so it is written twice there too.
#[must_use]
pub fn text(kind: Kind, value: &str) -> String {
    match kind {
        Kind::MySql | Kind::MariaDb => {
            let mut written = String::with_capacity(value.len() + 2);
            written.push('\'');
            for character in value.chars() {
                match character {
                    '\'' => written.push_str("''"),
                    '\\' => written.push_str("\\\\"),
                    '\0' => written.push_str("\\0"),
                    other => written.push(other),
                }
            }
            written.push('\'');
            written
        }
        Kind::PostgreSql | Kind::MongoDb => format!("'{}'", value.replace('\'', "''")),
    }
}

/// The longest name a table, a column or a constraint can have, and whether it is counted in bytes (else in
/// characters).
#[must_use]
pub fn longest(kind: Kind) -> (usize, bool) {
    match kind {
        Kind::MySql | Kind::MariaDb => (64, false),
        // NAMEDATALEN is 64 : 63 bytes and the end of the text. A longer name is cut, without an error.
        Kind::PostgreSql => (63, true),
        // A collection is named with its database in 255 bytes : the database is counted where it is known.
        Kind::MongoDb => (255, true),
    }
}

/// What is wrong with a name of a table, a column or a constraint, in words for the person : `None` when the
/// database takes it. `what` says what it names (`The table`).
#[must_use]
pub fn problem(kind: Kind, what: &str, name: &str) -> Option<String> {
    if name.trim().is_empty() {
        return Some(format!("{what} needs a name."));
    }
    if name.contains('\0') {
        return Some(format!("{what} can not have the character NUL in its name."));
    }
    let (most, in_bytes) = longest(kind);
    let length = if in_bytes { name.len() } else { name.chars().count() };
    if length > most {
        let unit = if in_bytes { "bytes" } else { "characters" };
        return Some(format!(
            "The name of {} is {length} {unit} long : {} takes {most} at most.",
            lower(what),
            kind.label()
        ));
    }
    match kind {
        Kind::MySql | Kind::MariaDb if name.ends_with(' ') => {
            Some(format!("{what} can not have a name which ends with a space on {}.", kind.label()))
        }
        Kind::MongoDb if name.contains('$') => Some(format!("{what} can not have `$` in its name on MongoDB.")),
        Kind::MongoDb if name.starts_with("system.") => {
            Some(format!("{what} can not have a name which starts with `system.` : MongoDB keeps those."))
        }
        _ => None,
    }
}

/// `The table` as `the table`.
fn lower(what: &str) -> String {
    let mut characters = what.chars();
    characters.next().map(|first| first.to_lowercase().chain(characters).collect()).unwrap_or_default()
}

/// A name made of parts (`fk_orders_customer_id`), cut to the longest a name can be : a cut name ends with a short
/// hash of the whole name, so that two long names which only differ at their ends stay apart.
#[must_use]
pub fn made(kind: Kind, parts: &[&str]) -> String {
    let whole: String =
        parts.iter().filter(|part| !part.is_empty()).copied().collect::<Vec<&str>>().join("_").replace(['.', ' '], "_");
    let (most, _) = longest(kind);
    if whole.len() <= most {
        return whole;
    }
    let hash = format!("{:08x}", fnv(&whole));
    let mut cut = String::with_capacity(most);
    for character in whole.chars() {
        if cut.len() + character.len_utf8() + 1 + hash.len() > most {
            break;
        }
        cut.push(character);
    }
    format!("{cut}_{hash}")
}

/// The FNV-1a hash of a text, folded into 32 bits : the same text gives the same hash on every machine.
fn fnv(text: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in text.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_quoted_the_way_each_database_keeps_what_was_typed() {
        assert_eq!(quote(Kind::MySql, "orders"), "`orders`");
        assert_eq!(quote(Kind::MariaDb, "a`b"), "`a``b`");
        assert_eq!(quote(Kind::PostgreSql, "orders"), "orders");
        assert_eq!(quote(Kind::PostgreSql, "_orders_2"), "_orders_2");
        for name in ["Orders", "my orders", "2orders", "order", "user", "where", "a\"b", "año", "a$b", ""] {
            assert_eq!(quote(Kind::PostgreSql, name), double_quoted(name), "{name}");
        }
        assert_eq!(double_quoted("a\"b"), "\"a\"\"b\"");
        assert_eq!(qualified(Kind::PostgreSql, Some("sales"), "Orders"), "sales.\"Orders\"");
        assert_eq!(qualified(Kind::PostgreSql, Some(""), "orders"), "orders");
        assert_eq!(qualified(Kind::MySql, None, "orders"), "`orders`");
    }

    #[test]
    fn a_text_is_written_so_that_nothing_in_it_ends_it() {
        assert_eq!(text(Kind::MySql, r"it's a \ path"), r"'it''s a \\ path'");
        assert_eq!(text(Kind::MariaDb, "nul\0"), r"'nul\0'");
        assert_eq!(text(Kind::PostgreSql, r"it's a \ path"), r"'it''s a \ path'");
    }

    #[test]
    fn a_name_is_refused_when_the_database_would_not_take_it_as_it_is() {
        assert_eq!(problem(Kind::MySql, "The table", "orders"), None);
        assert_eq!(problem(Kind::MySql, "The table", "  ").as_deref(), Some("The table needs a name."));
        assert!(problem(Kind::MySql, "A column", "a\0b").is_some_and(|said| said.contains("NUL")));
        assert_eq!(problem(Kind::MySql, "The table", &"a".repeat(64)), None);
        assert_eq!(
            problem(Kind::MySql, "The table", &"a".repeat(65)).as_deref(),
            Some("The name of the table is 65 characters long : MySQL takes 64 at most.")
        );
        // A letter of two bytes counts twice on PostgreSQL, once on MySQL.
        assert_eq!(problem(Kind::MySql, "The table", &"é".repeat(60)), None);
        assert!(problem(Kind::PostgreSql, "The table", &"é".repeat(32)).is_some());
        assert!(problem(Kind::MariaDb, "A column", "name ").is_some_and(|said| said.contains("space")));
        assert_eq!(problem(Kind::PostgreSql, "A column", "a\"b"), None);
        assert!(problem(Kind::MongoDb, "The collection", "a$b").is_some());
        assert!(problem(Kind::MongoDb, "The collection", "system.users").is_some());
    }

    #[test]
    fn a_made_name_fits_and_long_ones_stay_apart() {
        assert_eq!(made(Kind::MySql, &["fk", "orders", "customer_id"]), "fk_orders_customer_id");
        assert_eq!(made(Kind::PostgreSql, &["ix", "sales.orders", "", "at"]), "ix_sales_orders_at");
        let long = "a".repeat(80);
        let one = made(Kind::PostgreSql, &["ix", &long, "x"]);
        let two = made(Kind::PostgreSql, &["ix", &long, "y"]);
        assert!(one.len() <= 63 && two.len() <= 63, "{one} {two}");
        assert_ne!(one, two);
        assert_eq!(one, made(Kind::PostgreSql, &["ix", &long, "x"]), "the same parts make the same name");
        let wide = "é".repeat(40);
        assert!(made(Kind::PostgreSql, &["ix", &wide]).len() <= 63);
    }

    proptest::proptest! {
        /// Whatever a name holds, it reads back as one name : the quotes it is written between end where it ends.
        #[test]
        fn a_quoted_name_ends_where_the_name_ends(name in "[a-zA-Z0-9 _\"`\\]\\[$#é-]{0,20}") {
            for kind in [Kind::MySql, Kind::PostgreSql] {
                let written = quote(kind, &name);
                let (open, close) = match kind {
                    Kind::MySql => ('`', '`'),
                    _ => ('"', '"'),
                };
                if !written.starts_with(open) {
                    proptest::prop_assert_eq!(&written, &name);
                    continue;
                }
                // Read back : every doubled closing character is one character of the name.
                let inner = &written[open.len_utf8()..written.len() - close.len_utf8()];
                let doubled = format!("{close}{close}");
                proptest::prop_assert!(!inner.replace(&doubled, "").contains(close), "{}", written);
                proptest::prop_assert_eq!(inner.replace(&doubled, &close.to_string()), name.clone());
            }
        }
    }
}
