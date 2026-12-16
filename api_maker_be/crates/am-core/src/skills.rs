//! The skill for AI agents which moves an app from Supabase : what an agent needs to know to do it, cut so that it reads
//! only what its task needs. It follows the open format of skills (agentskills.io) : a folder with its `SKILL.md` (a
//! head of YAML with its name and its description, then its steps), and its parts in `references/`.
//!
//! - At the start an agent sees the name and the description of the skill.
//! - It opens `SKILL.md` when the task fits, and one part of it when a step needs that part.
//!
//! The skill goes with the version of the server : it is built into the program ([`FILES`]) and written where agents
//! read it :
//!
//! - every commit writes it into the repository of the account, into `.agents/skills/` and `.claude/skills/` (the parts
//!   [`crate::git::kinds::SyncType::AgentsSkills`] and [`crate::git::kinds::SyncType::ClaudeSkills`]) ;
//! - Launchpad writes it, with the block of `AGENTS.md`, into a folder which is "just a folder"
//!   (`GET /api/local-run/local-client?guides=true`, [`for_a_folder`]).
//!
//! A skill folder whose `SKILL.md` says `written-by: server` in its `metadata` is the server's : every commit writes it
//! again. Any other folder is the team's own, and the server never writes, moves or deletes it ([`is_the_servers`]).

use bson::Bson;

/// The folder of the skills Codex, Gemini CLI, Copilot and Cursor read in a repository.
pub const AGENTS_FOLDER: &str = ".agents/skills";

/// The folder of the skills Claude Code reads in a repository (it reads nothing under `.agents/`).
pub const CLAUDE_FOLDER: &str = ".claude/skills";

/// The file of a skill : its head and its steps.
pub const SKILL_MD: &str = "SKILL.md";

/// The key of `metadata` which says who writes a skill.
const WRITTEN_BY: &str = "written-by";

/// What [`WRITTEN_BY`] says of a skill of the server.
const SERVER: &str = "server";

/// The skills of the server : the folders of `assets/skills`.
pub const NAMES: [&str; 1] = ["api-maker-moving-from-supabase"];

/// The files of the skills, by their paths below the folder of the skills, each with its text.
macro_rules! skill_files {
    ($($path:literal),* $(,)?) => {
        &[$(($path, include_str!(concat!("../assets/skills/", $path)))),*]
    };
}

/// Every file of the skills of the server, by its path below the folder of the skills, in the order of the paths. A
/// test holds this list to the files of `assets/skills`.
pub const FILES: &[(&str, &str)] = skill_files![
    "api-maker-moving-from-supabase/SKILL.md",
    "api-maker-moving-from-supabase/references/commands.md",
    "api-maker-moving-from-supabase/references/differences.md",
    "api-maker-moving-from-supabase/references/going-live.md",
    "api-maker-moving-from-supabase/references/import-report.md",
    "api-maker-moving-from-supabase/references/prove-it.md",
];

/// The files of a skill of the server, by their paths inside its folder (`SKILL.md`, `references/commands.md`).
pub fn files_of(name: &str) -> impl Iterator<Item = (&'static str, &'static str)> + '_ {
    FILES.iter().filter_map(move |(path, text)| {
        let inside = path.strip_prefix(name)?.strip_prefix('/')?;
        Some((inside, *text))
    })
}

/// The head of a `SKILL.md` : the YAML between its first two lines `---`. `None` for a text without one.
fn head(text: &str) -> Option<bson::Document> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let rest = text.strip_prefix("---\n").or_else(|| text.strip_prefix("---\r\n"))?;
    let end =
        rest.find("\n---\n").or_else(|| rest.find("\n---\r\n")).or_else(|| rest.strip_suffix("\n---").map(str::len))?;
    match am_value::yaml_parse::parse(&rest[..end]) {
        Ok(Bson::Document(head)) => Some(head),
        _ => None,
    }
}

/// Whether the text of a `SKILL.md` is the one of a skill of the server : its head says `written-by: server` in its
/// `metadata`. A folder without that mark is the team's own.
#[must_use]
pub fn is_the_servers(skill_md: &str) -> bool {
    head(skill_md)
        .and_then(|head| head.get_document("metadata").ok()?.get_str(WRITTEN_BY).ok().map(|writer| writer == SERVER))
        .unwrap_or(false)
}

/// Whether a path of a repository is inside one of the two folders of skills (`.agents/skills/…`,
/// `.claude/skills/…`).
#[must_use]
pub fn is_in_a_skills_folder(path: &str) -> bool {
    let path = path.trim_start_matches('/');
    let path = path.strip_prefix("repo/").unwrap_or(path);
    [AGENTS_FOLDER, CLAUDE_FOLDER]
        .iter()
        .any(|folder| path.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
}

/// The files of the skills as a folder gets them : every file of every skill in both folders of skills, by its path
/// in the folder (`.agents/skills/api-maker-moving-from-supabase/SKILL.md`, the same below `.claude/skills`).
#[must_use]
pub fn for_a_folder() -> Vec<(String, &'static str)> {
    [AGENTS_FOLDER, CLAUDE_FOLDER]
        .iter()
        .flat_map(|folder| FILES.iter().map(move |(path, text)| (format!("{folder}/{path}"), *text)))
        .collect()
}

#[cfg(test)]
#[path = "skills_tests.rs"]
mod tests;
