//! The skill for AI agents : the files built into the program are the files of `assets/skills`, it has the head of the
//! open format, its files are short, its links lead somewhere, and what it names is there.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::*;

/// The fields the open format allows in the head of a skill. claude.ai refuses a skill with any other field.
const FIELDS: [&str; 6] = ["name", "description", "license", "compatibility", "metadata", "allowed-tools"];

/// The folder of the skills in this project.
fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/skills")
}

/// Every file under a folder, by its path below it with `/`.
fn walk(root: &Path, at: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    let Ok(entries) = std::fs::read_dir(at) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(root, &path, out);
        } else if let Ok(bytes) = std::fs::read(&path) {
            let inside = path.strip_prefix(root).expect("below the root");
            let inside = inside.components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>();
            out.insert(inside.join("/"), bytes);
        }
    }
}

/// The text of the `SKILL.md` of a skill.
fn skill(name: &str) -> &'static str {
    files_of(name).find(|(inside, _)| *inside == SKILL_MD).map(|(_, text)| text).expect("its SKILL.md")
}

/// The lines of a text which are outside its blocks of code.
fn prose_lines(text: &str) -> Vec<&str> {
    let mut fenced = false;
    let mut out = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if !fenced {
            out.push(line);
        }
    }
    out
}

/// The targets of the links of a text (`[words](target)`), outside its blocks of code.
fn links(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in prose_lines(text) {
        let mut rest = line;
        while let Some(at) = rest.find("](") {
            let after = &rest[at + 2..];
            let Some(end) = after.find(')') else { break };
            found.push(after[..end].to_owned());
            rest = &after[end..];
        }
    }
    found
}

#[test]
fn every_file_of_the_folder_is_built_into_the_program_and_nothing_else() {
    let mut disk = BTreeMap::new();
    walk(&folder(), &folder(), &mut disk);
    let built: BTreeMap<String, &str> = FILES.iter().map(|(path, text)| ((*path).to_owned(), *text)).collect();
    assert_eq!(
        built.keys().collect::<Vec<_>>(),
        disk.keys().collect::<Vec<_>>(),
        "the list of `FILES` in skills.rs is not the folder assets/skills"
    );
    for (path, bytes) in &disk {
        assert_eq!(built.get(path).map(|text| text.as_bytes()), Some(bytes.as_slice()), "{path}");
    }
    let paths: Vec<&str> = FILES.iter().map(|(path, _)| *path).collect();
    assert!(paths.is_sorted(), "in the order of the paths");
    // Every folder is a skill of the server, and every skill of the server has its folder.
    let folders: BTreeSet<&str> = paths.iter().filter_map(|path| path.split('/').next()).collect();
    assert_eq!(folders, NAMES.iter().copied().collect::<BTreeSet<_>>());
}

#[test]
fn a_skill_has_the_head_of_the_open_format_and_the_mark_of_the_server() {
    for name in NAMES {
        let text = skill(name);
        let head = head(text).unwrap_or_else(|| panic!("{name} has no head"));
        for field in head.keys() {
            assert!(FIELDS.contains(&field.as_str()), "{name} : the field {field} is none of the format");
        }
        // The name : 1 to 64 letters, digits and `-`, the name of its folder.
        assert_eq!(head.get_str("name").ok(), Some(name));
        assert!((1..=64).contains(&name.len()));
        assert!(name.chars().all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-'));
        // The description : what and when, the key words first, short, no tag.
        let description = head.get_str("description").expect("a description");
        assert!((1..=250).contains(&description.chars().count()), "{} characters", description.chars().count());
        assert!(!description.contains('<') && !description.contains('>') && description.contains(" Use when "));
        // The mark of the server, and the note which says that an edit is lost.
        assert!(is_the_servers(text));
        let note = head.get_document("metadata").expect("its metadata").get_str("note").expect("a note");
        assert!(note.contains("copy the folder"), "{note}");
    }
}

#[test]
fn the_files_are_short_and_every_link_leads_somewhere() {
    for name in NAMES {
        let files: BTreeSet<&str> = files_of(name).map(|(inside, _)| inside).collect();
        let mut linked = BTreeSet::from([SKILL_MD.to_owned()]);
        for target in links(skill(name)).into_iter().filter(|target| !target.starts_with("https://")) {
            assert!(files.contains(target.as_str()), "{name} links {target}, which is no file of it");
            linked.insert(target);
        }
        for (inside, text) in files_of(name) {
            assert!(linked.contains(inside), "{name} : {inside} is linked from nowhere");
            assert!(text.lines().count() <= 150, "{inside} is long");
            assert!(text.starts_with(if inside == SKILL_MD { "---\n" } else { "# " }), "{inside}");
            assert!(text.ends_with('\n') && !text.ends_with("\n\n") && !text.contains('\r'), "{inside}");
            // A part links no other file : an agent reads one part at a time.
            if inside != SKILL_MD {
                assert!(links(text).iter().all(|target| target.starts_with("https://")), "{inside}");
            }
            for word in ["BEGIN PRIVATE KEY", "eyJhbGciOi", "sk-ant-", "AKIA"] {
                assert!(!text.contains(word), "{inside} holds what looks like a secret : {word}");
            }
        }
    }
}

/// What the skill says of the providers of mails and SMS, of the pages of the panel and of the ways a mail goes out is
/// what the server has.
#[test]
fn what_the_skill_names_is_there() {
    use crate::supabase::auth::hooks::Name;
    use crate::supabase::auth::own_providers::names_of;
    let live = files_of(NAMES[0]).find(|(inside, _)| inside.ends_with("going-live.md")).expect("the part").1;
    for (hook, command) in [(Name::SendEmail, "hook new send-email"), (Name::SendSms, "hook new send-sms")] {
        let line = live.lines().find(|line| line.contains(command)).expect("its command");
        for provider in names_of(hook) {
            assert!(line.contains(provider), "{command} : {provider} is not named : {line}");
        }
    }
    for sending in [crate::supabase::auth::mail::Sending::Catcher, crate::supabase::auth::mail::Sending::Hook] {
        assert!(live.contains(&format!("| `{}` |", sending.name())), "{}", sending.name());
    }
}

#[test]
fn a_head_is_read_as_the_open_format_writes_it() {
    let text =
        "---\nname: am-x\ndescription: \"Does x: y. Use when z.\"\nmetadata:\n  written-by: server\n---\n\n# X\n";
    assert_eq!(head(text).expect("a head").get_str("description").ok(), Some("Does x: y. Use when z."));
    // The ends of line of Windows, a mark of byte order, a head at the very end of the file : read all the same.
    for text in [text.to_owned(), text.replace('\n', "\r\n"), format!("\u{feff}{text}")] {
        assert!(is_the_servers(&text), "{text:?}");
    }
    assert!(is_the_servers("---\nmetadata:\n  written-by: server\n---"));
    // A skill of the team : no mark, another writer, no head, a head without its end, or one which is no map.
    for text in [
        "---\nname: am-x\ndescription: d\n---\n",
        "---\nname: am-x\nmetadata:\n  written-by: team\n---\n",
        "---\nname: am-x\nmetadata: server\n---\n",
        "# notes\n",
        "---\nmetadata:\n  written-by: server\n",
        "---\n- a\n- b\n---\n",
        "---\nname: [a\n---\n",
    ] {
        assert!(!is_the_servers(text), "{text:?}");
    }
}

#[test]
fn a_folder_gets_every_file_in_both_folders_of_skills() {
    let written = for_a_folder();
    assert_eq!(written.len(), FILES.len() * 2);
    for root in [AGENTS_FOLDER, CLAUDE_FOLDER] {
        let path = format!("{root}/{}/{SKILL_MD}", NAMES[0]);
        assert!(written.iter().any(|(written, text)| *written == path && *text == skill(NAMES[0])), "{path}");
    }
    for (path, _) in &written {
        assert!(is_in_a_skills_folder(path) && !path.contains('\\') && !path.contains(".."), "{path}");
    }
    for path in [".agents/skills/x", "/repo/.claude/skills/am-x/SKILL.md", "repo/.agents/skills", ".claude/skills"] {
        assert!(is_in_a_skills_folder(path), "{path}");
    }
    for path in [".agents/skillsx/a", ".agents/a", "src/.agents/skills/a", "AGENTS.md", ".claude/settings.json", ""] {
        assert!(!is_in_a_skills_folder(path), "{path}");
    }
}
