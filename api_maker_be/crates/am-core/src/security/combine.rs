//! A second database with the same tables (`shop` and `shop_dev`) gives every finding a second time. Two findings which say
//! the same of the same table are one : it names both databases, and its fixes are made in both.
//!
//! A finding somebody skipped stays one of its own, and so does one of a database whose purpose is another one : what is
//! accepted for a test database is not accepted for the other.

use std::collections::HashSet;

use bson::{Bson, Document, doc};

fn text<'d>(document: &'d Document, name: &str) -> &'d str {
    document.get_str(name).unwrap_or_default()
}

/// The instance and the database a finding is about, when it is about a table.
fn place(finding: &Document) -> Option<(String, String)> {
    let target = finding.get_document("target").ok()?;
    let (instance, database, table) =
        (text(target, "instanceName"), text(target, "databaseName"), text(target, "collectionName"));
    (!instance.is_empty() && !database.is_empty() && !table.is_empty())
        .then(|| (instance.to_owned(), database.to_owned()))
}

/// A text with a name in the place of another one, where it stands as a word of its own.
fn renamed(text: &str, from: &str, to: &str) -> String {
    let is_part = |letter: Option<char>| letter.is_some_and(|letter| letter.is_alphanumeric() || letter == '_');
    let mut out = String::with_capacity(text.len());
    let mut rest = 0;
    for (at, _) in text.match_indices(from) {
        if at < rest || is_part(text[..at].chars().next_back()) || is_part(text[at + from.len()..].chars().next()) {
            continue;
        }
        out.push_str(&text[rest..at]);
        out.push_str(to);
        rest = at + from.len();
    }
    out.push_str(&text[rest..]);
    out
}

/// What a finding says, as if it were about another database.
fn said_of(finding: &Document, from: &(String, String), to: &(String, String)) -> String {
    let mut plain = finding.clone();
    for name in ["key", "firstSeenAt", "lastSeenAt", "cause", "closes", "alsoKeys"] {
        plain.remove(name);
    }
    if let Ok(target) = plain.get_document_mut("target") {
        // The documents of their settings and hooks have other ids, the files other names.
        for name in ["gitPath", "hookDocId", "hookId"] {
            target.remove(name);
        }
    }
    plain.remove("actions");
    plain.remove("hooksReviewed");
    // (The groups the grants come through stay : a table others reach in one database is another matter.)
    let said = am_value::json::document_to_string(&plain);
    // First to names nobody has : one name may be a part of the other.
    let marked = renamed(&renamed(&said, &from.1, "\u{1}"), &from.0, "\u{2}");
    renamed_marks(&marked, to)
}

fn renamed_marks(text: &str, to: &(String, String)) -> String {
    text.replace('\u{1}', &to.1).replace('\u{2}', &to.0)
}

/// Combines the findings of databases with the same tables. `skipped` : the keys of the findings somebody accepted.
/// `purposes` : what the databases are for, where their settings say it (`(instance, database, purpose)`).
pub(super) fn databases(
    findings: &mut Vec<Document>,
    skipped: &HashSet<String>,
    purposes: &[(String, String, String)],
) {
    let purpose_of = |place: &(String, String)| {
        let of = purposes.iter().find(|(instance, database, _)| *instance == place.0 && *database == place.1);
        of.map_or("", |(.., purpose)| purpose.as_str())
    };
    // The one the others are the copies of : the one for production, else the one with the shortest name.
    let rank = |place: &(String, String)| (u8::from(purpose_of(place) != "production"), place.1.len(), place.clone());
    let mut order: Vec<usize> = (0..findings.len()).filter(|at| place(&findings[*at]).is_some()).collect();
    order.sort_by_key(|at| place(&findings[*at]).map(|place| rank(&place)));
    let mut gone: HashSet<usize> = HashSet::new();
    let mut firsts: Vec<(usize, (String, String))> = Vec::new();
    let mut also: Vec<(usize, usize)> = Vec::new();
    for at in order {
        let finding = &findings[at];
        let Some(here) = place(finding) else { continue };
        if skipped.contains(text(finding, "key")) {
            continue;
        }
        let same = firsts.iter().find(|(first, there)| {
            let of = &findings[*first];
            *there != here
                && text(of, "type") == text(finding, "type")
                && (purpose_of(there) == purpose_of(&here) || purpose_of(&here).is_empty())
                && !also.iter().any(|(known, copy)| known == first && place(&findings[*copy]).as_ref() == Some(&here))
                && said_of(finding, &here, there) == said_of(of, there, there)
        });
        match same {
            Some((first, _)) => {
                also.push((*first, at));
                gone.insert(at);
            }
            None => firsts.push((at, here)),
        }
    }
    for (first, copy) in also {
        let copy = findings[copy].clone();
        let Some((instance, database)) = place(&copy) else { continue };
        let Some(finding) = findings.get_mut(first) else { continue };
        let is_same_instance = place(finding).is_some_and(|(of, _)| of == instance);
        let name = if is_same_instance { database } else { format!("{instance} / {database}") };
        if let Ok(target) = finding.get_document_mut("target") {
            let mut names = target.get_array("alsoIn").cloned().unwrap_or_default();
            names.push(Bson::String(name.clone()));
            target.insert("alsoIn", names);
        }
        let mut keys = finding.get_array("alsoKeys").cloned().unwrap_or_default();
        keys.push(Bson::from(text(&copy, "key")));
        finding.insert("alsoKeys", keys);
        if let Ok(evidence) = finding.get_array_mut("evidence") {
            evidence.push(Bson::Document(doc! { "label": "The same in the database", "value": &name }));
        }
        let copies = copy.get_array("actions").cloned().unwrap_or_default();
        let target = copy.get_document("target").cloned().unwrap_or_default();
        let Ok(actions) = finding.get_array_mut("actions") else { continue };
        for (action, copy) in
            actions.iter_mut().filter_map(Bson::as_document_mut).zip(copies.iter().filter_map(Bson::as_document))
        {
            if text(action, "kind") != text(copy, "kind") || text(action, "kind") == "OPEN_PAGE" {
                continue;
            }
            let mut others = action.get_array("also").cloned().unwrap_or_default();
            others.push(Bson::Document(
                doc! { "target": target.clone(), "params": copy.get_document("params").cloned().unwrap_or_default() },
            ));
            action.insert("also", others);
            // What the repository changes for both.
            let of_copy = copy
                .get_document("repository")
                .and_then(|repository| repository.get_array("changes"))
                .cloned()
                .unwrap_or_default();
            if let Ok(repository) = action.get_document_mut("repository") {
                let mut changes = repository.get_array("changes").cloned().unwrap_or_default();
                changes.extend(of_copy);
                repository.insert("changes", changes);
            }
        }
    }
    let mut at = 0;
    findings.retain(|_| {
        at += 1;
        !gone.contains(&(at - 1))
    });
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    fn finding(database: &str, table: &str, kind: &str) -> Document {
        doc! {
            "key": format!("{kind}|sql:{database}:{table}"), "type": kind, "title": format!("\"{table}\" of {database}"),
            "target": { "instanceName": "sql", "databaseName": database, "collectionName": table, "gitPath": format!("src/{database}.ts") },
            "evidence": [{ "label": "Granted", "value": format!("sql:{database}:{table}:GET_ALL") }],
            "actions": [
                { "kind": "SET_ROW_ACCESS", "params": { "databaseName": database }, "repository": { "changes": [{ "change": "CREATE", "file": format!("{database}.ts") }] } },
                { "kind": "OPEN_PAGE" },
            ],
        }
    }

    fn keys(findings: &[Document]) -> Vec<&str> {
        findings.iter().map(|finding| text(finding, "key")).collect()
    }

    #[test]
    fn equal_findings_of_two_databases_are_one_which_names_both() {
        let mut other = finding("shop_dev", "orders", "B");
        other.insert("title", "another one");
        let mut findings = vec![
            finding("shop_dev", "orders", "A"),
            finding("shop", "orders", "A"),
            finding("shop", "orders", "B"),
            other,
        ];
        databases(&mut findings, &HashSet::new(), &[]);
        assert_eq!(keys(&findings), ["A|sql:shop:orders", "B|sql:shop:orders", "B|sql:shop_dev:orders"]);
        let one = &findings[0];
        assert_eq!(
            one.get_document("target").and_then(|target| target.get_array("alsoIn")).ok(),
            Some(&vec![Bson::from("shop_dev")])
        );
        let actions = one.get_array("actions").expect("actions");
        let fix = actions[0].as_document().expect("a fix");
        let also = fix.get_array("also").expect("the other database")[0].as_document().expect("a place");
        assert_eq!(
            also.get_document("params").and_then(|params| params.get_str("databaseName")).ok(),
            Some("shop_dev")
        );
        assert_eq!(
            fix.get_document("repository").and_then(|repository| repository.get_array("changes")).ok(),
            Some(&vec![
                bson!({ "change": "CREATE", "file": "shop.ts" }),
                bson!({ "change": "CREATE", "file": "shop_dev.ts" })
            ])
        );
        assert!(!actions[1].as_document().expect("a page").contains_key("also"));
    }

    #[test]
    fn a_decision_and_a_purpose_keep_findings_apart() {
        let both = || vec![finding("shop", "orders", "A"), finding("shop_dev", "orders", "A")];
        let skipped = HashSet::from(["A|sql:shop_dev:orders".to_owned()]);
        let mut findings = both();
        databases(&mut findings, &skipped, &[]);
        assert_eq!(findings.len(), 2);
        let purposes = |of: &str| [("sql".to_owned(), "shop_dev".to_owned(), of.to_owned())];
        for purpose in ["test", "unused"] {
            let mut findings = both();
            databases(&mut findings, &HashSet::new(), &purposes(purpose));
            assert_eq!(findings.len(), 2, "{purpose}");
        }
        // The database for production is the one the other is a copy of, whatever their names.
        let mut findings = both();
        databases(&mut findings, &HashSet::new(), &purposes("production"));
        assert_eq!(keys(&findings), ["A|sql:shop_dev:orders"]);
        // The same table twice in one database are two findings.
        let mut findings = vec![finding("shop", "orders", "A"), finding("shop", "invoices", "A")];
        databases(&mut findings, &HashSet::new(), &[]);
        assert_eq!(findings.len(), 2);
    }

    #[test]
    fn a_name_is_replaced_as_a_word() {
        assert_eq!(
            renamed("shop, shop_dev, my.shop:orders, workshop", "shop", "x"),
            "x, shop_dev, my.x:orders, workshop"
        );
    }
}
