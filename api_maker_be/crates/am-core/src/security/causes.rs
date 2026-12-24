//! What findings have in common : one flag of a group opens twenty tables, one hook of a database is wrong for all of
//! them, one method of a utility class is called by ten custom APIs, two databases have the same tables. The finding to
//! fix is the cause, the others say so (`cause`), and it says how many go with it (`closes`).
//!
//! The score counts causes : fixing one of them shows, whatever the number of findings below it.

use std::collections::{HashMap, HashSet};

use am_value::js::value::is_truthy;
use bson::{Bson, Document, doc};

use super::{grade, severity_weight};

/// How many findings a line of evidence names.
const NAMED: usize = 25;

fn text<'d>(document: &'d Document, name: &str) -> &'d str {
    document.get_str(name).unwrap_or_default()
}

fn target_text(finding: &Document, name: &str) -> String {
    finding.get_document("target").ok().and_then(|target| target.get_str(name).ok()).unwrap_or_default().to_owned()
}

/// What one finding has in common with others : the place of the finding which is the cause of each, among the findings.
#[derive(Debug, Default)]
pub(super) struct Shared {
    cause_of: HashMap<usize, usize>,
}

impl Shared {
    /// Says that a finding goes with another one. The first cause of a finding stays, and no finding is its own cause.
    pub(super) fn add(&mut self, finding: usize, cause: usize) {
        if finding != cause && self.root_of(cause) != finding {
            self.cause_of.entry(finding).or_insert(cause);
        }
    }

    /// Of a group of findings with one cause : the first of them is the one to fix.
    pub(super) fn add_group(&mut self, findings: &[usize]) {
        if let Some((first, others)) = findings.split_first() {
            for other in others {
                self.add(*other, *first);
            }
        }
    }

    /// The cause at the end of the causes of a finding : itself for one which has none.
    fn root_of(&self, finding: usize) -> usize {
        let mut at = finding;
        for _ in 0..self.cause_of.len() + 1 {
            match self.cause_of.get(&at) {
                Some(cause) => at = *cause,
                None => return at,
            }
        }
        at
    }

    /// Writes the causes into the findings : `cause` (its key and its title) where there is one, `closes` (how many go
    /// with it) and a line of evidence into the cause.
    pub(super) fn write(&self, findings: &mut [Document]) {
        let mut below: HashMap<usize, Vec<usize>> = HashMap::new();
        for finding in 0..findings.len() {
            let root = self.root_of(finding);
            if root != finding {
                below.entry(root).or_default().push(finding);
            }
        }
        for (cause, others) in below {
            let said = doc! { "key": text(&findings[cause], "key"), "title": text(&findings[cause], "title") };
            let names: Vec<String> = others.iter().map(|at| place_of(&findings[*at])).collect();
            for at in &others {
                findings[*at].insert("cause", said.clone());
            }
            let finding = &mut findings[cause];
            finding.insert("closes", i64::try_from(others.len()).unwrap_or(i64::MAX));
            let mut unique: Vec<&String> = Vec::new();
            for name in &names {
                if !unique.contains(&name) {
                    unique.push(name);
                }
            }
            let more = unique.len().saturating_sub(NAMED);
            let mut listed = unique.iter().take(NAMED).map(|name| name.as_str()).collect::<Vec<_>>().join(", ");
            if more > 0 {
                listed.push_str(&format!(" and {more} more"));
            }
            let line = doc! { "label": "Findings with this cause", "value": format!("{} : {listed}", others.len()) };
            if let Ok(evidence) = finding.get_array_mut("evidence") {
                evidence.push(Bson::Document(line));
            }
        }
    }
}

/// What a finding is about, in a few words : a table, a piece of code, a group.
fn place_of(finding: &Document) -> String {
    let of = |name: &str| target_text(finding, name);
    let (database, table) = (of("databaseName"), of("collectionName"));
    if !table.is_empty() {
        return if database.is_empty() { table } else { format!("{database}.{table}") };
    }
    let code = of("codeName");
    if !code.is_empty() {
        return code;
    }
    ["groupName", "providerName", "customApiName", "apiUserName"]
        .iter()
        .map(|name| of(name))
        .find(|name| !name.is_empty())
        .unwrap_or_else(|| text(finding, "title").to_owned())
}

/// The causes the findings show by themselves : one hook which several tables run with, and one line of a utility class
/// several pieces of code call.
pub(super) fn of_the_findings(findings: &[Document], shared: &mut Shared) {
    let mut hooks: HashMap<(String, String), Vec<usize>> = HashMap::new();
    let mut classes: HashMap<(String, String, String), Vec<usize>> = HashMap::new();
    let mut own: HashMap<(String, String, String), usize> = HashMap::new();
    for (at, finding) in findings.iter().enumerate() {
        let kind = text(finding, "type").to_owned();
        let hook = target_text(finding, "hookId");
        // A hook of a collection runs for one table : the ones above it for many.
        if !hook.is_empty() && matches!(target_text(finding, "hookLevel").as_str(), "INSTANCE" | "DATABASE") {
            hooks.entry((kind.clone(), hook)).or_default().push(at);
        }
        let number = |name: &str| {
            finding
                .get_document("target")
                .ok()
                .and_then(|target| target.get_i64(name).ok())
                .unwrap_or_default()
                .to_string()
        };
        let class = target_text(finding, "className");
        if !class.is_empty() {
            classes.entry((kind, class, number("classLine"))).or_default().push(at);
        } else if target_text(finding, "codeKind") == "UTILITY_CLASS" {
            own.insert((kind, target_text(finding, "codeName"), number("line")), at);
        }
    }
    for group in hooks.values() {
        shared.add_group(group);
    }
    for (place, mut calls) in classes {
        // The class itself is told at the same line : that finding is the one to fix.
        if let Some(own) = own.get(&place) {
            calls.insert(0, *own);
        }
        shared.add_group(&calls);
    }
}

/// An open finding as the score sees it.
struct Open<'f> {
    key: &'f str,
    title: &'f str,
    kind: &'f str,
    severity: &'f str,
    cause: Option<&'f str>,
}

fn open_of(findings: &[Document]) -> Vec<Open<'_>> {
    findings
        .iter()
        .filter(|finding| !matches!(text(finding, "status"), "SKIPPED" | "FIXED"))
        .map(|finding| Open {
            key: text(finding, "key"),
            title: text(finding, "title"),
            kind: text(finding, "type"),
            severity: text(finding, "severity"),
            cause: finding.get_document("cause").ok().and_then(|cause| cause.get_str("key").ok()),
        })
        .collect()
}

/// A cause with what the findings below it add.
struct Cause<'f> {
    key: &'f str,
    title: &'f str,
    kind: &'f str,
    /// What the cause takes : its worst finding.
    weight: i64,
    is_critical: bool,
    /// What the findings below it add.
    more: f64,
    /// How many findings go with it, itself among them.
    findings: usize,
}

/// The causes of the open findings. A finding whose cause is skipped or gone is a cause itself.
fn causes_of<'f>(open: &'f [Open<'f>]) -> Vec<Cause<'f>> {
    let keys: HashSet<&str> = open.iter().map(|finding| finding.key).collect();
    let is_below = |finding: &Open<'_>| finding.cause.is_some_and(|cause| keys.contains(cause));
    let mut below: HashMap<&str, Vec<&Open<'_>>> = HashMap::new();
    for finding in open.iter().filter(|finding| is_below(finding)) {
        below.entry(finding.cause.unwrap_or_default()).or_default().push(finding);
    }
    open.iter()
        .filter(|finding| !is_below(finding))
        .map(|finding| {
            let others = below.remove(finding.key).unwrap_or_default();
            let mut weights: Vec<i64> = others.iter().map(|other| severity_weight(other.severity)).collect();
            weights.sort_unstable_by(|a, b| b.cmp(a));
            // Each further finding of a cause weighs less : a quarter, a ninth, a sixteenth …
            #[expect(clippy::cast_precision_loss, reason = "small numbers")]
            let more = weights.iter().enumerate().map(|(at, weight)| *weight as f64 / ((at + 2) as f64).powi(2)).sum();
            Cause {
                key: finding.key,
                title: finding.title,
                kind: finding.kind,
                weight: severity_weight(finding.severity).max(weights.first().copied().unwrap_or(0)),
                is_critical: finding.severity == "CRITICAL" || others.iter().any(|other| other.severity == "CRITICAL"),
                more,
                findings: others.len() + 1,
            }
        })
        .collect()
}

/// 100 without what the causes take : a cause counts with its worst finding, the second cause of one kind half, the third
/// a third … Below 40 the score goes down slower, so that every fix still shows, and an open critical finding keeps it
/// below 60 whatever the rest.
fn score_of(causes: &[Cause<'_>]) -> i64 {
    let mut kinds: HashMap<&str, Vec<i64>> = HashMap::new();
    let mut taken: f64 = 0.0;
    for cause in causes {
        kinds.entry(cause.kind).or_default().push(cause.weight);
        taken += cause.more;
    }
    // In the order of the kinds : the sum of numbers with fractions is the same on every scan.
    let mut kinds: Vec<(&str, Vec<i64>)> = kinds.into_iter().collect();
    kinds.sort_unstable();
    for (_, weights) in &mut kinds {
        weights.sort_unstable_by(|a, b| b.cmp(a));
        for (at, weight) in weights.iter().enumerate() {
            #[expect(clippy::cast_precision_loss, reason = "small numbers")]
            let part = *weight as f64 / (at + 1) as f64;
            taken += part;
        }
    }
    let score = if taken <= 60.0 { 100.0 - taken } else { 40.0 * 60.0 / taken };
    #[expect(clippy::cast_possible_truncation, reason = "a score between 0 and 100")]
    let score = score.round() as i64;
    if causes.iter().any(|cause| cause.is_critical) { score.min(59) } else { score }
}

/// The score of the findings of a report, and how many causes the open ones have.
#[must_use]
pub fn score(findings: &[Document]) -> (i64, usize) {
    let open = open_of(findings);
    let causes = causes_of(&open);
    (score_of(&causes), causes.iter().filter(|cause| cause.weight > 0).count())
}

/// How much a finding weighs with the ones which go with it : the order of the report.
#[must_use]
pub fn impacts(findings: &[Document]) -> HashMap<String, f64> {
    let open = open_of(findings);
    causes_of(&open)
        .iter()
        .map(|cause| {
            #[expect(clippy::cast_precision_loss, reason = "small numbers")]
            let impact = cause.weight as f64 + cause.more * 4.0;
            (cause.key.to_owned(), impact)
        })
        .collect()
}

/// The next grade, and the fixes which reach it : the causes whose fix gives the most, one after the other. `None` for the
/// best grade.
#[must_use]
pub fn next_grade(findings: &[Document]) -> Option<Document> {
    const MOST_STEPS: usize = 200;
    const SHOWN: usize = 5;
    let open = open_of(findings);
    let mut causes = causes_of(&open);
    let now = grade(score_of(&causes));
    if now == "A" {
        return None;
    }
    let mut steps: Vec<Bson> = Vec::new();
    let mut count = 0_i64;
    while count < i64::try_from(MOST_STEPS).unwrap_or(i64::MAX) {
        // A critical one first : while one is open the score stays below 60.
        let next = causes
            .iter()
            .enumerate()
            .filter(|(_, cause)| cause.weight > 0)
            .max_by(|(_, a), (_, b)| {
                (a.is_critical, a.weight, a.findings)
                    .cmp(&(b.is_critical, b.weight, b.findings))
                    .then_with(|| b.key.cmp(a.key))
            })
            .map(|(at, _)| at)?;
        let fixed = causes.remove(next);
        count += 1;
        if steps.len() < SHOWN {
            steps.push(Bson::Document(doc! { "key": fixed.key, "title": fixed.title }));
        }
        let reached = grade(score_of(&causes));
        if reached != now {
            return Some(doc! { "grade": reached, "fixes": count, "first": steps });
        }
    }
    None
}

/// What was done since the report had the most open findings : how many there were then, by severity, and how many of
/// them are gone. `None` before anything was fixed.
#[must_use]
pub fn progress(history: &[Bson], summary: &Document) -> Option<Document> {
    let number = |document: &Document, name: &str| {
        document.get(name).and_then(am_value::js::value::as_number).filter(|number| number.is_finite()).unwrap_or(0.0)
    };
    let points = history.iter().filter_map(Bson::as_document);
    // The last of the scans which had the most : what was fixed since.
    let from = points.fold(None::<&Document>, |most, point| match most {
        Some(known) if number(known, "open") > number(point, "open") => Some(known),
        _ => Some(point),
    })?;
    let (before, now) = (number(from, "open"), number(summary, "open"));
    if before <= now {
        return None;
    }
    #[expect(clippy::cast_possible_truncation, reason = "a count of findings")]
    let (before, fixed) = (before as i64, (before - now) as i64);
    let mut out = doc! { "from": from.get("at").cloned().unwrap_or(Bson::Null), "open": before, "fixed": fixed };
    if let Some(counts) = from.get("counts").filter(|counts| is_truthy(counts)) {
        out.insert("counts", counts.clone());
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(key: &str, kind: &str, severity: &str, cause: Option<&str>) -> Document {
        let mut out = doc! { "key": key, "type": kind, "severity": severity, "title": format!("title of {key}"), "status": "OPEN", "evidence": [], "target": {} };
        if let Some(cause) = cause {
            out.insert("cause", doc! { "key": cause });
        }
        out
    }

    fn many(count: usize, kind: &str, severity: &str) -> Vec<Document> {
        (0..count).map(|at| finding(&format!("{kind}|{at}"), kind, severity, None)).collect()
    }

    /// The account of the notes : 26 critical and 36 high findings, and some below. Each fix shows, and the work on
    /// everything above medium reaches a good grade.
    #[test]
    fn the_score_moves_while_the_work_goes_on() {
        let mut findings = many(26, "ROW_SCOPE_MISSING", "CRITICAL");
        findings.extend(many(20, "ROW_SCOPE_PARTIAL", "HIGH"));
        findings.extend(many(16, "ROW_SCOPE_NO_PERSON_TOKEN", "HIGH"));
        let rest: Vec<Document> = many(22, "ROW_SCOPE_WEAK_MERGE", "MEDIUM")
            .into_iter()
            .chain(many(15, "PROVIDER_NO_CONDITION", "LOW"))
            .collect();
        let whole: Vec<Document> = findings.iter().chain(&rest).cloned().collect();
        let start = score(&whole).0;
        assert!((5..=25).contains(&start), "{start}");
        // No step back on the way, and an open critical finding keeps the grade down.
        let mut before = start;
        for fixed in 0..findings.len() {
            let left: Vec<Document> = findings[fixed..].iter().chain(&rest).cloned().collect();
            let now = score(&left).0;
            assert!(now >= before, "after {fixed} : {now} < {before}");
            if left.iter().any(|finding| text(finding, "severity") == "CRITICAL") {
                assert!(now < 60, "{now}");
            }
            before = now;
        }
        let end = score(&rest).0;
        assert!(end >= 75, "with nothing above medium : {end}");
        assert_eq!(score(&[]).0, 100);
        assert_eq!(score(&many(9, "GROUP_UNUSED", "INFO")), (100, 0));
        assert_eq!(score(&many(1, "ROW_SCOPE_MISSING", "CRITICAL")), (59, 1));
        assert_eq!(score(&many(1, "ROW_SCOPE_PARTIAL", "HIGH")), (90, 1));
    }

    /// Twenty tables a flag opens are one cause : the score hardly knows them, and the next one weighs less.
    #[test]
    fn what_goes_with_a_cause_weighs_little() {
        let mut one = vec![finding("flag", "GROUP_ALL_INSTANCES", "CRITICAL", None)];
        let alone = score(&one).0;
        one.extend((0..20).map(|at| finding(&format!("t{at}"), "ROW_SCOPE_MISSING", "CRITICAL", Some("flag"))));
        let (with, causes) = score(&one);
        assert_eq!((alone, causes), (59, 1));
        assert!(with >= 55, "{with}");
        // The cause was accepted by the person : what is below it stands for itself.
        one[0].insert("status", "SKIPPED");
        assert_eq!(score(&one).1, 20);
        let impact = impacts(&one);
        assert_eq!(impact.len(), 20);
    }

    #[test]
    fn the_next_grade_names_the_fixes_which_reach_it() {
        let mut findings = many(3, "ROW_SCOPE_MISSING", "CRITICAL");
        findings.extend(many(2, "ROW_SCOPE_PARTIAL", "HIGH"));
        let next = next_grade(&findings).expect("a next grade");
        // The critical ones first : they hold the grade down.
        assert_eq!((next.get_str("grade").ok(), next.get_i64("fixes").ok()), (Some("B"), Some(3)), "{next}");
        let keys: Vec<&str> = next
            .get_array("first")
            .expect("the first ones")
            .iter()
            .filter_map(|step| step.as_document()?.get_str("key").ok())
            .collect();
        assert_eq!(keys, ["ROW_SCOPE_MISSING|0", "ROW_SCOPE_MISSING|1", "ROW_SCOPE_MISSING|2"]);
        assert_eq!(next_grade(&many(1, "PROVIDER_NO_CONDITION", "LOW")), None, "the best grade");
    }

    #[test]
    fn the_progress_is_told_from_the_scan_with_the_most() {
        let point = |open: i32, critical: i32| {
            Bson::Document(
                doc! { "at": bson::DateTime::from_millis(i64::from(open)), "open": open, "counts": { "CRITICAL": critical } },
            )
        };
        let history = [point(40, 10), point(99, 26), point(80, 20)];
        let now = progress(&history, &doc! { "open": 58 }).expect("some were fixed");
        assert_eq!((now.get_i64("open").ok(), now.get_i64("fixed").ok()), (Some(99), Some(41)));
        assert_eq!(now.get_document("counts").ok(), Some(&doc! { "CRITICAL": 26 }));
        assert_eq!(progress(&history, &doc! { "open": 99 }), None, "nothing was fixed");
        assert_eq!(progress(&[], &doc! { "open": 3 }), None);
    }

    /// A hook of the database which is wrong for each of its tables is one thing to fix, and so is a method ten APIs call.
    #[test]
    fn one_hook_and_one_method_are_one_cause() {
        let about = |mut finding: Document, target: Document| {
            finding.insert("target", target);
            finding
        };
        let of_hook = |table: &str| {
            about(
                finding(&format!("w|{table}"), "ROW_SCOPE_WEAK_MERGE", "MEDIUM", None),
                doc! { "databaseName": "shop", "collectionName": table, "hookId": "h1", "hookLevel": "DATABASE" },
            )
        };
        let of_call = |api: &str| {
            about(
                finding(&format!("c|{api}"), "CODE_OWNED_ROWS_UNSCOPED", "HIGH", None),
                doc! { "codeKind": "CUSTOM_API", "codeName": api, "className": "Orders", "classLine": 9_i64 },
            )
        };
        let class = about(
            finding("class", "CODE_OWNED_ROWS_UNSCOPED", "HIGH", None),
            doc! { "codeKind": "UTILITY_CLASS", "codeName": "Orders", "line": 9_i64 },
        );
        let mut findings = vec![of_hook("orders"), of_hook("items"), of_call("List"), of_call("Export"), class];
        let mut shared = Shared::default();
        of_the_findings(&findings, &mut shared);
        shared.write(&mut findings);
        let cause = |at: usize| findings[at].get_document("cause").ok().map(|cause| text(cause, "key"));
        assert_eq!([0, 1, 2, 3, 4].map(cause), [None, Some("w|orders"), Some("class"), Some("class"), None]);
        assert_eq!([0, 4].map(|at| findings[at].get_i64("closes").ok()), [Some(1), Some(2)]);
        let line = findings[4].get_array("evidence").expect("evidence")[0].as_document().expect("a line").clone();
        assert_eq!(line, doc! { "label": "Findings with this cause", "value": "2 : List, Export" });
        // A finding below two causes goes with the first, and a circle of causes ends.
        let mut shared = Shared::default();
        shared.add(1, 0);
        shared.add(1, 2);
        shared.add(0, 1);
        assert_eq!((shared.root_of(1), shared.root_of(0)), (0, 0));
    }
}
