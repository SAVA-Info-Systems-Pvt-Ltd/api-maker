//! The report of a scan (`SecurityReportUtils`, the parts without a database) : the findings merged with what the
//! user decided earlier, the summary and its score, the history of the score, the scope, and the digest which
//! tells whether a new scan says something new.

use std::collections::HashSet;

use am_sandbox::Family;
use am_value::js::value::{is_truthy, to_text};
use bson::{Bson, Document, doc};

use super::rules::Snapshot;
use super::{HISTORY_LIMIT, SEVERITY_ORDER, grade, grade_label, score};
use crate::sorting::locale_compare;

/// The categories of the findings, in the order of `ESecurityCategory` of the Node.js backend. No rule finds
/// `PLATFORM` any more (SQL written in queries, its one finding, is gone) : it stays for the counts the Node.js
/// backend makes, and for the reports which were made before.
pub const CATEGORIES: [&str; 6] = ["API_GATE", "ROW_GATE", "AUTH_PROVIDER", "PUBLIC_ACCESS", "PLATFORM", "HYGIENE"];

/// The settings of the scans with their defaults (`effectiveSettings`).
#[must_use]
pub fn effective_settings(settings: Option<&Document>) -> Document {
    let flag = |name: &str| match settings.and_then(|settings| settings.get(name)) {
        None | Some(Bson::Null | Bson::Undefined) => Bson::Boolean(true),
        Some(value) => value.clone(),
    };
    doc! { "includeLiveCatalog": flag("includeLiveCatalog"), "autoScan": flag("autoScan") }
}

/// The keys of `changes` which are set, on top of `base` (`mergeSettings`).
#[must_use]
pub fn merge_settings(base: Option<&Document>, changes: Option<&Document>) -> Document {
    let mut out = base.cloned().unwrap_or_default();
    for (key, value) in changes.into_iter().flatten() {
        if !matches!(value, Bson::Null | Bson::Undefined) {
            out.insert(key, value.clone());
        }
    }
    out
}

fn text_of(finding: &Document, name: &str) -> String {
    finding.get(name).map(to_text).unwrap_or_default()
}

fn present(value: Option<&Bson>) -> Option<Bson> {
    value.filter(|value| !matches!(value, Bson::Undefined)).cloned()
}

/// A hash of what the report says, without what changes on every scan (`computeReportDigest`) : dates, the
/// generated code which carries its date, the fixed findings. Two scans of an account nobody touched give the same.
#[must_use]
pub fn digest(findings: &[Document], scope: Option<&Document>) -> String {
    let mut kept: Vec<&Document> =
        findings.iter().filter(|finding| finding.get_str("status").ok() != Some("FIXED")).collect();
    kept.sort_by(|a, b| locale_compare(&text_of(a, "key"), &text_of(b, "key")));
    let normalized: Vec<Bson> = kept
        .into_iter()
        .map(|finding| {
            let mut out = Document::new();
            for name in [
                "key",
                "type",
                "category",
                "severity",
                "title",
                "description",
                "target",
                "evidence",
                "remediation",
                "status",
                "statusNote",
            ] {
                if let Some(value) = present(finding.get(name)) {
                    out.insert(name, value);
                }
            }
            let actions: Vec<Bson> = finding
                .get_array("actions")
                .map(|actions| {
                    actions
                        .iter()
                        .map(|action| {
                            let action = action.as_document().cloned().unwrap_or_default();
                            let mut out = Document::new();
                            for name in ["kind", "label"] {
                                if let Some(value) = present(action.get(name)) {
                                    out.insert(name, value);
                                }
                            }
                            out.insert("isRecommended", action.get("isRecommended").is_some_and(is_truthy));
                            if let Some(value) = present(action.get("params")) {
                                out.insert("params", value);
                            }
                            // What the fix changes in the repository (its lines, its files) : a change of them is a
                            // report which says something new, the date its code carries is not.
                            if let Some(value) = present(action.get("repository")) {
                                out.insert("repository", undated(&am_value::json::to_string(&value)));
                            }
                            Bson::Document(out)
                        })
                        .collect()
                })
                .unwrap_or_default();
            out.insert("actions", actions);
            if let Some(value) = present(finding.get("hooksReviewed")) {
                out.insert("hooksReviewed", value);
            }
            Bson::Document(out)
        })
        .collect();
    let scope = scope.map_or(Bson::Null, |scope| {
        let mut out = Document::new();
        for name in [
            "instances",
            "databases",
            "collections",
            "groups",
            "apiUsers",
            "authProviders",
            "customApis",
            "hooksAnalyzed",
            "warnings",
        ] {
            if let Some(value) = present(scope.get(name)) {
                out.insert(name, value);
            }
        }
        Bson::Document(out)
    });
    let text = am_value::json::to_string(&Bson::Document(doc! { "findings": normalized, "scope": scope }));
    am_crypto::hash::sha1_hex(text.as_bytes())
}

/// A text without the dates the code the report generates carries (`generated by the API Security Report on
/// 2026-10-26`) : the scan of the next day says the same.
fn undated(text: &str) -> String {
    const MARK: &str = "generated by the API Security Report on ";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(MARK) {
        let end = at + MARK.len();
        out.push_str(&rest[..end]);
        let date: usize = rest[end..].chars().take(10).map(char::len_utf8).sum();
        rest = &rest[end + date..];
    }
    out.push_str(rest);
    out
}

/// The findings of a scan with what is known about them (`mergeFindings`) : when they were first seen, whether the
/// user skipped them, and the findings of the previous scan which are gone, kept once more as `FIXED`.
#[must_use]
pub fn merge_findings(
    previous: Option<&Document>,
    current: Vec<Document>,
    skipped: &Document,
    now: bson::DateTime,
) -> Vec<Document> {
    let previous_findings: Vec<Document> = previous
        .and_then(|report| report.get_array("findings").ok())
        .map(|items| items.iter().filter_map(Bson::as_document).cloned().collect())
        .unwrap_or_default();
    let mut out = Vec::with_capacity(current.len());
    let mut seen: HashSet<String> = HashSet::new();
    for mut finding in current {
        let key = text_of(&finding, "key");
        // `previousByKey` keeps the last finding of a key.
        let old = previous_findings.iter().rev().find(|old| text_of(old, "key") == key);
        let first_seen = old
            .and_then(|old| old.get("firstSeenAt"))
            .filter(|value| is_truthy(value))
            .and_then(as_date)
            .unwrap_or(now);
        finding.insert("firstSeenAt", first_seen);
        finding.insert("lastSeenAt", now);
        match skipped.get_document(&key) {
            Ok(skip) => {
                finding.insert("status", "SKIPPED");
                set_or_undefined(&mut finding, "statusAt", skip.get("at"));
                set_or_undefined(&mut finding, "statusBy", skip.get("by"));
                set_or_undefined(&mut finding, "statusNote", skip.get("reason"));
            }
            Err(_) => {
                finding.insert("status", "OPEN");
                for name in ["statusAt", "statusBy", "statusNote"] {
                    finding.insert(name, Bson::Undefined);
                }
            }
        }
        seen.insert(key);
        out.push(finding);
    }
    for old in previous_findings {
        let status = text_of(&old, "status");
        if seen.contains(&text_of(&old, "key")) || status == "FIXED" {
            continue;
        }
        let mut fixed = old.clone();
        fixed.insert("status", "FIXED");
        fixed.insert("statusAt", now);
        let note = old.get("statusNote").filter(|note| is_truthy(note) && status != "SKIPPED").cloned();
        fixed.insert("statusNote", note.unwrap_or_else(|| Bson::String("Not found by the scan anymore.".to_owned())));
        fixed.insert("actions", Bson::Array(Vec::new()));
        out.push(fixed);
    }
    out
}

/// `obj.key = value`, also when the value is `undefined` : the key keeps its place.
fn set_or_undefined(document: &mut Document, name: &str, value: Option<&Bson>) {
    document.insert(name, value.cloned().unwrap_or(Bson::Undefined));
}

/// `new Date(value)` of a date as the report keeps it.
fn as_date(value: &Bson) -> Option<bson::DateTime> {
    match value {
        Bson::DateTime(date) => Some(*date),
        Bson::String(text) => am_value::js::date::parse(text).map(bson::DateTime::from_millis),
        other => am_value::js::value::as_number(other).filter(|millis| millis.is_finite()).map(|millis| {
            #[expect(clippy::cast_possible_truncation, reason = "milliseconds since the epoch")]
            bson::DateTime::from_millis(millis as i64)
        }),
    }
}

/// The summary of the findings : the score, its grade, the open findings by severity and category
/// (`computeSummary`). The leaks of the code (`CODE`) are counted after the categories of the Node.js backend, when
/// there are open ones.
#[must_use]
pub fn summary(findings: &[Document]) -> Document {
    let mut counts: Document = SEVERITY_ORDER.iter().map(|severity| ((*severity).to_owned(), Bson::Int32(0))).collect();
    let mut by_category: Document =
        CATEGORIES.iter().map(|category| ((*category).to_owned(), Bson::Int32(0))).collect();
    let bump = |map: &mut Document, key: &str| {
        let now = map.get(key).and_then(am_value::js::value::as_number).unwrap_or(0.0);
        #[expect(clippy::cast_possible_truncation, reason = "a count of findings")]
        map.insert(key, Bson::Int32(now as i32 + 1));
    };
    let (mut open, mut fixed, mut skipped) = (0_i32, 0_i32, 0_i32);
    for finding in findings {
        match finding.get_str("status").unwrap_or_default() {
            "SKIPPED" => skipped += 1,
            "FIXED" => fixed += 1,
            _ => {
                open += 1;
                bump(&mut counts, &text_of(finding, "severity"));
                bump(&mut by_category, &text_of(finding, "category"));
            }
        }
    }
    let mut open_counts = [0_i64; 5];
    for (at, severity) in SEVERITY_ORDER.iter().enumerate() {
        open_counts[at] = counts.get(*severity).and_then(am_value::js::value::as_number).map_or(0, |count| {
            #[expect(clippy::cast_possible_truncation, reason = "a count of findings")]
            let count = count as i64;
            count
        });
    }
    let score = score(&open_counts);
    let grade = grade(score);
    doc! {
        "score": score,
        "grade": grade,
        "gradeLabel": grade_label(grade),
        "counts": counts,
        "total": i64::try_from(findings.len()).unwrap_or(i64::MAX),
        "open": open,
        "fixed": fixed,
        "skipped": skipped,
        "byCategory": by_category,
    }
}

/// The history of the score with this scan, the last [`HISTORY_LIMIT`] scans (`pushHistory`).
#[must_use]
pub fn push_history(history: &[Bson], summary: &Document, now: bson::DateTime) -> Vec<Bson> {
    let mut out = history.to_vec();
    let mut point = doc! { "at": now };
    for name in ["score", "grade", "counts", "open"] {
        if let Some(value) = present(summary.get(name)) {
            point.insert(name, value);
        }
    }
    out.push(Bson::Document(point));
    let skip = out.len().saturating_sub(HISTORY_LIMIT);
    out.split_off(skip)
}

/// The first [`super::ACTION_LOG_LIMIT`] records of the log (`trimActionLog`).
#[must_use]
pub fn trim_action_log(log: &[Bson]) -> Vec<Bson> {
    log.iter().take(super::ACTION_LOG_LIMIT).cloned().collect()
}

/// What the scan looked at (`buildScope`).
#[must_use]
pub fn scope(snapshot: &Snapshot, warnings: &[String]) -> Document {
    let mut databases: Vec<String> = Vec::new();
    let mut add = |database: String| {
        if !databases.contains(&database) {
            databases.push(database);
        }
    };
    for collection in &snapshot.collections {
        add(format!("{}:{}", collection.instance_name, collection.database_name));
    }
    for instance in &snapshot.instances {
        for database in &instance.databases {
            add(format!("{}:{database}", instance.name));
        }
    }
    let count = |len: usize| i64::try_from(len).unwrap_or(i64::MAX);
    let mut scope = doc! {
        // The databases by their names (`Array.prototype.sort`) : a server lists them in an order of its own
        // (PostgreSQL by their sizes, which change with every write), and the scope is part of the digest.
        "instances": snapshot
            .instances
            .iter()
            .map(|instance| {
                let mut names = instance.databases.clone();
                names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
                doc! { "name": &instance.name, "type": &instance.kind, "databases": names, "reachable": instance.reachable }
            })
            .collect::<Vec<_>>(),
        "databases": count(databases.len()),
        "collections": count(snapshot.collections.len()),
        "collectionsFromLiveCatalog": count(snapshot.collections.iter().filter(|collection| collection.from_live_catalog).count()),
        "groups": count(snapshot.groups.len()),
        "apiUsers": count(snapshot.api_users.len()),
        "authProviders": count(snapshot.auth_providers.len()),
        "customApis": count(snapshot.custom_apis.len()),
        "hooksAnalyzed": count(snapshot.hooks.len()),
        "liveCatalog": snapshot.instances.iter().any(|instance| instance.reachable),
        "warnings": warnings.to_vec(),
    };
    // The code the scan of the code read : how many pieces, in which languages. Only for an account which has code.
    if !snapshot.code_units.is_empty() {
        let mut languages: Vec<&str> = Vec::new();
        for unit in &snapshot.code_units {
            let label =
                Family::of_language(Some(&unit.language)).map_or(unit.language.as_str(), |family| family.label());
            if !languages.contains(&label) {
                languages.push(label);
            }
        }
        scope.insert("codeUnits", count(snapshot.code_units.len()));
        scope.insert("codeLanguages", languages);
    }
    scope
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_and_history() {
        assert_eq!(
            effective_settings(Some(&doc! { "autoScan": false })),
            doc! { "includeLiveCatalog": true, "autoScan": false }
        );
        assert_eq!(
            merge_settings(
                Some(&doc! { "includeLiveCatalog": false, "autoScan": true }),
                Some(&doc! { "anotherSetting": false, "autoScan": Bson::Null })
            ),
            doc! { "includeLiveCatalog": false, "autoScan": true, "anotherSetting": false }
        );
        let history: Vec<Bson> =
            (0..HISTORY_LIMIT).map(|at| Bson::Int64(i64::try_from(at).unwrap_or_default())).collect();
        let pushed = push_history(&history, &doc! { "score": 90 }, bson::DateTime::from_millis(0));
        assert_eq!(pushed.len(), HISTORY_LIMIT);
        assert_eq!(pushed[0], Bson::Int64(1));
    }

    /// What a fix changes in the repository is part of what the report says : another line to change is a report to
    /// save (and write to git again), the date the code of the report carries is not.
    #[test]
    fn the_changes_of_the_repository_are_in_the_digest_their_dates_are_not() {
        let finding = |content: &str, line: i64| {
            doc! {
                "key": "K", "type": "T", "status": "OPEN",
                "actions": [{ "kind": "ADD_ROW_SCOPE_HOOK", "label": "Add", "params": { "level": "COLLECTION" }, "repository": { "changes": [
                    { "change": "CREATE", "file": "src/collection_hooks/a/a.ts", "content": content },
                    { "change": "EDIT", "file": "src/x.ts", "line": line, "lines": 1, "newLines": 1, "before": "a", "after": "b" },
                ] } }],
            }
        };
        let code =
            |date: &str| format!("/**\n * Row scoping pre-hook, generated by the API Security Report on {date}.\n */");
        let today = digest(&[finding(&code("2026-10-26"), 4)], None);
        assert_eq!(today, digest(&[finding(&code("2026-10-27"), 4)], None), "the next day says the same");
        assert_ne!(today, digest(&[finding(&code("2026-10-26"), 5)], None), "another line to change");
        assert_ne!(today, digest(&[finding("other code", 4)], None), "other code");
        let mut without = finding("x", 4);
        if let Ok(actions) = without.get_array_mut("actions")
            && let Some(action) = actions.first_mut().and_then(Bson::as_document_mut)
        {
            action.remove("repository");
        }
        assert_ne!(digest(&[without], None), digest(&[finding("x", 4)], None), "a report written before");
        assert_eq!(undated("on 2026-10-26."), "on 2026-10-26.");
        assert_eq!(
            undated(
                "a generated by the API Security Report on 2026-10-26. b generated by the API Security Report on 2027"
            ),
            "a generated by the API Security Report on . b generated by the API Security Report on "
        );
    }

    /// The code an account has is in the scope : how many pieces, in which languages. Leaks of the code are counted
    /// in their own category, only when some are open.
    #[test]
    fn the_scope_names_the_code_read() {
        let unit =
            |language: &str| doc! { "kind": "CUSTOM_API", "role": "CUSTOM_API", "codeLanguage": language, "code": "x" };
        let snapshot = Snapshot::of(
            &doc! { "codeUnits": [unit("typescript"), unit("javascript"), unit("typescript"), unit("cobol")] },
        );
        let scope = scope(&snapshot, &[]);
        assert_eq!(scope.get_i64("codeUnits").ok(), Some(4));
        // TypeScript and JavaScript are one family : named once. A language of no family is named as it is written.
        assert_eq!(
            scope.get_array("codeLanguages").ok(),
            Some(&vec![Bson::from("JavaScript / TypeScript"), Bson::from("cobol")])
        );
        let without = super::scope(&Snapshot::of(&doc! {}), &[]);
        assert!(without.get("codeUnits").is_none() && without.get("codeLanguages").is_none());
        let finding =
            |category: &str, status: &str| doc! { "category": category, "severity": "HIGH", "status": status };
        let counted = summary(&[finding("CODE", "OPEN"), finding("CODE", "FIXED"), finding("ROW_GATE", "OPEN")]);
        let by_category = counted.get_document("byCategory").expect("by category");
        assert_eq!(by_category.get_i32("CODE").ok(), Some(1));
        assert_eq!(by_category.keys().last().map(String::as_str), Some("CODE"));
        assert!(
            summary(&[finding("ROW_GATE", "OPEN")])
                .get_document("byCategory")
                .expect("by category")
                .get("CODE")
                .is_none()
        );
    }
}
