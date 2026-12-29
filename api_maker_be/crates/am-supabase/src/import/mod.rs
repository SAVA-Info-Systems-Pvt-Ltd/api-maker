//! The importer of a Supabase project (`api-maker supabase import`), without I/O : the statements of its migrations
//! read and named ([`sql`], [`classify`]), its Edge Functions looked at, the report written (`reports/import.md` and
//! `import.json`), and who owns each generated file (`import.lock.json`). `am-core` reads and writes the files.

pub mod classify;
pub mod sql;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Digest as _;

use crate::surface::Missed;
use classify::{Classified, Object, Outcome};

/// An Edge Function, as the importer found it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FunctionFound {
    /// Its name : the folder of `supabase/functions`.
    pub name: String,
    /// Whether a caller needs a JWT (`[functions.<name>] verify_jwt`).
    pub verify_jwt: bool,
    /// The packages it imports (`npm:`, `jsr:`, `https:`) : Deno fetches them when the engine starts.
    pub packages: Vec<String>,
    /// What it uses that needs something of a person (`Deno.Command`, `Deno.openKv`…), with what to do.
    pub unsupported: Vec<String>,
}

/// What a function has once a person did something, or does not have, and what to do. The functions run in Deno : the rest of
/// it is there.
const UNSUPPORTED: [(&str, &str); 4] = [
    ("Deno.openKv", "Deno KV : a table, or Redis through a custom API"),
    ("Deno.cron", "Deno.cron : a scheduler of API Maker"),
    (
        "Deno.Command",
        "other programs : Supabase runs none. Allow them in Sandbox Settings > Edge Functions, and install them in the Dockerfile of Deno",
    ),
    (
        "Deno.run(",
        "other programs, as Deno 1 started them : `new Deno.Command(…)`, allowed in Sandbox Settings > Edge Functions",
    ),
];

/// The model whose embeddings a function makes itself, as on Supabase : `new Supabase.ai.Session('gte-small')`.
const OWN_MODEL: &str = "gte-small";

/// The models a function asks for with `new Supabase.ai.Session(…)` which a server of the project has to have : their
/// names, or nothing of a name when the code works it out.
fn models_of(text: &str) -> Vec<Option<&str>> {
    let mut found = Vec::new();
    for (at, call) in text.match_indices("ai.Session(") {
        let given = text[at + call.len()..].trim_start();
        let quote = given.chars().next().filter(|first| matches!(first, '\'' | '"' | '`'));
        let name = quote.and_then(|quote| given[1..].split(quote).next()).filter(|name| !name.contains("${"));
        if name != Some(OWN_MODEL) && !found.contains(&name) {
            found.push(name);
        }
    }
    found
}

/// The packages a file of a function names, and what of Deno and of Supabase's runtime needs something of a person.
#[must_use]
pub fn deno_findings(text: &str) -> (Vec<String>, Vec<String>) {
    // Every specifier, in the order of the file. An address in the code may be one it fetches : an import alone is a
    // package.
    let mut found: Vec<(usize, String)> = Vec::new();
    for quote in ['\'', '"'] {
        for prefix in ["npm:", "jsr:", "https://"] {
            let opening = format!("{quote}{prefix}");
            let mut from = 0;
            while let Some(at) = text[from..].find(&opening) {
                let start = from + at + opening.len();
                let end = text[start..].find(quote).map_or(text.len(), |end| start + end);
                let before = text[..from + at].trim_end();
                let imported = ["from", "import", "import("].iter().any(|word| before.ends_with(word));
                if imported || !prefix.starts_with("https") {
                    found.push((from + at, format!("{prefix}{}", &text[start..end])));
                }
                from = end;
            }
        }
    }
    found.sort();
    let mut packages: Vec<String> = Vec::new();
    for (_, specifier) in found {
        if !packages.contains(&specifier) {
            packages.push(specifier);
        }
    }
    let mut unsupported: Vec<String> = UNSUPPORTED
        .iter()
        .filter(|(call, _)| text.contains(call))
        .map(|(call, instead)| format!("{} ({instead})", call.trim_end_matches('(')))
        .collect();
    unsupported.extend(models_of(text).into_iter().map(|model| {
        let model = model.map_or_else(|| "a model".to_owned(), |name| format!("the model {name}"));
        format!(
            "Supabase.ai with {model} (as on Supabase : set the secret AI_INFERENCE_API_HOST to the address of an Ollama, or of a server which answers as OpenAI)"
        )
    }));
    (packages, unsupported)
}

/// A file the importer wrote, or would write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Written {
    /// Its path in the api_maker folder.
    pub path: String,
    /// What it came from.
    pub source: String,
    /// What was done : `written`, `same` (nothing changed), `theirs` (a person changed it : kept, the new one beside).
    pub done: String,
}

/// What an import found and did.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Report {
    /// The name of the project.
    pub project: String,
    /// The migrations read, in order.
    pub migrations: Vec<String>,
    /// Every statement read, with what it became.
    pub objects: Vec<Classified>,
    /// The Edge Functions.
    pub functions: Vec<FunctionFound>,
    /// How many settings which say something else than Supabase's defaults are followed.
    pub settings_followed: usize,
    /// The settings which are not followed as on Supabase, with why.
    pub settings: Vec<Missed>,
    /// The files written.
    pub written: Vec<Written>,
    /// Who sends the mails and SMS of Auth, and its hooks : what works as it is, what to set before people use the app.
    pub auth: Vec<String>,
    /// Notes of the run (the types not written because the database did not answer…).
    pub notes: Vec<String>,
}

impl Report {
    /// How many objects, functions and settings work as they did on Supabase, of how many.
    #[must_use]
    pub fn score(&self) -> (usize, usize) {
        let objects = self.objects.iter().filter(|object| object.outcome != Outcome::NeedsLook).count();
        let functions = self.functions.iter().filter(|function| function.unsupported.is_empty()).count();
        let works = objects + functions + self.settings_followed;
        (works, self.objects.len() + self.functions.len() + self.settings_followed + self.settings_missed())
    }

    /// How many settings are not followed.
    fn settings_missed(&self) -> usize {
        self.settings.iter().map(|missed| missed.settings.len()).sum()
    }

    /// The share that works, in percent (100 for an empty project).
    #[must_use]
    pub fn percent(&self) -> usize {
        let (works, total) = self.score();
        (works * 100).checked_div(total).unwrap_or(100)
    }

    /// `reports/import.json`.
    #[must_use]
    pub fn json(&self) -> Value {
        let (works, total) = self.score();
        json!({
            "project": self.project,
            "compatibility": { "percent": self.percent(), "works": works, "total": total },
            "migrations": self.migrations,
            "objects": self.objects,
            "functions": self.functions,
            "settings": { "followed": self.settings_followed, "missed": self.settings },
            "written": self.written,
            "auth": self.auth,
            "notes": self.notes,
        })
    }

    /// `reports/import.md`.
    #[must_use]
    pub fn markdown(&self) -> String {
        let (works, total) = self.score();
        let mut text = format!(
            "# Import of the Supabase project {}\n\nCompatibility : **{} %** ({works} of {total} objects, functions and settings work as they did on Supabase).\n\n\
             The engine answers Supabase's APIs on the database itself : the SQL of the migrations is applied as it is, \
             the policies are enforced by PostgreSQL (`[policies] mode = \"native\"`).\n",
            self.project,
            self.percent()
        );
        let mut counts: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        for object in &self.objects {
            let entry = counts.entry(kind_name(&object.object).to_owned()).or_default();
            entry.0 += 1;
            if object.outcome == Outcome::NeedsLook {
                entry.1 += 1;
            }
        }
        text.push_str("\n## Summary\n\n| What | Count | Needs a look |\n|---|---:|---:|\n");
        for (kind, (count, look)) in &counts {
            text.push_str(&format!("| {kind} | {count} | {look} |\n"));
        }
        text.push_str(&format!(
            "| Edge Functions | {} | {} |\n",
            self.functions.len(),
            self.functions.iter().filter(|function| !function.unsupported.is_empty()).count()
        ));
        text.push_str(&format!(
            "| Settings which are not Supabase's defaults | {} | {} |\n",
            self.settings_followed + self.settings_missed(),
            self.settings_missed()
        ));
        let looks: Vec<&Classified> =
            self.objects.iter().filter(|object| object.outcome == Outcome::NeedsLook).collect();
        let function_looks: Vec<&FunctionFound> =
            self.functions.iter().filter(|function| !function.unsupported.is_empty()).collect();
        if !looks.is_empty() || !function_looks.is_empty() || !self.settings.is_empty() {
            text.push_str("\n## Needs a look\n\n");
            for object in looks {
                text.push_str(&format!(
                    "- `{}:{}` {} : {}\n",
                    object.file,
                    object.line,
                    describe(&object.object),
                    object.became
                ));
            }
            for function in function_looks {
                text.push_str(&format!(
                    "- Edge Function `{}` uses {}\n",
                    function.name,
                    function.unsupported.join(", ")
                ));
            }
            for missed in &self.settings {
                text.push_str(&format!("- {} : {}\n", names_of(missed), missed.said));
            }
        }
        if !self.auth.is_empty() {
            text.push_str("\n## Mails, SMS and the hooks of Auth\n\n");
            for note in &self.auth {
                text.push_str(&format!("- {note}\n"));
            }
        }
        if !self.functions.is_empty() {
            text.push_str("\n## Edge Functions\n\nServed at `/functions/v1/<name>` from `edge_functions/<name>/`, run by Deno as they are : each a process of its own in a sandbox of the project, with the permissions a function has on Supabase (Sandbox Settings > Edge Functions of the panel changes them). They are not custom APIs : the panel shows them in its Supabase section.\n\n| Function | verify_jwt | Packages |\n|---|---|---|\n");
            for function in &self.functions {
                let packages = if function.packages.is_empty() {
                    "-".to_owned()
                } else {
                    function.packages.iter().map(|package| format!("`{package}`")).collect::<Vec<_>>().join(", ")
                };
                text.push_str(&format!("| `{}` | {} | {packages} |\n", function.name, function.verify_jwt));
            }
        }
        let mut file = String::new();
        for object in &self.objects {
            if object.file != file {
                file.clone_from(&object.file);
                text.push_str(&format!("\n## {file}\n\n| Line | Object | Became |\n|---:|---|---|\n"));
            }
            text.push_str(&format!(
                "| {} | {} | {} |\n",
                object.line,
                describe(&object.object).replace('|', "\\|"),
                object.became
            ));
        }
        if !self.written.is_empty() {
            text.push_str("\n## Files\n\n| File | From | Done |\n|---|---|---|\n");
            for written in &self.written {
                let done = match written.done.as_str() {
                    "theirs" => "kept yours : the importer's version is beside it (`.import`)",
                    "same" => "unchanged",
                    other => other,
                };
                text.push_str(&format!("| `{}` | {} | {done} |\n", written.path, written.source));
            }
        }
        if !self.notes.is_empty() {
            text.push_str("\n## Notes\n\n");
            for note in &self.notes {
                text.push_str(&format!("- {note}\n"));
            }
        }
        text
    }
}

/// The names of settings, as the report and `doctor` say them.
#[must_use]
pub fn names_of(missed: &Missed) -> String {
    let named: Vec<String> = missed.settings.iter().map(|name| format!("`{name}`")).collect();
    let word = if named.len() == 1 { "The setting" } else { "The settings" };
    format!("{word} {}", named.join(", "))
}

/// The name of a kind of object, for the summary.
fn kind_name(object: &Object) -> &'static str {
    match object {
        Object::Schema { .. } => "Schemas",
        Object::Table { .. } => "Tables",
        Object::AlterTable { .. } => "Changes of tables",
        Object::Index { .. } => "Indexes",
        Object::Type { .. } => "Types",
        Object::View { .. } => "Views",
        Object::Function { .. } => "Functions",
        Object::Trigger { webhook: true, .. } => "Database webhooks",
        Object::Trigger { .. } => "Triggers",
        Object::Extension { .. } => "Extensions",
        Object::RowLevelSecurity { .. } => "Row level security",
        Object::Policy { .. } => "Policies",
        Object::Grant { .. } | Object::DefaultPrivileges => "Rights",
        Object::Publication { .. } => "Realtime publications",
        Object::Cron { .. } => "Cron jobs",
        Object::VaultSecret { .. } => "Vault secrets",
        Object::Bucket { .. } => "Storage buckets",
        Object::Comment { .. } => "Comments",
        Object::Data { .. } => "Data",
        Object::Role { .. } => "Roles",
        Object::Other { .. } => "Other statements",
    }
}

/// An object in a few words.
fn describe(object: &Object) -> String {
    match object {
        Object::Schema { name } => format!("schema `{name}`"),
        Object::Table { name } => format!("table `{name}`"),
        Object::AlterTable { name } => format!("change of `{name}`"),
        Object::Index { name, table } => format!("index `{name}` on `{table}`"),
        Object::Type { name } => format!("type `{name}`"),
        Object::View { name } => format!("view `{name}`"),
        Object::Function { name, .. } => format!("function `{name}`"),
        Object::Trigger { name, table, .. } => format!("trigger `{name}` on `{table}`"),
        Object::Extension { name } => format!("extension `{name}`"),
        Object::RowLevelSecurity { table, enabled } => {
            format!("row level security turned {} for `{table}`", if *enabled { "on" } else { "off" })
        }
        Object::Policy { name, table, command, .. } => format!("policy \"{name}\" ({command}) on `{table}`"),
        Object::Grant { text } => format!(
            "`{}`",
            if text.chars().count() > 80 {
                format!("{}…", text.chars().take(80).collect::<String>())
            } else {
                text.clone()
            }
        ),
        Object::DefaultPrivileges => "default privileges".to_owned(),
        Object::Publication { name, tables } => format!("publication `{name}` : {}", tables.join(", ")),
        Object::Cron { job, schedule, .. } => format!("cron job `{job}` ({schedule})"),
        Object::VaultSecret { name } => format!("Vault secret `{name}`"),
        Object::Bucket { ids } => {
            format!("buckets {}", ids.iter().map(|id| format!("`{id}`")).collect::<Vec<_>>().join(", "))
        }
        Object::Comment { on } => format!("comment on a {on}"),
        Object::Data { verb, table } => format!("{verb} `{table}`"),
        Object::Role { name, setting: Some(setting) } => format!("setting `{setting}` of the role `{name}`"),
        Object::Role { name, .. } => format!("role `{name}`"),
        Object::Other { begins } => format!("`{begins} …`"),
    }
}

/// The lock of the importer (`import.lock.json`) : for each file it wrote, what it came from and the hash of what was
/// written. A file whose content is no longer that hash was changed by a person : it is theirs from then on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lock {
    /// The version of the shape of the lock.
    pub version: u32,
    /// The files, by their path in the api_maker folder.
    pub files: BTreeMap<String, Locked>,
}

/// One file of the lock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Locked {
    /// What it came from.
    pub source: String,
    /// The SHA-256 of what was written.
    pub hash: String,
}

/// What to do with a file the importer makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Write it : it is not there, or it is the importer's own and changed.
    Write,
    /// It is there as the importer would write it.
    Same,
    /// A person changed it : it stays, the importer's version is written beside it.
    Theirs,
}

/// The SHA-256 of a content, in hexadecimal.
#[must_use]
pub fn hash(content: &[u8]) -> String {
    hex::encode(sha2::Sha256::digest(content))
}

/// What to do with `path` : `there` is what the file holds now, `made` what the importer makes.
#[must_use]
pub fn decide(lock: &Lock, path: &str, there: Option<&[u8]>, made: &[u8]) -> Decision {
    let Some(there) = there else { return Decision::Write };
    if there == made {
        return Decision::Same;
    }
    match lock.files.get(path) {
        // Written by the importer, and not changed since : the importer's to write again.
        Some(locked) if locked.hash == hash(there) => Decision::Write,
        // Not the importer's (no lock), or changed by a person.
        _ => Decision::Theirs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_changed_by_a_person_are_theirs() {
        let mut lock = Lock::default();
        assert_eq!(decide(&lock, "a.sql", None, b"new"), Decision::Write);
        assert_eq!(decide(&lock, "a.sql", Some(b"new"), b"new"), Decision::Same);
        // A file the importer did not write.
        assert_eq!(decide(&lock, "a.sql", Some(b"mine"), b"new"), Decision::Theirs);
        lock.files.insert("a.sql".to_owned(), Locked { source: "m.sql".to_owned(), hash: hash(b"old") });
        // Written by the importer, unchanged : written again.
        assert_eq!(decide(&lock, "a.sql", Some(b"old"), b"new"), Decision::Write);
        // Written by the importer, changed by a person.
        assert_eq!(decide(&lock, "a.sql", Some(b"edited"), b"new"), Decision::Theirs);
        let text = serde_json::to_string(&lock).unwrap();
        assert_eq!(serde_json::from_str::<Lock>(&text).unwrap(), lock);
    }

    #[test]
    fn functions_say_what_they_import_and_use() {
        let (packages, unsupported) = deno_findings(
            "import { createClient } from 'jsr:@supabase/supabase-js@2'\nimport x from \"npm:stripe@14\"\nconst kv = await Deno.openKv()\nDeno.serve(() => new Response())",
        );
        assert_eq!(packages, ["jsr:@supabase/supabase-js@2", "npm:stripe@14"]);
        assert_eq!(unsupported, ["Deno.openKv (Deno KV : a table, or Redis through a custom API)"]);
        assert_eq!(deno_findings("Deno.serve(() => new Response('ok'))"), (Vec::new(), Vec::new()));
        // An address which is imported is a package, one which is fetched is not ; a socket is served.
        let (packages, unsupported) = deno_findings(
            "import { serve } from 'https://deno.land/std@0.168.0/http/server.ts'\nconst x = await import('https://esm.sh/zod@3')\nawait fetch('https://api.example.com/v1')\nDeno.upgradeWebSocket(req)\nnew Supabase.ai.Session('gte-small')",
        );
        assert_eq!(packages, ["https://deno.land/std@0.168.0/http/server.ts", "https://esm.sh/zod@3"]);
        assert!(unsupported.is_empty(), "a function makes the embeddings of gte-small itself : {unsupported:?}");
    }

    #[test]
    fn a_function_says_what_it_needs_of_a_person() {
        let needs = |text: &str| deno_findings(text).1;
        // Another model is one of a server of the project, as on Supabase.
        let models = needs(
            "const a = new Supabase.ai.Session( 'mistral' )\nnew Supabase.ai.Session(\"gte-small\")\nnew EdgeRuntime.ai.Session('mistral')\nnew Supabase.ai.Session(model)\nnew Supabase.ai.Session(`x-${size}`)",
        );
        assert_eq!(models.len(), 2, "{models:?}");
        assert!(models[0].starts_with("Supabase.ai with the model mistral (as on Supabase"), "{}", models[0]);
        assert!(models[1].starts_with("Supabase.ai with a model (") && models[1].contains("AI_INFERENCE_API_HOST"));
        // Another program : allowed and installed in the Sandbox Settings.
        let programs = needs("await new Deno.Command('ffmpeg', { args: [] }).output()");
        assert!(
            programs.len() == 1
                && programs[0].starts_with("Deno.Command (")
                && programs[0].contains("Dockerfile of Deno")
        );
    }

    #[test]
    fn the_report_says_what_works() {
        let statements = sql::split(
            "create table public.a (id int); create role reporter; create policy p on public.a using (true)",
        );
        let mut webhooks = Vec::new();
        let report = Report {
            project: "demo".to_owned(),
            migrations: vec!["1_a.sql".to_owned()],
            objects: classify::classify("1_a.sql", &statements, &mut webhooks, true),
            functions: vec![FunctionFound {
                name: "hello".to_owned(),
                verify_jwt: false,
                packages: Vec::new(),
                unsupported: Vec::new(),
            }],
            settings_followed: 3,
            settings: vec![Missed {
                settings: vec!["auth.web3.solana.enabled".to_owned()],
                state: crate::surface::State::Absent,
                said: "Nobody signs in with a wallet (Web3).".to_owned(),
            }],
            written: vec![Written {
                path: "src/x.sql".to_owned(),
                source: "1_a.sql".to_owned(),
                done: "theirs".to_owned(),
            }],
            auth: vec!["Mails : your SMTP server sends them.".to_owned()],
            notes: vec!["the types were not written".to_owned()],
        };
        // The role needs a look, and a setting is not followed : 6 of 8 work.
        assert_eq!(report.score(), (6, 8));
        assert_eq!(report.percent(), 75);
        let text = report.markdown();
        assert!(text.contains("Compatibility : **75 %** (6 of 8 objects, functions and settings work"), "{text}");
        assert!(text.contains("## Needs a look\n\n- `1_a.sql:1` role `reporter`"), "{text}");
        assert!(
            text.contains("- The setting `auth.web3.solana.enabled` : Nobody signs in with a wallet (Web3).\n"),
            "{text}"
        );
        assert!(text.contains("| Settings which are not Supabase's defaults | 4 | 1 |\n"), "{text}");
        assert!(text.contains("| `hello` | false | - |"));
        assert!(text.contains("kept yours"));
        assert!(text.contains("## Notes\n\n- the types were not written"));
        assert!(text.contains("## Mails, SMS and the hooks of Auth\n\n- Mails : your SMTP server sends them.\n"));
        let json = report.json();
        assert_eq!(json["compatibility"]["percent"], 75);
        assert_eq!(json["objects"][2]["object"]["kind"], "policy");
        assert_eq!(json["settings"]["missed"][0]["state"], "absent");
    }
}
