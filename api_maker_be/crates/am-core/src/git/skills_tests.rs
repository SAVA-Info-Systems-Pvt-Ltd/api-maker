//! The skills for AI agents in a commit : written into both folders the tools read, the team's own never touched, and
//! listed by the Git page under their parts.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bson::{Bson, Document, doc};

use super::kinds::{REPO, SyncType};
use super::memfs::{MemFs, join};
use super::write::Writer;
use crate::app::App;
use crate::skills;

/// The two parts of a commit the skills are.
const PARTS: [SyncType; 2] = [SyncType::AgentsSkills, SyncType::ClaudeSkills];

/// A `SKILL.md` of the team : no mark of the server.
const TEAM_SKILL: &str =
    "---\nname: our-release\ndescription: \"Releases our way. Use when releasing.\"\n---\n\n# Ours\n";

fn writer(app: &Arc<App>) -> Writer<'_> {
    Writer {
        app,
        fs: MemFs::new(),
        status: std::collections::HashMap::new(),
        user: Document::new(),
        admin: Document::new(),
        old_admin_user: None,
    }
}

/// The path of a file of the skills in a folder of skills of the tree of a writer.
fn skill_file(kind: SyncType, inside: &str) -> String {
    join(&[REPO, kind.folder(), inside])
}

/// The skill of the server.
fn ours() -> &'static str {
    skills::NAMES[0]
}

#[test]
fn the_skills_are_two_parts_of_every_commit_and_no_item() {
    for (kind, key, folder) in [
        (SyncType::AgentsSkills, "AGENTS_SKILLS", ".agents/skills"),
        (SyncType::ClaudeSkills, "CLAUDE_SKILLS", ".claude/skills"),
    ] {
        assert!(super::items_of(&[]).contains(&kind), "a commit of everything writes them");
        assert_eq!(super::items_of(&[key.to_owned()]), BTreeSet::from([kind]));
        assert_eq!(super::model_of(kind), None, "no item of the database");
        assert_eq!((kind.name(), kind.folder(), kind.key()), (folder, folder, key));
        assert_eq!(SyncType::of_folder(folder), Some(kind));
        assert_eq!(SyncType::of_skills_path(&format!("{folder}/{}/SKILL.md", ours())), Some(kind));
        assert_eq!(SyncType::of_skills_path(&format!("/repo/{folder}/x")), Some(kind));
        // Written again by every commit : the Git page can not take a change back, and there is no history of it.
        for state in [super::status::ADDED, super::status::MODIFIED, super::status::DELETED] {
            let change = doc! { "gitSyncTypeMain": folder, "gitStatus": state, "gitSyncSub1": Bson::Null };
            assert!(!super::status::revert_supported(&change), "{folder} {state}");
        }
        assert!(super::history::config_of(&Bson::String(folder.to_owned())).is_err());
    }
    assert_eq!(SyncType::of_skills_path(".agents/skillsx/a"), None);
    assert_eq!(SyncType::of_skills_path("src/custom_apis/a/a.ts"), None);
    assert_eq!(SyncType::of_skills_path(".agents/other/a"), None);
}

#[test]
fn the_guide_lists_every_skill_where_a_commit_writes_it() {
    let map = crate::standalone::AGENTS_MD;
    let rows: Vec<&str> = map.lines().filter(|line| line.contains("/SKILL.md`")).collect();
    assert_eq!(rows.len(), skills::NAMES.len());
    for (row, name) in rows.iter().zip(skills::NAMES) {
        assert!(row.contains(&format!("`{}/{name}/{}`", skills::AGENTS_FOLDER, skills::SKILL_MD)), "{row}");
        for folder in [skills::AGENTS_FOLDER, skills::CLAUDE_FOLDER] {
            assert!(map.contains(&format!("`{folder}/{name}/`")), "never edited by hand : {folder}/{name}");
        }
    }
    assert!(map.contains("`written-by: server`"), "the mark of the server");
}

#[tokio::test]
async fn a_commit_writes_the_skills_of_the_server_into_both_folders_and_never_touches_the_teams() {
    let (app, _root) = crate::testing::app().await;

    // A repository without skills : every file in both folders, each listed under its part.
    let mut first = writer(&app);
    for kind in PARTS {
        first.write_skills(kind);
    }
    for kind in PARTS {
        for (path, text) in skills::FILES {
            let file = skill_file(kind, path);
            assert_eq!(first.fs.read_text(&file).as_deref(), Some(*text), "{file}");
            let status = first.status.get(&file).unwrap_or_else(|| panic!("no status of {file}"));
            assert_eq!(status.get_str("gitSyncTypeMain").ok(), Some(kind.name()));
            assert_eq!(status.get("itemObjectIdMain"), Some(&Bson::Null));
        }
    }
    assert_eq!(first.status.len(), skills::FILES.len() * 2);

    // The files of the branch are the ones of today : nothing is written, nothing is listed.
    let mut second = writer(&app);
    second.fs = first.fs.clone();
    for kind in PARTS {
        second.write_skills(kind);
    }
    assert!(second.status.is_empty(), "{:?}", second.status.keys().collect::<Vec<_>>());

    // An older version of the server : a file changed, a file this version has not, a skill this version has not.
    let mut third = writer(&app);
    third.fs = first.fs.clone();
    let edited = skill_file(SyncType::AgentsSkills, &format!("{}/SKILL.md", ours()));
    third.fs.write(&edited, "---\nname: x\nmetadata:\n  written-by: server\n---\n# Old\n");
    let gone_part = skill_file(SyncType::AgentsSkills, &format!("{}/references/old-part.md", ours()));
    third.fs.write(&gone_part, "# A part of before\n");
    let old_skill = skill_file(SyncType::AgentsSkills, "am-old-skill/SKILL.md");
    third.fs.write(&old_skill, "---\nname: am-old-skill\nmetadata:\n  written-by: server\n---\n# Old\n");
    let old_part = skill_file(SyncType::AgentsSkills, "am-old-skill/references/a.md");
    third.fs.write(&old_part, "# A\n");
    // The team's own skills : one beside ours, and in the other folder one with the name of the server's.
    let team = skill_file(SyncType::AgentsSkills, "our-release/SKILL.md");
    third.fs.write(&team, TEAM_SKILL);
    let team_notes = skill_file(SyncType::AgentsSkills, "our-release/references/steps.md");
    third.fs.write(&team_notes, "# Steps\n");
    let taken_folder = skill_file(SyncType::ClaudeSkills, ours());
    third.fs.remove_all(&taken_folder);
    let taken = format!("{taken_folder}/SKILL.md");
    third.fs.write(&taken, TEAM_SKILL.replace("our-release", ours()));
    for kind in PARTS {
        third.write_skills(kind);
    }
    // The file of the server is the one of today again.
    let today = skills::files_of(ours()).find(|(inside, _)| *inside == skills::SKILL_MD).map(|(_, text)| text);
    assert_eq!(third.fs.read_text(&edited).as_deref(), today);
    // What this version has not is gone, and listed under its part for the Git page.
    for path in [&gone_part, &old_skill, &old_part] {
        assert!(!third.fs.exists(path), "{path}");
        let status = third.status.get(path).unwrap_or_else(|| panic!("no status of {path}"));
        assert_eq!(status.get_str("gitSyncTypeMain").ok(), Some(".agents/skills"), "{path}");
        assert_eq!(status.get_str("filePath").ok(), Some(path.as_str()));
    }
    assert!(!third.fs.exists(&skill_file(SyncType::AgentsSkills, "am-old-skill")), "the folder goes with its files");
    // The team's folders are as they were, and nothing of the server was written into the one which has its name.
    for (path, text) in [(&team, TEAM_SKILL), (&team_notes, "# Steps\n")] {
        assert_eq!(third.fs.read_text(path).as_deref(), Some(text), "{path}");
        assert!(!third.status.contains_key(path.as_str()), "{path}");
    }
    assert_eq!(third.fs.read_text(&taken), Some(TEAM_SKILL.replace("our-release", ours())));
    assert!(!third.fs.exists(&format!("{taken_folder}/references")));
    assert!(!third.status.keys().any(|path| path.contains("/.claude/skills/")));
}

/// A branch with these files, cloned : one commit of them, its tree checked out into `/repo`.
fn branch(files: &BTreeMap<String, String>) -> super::clone::Clone {
    use am_git::{Commit, Kind, Oid, Person};
    let mut repo = am_git::Repo::new();
    let blobs: BTreeMap<String, Oid> =
        files.iter().map(|(path, text)| (path.clone(), repo.write(Kind::Blob, text.as_bytes().to_vec()))).collect();
    let tree = repo.write_tree_of_files(&blobs, &|_| None);
    let person = Person { name: "t".to_owned(), email: "t@example.com".to_owned(), timestamp: 0, offset_minutes: 0 };
    let commit =
        Commit { tree, parents: Vec::new(), author: person.clone(), committer: person, message: "t\n".to_owned() };
    repo.head = Some(repo.write(Kind::Commit, commit.write()));
    let mut fs = MemFs::new();
    for (path, text) in files {
        fs.write(&join(&[REPO, path]), text.as_str());
    }
    super::clone::Clone { remote: am_git::remote::Remote::of("https://example.com/x.git"), repo, fs }
}

/// The skills as the Git page lists them : a branch of an older version, staged after the writers of the skills ran.
#[tokio::test]
async fn the_git_page_lists_the_changes_of_the_skills_under_their_parts() {
    let (app, _root) = crate::testing::app().await;
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    for kind in PARTS {
        for (path, text) in skills::FILES {
            files.insert(format!("{}/{path}", kind.folder()), (*text).to_owned());
        }
    }
    let gone = format!(".agents/skills/{}/references/old-part.md", ours());
    files.insert(gone.clone(), "# Before\n".to_owned());
    let changed = format!(".claude/skills/{}/SKILL.md", ours());
    files.insert(changed.clone(), "---\nname: x\nmetadata:\n  written-by: server\n---\n# Old\n".to_owned());
    files.insert(".agents/skills/our-release/SKILL.md".to_owned(), TEAM_SKILL.to_owned());
    let mut cloned = branch(&files);
    let mut written = writer(&app);
    written.fs = cloned.fs.clone();
    for kind in PARTS {
        written.write_skills(kind);
    }
    let staged = super::status::stage(&mut written, &mut cloned).expect("staged");
    let mut changes: Vec<(String, String, String)> = staged
        .changed
        .iter()
        .map(|change| {
            let original = change.get_str("filePathOriginal").unwrap_or_default().to_owned();
            let part = written
                .status
                .get(&format!("{REPO}/{original}"))
                .and_then(|status| status.get_str("gitSyncTypeMain").ok())
                .unwrap_or_default()
                .to_owned();
            (change.get_str("gitStatus").unwrap_or_default().to_owned(), original, part)
        })
        .collect();
    changes.sort();
    assert_eq!(
        changes,
        vec![
            (super::status::DELETED.to_owned(), gone, ".agents/skills".to_owned()),
            (super::status::MODIFIED.to_owned(), changed, ".claude/skills".to_owned()),
        ],
        "only what differs : the team's skill, and every file of today, are no change"
    );
}
