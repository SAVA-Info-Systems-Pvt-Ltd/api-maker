//! Changes made to the project's own files : keys of a table of `api_maker/config.toml` ([`write_keys`] : the rest of
//! the file as it was, its comments too ; the page Queues of the panel adds `pgmq_public` to `[api] schemas` so), and
//! the secrets of the Edge Functions. `npx api-maker supabase secrets set` writes those into
//! `api_maker/edge_functions/.env` ([`write_function_secrets`]), the file the owner's only and never committed
//! (`.gitignore` says so), the rest of the file as it was, its comments too. The functions, and the account of the
//! project with `getSecret`, read them within seconds.
//!
//! The secret a hook of Auth is signed with is in `api_maker/.env.secrets` ([`write_secret`]), which is never committed
//! either : `config.toml` names it (`env(NAME)`).

use std::path::{Path, PathBuf};

/// A value of a key of TOML.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Toml {
    /// A text.
    Text(String),
    /// A whole number.
    Integer(i64),
    /// A boolean.
    Bool(bool),
    /// A list of texts.
    Texts(Vec<String>),
}

impl Toml {
    /// As TOML writes it.
    #[must_use]
    pub fn written(&self) -> String {
        match self {
            Self::Texts(texts) => {
                let items: Vec<String> = texts.iter().map(|text| Self::Text(text.clone()).written()).collect();
                format!("[{}]", items.join(", "))
            }
            Self::Text(text) => {
                let mut out = String::from("\"");
                for c in text.chars() {
                    match c {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        '\n' => out.push_str("\\n"),
                        '\r' => out.push_str("\\r"),
                        '\t' => out.push_str("\\t"),
                        c if c.is_control() => out.push_str(&format!("\\u{:04X}", u32::from(c))),
                        c => out.push(c),
                    }
                }
                out.push('"');
                out
            }
            Self::Integer(number) => number.to_string(),
            Self::Bool(flag) => flag.to_string(),
        }
    }
}

/// Whether a line is the header of a table (`[storage.s3]`), and which.
fn header_of(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.starts_with("[[") {
        return Some(trimmed.to_owned());
    }
    let inner = trimmed.strip_prefix('[')?.split(']').next()?;
    Some(inner.split('.').map(str::trim).collect::<Vec<_>>().join("."))
}

/// Whether a line sets a key (`host = …`).
fn sets(line: &str, key: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.strip_prefix(key).is_some_and(|rest| rest.trim_start().starts_with('='))
}

/// How many lines the value of the key set at `at` takes : one, or more for a list written over several lines (its
/// brackets counted outside of texts and comments).
fn lines_of_value(lines: &[String], at: usize) -> usize {
    let mut depth = 0_i32;
    for (taken, line) in lines[at..].iter().enumerate() {
        let piece = if taken == 0 { line.split_once('=').map_or("", |(_, value)| value) } else { line.as_str() };
        let mut quoted: Option<char> = None;
        let mut escaped = false;
        for letter in piece.chars() {
            match (quoted, letter) {
                (Some('"'), '\\') if !escaped => {
                    escaped = true;
                    continue;
                }
                (Some(quote), found) if found == quote && !escaped => quoted = None,
                (None, '"' | '\'') => quoted = Some(letter),
                (None, '#') => break,
                (None, '[') => depth += 1,
                (None, ']') => depth -= 1,
                _ => {}
            }
            escaped = false;
        }
        if depth <= 0 {
            return taken + 1;
        }
    }
    lines.len() - at
}

/// A text of TOML with keys of a table set (`Some`) or taken away (`None`) : a key is changed where it is, a new one
/// written after the table's last key, a new table at the end.
#[must_use]
pub fn set_keys(text: &str, table: &str, values: &[(&str, Option<Toml>)]) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let start = lines.iter().position(|line| header_of(line).as_deref() == Some(table));
    let Some(start) = start else {
        let written: Vec<String> = values
            .iter()
            .filter_map(|(key, value)| value.as_ref().map(|value| format!("{key} = {}", value.written())))
            .collect();
        if written.is_empty() {
            return text.to_owned();
        }
        let mut out = text.trim_end().to_owned();
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(&format!("[{table}]\n{}\n", written.join("\n")));
        return out;
    };
    let end =
        lines[start + 1..].iter().position(|line| header_of(line).is_some()).map_or(lines.len(), |at| start + 1 + at);
    let mut end = end;
    for (key, value) in values {
        let found = lines[start + 1..end].iter().position(|line| sets(line, key)).map(|at| start + 1 + at);
        match (found, value) {
            (Some(at), Some(value)) => {
                let taken = lines_of_value(&lines, at);
                lines.splice(at..at + taken, [format!("{key} = {}", value.written())]);
                end -= taken - 1;
            }
            (Some(at), None) => {
                let taken = lines_of_value(&lines, at);
                lines.drain(at..at + taken);
                end -= taken;
            }
            (None, Some(value)) => {
                // After the last line of the table which is not empty.
                let mut at = end;
                while at > start + 1 && lines[at - 1].trim().is_empty() {
                    at -= 1;
                }
                lines.insert(at, format!("{key} = {}", value.written()));
                end += 1;
            }
            (None, None) => {}
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Sets keys of a table of `config.toml` of a project folder (`api_maker/`).
///
/// # Errors
///
/// When the file can not be read or written.
pub fn write_keys(folder: &Path, table: &str, values: &[(&str, Option<Toml>)]) -> std::io::Result<()> {
    let path = folder.join("config.toml");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    std::fs::write(&path, set_keys(&text, table, values))
}

/// The lines of a text of `.env`, each with the name of the variable it starts (`None` for a comment, a blank line),
/// a value between double quotes over several lines kept with its first line.
fn entries(text: &str) -> Vec<(Option<String>, String)> {
    let mut found: Vec<(Option<String>, String)> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        if open {
            if let Some((_, whole)) = found.last_mut() {
                whole.push('\n');
                whole.push_str(line);
            }
            open = !closes(line);
            continue;
        }
        let bare = line.trim_start();
        let bare = bare.strip_prefix("export ").map_or(bare, str::trim_start);
        let named = (!bare.starts_with('#')).then(|| bare.split_once('=')).flatten();
        match named {
            Some((name, value)) => {
                let value = value.trim_start();
                open = value.strip_prefix('"').is_some_and(|rest| !closes(rest));
                found.push((Some(name.trim().to_owned()), line.to_owned()));
            }
            None => found.push((None, line.to_owned())),
        }
    }
    found
}

/// Whether a piece of a value between double quotes holds its closing quote (one no `\\` escapes).
fn closes(piece: &str) -> bool {
    let mut escaped = false;
    for letter in piece.chars() {
        match letter {
            '\\' if !escaped => escaped = true,
            '"' if !escaped => return true,
            _ => escaped = false,
        }
    }
    false
}

/// A text of `.env` with variables set (`Some`) or removed (`None`) : a variable set is changed where it is, else
/// added at the end ; comments and the other variables stay as they were.
#[must_use]
pub fn set_envs(text: &str, values: &[(&str, Option<&str>)]) -> String {
    let line_of = |name: &str, value: &str| {
        let escaped = value.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
        format!("{name}=\"{escaped}\"")
    };
    let mut lines: Vec<String> = Vec::new();
    let mut done: Vec<&str> = Vec::new();
    for (name, whole) in entries(text) {
        let asked = name.as_deref().and_then(|name| values.iter().rev().find(|(asked, _)| *asked == name));
        match asked {
            Some((name, value)) => {
                // A variable twice in the file : its first line takes the value, the others go.
                if let Some(value) = value
                    && !done.contains(name)
                {
                    lines.push(line_of(name, value));
                }
                done.push(name);
            }
            None => lines.push(whole),
        }
    }
    for (name, value) in values {
        if let Some(value) = value
            && !done.contains(name)
        {
            lines.push(line_of(name, value));
            done.push(name);
        }
    }
    if lines.is_empty() {
        return String::new();
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// The file of the secrets of the Edge Functions of a project folder.
#[must_use]
pub fn function_secrets_path(folder: &Path) -> PathBuf {
    folder.join(super::functions::FOLDER).join(".env")
}

/// The line of `.gitignore` which keeps the secrets of the functions out of every commit.
pub const FUNCTION_SECRETS_IGNORED: &str = "edge_functions/.env";

/// Sets (`Some`) or removes (`None`) secrets of the Edge Functions of a project folder, in `edge_functions/.env` :
/// the file is the owner's only, and `.gitignore` keeps it out of every commit (its line added when missing).
///
/// # Errors
///
/// When a file can not be read or written.
pub fn write_function_secrets(folder: &Path, values: &[(&str, Option<&str>)]) -> std::io::Result<()> {
    let path = function_secrets_path(folder);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let ignore = folder.join(".gitignore");
    let ignored = std::fs::read_to_string(&ignore).unwrap_or_default();
    if !ignored.lines().any(|line| line.trim() == FUNCTION_SECRETS_IGNORED) {
        let mut text = ignored;
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(FUNCTION_SECRETS_IGNORED);
        text.push('\n');
        std::fs::write(&ignore, text)?;
    }
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    super::cli::write_private(&path, &set_envs(&text, values))
}

/// Sets a secret of `.env.secrets` of a project folder : the file is the owner's only.
///
/// # Errors
///
/// When the file can not be read or written.
pub fn write_secret(folder: &Path, name: &str, value: &str) -> std::io::Result<()> {
    let path = folder.join(".env.secrets");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    super::cli::write_private(&path, &set_envs(&text, &[(name, Some(value))]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_set_where_they_are_and_the_rest_stays() {
        let text = "# The project\n[project]\nname = \"p\"\n\n[storage]\n# the limit\nfile_size_limit = \"50MiB\"\nbackend = \"folder\"\n\n[api]\nport = 54321\n";
        let changed = set_keys(
            text,
            "storage",
            &[
                ("file_size_limit", Some(Toml::Text("1GiB".to_owned()))),
                ("backend", None),
                ("folder", Some(Toml::Text("a \"quoted\" place".to_owned()))),
                ("transforms", Some(Toml::Bool(true))),
            ],
        );
        assert_eq!(
            changed,
            "# The project\n[project]\nname = \"p\"\n\n[storage]\n# the limit\nfile_size_limit = \"1GiB\"\nfolder = \"a \\\"quoted\\\" place\"\ntransforms = true\n\n[api]\nport = 54321\n"
        );
        let added = set_keys("[project]\nname = \"p\"\n", "api", &[("max_rows", Some(Toml::Integer(10)))]);
        assert_eq!(added, "[project]\nname = \"p\"\n\n[api]\nmax_rows = 10\n");
        assert_eq!(set_keys("[a]\nx = 1\n", "b", &[("y", None)]), "[a]\nx = 1\n", "nothing to write");
        // A table written with spaces, and a sub-table, are told apart.
        let spaced = set_keys("[ api ]\nport = 1\n[api.more]\nport = 2\n", "api", &[("port", Some(Toml::Integer(3)))]);
        assert_eq!(spaced, "[ api ]\nport = 3\n[api.more]\nport = 2\n");
        assert_eq!(Toml::Text("tab\there".to_owned()).written(), "\"tab\\there\"");
    }

    #[test]
    fn a_list_is_written_whole_where_it_was_even_over_several_lines() {
        let schemas = Toml::Texts(vec!["public".to_owned(), "pgmq_public".to_owned()]);
        assert_eq!(schemas.written(), "[\"public\", \"pgmq_public\"]");
        assert_eq!(Toml::Texts(Vec::new()).written(), "[]");
        // On one line : changed where it is, its comment of the line before kept.
        let one = "[api]\n# exposed\nschemas = [\"public\"] # the default\nport = 54321\n";
        assert_eq!(
            set_keys(one, "api", &[("schemas", Some(schemas.clone()))]),
            "[api]\n# exposed\nschemas = [\"public\", \"pgmq_public\"]\nport = 54321\n"
        );
        // Over several lines, with a bracket in a text and in a comment : the whole value goes.
        let several =
            "[api]\nschemas = [\n  \"public\", # [the default]\n  \"odd]name\",\n]\nport = 54321\n[db]\nurl = \"x\"\n";
        assert_eq!(
            set_keys(several, "api", &[("schemas", Some(schemas.clone())), ("max_rows", Some(Toml::Integer(10)))]),
            "[api]\nschemas = [\"public\", \"pgmq_public\"]\nport = 54321\nmax_rows = 10\n[db]\nurl = \"x\"\n"
        );
        assert_eq!(set_keys(several, "api", &[("schemas", None)]), "[api]\nport = 54321\n[db]\nurl = \"x\"\n");
        // No [api] yet : written at the end.
        assert_eq!(
            set_keys("[db]\nurl = \"x\"\n", "api", &[("schemas", Some(schemas))]),
            "[db]\nurl = \"x\"\n\n[api]\nschemas = [\"public\", \"pgmq_public\"]\n"
        );
    }

    #[test]
    fn variables_of_env_are_set_and_removed_where_they_are() {
        let text = "# keys\nexport A=1\nB=\"two\nlines\"\n\n# end\nC='x'\nA=again\n";
        // Set in place, the second `A` gone ; a value over two lines replaced whole ; a new one at the end.
        assert_eq!(
            set_envs(text, &[("A", Some("new")), ("B", Some("b")), ("D", Some("a \"quoted\"\nvalue"))]),
            "# keys\nA=\"new\"\nB=\"b\"\n\n# end\nC='x'\nD=\"a \\\"quoted\\\"\\nvalue\"\n"
        );
        // Removed : every line of the variable, the comments stay.
        assert_eq!(set_envs(text, &[("B", None), ("A", None)]), "# keys\n\n# end\nC='x'\n");
        assert_eq!(set_envs("A=1\n", &[("A", None)]), "");
        // What the parser of `.env` reads back.
        let written = set_envs("", &[("JSON", Some("{\"a\":\"b\\\\c\"}")), ("LINES", Some("1\n2"))]);
        let read = am_supabase::env_file::parse(&written);
        assert_eq!(read.get("JSON").map(String::as_str), Some("{\"a\":\"b\\\\c\"}"));
        assert_eq!(read.get("LINES").map(String::as_str), Some("1\n2"));
        assert_eq!(set_envs("X=1\n", &[("Y", Some("2"))]), "X=1\nY=\"2\"\n");
    }

    #[test]
    fn the_secrets_of_the_functions_are_the_owners_and_never_committed() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join(".gitignore"), "# Written by the engine\n.run/").unwrap();
        write_function_secrets(folder.path(), &[("STRIPE_KEY", Some("sk_test_1")), ("OTHER", Some("o"))]).unwrap();
        write_function_secrets(folder.path(), &[("OTHER", None)]).unwrap();
        let path = function_secrets_path(folder.path());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "STRIPE_KEY=\"sk_test_1\"\n");
        let ignore = std::fs::read_to_string(folder.path().join(".gitignore")).unwrap();
        assert_eq!(ignore, "# Written by the engine\n.run/\nedge_functions/.env\n", "its line once");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }
}
