//! Statements read the way a database reads its quotes, for the tests of the statements of the catalogs.
//!
//! A statement is words and signs of SQL, and texts and names between quotes. What a caller named (a database, a
//! table, a field, an index) stands between quotes, or is no part of the text at all (a value which is bound) : the
//! words and signs of a statement are then the same whatever was named. The tests of the engines make names by
//! chance ([`name`], with `proptest` : a name a statement fails for is made smaller until the smallest one which
//! still fails is told) and hold every statement of a catalog to that ([`holds`]).

use proptest::prelude::*;
use proptest::sample::select;

/// How a database reads the quotes of a statement.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Quotes {
    /// A `\` inside a text takes the letter after it with it (MySQL and MariaDB, as they are set up).
    backslash: bool,
    /// Names stand between backticks (MySQL and MariaDB).
    backticks: bool,
}

pub(crate) const MYSQL: Quotes = Quotes { backslash: true, backticks: true };
pub(crate) const POSTGRESQL: Quotes = Quotes { backslash: false, backticks: false };

/// A statement as a database reads it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Read {
    /// Its words and signs outside every quote, with the opening quote where a text or a name stood.
    pub(crate) sql: Vec<String>,
    /// What stood between quotes, each text and name as the database takes it.
    pub(crate) quoted: Vec<String>,
}

/// Reads a statement. `None` when a quote is opened and never closed : what follows the statement on its way to
/// the database would be read as a part of it.
pub(crate) fn read(sql: &str, quotes: Quotes) -> Option<Read> {
    let mut read = Read { sql: Vec::new(), quoted: Vec::new() };
    let mut word = String::new();
    let mut letters = sql.chars().peekable();
    while let Some(letter) = letters.next() {
        let closing = match letter {
            '\'' | '"' => Some(letter),
            '`' if quotes.backticks => Some('`'),
            _ => None,
        };
        if let Some(closing) = closing {
            if !word.is_empty() {
                read.sql.push(std::mem::take(&mut word));
            }
            // A text takes a `\` with the letter after it where the database does. A name never does.
            let escapes = quotes.backslash && matches!(letter, '\'' | '"');
            let mut inside = String::new();
            loop {
                match letters.next()? {
                    '\\' if escapes => inside.push(match letters.next()? {
                        '0' => '\0',
                        'b' => '\u{8}',
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        'Z' => '\u{1a}',
                        other => other,
                    }),
                    found if found == closing => {
                        // Written twice, it is the letter itself.
                        if letters.peek() == Some(&closing) {
                            letters.next();
                            inside.push(closing);
                        } else {
                            break;
                        }
                    }
                    other => inside.push(other),
                }
            }
            read.sql.push(letter.to_string());
            read.quoted.push(inside);
        } else if letter.is_alphanumeric() || matches!(letter, '_' | '$' | '@' | ':' | '.') {
            word.push(letter);
        } else {
            if !word.is_empty() {
                read.sql.push(std::mem::take(&mut word));
            }
            if !letter.is_whitespace() {
                read.sql.push(letter.to_string());
            }
        }
    }
    if !word.is_empty() {
        read.sql.push(word);
    }
    Some(read)
}

/// What the names made by chance are made of : what ends a name, a text or a statement in one database or
/// another, what begins a comment, and what stands for a value.
const PIECES: [&str; 40] = [
    "a",
    "B",
    "7",
    "_",
    " ",
    "'",
    "''",
    "\"",
    "\"\"",
    "`",
    "``",
    "[",
    "]",
    "]]",
    "\\",
    "\\'",
    "\\\\",
    "\\\"",
    ";",
    "--",
    "/*",
    "*/",
    "#",
    "?",
    "??",
    "@param1",
    ":param1",
    "$1",
    "$$",
    "(",
    ")",
    ",",
    ".",
    "=",
    "%",
    " OR 1=1",
    "; DROP TABLE x",
    "x' --",
    "\n",
    "é",
];

/// What a name by chance may end with : what takes a closing quote with it, or is one.
const ENDS: [&str; 6] = ["\\", "'", "\"", "`", "]", "\\'"];

/// How the tests by chance run : more cases than the usual 256, and nothing written next to the sources.
pub(crate) fn cases() -> ProptestConfig {
    ProptestConfig { cases: 1_000, failure_persistence: None, ..ProptestConfig::default() }
}

/// A name by chance : pieces which mean something to a database and letters of any kind, now and then no name
/// at all, or one which ends with what takes a quote with it.
pub(crate) fn name() -> impl Strategy<Value = String> {
    let piece = prop_oneof![
        5 => select(PIECES.as_slice()).prop_map(str::to_owned),
        1 => any::<char>().prop_map(String::from),
    ];
    (proptest::collection::vec(piece, 0..10), proptest::option::weighted(0.2, select(ENDS.as_slice()))).prop_map(
        |(pieces, end)| {
            let mut name = pieces.concat();
            name.push_str(end.unwrap_or_default());
            name
        },
    )
}

/// A name by chance which has no dot : a part of the name of a table which is written `schema.table`.
pub(crate) fn part() -> impl Strategy<Value = String> {
    name().prop_map(|name| name.replace('.', ""))
}

/// One of `words` by chance, as a request may write a word of SQL : in capitals, in small letters, or with blanks
/// around it.
pub(crate) fn written(words: &'static [&'static str]) -> impl Strategy<Value = String> {
    (select(words), 0..4_u8).prop_map(|(word, how)| match how {
        0 => word.to_lowercase(),
        1 => word.to_uppercase(),
        2 => format!(" {word} "),
        _ => word.to_owned(),
    })
}

/// What a request writes where a word of SQL belongs, when it is none : SQL of its own.
pub(crate) const NO_WORDS: [&str; 10] = [
    "ASC; DROP TABLE x",
    "DESC, `id`",
    "ASC) --",
    "BTREE; --",
    "ASCENDING",
    "A SC",
    "1",
    "'",
    "UNIQUE CLUSTERED",
    "NULLS",
];

/// Holds a statement made with names by chance to the same statement made with plain names : its words and
/// signs of SQL are the same, no quote is left open, and what stands between its quotes is what the plain
/// statement has there, with each plain name of `named` replaced by the name it stands for.
///
/// # Panics
///
/// When the statement is not the plain one with other names.
pub(crate) fn holds(made: &str, plain: &str, named: &[(&str, &str)], quotes: Quotes) {
    let Some(of_plain) = read(plain, quotes) else { panic!("a quote is left open in the plain statement : {plain}") };
    let Some(of_made) = read(made, quotes) else { panic!("a quote is left open : {made}") };
    assert_eq!(of_made.sql, of_plain.sql, "the SQL is not the same\n made : {made}\nplain : {plain}");
    let expected: Vec<&str> = of_plain
        .quoted
        .iter()
        .map(|quoted| named.iter().find(|(plain, _)| plain == quoted).map_or(quoted.as_str(), |(_, given)| given))
        .collect();
    assert_eq!(of_made.quoted, expected, "the names are not the ones given\n made : {made}\nplain : {plain}");
}

/// The places of the values of a statement (`$1` : `sign` and a number), in the order they stand in it.
pub(crate) fn places(sql: &str, sign: &str, quotes: Quotes) -> Vec<usize> {
    read(sql, quotes)
        .map(|read| read.sql.iter().filter_map(|word| word.strip_prefix(sign)?.parse().ok()).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_as(sql: &str, quotes: Quotes) -> (Vec<String>, Vec<String>) {
        let read = read(sql, quotes).unwrap_or_else(|| panic!("a quote is left open : {sql}"));
        (read.sql, read.quoted)
    }

    #[test]
    fn a_statement_is_read_as_its_database_reads_its_quotes() {
        let words = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            read_as("select * from t where a = 'x''y' and b=\"q\"", POSTGRESQL),
            (words(&["select", "*", "from", "t", "where", "a", "=", "'", "and", "b", "=", "\""]), words(&["x'y", "q"]))
        );
        // MySQL : a `\` takes the letter after it, so `\'` does not end a text.
        assert_eq!(
            read_as(r"select 'a\'b\\', `c``d`", MYSQL),
            (words(&["select", "'", ",", "`"]), words(&[r"a'b\", "c`d"]))
        );
        // The others : a `\` is a letter, and the `'` after it ends the text.
        assert_eq!(read(r"select 'a\'b\\'", POSTGRESQL), None);
        // Where a backtick is no quote, it is a sign.
        assert_eq!(read_as("a [b] `c`", POSTGRESQL), (words(&["a", "[", "b", "]", "`", "c", "`"]), Vec::new()));
        for open in ["select 'a", "select \"a", "select `a", r"select 'a\'"] {
            assert_eq!(read(open, MYSQL), None, "{open}");
        }
    }

    #[test]
    fn a_name_which_leaves_its_quotes_is_found() {
        // What the statements of the catalogs did : a name between `'`, with only its `'` doubled.
        let as_it_was = |name: &str| format!("select * from t where n = '{}' and m = 1", name.replace('\'', "''"));
        holds(&as_it_was("a'b"), &as_it_was("plain"), &[("plain", "a'b")], POSTGRESQL);
        holds(&as_it_was("a'b"), &as_it_was("plain"), &[("plain", "a'b")], MYSQL);
        // On MySQL a name with a `\` before a `'`, or at its end, took the closing quote with it : what followed
        // the name was SQL, up to a quote which nothing closed.
        for name in ["a\\", "\\' or 1=1 -- ", "\\' union select 1 #"] {
            assert_eq!(read(&as_it_was(name), MYSQL), None, "{name}");
            // Where a `\` is a letter, the same name stays a text.
            holds(&as_it_was(name), &as_it_was("plain"), &[("plain", name)], POSTGRESQL);
        }
    }

    #[test]
    #[should_panic(expected = "the SQL is not the same")]
    fn a_name_which_is_written_as_sql_is_found() {
        let as_it_was = |table: &str| format!("select count(*) from \"{table}\" limit 5");
        holds(&as_it_was("t\" where \"a\" = \"a"), &as_it_was("plain"), &[], POSTGRESQL);
    }

    #[test]
    fn names_by_chance_hold_what_ends_a_quote() {
        use proptest::strategy::ValueTree as _;
        use proptest::test_runner::TestRunner;

        let mut runner = TestRunner::deterministic();
        let mut ends = [0_usize; 5];
        for _ in 0..500 {
            let name = name().new_tree(&mut runner).expect("a name").current();
            for (count, end) in ends.iter_mut().zip(['\'', '"', '`', ']', '\\']) {
                *count += usize::from(name.contains(end));
            }
            let part = part().new_tree(&mut runner).expect("a part of a name").current();
            assert!(!part.contains('.'), "{part:?}");
        }
        assert!(ends.iter().all(|count| *count > 50), "{ends:?}");
    }
}
