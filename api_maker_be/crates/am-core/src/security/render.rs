//! The text files the report is written as (`SecurityReportRender`) : the Markdown a person or an LLM reads, the
//! YAML with the decisions of the user, the README of the folder, and the shape of an export.

use am_value::js::value::{as_number, is_truthy, to_text};
use bson::{Bson, Document, doc};

use super::{REPORT_FORMAT_VERSION, SEVERITY_ORDER};
use crate::sorting::locale_compare;

/// The files of the report folder (`SECURITY_REPORT_FILES`).
pub const README: &str = "README.md";
/// See [`README`].
pub const REPORT_MD: &str = "report.md";
/// See [`README`].
pub const REPORT_YAML: &str = "report.yaml";
/// See [`README`].
pub const ACTIONS_YAML: &str = "actions.yaml";

/// The categories of the findings in report.md, in the order of the page (`SECURITY_CATEGORIES`). `PLATFORM` is no
/// category of a finding any more : a report which was made before still shows its findings of it.
const CATEGORY_ORDER: [(&str, &str); 7] = [
    ("ROW_GATE", "Row gate : does every collection limit persons to their own rows ?"),
    ("PUBLIC_ACCESS", "Public access : APIs reachable without a token"),
    ("CODE", "Code : what the code itself leaks"),
    ("API_GATE", "API gate : what the groups let the API users call"),
    ("AUTH_PROVIDER", "Auth providers : the tokens of the persons"),
    ("PLATFORM", "Platform switches"),
    ("HYGIENE", "Hygiene"),
];

/// `${value}` of JavaScript.
fn shown(value: Option<&Bson>) -> String {
    match value {
        None | Some(Bson::Undefined) => "undefined".to_owned(),
        Some(value) => to_text(value),
    }
}

fn text_of(document: &Document, name: &str) -> String {
    shown(document.get(name))
}

/// `value || ''`
fn or_empty(value: Option<&Bson>) -> String {
    value.filter(|value| is_truthy(value)).map(to_text).unwrap_or_default()
}

fn truthy(document: &Document, name: &str) -> bool {
    document.get(name).is_some_and(is_truthy)
}

fn list<'a>(document: &'a Document, name: &str) -> Vec<&'a Document> {
    document.get_array(name).map(|items| items.iter().filter_map(Bson::as_document).collect()).unwrap_or_default()
}

/// `2026-09-29 10:00 UTC` (`date`) : nothing for nothing, the value itself for what is no date.
#[must_use]
pub fn date(value: Option<&Bson>) -> String {
    let Some(value) = value.filter(|value| is_truthy(value)) else { return String::new() };
    let millis = match value {
        Bson::DateTime(date) => Some(date.timestamp_millis()),
        Bson::String(text) => am_value::js::date::parse(text),
        other => as_number(other).filter(|number| number.is_finite()).map(|number| {
            #[expect(clippy::cast_possible_truncation, reason = "milliseconds since the epoch")]
            let millis = number as i64;
            millis
        }),
    };
    match millis.and_then(am_value::js::date::iso_string) {
        Some(iso) => format!("{} UTC", iso.replacen('T', " ", 1).chars().take(16).collect::<String>()),
        None => to_text(value),
    }
}

/// `yes` / `no`
fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

/// A text for a cell of a Markdown table (`cell`).
#[must_use]
pub fn cell(value: Option<&Bson>) -> String {
    or_empty(value).replace('|', "\\|").replace('\n', " ")
}

/// The findings, the worst first, then by title (`sortBySeverity`). A severity which is none of the known ones
/// comes first (`indexOf` gives -1).
#[must_use]
pub fn sort_by_severity(findings: &[Document]) -> Vec<Document> {
    let rank = |finding: &Document| -> i64 {
        let severity = finding.get_str("severity").unwrap_or_default();
        SEVERITY_ORDER.iter().position(|known| *known == severity).map_or(-1, |at| i64::try_from(at).unwrap_or(0))
    };
    let mut sorted = findings.to_vec();
    sorted
        .sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| locale_compare(&text_of(a, "title"), &text_of(b, "title"))));
    sorted
}

/// Told to every reader of the folder, humans and LLMs alike (`renderReadme`).
#[must_use]
pub fn readme() -> String {
    [
        "# API Security Report",
        "",
        "This folder is written by the **APIs Security Report & Actions** page of the admin panel",
        "(Security menu). Every file in it is generated from the database on every scan and on every commit.",
        "",
        "## Rules for humans and for AI assistants",
        "",
        "- **Read only.** Do not edit these files. They are never read back, except the `skipped` section of",
        &format!("  `{ACTIONS_YAML}` (the findings the user marked as acceptable), which a git pull restores."),
        "  Any other change is overwritten by the next scan or commit.",
        &format!(
            "- **Work on the findings, not on the report.** `{REPORT_MD}` is the list : the score, what closes the"
        ),
        "  most first, one line per finding with a link. `findings/<type>/` has a file for each open finding : its",
        "  target (instance / database / collection, group, auth provider ...), the reachable APIs, the hooks which",
        "  were reviewed, an example of the attack, what to do about it, and the file of the repository which holds",
        "  the thing to change. A finding which is fixed is a file which is gone. `templates/` has the code several",
        &format!(
            "  findings share : each says the lines which are its own. `{REPORT_YAML}` has the counts, for programs."
        ),
        &format!("- **Fix through the repository or the admin panel.** `{HOW_TO_FIX}` lists the fixes of a finding :"),
        "  each is a button of the page, written as the change of the repository it makes (the files to create, the",
        "  lines to change, the keys of the YAML to set). Making that change in the files fixes the finding as the",
        "  button does. With the local client running, save the files and run `npm run security` : it scans again and",
        "  lists what is left. Else commit, push and Pull on the Git page, then scan from the admin panel.",
        "  Secrets are not in the repository : a fix which changes one is made on the Secrets page.",
        "- **Skipped findings** carry the reason the user gave. Respect them unless the reason no longer holds.",
        "",
        "## What the report checks",
        "",
        "1. **Row gate** (the main purpose) : for every collection reachable through the generated APIs, whether",
        "   an active pre-hook limits the request to the rows of the person behind it : it reads the person",
        "   (`g.req.auth.authAMDB`, `authAWS`, `authGoogle`, `authAzure`, `authCustom`) and puts it into the filter of",
        "   every family of APIs (query.find, body.find), merges with `$and`, stamps the owner on writes and refuses",
        "   aggregate / distinct.",
        "2. **Public access** : instance APIs, custom APIs and system APIs which answer without any token.",
        "3. **Code** : what the code of the account leaks on its own (a secret written in it, SQL put together from",
        "   the request, the users table read with its passwords ...), in every supported language, at its line.",
        "4. **API gate** : groups with broad flags (`allInstances`, `allCollections`, `allSystemApis` ...) and",
        "   sensitive grants.",
        "5. **Auth providers** : unhashed passwords, tokens of Google or Azure taken whatever application they were",
        "   made for, missing groups column, token lifetime.",
        "",
        &format!("Format version {REPORT_FORMAT_VERSION}."),
        "",
    ]
    .join("\n")
}

/// The report as Markdown (`renderMarkdown`).
#[must_use]
pub fn markdown(report: &Document) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut push = |line: String| lines.push(line);
    let summary = report.get_document("summary").ok();
    push("# API Security Report".to_owned());
    push(String::new());
    push("> Generated automatically. Read only : work on the findings below, then rescan from the admin panel. See README.md.".to_owned());
    let fixable = list(report, "findings")
        .iter()
        .any(|finding| list(finding, "actions").iter().any(|action| action.contains_key("repository")));
    if fixable {
        push(format!(
            "> Each fix under `{HOW_TO_FIX}` is a button of the APIs Security Report page, and the change of the repository which makes the same fix : make it in these files, commit, push and Pull on the Git page of the admin panel (or save the files with the local client running), then rescan."
        ));
    }
    push(String::new());
    push(format!("- Generated at : {}", date(report.get("generatedAt"))));
    if truthy(report, "generatedBy") {
        push(format!("- Generated by : {}", text_of(report, "generatedBy")));
    }
    if let Some(summary) = summary {
        push(format!(
            "- Score : **{} / 100** (grade {}, {})",
            text_of(summary, "score"),
            text_of(summary, "grade"),
            text_of(summary, "gradeLabel")
        ));
        push(format!(
            "- Findings : {} open, {} skipped, {} fixed",
            text_of(summary, "open"),
            text_of(summary, "skipped"),
            text_of(summary, "fixed")
        ));
    }
    push(String::new());

    if let Some(summary) = summary {
        push("## Summary".to_owned());
        push(String::new());
        push("| Severity | Open findings |".to_owned());
        push("|---|---|".to_owned());
        let counts = summary.get_document("counts").cloned().unwrap_or_default();
        for severity in SEVERITY_ORDER {
            let count = counts.get(severity).filter(|count| is_truthy(count)).map_or_else(|| "0".to_owned(), to_text);
            push(format!("| {severity} | {count} |"));
        }
        push(String::new());
    }

    if let Ok(scope) = report.get_document("scope") {
        let live = truthy(scope, "liveCatalog");
        push("## Scope".to_owned());
        push(String::new());
        let instances = list(scope, "instances")
            .iter()
            .map(|instance| {
                let unreachable = if live && !truthy(instance, "reachable") { ", not reachable" } else { "" };
                format!("{} ({}{unreachable})", text_of(instance, "name"), text_of(instance, "type"))
            })
            .collect::<Vec<_>>()
            .join(", ");
        push(format!("- Instances : {}", if instances.is_empty() { "none".to_owned() } else { instances }));
        let from_live = if live {
            format!(" ({} only known from the live databases)", text_of(scope, "collectionsFromLiveCatalog"))
        } else {
            String::new()
        };
        push(format!(
            "- Databases : {}, collections : {}{from_live}",
            text_of(scope, "databases"),
            text_of(scope, "collections")
        ));
        push(format!(
            "- Groups : {}, API users : {}, auth providers : {}, custom APIs : {}, pre-hooks analysed : {}",
            text_of(scope, "groups"),
            text_of(scope, "apiUsers"),
            text_of(scope, "authProviders"),
            text_of(scope, "customApis"),
            text_of(scope, "hooksAnalyzed")
        ));
        // What the scan of the code could not look at : said, so nobody takes silence for a clean bill.
        let not_followed = scope.get_array("codeNotFollowed").map(Vec::as_slice).unwrap_or_default();
        if !not_followed.is_empty() {
            push("- This code passes request data to utility classes in a way this report does not follow, look at it yourself :".to_owned());
            for one in not_followed {
                push(format!("  - {}", to_text(one)));
            }
        }
        let warnings = scope.get_array("warnings").map(Vec::as_slice).unwrap_or_default();
        if !warnings.is_empty() {
            push("- Warnings :".to_owned());
            for warning in warnings {
                push(format!("  - {}", to_text(warning)));
            }
        }
        push(String::new());
    }

    let findings: Vec<Document> = list(report, "findings").into_iter().cloned().collect();
    let status = |finding: &Document| finding.get_str("status").unwrap_or_default().to_owned();
    let open: Vec<Document> =
        findings.iter().filter(|finding| status(finding) != "SKIPPED" && status(finding) != "FIXED").cloned().collect();
    let skipped: Vec<Document> = findings.iter().filter(|finding| status(finding) == "SKIPPED").cloned().collect();
    let fixed: Vec<Document> = findings.iter().filter(|finding| status(finding) == "FIXED").cloned().collect();

    push("## Findings".to_owned());
    push(String::new());
    if open.is_empty() {
        push("No open finding.".to_owned());
    }
    for (category, title) in CATEGORY_ORDER {
        let of_category: Vec<Document> =
            open.iter().filter(|finding| finding.get_str("category").ok() == Some(category)).cloned().collect();
        if of_category.is_empty() {
            continue;
        }
        push(format!("### {title}"));
        push(String::new());
        for finding in sort_by_severity(&of_category) {
            for line in render_finding(&finding) {
                push(line);
            }
        }
    }

    if !skipped.is_empty() {
        push("## Skipped findings".to_owned());
        push(String::new());
        push("Marked as acceptable by the user. Left out of the score.".to_owned());
        push(String::new());
        let reasons = report.get_document("skipped").ok();
        for finding in sort_by_severity(&skipped) {
            push(format!(
                "- **[{}] {}** (`{}`)",
                text_of(&finding, "severity"),
                text_of(&finding, "title"),
                text_of(&finding, "key")
            ));
            let reason = Some(or_empty(finding.get("statusNote")))
                .filter(|reason| !reason.is_empty())
                .or_else(|| {
                    let key = finding.get_str("key").unwrap_or_default();
                    reasons.and_then(|reasons| reasons.get_document(key).ok()).map(|skip| or_empty(skip.get("reason")))
                })
                .unwrap_or_default();
            let by = if truthy(&finding, "statusBy") {
                format!(" ({}, {})", text_of(&finding, "statusBy"), date(finding.get("statusAt")))
            } else {
                String::new()
            };
            push(format!("  - Reason : {reason}{by}"));
        }
        push(String::new());
    }

    if !fixed.is_empty() {
        push("## Fixed since the previous scan".to_owned());
        push(String::new());
        for finding in &fixed {
            let note = if truthy(finding, "statusNote") {
                format!(" : {}", text_of(finding, "statusNote"))
            } else {
                String::new()
            };
            push(format!("- {} (`{}`){note}", text_of(finding, "title"), text_of(finding, "key")));
        }
        push(String::new());
    }

    let action_log = list(report, "actionLog");
    if !action_log.is_empty() {
        push("## Actions taken from the page".to_owned());
        push(String::new());
        push("| When | Who | Action | Finding | Result |".to_owned());
        push("|---|---|---|---|---|".to_owned());
        for action in action_log.iter().take(50) {
            push(format!(
                "| {} | {} | {} | {} | {} : {} |",
                date(action.get("at")),
                cell(action.get("by")),
                text_of(action, "kind"),
                cell(action.get("findingTitle")),
                if truthy(action, "success") { "OK" } else { "FAILED" },
                cell(action.get("message"))
            ));
        }
        push(String::new());
    }

    let history = list(report, "history");
    if history.len() > 1 {
        push("## Score history".to_owned());
        push(String::new());
        push("| Scan | Score | Open findings |".to_owned());
        push("|---|---|---|".to_owned());
        for point in history.iter().skip(history.len().saturating_sub(20)) {
            push(format!(
                "| {} | {} ({}) | {} |",
                date(point.get("at")),
                text_of(point, "score"),
                text_of(point, "grade"),
                text_of(point, "open")
            ));
        }
        push(String::new());
    }
    lines.join("\n")
}

/// One finding of the Markdown (`renderFinding`).
#[must_use]
pub fn render_finding(finding: &Document) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(format!("#### [{}] {}", text_of(finding, "severity"), text_of(finding, "title")));
    lines.push(String::new());
    lines.push(format!("- Key : `{}`", text_of(finding, "key")));
    lines.push(format!("- Type : {}", text_of(finding, "type")));
    let target = finding.get_document("target").cloned().unwrap_or_default();
    let mut parts: Vec<String> = Vec::new();
    for (name, label) in [
        ("instanceName", "instance"),
        ("databaseName", "database"),
        ("collectionName", "collection"),
        ("groupName", "group"),
        ("apiUserName", "API user"),
        ("providerName", "auth provider"),
        ("customApiName", "custom API"),
        ("systemApiId", "system API"),
    ] {
        if truthy(&target, name) {
            parts.push(format!("{label} `{}`", text_of(&target, name)));
        }
    }
    if truthy(&target, "hookName") {
        parts.push(format!(
            "hook `{}` ({} level)",
            text_of(&target, "hookName"),
            or_empty(target.get("hookLevel")).to_lowercase()
        ));
    }
    if truthy(&target, "settingKey") {
        parts.push(format!("setting `{}`", text_of(&target, "settingKey")));
    }
    if !parts.is_empty() {
        lines.push(format!("- Target : {}", parts.join(", ")));
    }
    // A leak of the code : the piece of code, the line, the language.
    if truthy(&target, "codeKind") {
        let language = or_empty(target.get("codeLanguage"));
        let language = am_sandbox::Family::of_language(Some(&language))
            .map_or(language.clone(), |family| family.label().to_owned());
        lines.push(format!(
            "- Code : {} `{}`, line {} ({language})",
            super::rules::code_kind_label(&text_of(&target, "codeKind")),
            text_of(&target, "codeName"),
            text_of(&target, "line")
        ));
    }
    let api_ids = target.get_array("apiIds").map(Vec::as_slice).unwrap_or_default();
    if !api_ids.is_empty() {
        lines.push(format!("- APIs : {}", api_ids.iter().map(to_text).collect::<Vec<_>>().join(", ")));
    }
    if truthy(&target, "gitPath") {
        lines.push(format!("- Repository path : `{}`", text_of(&target, "gitPath")));
    }
    if truthy(&target, "pageRoute") {
        lines.push(format!("- Admin panel page : `{}`", text_of(&target, "pageRoute")));
    }
    lines.push(String::new());
    lines.push(text_of(finding, "description"));
    lines.push(String::new());
    let evidence = list(finding, "evidence");
    if !evidence.is_empty() {
        lines.push("Evidence :".to_owned());
        lines.push(String::new());
        for line in evidence {
            lines.push(format!("- {} : {}", text_of(line, "label"), text_of(line, "value")));
        }
        lines.push(String::new());
    }
    let reviews = list(finding, "hooksReviewed");
    if !reviews.is_empty() {
        lines.push("Pre-hooks reviewed :".to_owned());
        lines.push(String::new());
        lines.push("| Hook | Level | Active | Groups | Identity | query.find | body.find | stamps writes | refuses aggregate/distinct | merge | verdict |".to_owned());
        lines.push("|---|---|---|---|---|---|---|---|---|---|---|".to_owned());
        for hook in &reviews {
            let groups = hook.get_array("groupNames").map(Vec::as_slice).unwrap_or_default();
            let groups = if groups.is_empty() {
                "all".to_owned()
            } else {
                groups.iter().map(to_text).collect::<Vec<_>>().join(", ")
            };
            let identities = hook
                .get_array("identities")
                .map(|items| items.iter().map(to_text).collect::<Vec<_>>().join(", "))
                .unwrap_or_default();
            lines.push(format!(
                "| {} | {} | {} | {groups} | {} | {} | {} | {} | {} | {} | {}{} |",
                cell(hook.get("name")),
                text_of(hook, "level").to_lowercase(),
                yes_no(truthy(hook, "isActive")),
                if identities.is_empty() { "-".to_owned() } else { identities },
                yes_no(truthy(hook, "scopesQueryFind")),
                yes_no(truthy(hook, "scopesBodyFind")),
                yes_no(truthy(hook, "stampsBody")),
                yes_no(truthy(hook, "deniesUnscopable")),
                text_of(hook, "mergeStyle"),
                text_of(hook, "verdict"),
                if truthy(hook, "parseError") { " (parse error)" } else { "" }
            ));
        }
        lines.push(String::new());
        // A hook which picks the APIs it scopes by their id : which ones, the others of their families are open.
        for hook in &reviews {
            let picked = hook.get_array("pickedApis").map(Vec::as_slice).unwrap_or_default();
            if !picked.is_empty() {
                lines.push(format!(
                    "- {} picks the APIs it scopes by their id : {}",
                    cell(hook.get("name")),
                    picked.iter().map(to_text).collect::<Vec<_>>().join(", ")
                ));
            }
        }
        if reviews.iter().any(|hook| hook.get_array("pickedApis").is_ok_and(|picked| !picked.is_empty())) {
            lines.push(String::new());
        }
    }
    if truthy(finding, "attackExample") {
        lines.push("How it is exploited :".to_owned());
        lines.push(String::new());
        lines.push("```bash".to_owned());
        lines.push(text_of(finding, "attackExample"));
        lines.push("```".to_owned());
        lines.push(String::new());
    }
    lines.push(format!("**What to do :** {}", text_of(finding, "remediation")));
    lines.push(String::new());
    let actions = list(finding, "actions");
    // The code a fix writes is shown with the fix, where it is written : not twice.
    let suggested = or_empty(finding.get("suggestedCode"));
    if !suggested.trim().is_empty() && !actions.iter().any(|action| writes(action, &suggested)) {
        lines.push("Suggested code :".to_owned());
        lines.push(String::new());
        let language = Some(or_empty(finding.get("suggestedCodeLanguage")))
            .filter(|language| !language.is_empty())
            .unwrap_or_else(|| "typescript".to_owned());
        lines.extend(code_block(&language, suggested.trim_end_matches('\n')));
    }
    if truthy(finding, "suggestedTemplate") {
        lines.push(format!("Suggested code : {}", text_of(finding, "suggestedTemplate")));
        lines.push(String::new());
    }
    if actions.iter().any(|action| action.contains_key("repository")) {
        render_fixes(&actions, &mut lines);
    } else if !actions.is_empty() {
        // A report made before its fixes said their changes : what the page offers, by name.
        lines.push(format!(
            "Actions offered by the page : {}",
            actions.iter().map(|action| text_of(action, "label")).collect::<Vec<_>>().join(" ; ")
        ));
    }
    if truthy(finding, "docsUrl") {
        lines.push(format!("Docs : {}", text_of(finding, "docsUrl")));
    }
    lines.push(String::new());
    lines
}

/// The label of the part of a finding which lists its fixes.
pub const HOW_TO_FIX: &str = "How to fix it";

/// Whether a fix writes this code into a file of the repository (`repository.changes`, created or replaced).
fn writes(action: &Document, code: &str) -> bool {
    let changes = action.get_document("repository").map(|repository| list(repository, "changes")).unwrap_or_default();
    changes.iter().any(|change| {
        matches!(change.get_str("change"), Ok("CREATE" | "REPLACE"))
            && change.get_str("content").is_ok_and(|content| content.trim() == code.trim())
    })
}

/// A block of code : fenced by more backticks than the code has in a row.
fn code_block(language: &str, code: &str) -> Vec<String> {
    let mut longest = 0;
    let mut run = 0;
    for letter in code.chars() {
        run = if letter == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat(longest.max(2) + 1);
    vec![format!("{fence}{language}"), code.to_owned(), fence, String::new()]
}

/// A whole number of a change (`line`, `lines`).
fn number_of(change: &Document, name: &str) -> i64 {
    change.get(name).and_then(as_number).filter(|number| number.is_finite()).map_or(0, |number| {
        #[expect(clippy::cast_possible_truncation, reason = "a line of a file")]
        let number = number as i64;
        number
    })
}

/// A value of a YAML file in a sentence, as YAML (and JSON) write it : `false`, `["Default"]`.
fn value_shown(value: Option<&Bson>) -> String {
    value.map_or_else(|| "null".to_owned(), am_value::json::to_string)
}

/// The values of a list of a YAML file in a sentence (`ADD`, `REMOVE`) : the grants of APIs (`<collection>:<API>`)
/// collection by collection, every other value between backticks ; what the change leaves out, said.
fn values_shown(change: &Document, verb: &str, lines: &mut Vec<String>) {
    let key = text_of(change, "key");
    let values: Vec<String> =
        change.get_array("values").map(|values| values.iter().map(to_text).collect()).unwrap_or_default();
    let omitted = number_of(change, "omitted");
    let more = if omitted > 0 {
        format!(
            " ; and {omitted} more, which the button of the page writes : apply it there, or list them the same way"
        )
    } else {
        String::new()
    };
    let of_apis = key.ends_with("supportedApiNames") && values.iter().all(|value| value.matches(':').count() >= 3);
    if !of_apis {
        let shown: Vec<String> = values.iter().map(|value| format!("`{value}`")).collect();
        lines.push(format!("- {verb} `{key}` : {}{more}", shown.join(", ")));
        return;
    }
    lines.push(format!("- {verb} `{key}` the {} entries `<collection>:<API>` of the APIs below{more} :", values.len()));
    let mut by_collection: Vec<(String, Vec<String>)> = Vec::new();
    for value in &values {
        let (collection, api) = value.rsplit_once(':').unwrap_or((value.as_str(), ""));
        match by_collection.iter_mut().find(|(known, _)| known == collection) {
            Some((_, apis)) => apis.push(api.to_owned()),
            None => by_collection.push((collection.to_owned(), vec![api.to_owned()])),
        }
    }
    for (collection, apis) in by_collection {
        let apis: Vec<String> = apis.iter().map(|api| format!("`{api}`")).collect();
        lines.push(format!("  - `{collection}` : {}", apis.join(", ")));
    }
}

/// The line of a change of lines of a file : `line 4`, `lines 4 to 6`.
fn lines_named(line: i64, count: i64) -> String {
    if count <= 1 { format!("line {line}") } else { format!("lines {line} to {}", line + count - 1) }
}

/// The changes of the repository one fix makes ([`super::rules`], `repository`), in words and code : the keys of a
/// YAML file together, each file of code with its code. A code already shown by an earlier fix (`shown`, with the
/// number of its fix) is named, not shown again.
fn render_changes(repository: &Document, number: usize, shown: &mut Vec<(String, usize)>, lines: &mut Vec<String>) {
    let changes = list(repository, "changes");
    let mut at = 0;
    while at < changes.len() {
        let change = changes[at];
        let file = or_empty(change.get("file"));
        let kind = change.get_str("change").unwrap_or_default();
        let language = or_empty(change.get("language"));
        match kind {
            "SET" | "ADD" | "REMOVE" => {
                lines.push(format!("In `{file}` :"));
                lines.push(String::new());
                let mut one = at;
                while one < changes.len()
                    && or_empty(changes[one].get("file")) == file
                    && matches!(changes[one].get_str("change"), Ok("SET" | "ADD" | "REMOVE"))
                {
                    let each = changes[one];
                    match each.get_str("change").unwrap_or_default() {
                        "SET" => lines.push(format!(
                            "- set `{}` to `{}`",
                            text_of(each, "key"),
                            value_shown(each.get("value"))
                        )),
                        "ADD" => values_shown(each, "add to", lines),
                        _ => values_shown(each, "remove from", lines),
                    }
                    one += 1;
                }
                lines.push(String::new());
                at = one;
                continue;
            }
            "CREATE" | "REPLACE" => {
                let content = or_empty(change.get("content"));
                let what = if kind == "CREATE" {
                    format!("Create `{file}`")
                } else {
                    format!("Replace the whole content of `{file}`")
                };
                if truthy(change, "isTemplate") {
                    // The code is kept once for many findings : its file, and the lines which are its own.
                    lines.push(format!("{what} with {content}"));
                    lines.push(String::new());
                    at += 1;
                    continue;
                }
                match shown.iter().find(|(code, _)| code.trim() == content.trim()) {
                    Some((_, fix)) => {
                        lines.push(format!("{what} with the code of fix {fix} above."));
                        lines.push(String::new());
                    }
                    None => {
                        lines.push(format!("{what} {}:", if kind == "CREATE" { "" } else { "with " }));
                        lines.push(String::new());
                        lines.extend(code_block(&language, content.trim_end_matches('\n')));
                        shown.push((content, number));
                    }
                }
            }
            "EDIT" => {
                let place = if file.is_empty() { or_empty(change.get("what")) } else { format!("`{file}`") };
                let (line, count) = (number_of(change, "line"), number_of(change, "lines"));
                let (before, after) = (or_empty(change.get("before")), or_empty(change.get("after")));
                let added = number_of(change, "newLines") > 0;
                if count == 0 {
                    let at_line =
                        if line <= 1 { "at the start".to_owned() } else { format!("after line {}", line - 1) };
                    lines.push(format!("In {place}, {at_line}, add :"));
                    lines.push(String::new());
                    lines.extend(code_block(&language, &after));
                } else if !added {
                    lines.push(format!("In {place}, remove {} :", lines_named(line, count)));
                    lines.push(String::new());
                    lines.extend(code_block(&language, &before));
                } else {
                    lines.push(format!("In {place}, {} :", lines_named(line, count)));
                    lines.push(String::new());
                    lines.extend(code_block(&language, &before));
                    lines.push("becomes :".to_owned());
                    lines.push(String::new());
                    lines.extend(code_block(&language, &after));
                }
            }
            "DELETE" => {
                lines.push(format!("Delete `{file}`."));
                lines.push(String::new());
            }
            _ => {}
        }
        at += 1;
    }
    if truthy(repository, "note") {
        lines.push(text_of(repository, "note"));
        lines.push(String::new());
    }
}

/// The fixes of a finding (`actions`) : each a button of the page, with the change of the repository it makes, so a
/// person or an AI agent makes the same change in the files ; then the pages of the admin panel the other actions
/// open.
fn render_fixes(actions: &[&Document], lines: &mut Vec<String>) {
    let is_page =
        |action: &&&Document| action.get_str("kind").ok() == Some("OPEN_PAGE") && !action.contains_key("repository");
    let fixes: Vec<&Document> = actions.iter().filter(|action| !is_page(action)).copied().collect();
    if !fixes.is_empty() {
        lines.push(format!(
            "**{HOW_TO_FIX}** : each fix is a button of the page, and the change of the repository below makes the same fix."
        ));
        lines.push(String::new());
        let mut shown: Vec<(String, usize)> = Vec::new();
        for (at, action) in fixes.iter().enumerate() {
            let number = at + 1;
            let mut head = format!("**Fix {number} : {}**", text_of(action, "label"));
            if truthy(action, "isRecommended") {
                head.push_str(" (recommended)");
            }
            let description = or_empty(action.get("description"));
            if action.get_str("kind").ok() == Some("OPEN_PAGE") {
                head.push_str(&format!(" : admin panel page `{description}`."));
            } else if !description.is_empty() {
                head.push_str(&format!(" : {description}"));
            }
            lines.push(head);
            lines.push(String::new());
            match action.get_document("repository") {
                Ok(repository) => render_changes(repository, number, &mut shown, lines),
                Err(_) => {
                    lines.push("Made by its button : the change is worked out when it is applied.".to_owned());
                    lines.push(String::new());
                }
            }
        }
    }
    let pages: Vec<String> = actions
        .iter()
        .filter(|action| is_page(action))
        .map(|page| format!("{} (`{}`)", text_of(page, "label"), or_empty(page.get("description"))))
        .collect();
    if !pages.is_empty() {
        lines.push(format!("Pages of the admin panel : {}.", pages.join(" ; ")));
    }
}

/// The target of a skipped finding, without what only the admin panel needs (`compactTarget`).
#[must_use]
pub fn compact_target(target: Option<&Bson>) -> Option<Document> {
    let target = target.filter(|target| is_truthy(target))?;
    let target = target.as_document().cloned().unwrap_or_default();
    let mut out = Document::new();
    for name in [
        "instanceName",
        "databaseName",
        "collectionName",
        "groupName",
        "apiUserName",
        "providerName",
        "customApiName",
        "systemApiId",
        "hookName",
        "hookLevel",
        "settingKey",
        "apiIds",
        // A finding of the code : the piece of code and its line, whatever holds it (a scheduler has no other name).
        "codeKind",
        "codeName",
        "line",
    ] {
        if let Some(value) = target.get(name).filter(|value| !matches!(value, Bson::Null | Bson::Undefined)) {
            out.insert(name, value.clone());
        }
    }
    Some(out)
}

/// `key: value` for a value which may be missing.
fn put(out: &mut Document, name: &str, value: Option<&Bson>) {
    if let Some(value) = value.filter(|value| !matches!(value, Bson::Undefined)) {
        out.insert(name, value.clone());
    }
}

/// The object `actions.yaml` is made of (`renderActionsYaml`) : the decisions of the user, the only content of the
/// folder API Maker reads back.
#[must_use]
pub fn actions_object(report: &Document) -> Document {
    let skipped_map = report.get_document("skipped").cloned().unwrap_or_default();
    let mut keys: Vec<&String> = skipped_map.keys().collect();
    // `Array.prototype.sort` : units of UTF-16.
    keys.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    let mut skipped = Document::new();
    for key in keys {
        let skip = skipped_map.get_document(key).cloned().unwrap_or_default();
        let mut out = Document::new();
        for name in ["key", "type", "title", "reason", "at", "by"] {
            put(&mut out, name, skip.get(name));
        }
        if let Some(target) = compact_target(skip.get("target")) {
            out.insert("target", target);
        }
        skipped.insert(key.clone(), out);
    }
    let action_log: Vec<Bson> = list(report, "actionLog")
        .iter()
        .take(100)
        .map(|action| {
            let mut out = Document::new();
            for name in ["at", "by", "kind", "findingKey", "findingTitle", "success", "message", "params"] {
                put(&mut out, name, action.get(name));
            }
            Bson::Document(out)
        })
        .collect();
    let mut out = doc! {
        "note": "Written by the APIs Security Report page. Only \"skipped\" is read back (on a git pull) ; everything else is overwritten by the next scan.",
        "formatVersion": REPORT_FORMAT_VERSION,
    };
    put(&mut out, "updatedAt", report.get("generatedAt"));
    out.insert("skipped", skipped);
    out.insert("actionLog", action_log);
    out
}

/// `actions.yaml`.
///
/// # Errors
///
/// A value the writer of YAML does not print.
pub fn actions_yaml(report: &Document) -> Result<String, am_value::yaml::Unsupported> {
    am_value::yaml::write(&Bson::Document(actions_object(report)))
}

/// The findings and the summary in a shape which is stable and free of internal ids (`toExportObject`).
#[must_use]
pub fn export_object(report: &Document) -> Document {
    let mut out = Document::new();
    for name in ["name", "formatVersion", "generatedAt", "generatedBy", "summary", "scope"] {
        put(&mut out, name, report.get(name));
    }
    let findings: Vec<Document> = list(report, "findings").into_iter().cloned().collect();
    out.insert("findings", sort_by_severity(&findings));
    for name in ["skipped", "history"] {
        put(&mut out, name, report.get(name));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_cells_and_order() {
        assert_eq!(date(Some(&Bson::DateTime(bson::DateTime::from_millis(0)))), "1970-01-01 00:00 UTC");
        assert_eq!(date(Some(&Bson::String("not a date".to_owned()))), "not a date");
        assert_eq!(date(None), "");
        assert_eq!(cell(Some(&Bson::String("a|b\nc".to_owned()))), "a\\|b c");
        let sorted = sort_by_severity(&[
            doc! { "severity": "LOW", "title": "b" },
            doc! { "severity": "HIGH", "title": "z" },
            doc! { "severity": "LOW", "title": "a" },
        ]);
        assert_eq!(
            sorted.iter().map(|finding| finding.get_str("title").unwrap_or_default()).collect::<String>(),
            "zab"
        );
    }

    /// A leak of the code says where it is : the piece of code, its line and its language.
    #[test]
    fn a_leak_of_the_code_names_its_line() {
        let finding = doc! {
            "severity": "HIGH", "title": "The code turns the checks of TLS off", "key": "k", "type": "CODE_TLS_VERIFY_DISABLED",
            "target": { "customApiName": "orders_report", "codeKind": "CUSTOM_API", "codeName": "orders_report", "codeLanguage": "javascript", "line": 4_i64 },
        };
        let lines = render_finding(&finding);
        assert!(lines.contains(&"- Target : custom API `orders_report`".to_owned()), "{lines:?}");
        assert!(
            lines.contains(&"- Code : Custom API `orders_report`, line 4 (JavaScript / TypeScript)".to_owned()),
            "{lines:?}"
        );
        let other = render_finding(&doc! { "target": { "collectionName": "orders" } });
        assert!(!other.iter().any(|line| line.starts_with("- Code :")));
    }

    /// The findings of the code are listed in report.md like every other open finding, under their own category :
    /// the summary counted them, the list left them out.
    #[test]
    fn the_findings_of_the_code_are_listed_in_the_report() {
        let finding = |category: &str, title: &str| {
            doc! {
                "key": format!("K|{title}"), "type": "T", "category": category, "severity": "HIGH", "title": title,
                "description": "d", "target": {}, "evidence": [], "remediation": "r", "actions": [], "status": "OPEN",
            }
        };
        let report = doc! {
            "summary": { "score": 80, "grade": "B", "gradeLabel": "Good, a few gaps", "open": 2, "skipped": 0, "fixed": 0, "counts": { "HIGH": 2 } },
            "findings": [finding("API_GATE", "A group"), finding("CODE", "The code turns the checks of TLS off")],
        };
        let markdown = markdown(&report);
        let code = markdown.find("### Code : what the code itself leaks").expect("the category of the code");
        let gate = markdown.find("### API gate").expect("the category of the groups");
        assert!(code < gate, "in the order of the page :\n{markdown}");
        assert!(markdown.contains("#### [HIGH] The code turns the checks of TLS off"), "{markdown}");
    }

    /// Every fix of a finding is written as the change of the repository it makes : the files to create (YAML and
    /// code), a file written again, the lines to change, add or remove, the keys of a YAML file to set, the values of a
    /// list to add or take out (the grants of APIs collection by collection), what only the button writes, a fix whose
    /// change is outside the repository. The code a fix writes is not shown twice, and the pages are named last.
    #[test]
    fn every_fix_is_written_as_the_change_of_the_repository_it_makes() {
        let hook = "async function main(g) {\n    return;\n}";
        let finding = doc! {
            "severity": "CRITICAL", "title": "orders is not scoped", "key": "ROW_SCOPE_MISSING|m:shop:orders", "type": "ROW_SCOPE_MISSING",
            "description": "d", "remediation": "Add the hook.", "suggestedCode": format!("{hook}\n"), "suggestedCodeLanguage": "typescript",
            "actions": [
                { "kind": "ADD_ROW_SCOPE_HOOK", "label": "Add a row scoping pre-hook", "description": "Installs the hook.", "isRecommended": true, "repository": { "changes": [
                    { "change": "CREATE", "file": "src/collection_hooks/Row_scope-orders/Row_scope-orders.yaml", "language": "yaml", "content": "name: Row scope - orders\n" },
                    { "change": "CREATE", "file": "src/collection_hooks/Row_scope-orders/Row_scope-orders.ts", "language": "typescript", "content": hook },
                ] } },
                { "kind": "REPLACE_HOOK_CODE", "label": "Rewrite the hook", "repository": { "changes": [
                    { "change": "REPLACE", "file": "src/collection_hooks/Mine/Mine.ts", "language": "typescript", "content": hook },
                ] } },
                { "kind": "NARROW_GROUP", "label": "Freeze to an explicit allow-list", "repository": { "changes": [
                    { "change": "SET", "file": "src/groups/app/app.yaml", "key": "apisRegex.allInstances", "value": false },
                    { "change": "ADD", "file": "src/groups/app/app.yaml", "key": "queryParams.instanceNames", "values": ["m"] },
                    { "change": "ADD", "file": "src/groups/app/app.yaml", "key": "queryParams.supportedApiNames", "values": ["m:shop:orders:GEN_GET_ALL", "m:shop:orders:GEN_GET_BY_ID", "m:shop:items:GEN_GET_ALL"], "omitted": 7 },
                ] } },
                { "kind": "REVOKE_GRANT", "label": "Revoke these system APIs", "repository": { "changes": [
                    { "change": "REMOVE", "file": "src/groups/app/app.yaml", "key": "queryParams.systemApiNames", "values": ["GET_SECRET"] },
                ] } },
                { "kind": "APPLY_CODE_FIX", "label": "Turn the checks of TLS back on", "repository": { "changes": [
                    { "change": "EDIT", "file": "src/custom_apis/r/r.ts", "language": "typescript", "line": 4, "lines": 1, "newLines": 1, "before": "    rejectUnauthorized: false,", "after": "    rejectUnauthorized: true," },
                    { "change": "EDIT", "what": "the code of Scheduler \"nightly\"", "language": "typescript", "line": 2, "lines": 2, "newLines": 1, "before": "a\nb", "after": "" },
                ] } },
                { "kind": "ADD_INTERNAL_GUARD", "label": "Let the internal calls through", "repository": { "changes": [
                    { "change": "EDIT", "file": "src/collection_hooks/Mine/Mine.ts", "language": "typescript", "line": 2, "lines": 0, "newLines": 2, "before": "", "after": "    if (!g.req.isApiRequestFromUser) return;\n" },
                    { "change": "EDIT", "file": "src/collection_hooks/Mine/Mine.ts", "language": "typescript", "line": 9, "lines": 2, "newLines": 0, "before": "x\ny", "after": "" },
                ] } },
                { "kind": "REQUIRE_PERSON_TOKEN", "label": "Require a person token" },
                { "kind": "OPEN_PAGE", "label": "Open the default secret", "description": "/accounts/secret-management", "repository": { "changes": [], "note": "The secrets are not in the repository." } },
                { "kind": "OPEN_PAGE", "label": "Open the collection", "description": "/api-info/db-cell/layout" },
            ],
        };
        let markdown = render_finding(&finding).join("\n");
        for line in [
            "**How to fix it** : each fix is a button of the page, and the change of the repository below makes the same fix.",
            "**Fix 1 : Add a row scoping pre-hook** (recommended) : Installs the hook.",
            "Create `src/collection_hooks/Row_scope-orders/Row_scope-orders.yaml` :",
            "```yaml\nname: Row scope - orders\n```",
            "Create `src/collection_hooks/Row_scope-orders/Row_scope-orders.ts` :\n\n```typescript\nasync function main(g) {\n    return;\n}\n```",
            "**Fix 2 : Rewrite the hook**",
            "Replace the whole content of `src/collection_hooks/Mine/Mine.ts` with the code of fix 1 above.",
            "In `src/groups/app/app.yaml` :\n\n- set `apisRegex.allInstances` to `false`\n- add to `queryParams.instanceNames` : `m`\n- add to `queryParams.supportedApiNames` the 3 entries `<collection>:<API>` of the APIs below ; and 7 more, which the button of the page writes : apply it there, or list them the same way :\n  - `m:shop:orders` : `GEN_GET_ALL`, `GEN_GET_BY_ID`\n  - `m:shop:items` : `GEN_GET_ALL`",
            "- remove from `queryParams.systemApiNames` : `GET_SECRET`",
            "In `src/custom_apis/r/r.ts`, line 4 :\n\n```typescript\n    rejectUnauthorized: false,\n```\n\nbecomes :\n\n```typescript\n    rejectUnauthorized: true,\n```",
            // Two lines become one blank line : a change, not a removal.
            "In the code of Scheduler \"nightly\", lines 2 to 3 :",
            "In `src/collection_hooks/Mine/Mine.ts`, after line 1, add :\n\n```typescript\n    if (!g.req.isApiRequestFromUser) return;\n\n```",
            "In `src/collection_hooks/Mine/Mine.ts`, remove lines 9 to 10 :\n\n```typescript\nx\ny\n```",
            "**Fix 7 : Require a person token**\n\nMade by its button : the change is worked out when it is applied.",
            "**Fix 8 : Open the default secret** : admin panel page `/accounts/secret-management`.\n\nThe secrets are not in the repository.",
            "Pages of the admin panel : Open the collection (`/api-info/db-cell/layout`).",
        ] {
            assert!(markdown.contains(line), "no\n{line}\nin\n{markdown}");
        }
        // The code of the hook is shown once, with the fix which writes it : not as suggested code too.
        assert!(!markdown.contains("Suggested code :"), "{markdown}");
        assert_eq!(markdown.matches("async function main(g) {").count(), 1, "{markdown}");
        // Code which holds backticks is fenced by more of them.
        assert_eq!(code_block("ts", "a ``` b")[0], "````ts");
        // Without a fix which writes it, the suggested code is there.
        let alone = doc! { "suggestedCode": "common: {}", "actions": [{ "kind": "OPEN_PAGE", "label": "Open the default secret", "description": "/accounts/secret-management" }] };
        let markdown = render_finding(&alone).join("\n");
        assert!(markdown.contains("Suggested code :\n\n```typescript\ncommon: {}\n```"), "{markdown}");
        assert!(!markdown.contains(HOW_TO_FIX), "{markdown}");
    }

    /// The README says what the report checks today : the code, the system APIs, no SQL written in queries.
    #[test]
    fn the_readme_says_what_is_checked() {
        let readme = readme();
        assert!(readme.contains("(Security menu)"), "{readme}");
        assert!(
            readme.contains("3. **Code**") && readme.contains("system APIs which answer without any token"),
            "{readme}"
        );
        assert!(!readme.contains("Platform switches") && !readme.contains("passwords in tokens"), "{readme}");
    }

    /// A skipped finding of the code keeps where it is in `actions.yaml`, also for code which has no other name (a
    /// scheduler), and a public system API keeps its id.
    #[test]
    fn a_skipped_finding_keeps_its_place() {
        let target = doc! {
            "codeKind": "SCHEDULER", "codeName": "nightly export", "line": 4_i64, "codeDocId": "d1",
            "codePlace": { "field": "schedulerCode" }, "pageRoute": "/api-info/schedulers/scheduler-layout",
        };
        assert_eq!(
            compact_target(Some(&Bson::Document(target))),
            Some(doc! { "codeKind": "SCHEDULER", "codeName": "nightly export", "line": 4_i64 })
        );
        let target = doc! { "systemApiId": "EXECUTE_PLAIN_QUERY", "pageRoute": "/api-info/system-api/layout" };
        assert_eq!(compact_target(Some(&Bson::Document(target))), Some(doc! { "systemApiId": "EXECUTE_PLAIN_QUERY" }));
    }
}
