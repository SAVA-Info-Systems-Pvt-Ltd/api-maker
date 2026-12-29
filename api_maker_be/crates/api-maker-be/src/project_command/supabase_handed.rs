//! The commands Supabase's own command line does best, on the database of the project : what a schema became (`supabase db diff`, `db pull`,
//! `db dump`, `migration squash`), what is wrong with it (`db lint`, `db advisors`, `issues`), how it runs (`inspect …`), its types in
//! other languages. They need nothing but a PostgreSQL, so they are handed on, told where that is.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::{Failure, Options, absolute, of_database};

/// The commands which are handed on, by their first words.
const HANDED: [&[&str]; 13] = [
    &["db", "advisors"],
    &["db", "diff"],
    &["db", "dump"],
    &["db", "lint"],
    &["db", "pull"],
    &["db", "schema"],
    &["config", "convert"],
    &["config", "validate"],
    &["gen", "types"],
    &["inspect", "db"],
    &["inspect", "report"],
    &["issues"],
    &["migration", "squash"],
];

/// Whether a command is one of these. (The types of TypeScript are the engine's own : `gen types` comes here for other languages.)
pub(super) fn is_handed(verbs: &[&str]) -> bool {
    HANDED.iter().any(|words| verbs.starts_with(words))
}

/// Supabase's command line : the one of the app (`node_modules/.bin/supabase`, in its folder or above it), else the one of the machine.
fn program(app: &Path) -> Option<PathBuf> {
    let name = if cfg!(windows) { "supabase.cmd" } else { "supabase" };
    let of_the_app = app.ancestors().map(|folder| folder.join("node_modules").join(".bin").join(name));
    let on_the_path = std::env::var_os("PATH").unwrap_or_default();
    let on_the_path: Vec<PathBuf> = std::env::split_paths(&on_the_path)
        .flat_map(|folder| [folder.join(name), folder.join(if cfg!(windows) { "supabase.exe" } else { "supabase" })])
        .collect();
    of_the_app.chain(on_the_path).find(|file| file.is_file())
}

/// The option which names a database, as the help of a command has it : `--remote=<url>` since version 3 of the command line, `--db-url`
/// before. None : the command asks no database.
fn database_option(help: &str) -> Option<&'static str> {
    ["--remote", "--db-url"].into_iter().find(|option| help.split_whitespace().any(|word| word.starts_with(option)))
}

/// Runs a command by Supabase's own command line, in the folder of the app : its words as they were written (`args`, without the ones of
/// API Maker), and the database of the project unless they name another one.
pub(super) fn hand_on(options: &Options, args: &[String]) -> Result<(), Failure> {
    let folder = absolute(&options.folder())?;
    let app = folder.parent().ok_or_else(|| "the api_maker folder has no parent".to_owned())?;
    let words = options.verbs[1..].join(" ");
    let Some(program) = program(app) else {
        return Err(Failure::Usage(format!(
            "`supabase {words}` is done by Supabase's own command line, on the database of this project. It is not here :\n  \
             npm install supabase --save-dev"
        )));
    };
    let mut given: Vec<String> = Vec::new();
    let mut args = args.iter().skip_while(|word| *word != "supabase").skip(1).peekable();
    while let Some(word) = args.next() {
        // What names the project : the command runs in its folder.
        if word == "--dir" || word == "--workdir" {
            args.next();
        } else if !word.starts_with("--dir=") && !word.starts_with("--workdir=") && word != "--local" {
            given.push(word.clone());
        }
    }
    let names_one =
        ["db-url", "remote", "linked", "project-id", "project-ref"].iter().any(|name| options.get(name).is_some());
    if !names_one {
        // (An argument of the command, a file or a language, is no word of its help.)
        let command = options.verbs[1..]
            .iter()
            .take_while(|word| word.chars().all(|letter| letter.is_ascii_lowercase() || letter == '-'));
        let help = Command::new(&program).args(command).arg("--help").output();
        let help = help.map_err(|error| format!("{} : {error}", program.display()))?;
        let help = [help.stdout, help.stderr].map(|text| String::from_utf8_lossy(&text).into_owned()).concat();
        if let Some(option) = database_option(&help) {
            given.push(format!("{option}={}", of_database(options)?.db_url));
        }
    }
    let done = Command::new(&program).args(&given).current_dir(app).status();
    let done = done.map_err(|error| format!("{} : {error}", program.display()))?;
    match done.code() {
        Some(0) => Ok(()),
        // (It said why itself.)
        code => Err(Failure::Ended(code.and_then(|code| u8::try_from(code).ok()).unwrap_or(1))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_names_the_database_as_its_version_takes_it() {
        // (Lines of the help of the command line 3.6 and 2.116.)
        let newer = "FLAGS\n  --remote[=<ref|branch|url>]    Target a remote database\n  --schema, -s string";
        assert_eq!(database_option(newer), Some("--remote"));
        let older = "Flags:\n      --db-url string        Dumps from the database specified by the connection string.\n      --linked";
        assert_eq!(database_option(older), Some("--db-url"));
        assert_eq!(database_option("FLAGS\n  --name string    Name for the generated migration file."), None);
    }

    #[test]
    fn what_is_handed_on_is_known_by_its_first_words() {
        for handed in
            [&["db", "diff"][..], &["db", "schema", "declarative", "sync"], &["inspect", "db", "bloat"], &["issues"]]
        {
            assert!(is_handed(handed), "{handed:?}");
        }
        for own in [&["db"][..], &["db", "push"], &["migration", "up"], &["inspect"], &["config", "push"]] {
            assert!(!is_handed(own), "{own:?}");
        }
    }

    #[test]
    #[cfg(unix)]
    fn the_command_line_of_the_app_is_taken_before_the_one_of_the_machine() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path().join("apps").join("web");
        let bin = folder.path().join("node_modules").join(".bin");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("supabase"), "").unwrap();
        assert_eq!(program(&app), Some(bin.join("supabase")), "the one of the workspace, above the app");
        std::fs::create_dir_all(app.join("node_modules/.bin")).unwrap();
        std::fs::write(app.join("node_modules/.bin/supabase"), "").unwrap();
        assert_eq!(program(&app), Some(app.join("node_modules/.bin/supabase")));
    }
}
