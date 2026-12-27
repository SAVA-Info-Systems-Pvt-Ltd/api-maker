//! The files of the report in the repository of the account (`src/api_security_report/`) : short enough to be read, by
//! people and by coding agents.
//!
//! - `report.md` : the score, what to fix first, one line per finding with a link ;
//! - `findings/<type>/<what it is about>.md` : one finding, with its proof and its fixes. A finding which is fixed is a file
//!   which goes ;
//! - `templates/` : the code several fixes write, once : each finding says the lines which are its own ;
//! - `report.yaml` : the counts and the scope, for programs ;
//! - `actions.yaml` : the decisions of the team, the only file which is read back.
//!
//! Nothing in them says when the scan ran : a scan which finds the same writes the same files.

use std::collections::{BTreeMap, HashMap, HashSet};

use am_value::js::value::{as_number, is_truthy, to_text};
use bson::{Bson, Document, doc};

use super::render::{self, cell, date};
use super::{SEVERITY_ORDER, causes};

/// The most a file of a finding takes, in bytes.
const MOST_OF_A_FINDING: usize = 15_000;
/// How many findings are listed below the one which causes them, and how many fixed ones.
const MOST_BELOW: usize = 8;
const MOST_FIXED: usize = 40;
const MOST_SKIPPED: usize = 60;
/// Code of fewer lines is written where it is used.
const LEAST_OF_A_TEMPLATE: usize = 40;
/// How many lines of a template a finding may have of its own.
const MOST_OWN_LINES: usize = 14;

fn text(document: &Document, name: &str) -> String {
    document.get(name).filter(|value| is_truthy(value)).map(to_text).unwrap_or_default()
}

fn list<'d>(document: &'d Document, name: &str) -> Vec<&'d Document> {
    document.get_array(name).map(|items| items.iter().filter_map(Bson::as_document).collect()).unwrap_or_default()
}

fn count(document: &Document, name: &str) -> i64 {
    #[expect(clippy::cast_possible_truncation, reason = "a count")]
    let count = document.get(name).and_then(as_number).filter(|number| number.is_finite()).unwrap_or(0.0) as i64;
    count
}

// ----------------------------------------------------------------------------------------------- the APIs of a finding

/// What an API reads : the other ones write.
const READS: [&str; 9] = [
    "GET_ALL",
    "GET_ALL_STREAM",
    "GET_BY_ID",
    "POST_QUERY",
    "POST_QUERY_STREAM",
    "POST_AGGREGATE",
    "POST_COUNT",
    "GET_DISTINCT",
    "POST_DISTINCT_QUERY",
];

/// The names of APIs in a few words : `all 34 APIs`, `all reads`, `all except aggregate`, or the names themselves.
#[must_use]
pub fn apis_in_words(apis: &[String]) -> String {
    let all: Vec<&str> = super::all_instance_api_ids();
    let names = |prefix: &str, of: &mut dyn Iterator<Item = &str>| -> Vec<String> {
        of.filter_map(|api| api.strip_prefix(prefix)).map(str::to_owned).collect()
    };
    let given = |prefix: &str| names(prefix, &mut apis.iter().map(String::as_str));
    let known = |prefix: &str| names(prefix, &mut all.iter().copied());
    let is_known = |api: &String| all.contains(&api.as_str());
    if apis.len() < 4 || !apis.iter().all(is_known) {
        return apis.join(", ");
    }
    // A table of an SQL database has fewer of them.
    let of_sql = super::instance_api_ids_of("");
    if apis.len() == of_sql.len() && of_sql.iter().all(|api| apis.iter().any(|given| given == api)) {
        return format!("all {} APIs", apis.len());
    }
    let shown =
        |name: &str| name.to_lowercase().replace('_', " ").replace("post ", "").replace("put ", "").replace("del ", "");
    let words = |prefix: &str| -> Option<String> {
        let (of, whole) = (given(prefix), known(prefix));
        if of.is_empty() {
            return None;
        }
        let has = |name: &String| of.contains(name);
        let missing: Vec<&String> = whole.iter().filter(|name| !has(name)).collect();
        let reads: Vec<&String> = whole.iter().filter(|name| READS.contains(&name.as_str())).collect();
        let writes: Vec<&String> = whole.iter().filter(|name| !READS.contains(&name.as_str())).collect();
        let said = |names: &[&String]| names.iter().map(|name| shown(name)).collect::<Vec<_>>().join(", ");
        if missing.is_empty() {
            return Some("all".to_owned());
        }
        if missing.len() <= 3 && of.len() > 5 {
            return Some(format!("all except {}", said(&missing)));
        }
        for (what, group) in [("all reads", &reads), ("all writes", &writes)] {
            if group.iter().all(|name| has(name)) {
                let rest: Vec<&String> = of.iter().filter(|name| !group.contains(name)).collect();
                return Some(if rest.is_empty() { what.to_owned() } else { format!("{what}, and {}", said(&rest)) });
            }
        }
        Some(said(&of.iter().collect::<Vec<_>>()))
    };
    let (schema, plain) = (words("SCHEMA_"), words("GEN_"));
    match (schema, plain) {
        (Some(schema), Some(plain)) if schema == plain => {
            if schema == "all" {
                format!("all {} APIs", apis.len())
            } else {
                format!("{schema} (with a schema and without)")
            }
        }
        (Some(schema), Some(plain)) => format!("with a schema : {schema} ; without : {plain}"),
        (Some(schema), None) => {
            if schema == "all" {
                format!("all {} APIs with a schema", apis.len())
            } else {
                schema
            }
        }
        (None, Some(plain)) => {
            if plain == "all" {
                format!("all {} APIs without a schema", apis.len())
            } else {
                format!("without a schema : {plain}")
            }
        }
        (None, None) => apis.join(", "),
    }
}

/// A line of proof with its lists of APIs in words.
fn proof_in_words(value: &str) -> String {
    let apis: Vec<String> = value.split(", ").map(str::to_owned).collect();
    if apis.len() >= 4 { apis_in_words(&apis) } else { value.to_owned() }
}

/// A finding as its file says it : the lists of APIs in words.
fn in_words(finding: &Document) -> Document {
    let mut out = finding.clone();
    if let Ok(target) = out.get_document_mut("target")
        && let Ok(apis) = target.get_array("apiIds")
    {
        let apis: Vec<String> = apis.iter().map(to_text).collect();
        let said = apis_in_words(&apis);
        target.insert("apiIds", if apis.is_empty() { Vec::new() } else { vec![Bson::String(said)] });
    }
    if let Ok(evidence) = out.get_array_mut("evidence") {
        for line in evidence.iter_mut().filter_map(Bson::as_document_mut) {
            let value = text(line, "value");
            if value.len() > 60 {
                line.insert("value", proof_in_words(&value));
            }
        }
    }
    out
}

// ------------------------------------------------------------------------------------------------------- the templates

/// Code several findings write into files, kept once.
#[derive(Default)]
struct Templates {
    /// The name of the file, its language, its lines.
    kept: Vec<(String, String, Vec<String>)>,
}

impl Templates {
    /// The words which stand for a code in a finding : the template with the lines which are its own. `None` for short code.
    fn take(&mut self, language: &str, code: &str) -> Option<String> {
        let lines: Vec<String> = code.trim_end().split('\n').map(str::to_owned).collect();
        if lines.len() < LEAST_OF_A_TEMPLATE {
            return None;
        }
        let own_of = |kept: &[String]| -> Option<Vec<usize>> {
            if kept.len() != lines.len() {
                return None;
            }
            let own: Vec<usize> = (0..lines.len()).filter(|at| kept[*at] != lines[*at]).collect();
            (own.len() <= MOST_OWN_LINES).then_some(own)
        };
        let known = self
            .kept
            .iter()
            .filter(|(_, of, _)| of == language)
            .find_map(|(name, _, kept)| Some((name.clone(), own_of(kept)?)));
        let Some((name, own)) = known else {
            let extension = match language {
                "javascript" => "js",
                _ => "ts",
            };
            let number = self.kept.iter().filter(|(_, of, _)| of == language).count() + 1;
            let name = if number == 1 { format!("hook.{extension}") } else { format!("hook_{number}.{extension}") };
            self.kept.push((name.clone(), language.to_owned(), lines));
            return Some(format!("the code of `templates/{name}`, as it is"));
        };
        if own.is_empty() {
            return Some(format!("the code of `templates/{name}`, as it is"));
        }
        let own: Vec<String> = own.iter().map(|at| format!("{:>4}  {}", at + 1, lines[*at])).collect();
        Some(format!(
            "the code of `templates/{name}`, with these lines (each after its number) :\n\n```\n{}\n```",
            own.join("\n")
        ))
    }
}

/// A finding with the long code of its fixes in templates : a note in the place of the content.
fn with_templates(finding: &mut Document, templates: &mut Templates) {
    let Ok(actions) = finding.get_array_mut("actions") else { return };
    let mut written: Vec<String> = Vec::new();
    for action in actions.iter_mut().filter_map(Bson::as_document_mut) {
        let Ok(changes) =
            action.get_document_mut("repository").and_then(|repository| repository.get_array_mut("changes"))
        else {
            continue;
        };
        for change in changes.iter_mut().filter_map(Bson::as_document_mut) {
            if !matches!(change.get_str("change"), Ok("CREATE" | "REPLACE")) {
                continue;
            }
            let content = text(change, "content");
            if let Some(said) = templates.take(&text(change, "language"), &content) {
                written.push(content);
                change.insert("content", said);
                change.insert("isTemplate", true);
            }
        }
    }
    // The code the finding suggests is the one a fix writes : said there.
    let suggested = text(finding, "suggestedCode");
    if written.iter().any(|code| code.trim() == suggested.trim()) {
        finding.remove("suggestedCode");
    } else if !suggested.is_empty() {
        let language = Some(text(finding, "suggestedCodeLanguage"))
            .filter(|language| !language.is_empty())
            .unwrap_or_else(|| "typescript".to_owned());
        if let Some(said) = templates.take(&language, &suggested) {
            finding.remove("suggestedCode");
            finding.insert("suggestedTemplate", said);
        }
    }
}

// -------------------------------------------------------------------------------------------------------- the findings

/// A name as a file has it : letters, digits, `.`, `-` and `_`.
fn as_a_file(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|letter| if letter.is_ascii_alphanumeric() || matches!(letter, '.' | '-' | '_') { letter } else { '_' })
        .collect();
    out.truncate(100);
    let out = out.trim_matches(['.', '_']).to_owned();
    if out.is_empty() { "finding".to_owned() } else { out }
}

/// The file of each open finding, by its key : a folder per type, no two names which only differ in their capitals.
fn files_of(findings: &[&Document]) -> HashMap<String, String> {
    let mut taken: HashSet<String> = HashSet::new();
    let mut files = HashMap::new();
    for finding in findings {
        let (key, kind) = (text(finding, "key"), text(finding, "type"));
        let about = key.strip_prefix(&format!("{kind}|")).unwrap_or(&key);
        let (folder, name) = (as_a_file(&kind), as_a_file(about));
        let mut file = format!("findings/{folder}/{name}.md");
        let mut counter = 2;
        while !taken.insert(file.to_lowercase()) {
            file = format!("findings/{folder}/{name}_{counter}.md");
            counter += 1;
        }
        files.insert(key, file);
    }
    files
}

/// Cuts the longest lines until a text fits, and says what is left out.
fn fitted(mut lines: Vec<String>, most: usize) -> String {
    const LEFT: usize = 600;
    loop {
        let whole: usize = lines.iter().map(|line| line.len() + 1).sum();
        if whole <= most {
            return lines.join("\n");
        }
        let Some((at, longest)) = lines.iter().map(String::len).enumerate().max_by_key(|(_, length)| *length) else {
            break;
        };
        if longest <= LEFT + 120 {
            break;
        }
        // As much as has to go, and no more : at least a few lines of it stay.
        let keep = longest.saturating_sub(whole - most + 160).max(LEFT);
        let mut end = keep;
        while !lines[at].is_char_boundary(end) {
            end -= 1;
        }
        let gone = longest - end;
        lines[at].truncate(end);
        lines[at].push_str(&format!(" … ({gone} characters more : the button of the page makes the whole change)"));
    }
    // Many short lines : the first ones.
    let mut out = String::new();
    for line in &lines {
        if out.len() + line.len() + 120 > most {
            out.push_str("\n… (cut here : the page of the report shows the whole finding)\n");
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// The file of a finding.
fn file_of_finding(
    finding: &Document,
    files: &HashMap<String, String>,
    below: &[&Document],
    templates: &mut Templates,
) -> String {
    let mut shown = in_words(finding);
    with_templates(&mut shown, templates);
    let mut lines = vec!["[The report](../../report.md)".to_owned(), String::new()];
    lines.extend(render::render_finding(&shown).into_iter().enumerate().map(|(at, line)| match at {
        // The heading of a file of its own.
        0 => line.replacen("#### ", "# ", 1),
        _ => line,
    }));
    let link = |other: &Document| {
        let key = text(other, "key");
        let title = text(other, "title");
        files.get(&key).map_or_else(|| title.clone(), |file| format!("[{title}](../../{file})"))
    };
    if let Ok(cause) = finding.get_document("cause") {
        lines.push(format!("Goes with : {}. Fix that one first.", link(cause)));
        lines.push(String::new());
    }
    if !below.is_empty() {
        lines.push(format!("Fixing this closes {} more :", below.len()));
        lines.push(String::new());
        lines.extend(below.iter().take(40).map(|other| format!("- {}", link(other))));
        if below.len() > 40 {
            lines.push(format!("- … and {} more", below.len() - 40));
        }
        lines.push(String::new());
    }
    fitted(lines, MOST_OF_A_FINDING)
}

// --------------------------------------------------------------------------------------------------------- the report

/// What a finding is listed under : its database, or its category.
fn group_of(finding: &Document) -> (u8, String) {
    let target = finding.get_document("target").cloned().unwrap_or_default();
    let (instance, database) = (text(&target, "instanceName"), text(&target, "databaseName"));
    if !database.is_empty() && !text(&target, "collectionName").is_empty() {
        let also: Vec<String> = target.get_array("alsoIn").into_iter().flatten().map(to_text).collect();
        let also = if also.is_empty() {
            String::new()
        } else {
            format!(", the same in {}", also.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", "))
        };
        return (0, format!("`{instance}` / `{database}`{also}"));
    }
    let (order, title) = match text(finding, "category").as_str() {
        "PUBLIC_ACCESS" => (1, "APIs without a token"),
        "CODE" => (2, "Code"),
        "API_GATE" => (3, "Groups and API users"),
        "AUTH_PROVIDER" => (4, "Auth providers"),
        "ROW_GATE" => (0, "Rows"),
        _ => (5, "Hygiene"),
    };
    (order, title.to_owned())
}

fn severity_rank(finding: &Document) -> usize {
    let severity = text(finding, "severity");
    SEVERITY_ORDER.iter().position(|known| *known == severity).unwrap_or(0)
}

/// The open findings in a few words each, the worst first and what closes the most before the others : for the terminal.
#[must_use]
pub fn open_findings(report: &Document) -> Vec<Bson> {
    const MOST: usize = 500;
    let mut open: Vec<&Document> = list(report, "findings")
        .into_iter()
        .filter(|finding| !matches!(finding.get_str("status"), Ok("SKIPPED" | "FIXED")))
        .collect();
    open.sort_by_key(|finding| text(finding, "key"));
    let files = files_of(&open);
    let whole: Vec<Document> = open.iter().map(|finding| (*finding).clone()).collect();
    let impacts = causes::impacts(&whole);
    let impact = |finding: &Document| impacts.get(&text(finding, "key")).copied().unwrap_or(0.0);
    open.sort_by(|a, b| severity_rank(a).cmp(&severity_rank(b)).then_with(|| impact(b).total_cmp(&impact(a))));
    open.iter()
        .take(MOST)
        .map(|finding| {
            let key = text(finding, "key");
            let mut out = doc! { "key": &key, "severity": text(finding, "severity"), "title": text(finding, "title") };
            if let Some(file) = files.get(&key) {
                out.insert("file", file);
            }
            if let Ok(cause) = finding.get_document("cause") {
                out.insert("cause", text(cause, "key"));
            }
            Bson::Document(out)
        })
        .collect()
}

/// `report.md`.
fn index(report: &Document, open: &[&Document], files: &HashMap<String, String>) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut push = |line: String| lines.push(line);
    let link =
        |key: &str, title: &str| files.get(key).map_or_else(|| title.to_owned(), |file| format!("[{title}]({file})"));
    push("# API Security Report".to_owned());
    push(String::new());
    push("> Generated by API Maker, read only : fix what a finding is about, not this file. Each line below links to the finding, with its proof and its fixes. How to work with it : README.md.".to_owned());
    push(String::new());
    let summary = report.get_document("summary").cloned().unwrap_or_default();
    if !summary.is_empty() {
        push(format!(
            "- Score : **{} / 100** (grade {}, {})",
            text_or_zero(&summary, "score"),
            text(&summary, "grade"),
            text(&summary, "gradeLabel")
        ));
        let counts = summary.get_document("counts").cloned().unwrap_or_default();
        let by_severity: Vec<String> = SEVERITY_ORDER
            .iter()
            .filter(|severity| count(&counts, severity) > 0)
            .map(|severity| format!("{} {}", count(&counts, severity), severity.to_lowercase()))
            .collect();
        push(format!(
            "- Open : {}{}, skipped : {}, fixed : {}",
            text_or_zero(&summary, "open"),
            if by_severity.is_empty() { String::new() } else { format!(" ({})", by_severity.join(", ")) },
            text_or_zero(&summary, "skipped"),
            text_or_zero(&summary, "fixed")
        ));
        if let Ok(progress) = summary.get_document("progress") {
            let critical = progress.get_document("counts").map(|counts| count(counts, "CRITICAL")).unwrap_or_default();
            let was = if critical > 0 {
                format!(", critical {critical} → {}", count(&counts, "CRITICAL"))
            } else {
                String::new()
            };
            push(format!("- Done so far : {} of {} fixed{was}", count(progress, "fixed"), count(progress, "open")));
        }
        if let Ok(next) = summary.get_document("nextGrade") {
            let steps: Vec<String> =
                list(next, "first").iter().map(|step| link(&text(step, "key"), &text(step, "title"))).collect();
            let more = count(next, "fixes") - i64::try_from(steps.len()).unwrap_or(0);
            let more = if more > 0 { format!(" ; and {more} more") } else { String::new() };
            push(format!(
                "- Grade {} is {} fix(es) away : {}{more}",
                text(next, "grade"),
                count(next, "fixes"),
                steps.join(" ; ")
            ));
        }
        push(String::new());
    }

    push("## Findings".to_owned());
    push(String::new());
    if open.is_empty() {
        push("No open finding.".to_owned());
        push(String::new());
    }
    // The ones which go with another one are listed below it. What closes the most comes first.
    let keys: HashSet<String> = open.iter().map(|finding| text(finding, "key")).collect();
    let cause_of = |finding: &Document| {
        finding.get_document("cause").ok().map(|cause| text(cause, "key")).filter(|key| keys.contains(key))
    };
    let whole: Vec<Document> = open.iter().map(|finding| (*finding).clone()).collect();
    let impacts = causes::impacts(&whole);
    let mut below: HashMap<String, Vec<&Document>> = HashMap::new();
    let mut groups: BTreeMap<(u8, String), Vec<&Document>> = BTreeMap::new();
    for finding in open {
        match cause_of(finding) {
            Some(cause) => below.entry(cause).or_default().push(finding),
            None => groups.entry(group_of(finding)).or_default().push(finding),
        }
    }
    for ((_, title), mut findings) in groups {
        let impact = |finding: &Document| impacts.get(&text(finding, "key")).copied().unwrap_or(0.0);
        findings.sort_by(|a, b| {
            severity_rank(a)
                .cmp(&severity_rank(b))
                .then_with(|| impact(b).total_cmp(&impact(a)))
                .then_with(|| text(a, "title").cmp(&text(b, "title")))
        });
        push(format!("### {title}"));
        push(String::new());
        for finding in findings {
            let key = text(finding, "key");
            let others = below.get(&key).map(Vec::as_slice).unwrap_or_default();
            let closes = if others.is_empty() { String::new() } else { format!(" : closes {} more", others.len()) };
            push(format!("- **{}** {}{closes}", text(finding, "severity"), link(&key, &text(finding, "title"))));
            for other in others.iter().take(MOST_BELOW) {
                push(format!("  - {} {}", text(other, "severity"), link(&text(other, "key"), &text(other, "title"))));
            }
            if others.len() > MOST_BELOW {
                push(format!("  - … and {} more, listed in the finding", others.len() - MOST_BELOW));
            }
        }
        push(String::new());
    }

    let scope = report.get_document("scope").cloned().unwrap_or_default();
    let sees = list(&scope, "seesAllRows");
    if !sees.is_empty() {
        push("## Who sees all rows".to_owned());
        push(String::new());
        push(
            "The tables which are limited to the rows of each person, and the persons who are not limited.".to_owned(),
        );
        push(String::new());
        push("| Table | Who | Said by |".to_owned());
        push("|---|---|---|".to_owned());
        for row in sees.iter().take(60) {
            push(format!("| {} | {} | {} |", cell(row.get("table")), cell(row.get("who")), cell(row.get("by"))));
        }
        if sees.len() > 60 {
            push(format!("| … and {} more | | |", sees.len() - 60));
        }
        push(String::new());
    }

    let of_status = |status: &str| -> Vec<&Document> {
        list(report, "findings").into_iter().filter(|finding| finding.get_str("status").ok() == Some(status)).collect()
    };
    let skipped = of_status("SKIPPED");
    if !skipped.is_empty() {
        push("## Skipped findings".to_owned());
        push(String::new());
        for finding in skipped.iter().take(MOST_SKIPPED) {
            let by = Some(text(finding, "statusBy"))
                .filter(|by| !by.is_empty())
                .map(|by| format!(" ({by}, {})", day(finding)))
                .unwrap_or_default();
            push(format!(
                "- {} {} : {}{by}",
                text(finding, "severity"),
                text(finding, "title"),
                text(finding, "statusNote")
            ));
        }
        if skipped.len() > MOST_SKIPPED {
            push(format!("- … and {} more, in actions.yaml", skipped.len() - MOST_SKIPPED));
        }
        push(String::new());
    }
    let fixed = of_status("FIXED");
    if !fixed.is_empty() {
        push("## Fixed since the previous scan".to_owned());
        push(String::new());
        for finding in fixed.iter().take(MOST_FIXED) {
            push(format!("- {} : {}", day(finding), text(finding, "title")));
        }
        if fixed.len() > MOST_FIXED {
            push(format!("- … and {} more", fixed.len() - MOST_FIXED));
        }
        push(String::new());
    }
    if !scope.is_empty() {
        lines.extend(scope_lines(&scope));
    }
    lines.join("\n")
}

fn text_or_zero(document: &Document, name: &str) -> String {
    Some(text(document, name)).filter(|text| !text.is_empty()).unwrap_or_else(|| "0".to_owned())
}

/// The day a finding was fixed or skipped : `2026-12-24`.
fn day(finding: &Document) -> String {
    date(finding.get("statusAt")).chars().take(10).collect()
}

/// What the scan looked at.
fn scope_lines(scope: &Document) -> Vec<String> {
    let mut lines = vec!["## Scope".to_owned(), String::new()];
    lines.push(format!(
        "- {} databases, {} tables, {} groups, {} API users, {} auth providers, {} custom APIs, {} hooks",
        text_or_zero(scope, "databases"),
        text_or_zero(scope, "collections"),
        text_or_zero(scope, "groups"),
        text_or_zero(scope, "apiUsers"),
        text_or_zero(scope, "authProviders"),
        text_or_zero(scope, "customApis"),
        text_or_zero(scope, "hooksAnalyzed")
    ));
    for database in list(scope, "databaseList").iter().take(60) {
        let purpose = Some(text(database, "purpose"))
            .filter(|purpose| !purpose.is_empty())
            .map(|purpose| format!(", {purpose}"))
            .unwrap_or_default();
        let reached = count(database, "reached");
        let said = if reached == 0 {
            "no group reaches it".to_owned()
        } else {
            format!("groups reach {reached} of its {} tables", count(database, "tables"))
        };
        lines.push(format!(
            "- `{}` / `{}`{purpose} : {said}",
            text(database, "instanceName"),
            text(database, "databaseName")
        ));
    }
    let not_followed = scope.get_array("codeNotFollowed").map(Vec::as_slice).unwrap_or_default();
    if !not_followed.is_empty() {
        lines.push("- This code passes request data to utility classes in a way this report does not follow, look at it yourself :".to_owned());
        lines.extend(not_followed.iter().take(40).map(|one| format!("  - {}", to_text(one))));
    }
    let warnings = scope.get_array("warnings").map(Vec::as_slice).unwrap_or_default();
    if !warnings.is_empty() {
        lines.push("- Warnings :".to_owned());
        lines.extend(warnings.iter().take(20).map(|warning| format!("  - {}", to_text(warning))));
    }
    lines.push(String::new());
    lines
}

/// What programs read : the counts and the scope (`report.yaml`), without the findings.
#[must_use]
pub fn yaml_row(report: &Document) -> Document {
    let mut out = Document::new();
    for name in ["name", "formatVersion", "summary", "scope", "active"] {
        if let Some(value) = report.get(name).filter(|value| !matches!(value, Bson::Undefined)) {
            out.insert(name, value.clone());
        }
    }
    if let Ok(scope) = out.get_document_mut("scope") {
        // They are in `report.md`.
        for name in ["seesAllRows", "codeNotFollowed"] {
            scope.remove(name);
        }
    }
    out
}

/// `actions.yaml` : the decisions of the team, without the time of the scan.
///
/// # Errors
///
/// A value the writer of YAML does not print.
fn actions(report: &Document) -> Result<String, am_value::yaml::Unsupported> {
    let mut actions = render::actions_object(report);
    actions.remove("updatedAt");
    am_value::yaml::write(&Bson::Document(actions))
}

/// The files of a report below its folder, without `report.yaml` ([`yaml_row`]) : each with its content.
///
/// # Errors
///
/// A value the writer of YAML does not print.
pub fn of(report: &Document) -> Result<Vec<(String, String)>, am_value::yaml::Unsupported> {
    let findings = list(report, "findings");
    let mut open: Vec<&Document> =
        findings.into_iter().filter(|finding| !matches!(finding.get_str("status"), Ok("SKIPPED" | "FIXED"))).collect();
    // The order the files get their names in is the one of the keys : the same name on every scan.
    open.sort_by_key(|finding| text(finding, "key"));
    let files = files_of(&open);
    let mut templates = Templates::default();
    let mut out = vec![
        (render::README.to_owned(), render::readme()),
        (render::REPORT_MD.to_owned(), index(report, &open, &files)),
        (render::ACTIONS_YAML.to_owned(), actions(report)?),
    ];
    for finding in &open {
        let key = text(finding, "key");
        let below: Vec<&Document> = open
            .iter()
            .filter(|other| other.get_document("cause").is_ok_and(|cause| text(cause, "key") == key))
            .copied()
            .collect();
        let Some(file) = files.get(&key) else { continue };
        out.push((file.clone(), file_of_finding(finding, &files, &below, &mut templates)));
    }
    for (name, _, lines) in templates.kept {
        out.push((format!("templates/{name}"), format!("{}\n", lines.join("\n"))));
    }
    Ok(out)
}

#[cfg(test)]
#[path = "report_files_tests.rs"]
mod tests;
