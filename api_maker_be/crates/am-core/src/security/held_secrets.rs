//! The same secret in several places. Who changes a secret after the first finding breaks the second place, so the findings
//! of one secret are linked : each says where else it is, the first one is the cause of the others, and one fix moves every
//! place to the same key of Secret Management. Two secrets never get the same key.
//!
//! The value of a secret is read here and in the fix, and is never written into a report : it is shown by its first
//! letters, and compared where the code is.

use bson::{Bson, Document, doc};

use super::causes::Shared;
use super::code::reader::norm;

/// A secret written in a piece of code, and the finding which tells it.
#[derive(Debug, Clone)]
pub(super) struct Held {
    /// The finding, by its place among the findings of the code.
    pub finding: usize,
    pub value: String,
    /// The key it moves to : `common.stripeSecretKey`.
    pub key: String,
    /// What holds it, in words : `Custom API "Orders", line 3`.
    pub what: String,
    /// Where the code is : the parameters of the fix (`codeCollection`, `codeDocId`, `codePlace`, `start`, `end`, `codeHash`).
    pub place: Document,
}

/// A secret with every place the rules found it in : what the scan looks for in everything else of the account.
#[derive(Debug, Clone, Default)]
pub struct Found {
    /// The secret itself : for the comparison only.
    pub(super) value: String,
    /// The keys of its findings, the first one is the one which is told.
    pub(super) findings: Vec<String>,
    /// The documents which hold it already, by the collection and the id.
    pub(super) held_in: Vec<(String, String)>,
}

fn text(document: &Document, name: &str) -> String {
    document.get_str(name).unwrap_or_default().to_owned()
}

/// Links the findings of each secret, and offers the fix which moves all its places to one key. `first` : the place of the
/// first finding of the code among `findings`.
pub(super) fn link(findings: &mut [Document], first: usize, held: Vec<Held>, shared: &mut Shared) -> Vec<Found> {
    let mut groups: Vec<Vec<Held>> = Vec::new();
    for one in held {
        match groups.iter_mut().find(|group| group[0].value == one.value) {
            Some(group) => group.push(one),
            None => groups.push(vec![one]),
        }
    }
    let mut keys: Vec<String> = Vec::new();
    let mut found = Vec::new();
    for group in groups {
        // Two names which only differ in their capitals would be read as one.
        let key = (1..)
            .map(|counter| if counter == 1 { group[0].key.clone() } else { format!("{}{counter}", group[0].key) })
            .find(|key| !keys.iter().any(|known| norm(known) == norm(key)))
            .unwrap_or_default();
        keys.push(key.clone());
        let places: Vec<Bson> = group.iter().map(|one| Bson::Document(one.place.clone())).collect();
        let mut names: Vec<String> = Vec::new();
        for one in &group {
            if !names.contains(&one.what) {
                names.push(one.what.clone());
            }
        }
        let count = places.len();
        for one in &group {
            let Some(finding) = findings.get_mut(first + one.finding) else { continue };
            for name in ["remediation", "suggestedCode"] {
                let said = text(finding, name);
                if one.key != key && !said.is_empty() {
                    finding.insert(name, said.replace(&one.key, &key));
                }
            }
            if count > 1
                && let Ok(evidence) = finding.get_array_mut("evidence")
            {
                evidence.push(Bson::Document(
                    doc! { "label": "The same secret in", "value": format!("{count} places : {}", names.join(" ; ")) },
                ));
            }
            let Ok(actions) = finding.get_array_mut("actions") else { continue };
            let fix = doc! {
                "kind": "MOVE_SECRET",
                "label": if count == 1 { "Move it to a secret".to_owned() } else { format!("Move all {count} places to one secret") },
                "description": format!(
                    "Keeps the value once in the default secret of the account (key {key}), and changes the code of {} to read it from there. Then change the secret itself : it has been in the code, in git and in every copy of it.",
                    if count == 1 { "the place" } else { "every place" }
                ),
                "isRecommended": true,
                "params": { "secretKey": &key, "places": places.clone() },
            };
            actions.insert(0, Bson::Document(fix));
        }
        let indices: Vec<usize> = group.iter().map(|one| first + one.finding).collect();
        shared.add_group(&indices);
        let mut held_in: Vec<(String, String)> = Vec::new();
        for one in &group {
            let at = (text(&one.place, "codeCollection"), text(&one.place, "codeDocId"));
            if !held_in.contains(&at) {
                held_in.push(at);
            }
        }
        let findings = indices.iter().filter_map(|at| findings.get(*at)).map(|finding| text(finding, "key")).collect();
        found.push(Found { value: group[0].value.clone(), findings, held_in });
    }
    found
}

/// Whether a text holds a secret as a word of its own : not as a part of a longer one.
fn is_in(text: &str, secret: &str) -> bool {
    let is_part = |letter: Option<char>| letter.is_some_and(char::is_alphanumeric);
    text.match_indices(secret)
        .any(|(at, _)| !is_part(text[..at].chars().next_back()) && !is_part(text[at + secret.len()..].chars().next()))
}

/// Whether something of a document holds a secret : its texts at any depth, without what is made of its code
/// (`functionCodeJS`, `functionCodeMap`).
pub(super) fn holds(value: &Bson, secret: &str) -> bool {
    match value {
        Bson::String(text) => is_in(text, secret),
        Bson::Array(items) => items.iter().any(|item| holds(item, secret)),
        Bson::Document(document) => {
            document.iter().any(|(key, value)| !key.ends_with("JS") && !key.ends_with("Map") && holds(value, secret))
        }
        _ => false,
    }
}

/// Says in the finding of a secret where else in the account it is : in what is no code (a state of the API testing page, a
/// migration, settings).
pub(super) fn say_also_in(findings: &mut [Document], found: &Found, places: &[String]) {
    const MOST: usize = 10;
    if places.is_empty() {
        return;
    }
    let mut said = places.iter().take(MOST).cloned().collect::<Vec<_>>().join(", ");
    if places.len() > MOST {
        said.push_str(&format!(" and {} more", places.len() - MOST));
    }
    for finding in findings.iter_mut().filter(|finding| found.findings.iter().any(|key| text(finding, "key") == *key)) {
        if let Ok(evidence) = finding.get_array_mut("evidence") {
            evidence.push(Bson::Document(doc! { "label": "Also written in", "value": &said }));
        }
    }
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    fn held(finding: usize, value: &str, key: &str, document: &str) -> Held {
        Held {
            finding,
            value: value.to_owned(),
            key: key.to_owned(),
            what: format!("Custom API \"{document}\", line 1"),
            place: doc! { "codeCollection": "am_custom_apis", "codeDocId": document },
        }
    }

    fn finding(key: &str) -> Document {
        doc! { "key": key, "title": key, "remediation": "read common.apiToken", "suggestedCode": "common.apiToken", "evidence": [], "actions": [{ "kind": "OPEN_PAGE" }] }
    }

    #[test]
    fn the_same_secret_is_one_group_with_one_key() {
        let mut findings = vec![finding("before"), finding("a"), finding("b"), finding("c")];
        let mut shared = Shared::default();
        let secrets = vec![
            held(0, "tok_1", "common.apiToken", "x"),
            held(1, "tok_1", "common.token", "y"),
            // Another secret under a name which reads the same.
            held(2, "tok_2", "common.api_token", "z"),
        ];
        let found = link(&mut findings, 1, secrets, &mut shared);
        assert_eq!(found.iter().map(|one| one.findings.clone()).collect::<Vec<_>>(), [vec!["a", "b"], vec!["c"]]);
        let fix = |finding: &Document| {
            finding.get_array("actions").expect("actions")[0].as_document().cloned().expect("a fix")
        };
        for one in &findings[1..3] {
            let fix = fix(one);
            assert_eq!(fix.get_str("label").ok(), Some("Move all 2 places to one secret"));
            let params = fix.get_document("params").expect("params");
            assert_eq!(params.get_str("secretKey").ok(), Some("common.apiToken"));
            assert_eq!(params.get_array("places").map(Vec::len).ok(), Some(2));
            let evidence = one.get_array("evidence").expect("evidence")[0].as_document().cloned().expect("a line");
            assert_eq!(
                evidence.get_str("value").ok(),
                Some("2 places : Custom API \"x\", line 1 ; Custom API \"y\", line 1")
            );
        }
        assert_eq!(fix(&findings[3]).get_str("label").ok(), Some("Move it to a secret"));
        assert_eq!(
            fix(&findings[3]).get_document("params").and_then(|params| params.get_str("secretKey")).ok(),
            Some("common.api_token2")
        );
        assert_eq!(findings[0], finding("before"));
        shared.write(&mut findings);
        assert_eq!(findings[2].get_document("cause").and_then(|cause| cause.get_str("key")).ok(), Some("a"));
        assert!(findings[1].get("cause").is_none() && findings[3].get("cause").is_none());
        // The value itself is nowhere.
        assert!(findings.iter().all(|finding| !am_value::json::document_to_string(finding).contains("tok_")));
    }

    #[test]
    fn a_secret_is_looked_for_as_a_whole_word() {
        let secret = "s3cr3t";
        for (value, expected) in [
            (bson!("Bearer s3cr3t"), true),
            (bson!({ "a": [{ "b": "x-key: s3cr3t," }] }), true),
            (bson!("s3cr3t2"), false),
            (bson!("as3cr3t"), false),
            (bson!({ "functionCodeJS": "s3cr3t", "functionCodeMap": "s3cr3t" }), false),
            (bson!(5), false),
        ] {
            assert_eq!(holds(&value, secret), expected, "{value}");
        }
    }
}
