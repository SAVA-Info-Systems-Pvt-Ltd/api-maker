//! What is known of a finding goes with it from one scan to the next : since when it is there, and whether somebody accepted it
//! (`actions.yaml`). A finding is known by its key, and the key of one about a piece of code or an API user names the item by its
//! `guid`, which is what tells an item apart in git : it is the same after a pull, which makes every row anew with an id of its
//! own, on every server of the account, and when the item gets another name.
//!
//! Until 4.8.1 those keys named the item by the id of its row, and the key of an item without a `guid` still does. What is known
//! under such a key moves to the key the finding has now ([`moved`]) : by the row while it is there, else by everything else the key
//! says and the name of the item. Only where one finding alone fits : what somebody accepted never goes to another code.

use std::collections::{HashMap, HashSet};

use bson::{Bson, Document};

use super::report::as_date;
use super::rules::Snapshot;

fn text<'d>(document: &'d Document, name: &str) -> &'d str {
    document.get_str(name).unwrap_or_default()
}

/// The key of a finding which names an item : `CODE_SSRF|am_custom_apis|<item>|<id of a hook>|<line>`,
/// `API_USER_NO_GROUPS|<item>`. The keys of the other findings are made of names (of a table, a group, a custom API).
#[derive(Debug, Clone, Copy)]
struct Key<'a> {
    /// What was found, and where such items are kept : `CODE_SSRF|am_custom_apis`.
    before: &'a str,
    /// The guid of the item, or the id of its row.
    item: &'a str,
    /// Where it is in the item : `|<id of a hook>|<line>`, `|<line>`. Nothing for an API user.
    behind: &'a str,
}

impl<'a> Key<'a> {
    fn read(key: &'a str) -> Option<Self> {
        let words_before = if key.starts_with("CODE_") {
            2
        } else if key.starts_with("API_USER_") {
            1
        } else {
            return None;
        };
        let (at, _) = key.match_indices('|').nth(words_before - 1)?;
        let (before, rest) = (&key[..at], &key[at + 1..]);
        let end = rest.find('|').unwrap_or(rest.len());
        Some(Self { before, item: &rest[..end], behind: &rest[end..] })
    }

    /// The key of the same finding which names its item by another word.
    fn naming(&self, item: &str) -> String {
        format!("{}|{item}{}", self.before, self.behind)
    }

    /// Where its items are kept (`am_custom_apis`).
    fn kept_in(&self) -> &'a str {
        self.before.split_once('|').map_or("", |(_, collection)| collection)
    }

    /// The id of the hook or of the listener it is about, in an item which holds several.
    fn part(&self) -> &'a str {
        let mut words = self.behind.split('|').skip(1);
        words.next().filter(|_| words.next().is_some()).unwrap_or_default()
    }

    /// Whether it names its item by the id of a row.
    fn is_by_row(&self) -> bool {
        self.item.len() == 24 && self.item.bytes().all(|byte| byte.is_ascii_hexdigit())
    }
}

/// What tells a finding apart beside the word for its item : the rest of its key, and the name of the item.
type Told<'a> = (&'a str, &'a str, &'a str);

fn told<'a>(key: Key<'a>, target: Option<&'a Document>) -> Option<Told<'a>> {
    let name = ["codeName", "apiUserName"].into_iter().find_map(|name| target?.get_str(name).ok())?;
    (!name.trim().is_empty()).then_some((key.before, key.behind, name))
}

fn target(of: &Document) -> Option<&Document> {
    of.get_document("target").ok()
}

/// Whether a finding is one the last scan did not find any more.
fn is_fixed(finding: &Document) -> bool {
    text(finding, "status") == "FIXED"
}

/// The pieces of code and the API users of an account, as a scan read them.
#[derive(Debug, Default)]
pub(super) struct Items {
    /// The guid of each row, by where it is kept and its id. Empty for a row without one.
    rows: HashMap<(String, String), String>,
    /// How many have a name, by where they are kept, the hook or the listener, and the name.
    names: HashMap<(String, String, String), usize>,
}

impl Items {
    pub(super) fn of(snapshot: &Snapshot) -> Self {
        let mut items = Self::default();
        for unit in &snapshot.code_units {
            let part = unit.place.get_str("itemId").unwrap_or_default();
            items.add([&unit.collection, &unit.doc_id, &unit.guid], part, &unit.name);
        }
        for user in &snapshot.api_users {
            items.add(["", &user.id, &user.guid], "", user.shown_name());
        }
        items
    }

    fn add(&mut self, [kept_in, id, guid]: [&str; 3], part: &str, name: &str) {
        self.rows.insert((kept_in.to_owned(), id.to_owned()), guid.to_owned());
        *self.names.entry((kept_in.to_owned(), part.to_owned(), name.to_owned())).or_default() += 1;
    }

    /// The guid of the row a key names. `None` when that row is not there any more.
    fn guid_of(&self, key: Key<'_>) -> Option<&str> {
        self.rows.get(&(key.kept_in().to_owned(), key.item.to_owned())).map(String::as_str)
    }

    /// Whether one item alone has the name a finding was told with.
    fn is_one(&self, key: Key<'_>, name: &str) -> bool {
        self.names.get(&(key.kept_in().to_owned(), key.part().to_owned(), name.to_owned())) == Some(&1)
    }
}

/// The keys which are others now, each with the one its finding has : the ones of the findings of the report before (`previous`)
/// and of what somebody accepted (`skipped`). `current` : the findings of this scan.
pub(super) fn moved(
    items: &Items,
    previous: Option<&Document>,
    skipped: &Document,
    current: &[Document],
) -> HashMap<String, String> {
    let of_findings = previous
        .and_then(|report| report.get_array("findings").ok())
        .into_iter()
        .flatten()
        .filter_map(Bson::as_document)
        .filter(|finding| !is_fixed(finding))
        .map(|finding| (text(finding, "key"), finding, true));
    let of_skips = skipped.iter().filter_map(|(key, skip)| Some((key.as_str(), skip.as_document()?, false)));
    let of_now: HashSet<&str> = current.iter().map(|finding| text(finding, "key")).collect();
    let mut moved = HashMap::new();
    // The ones whose row is not there any more : their keys, and which of them were findings of the report before.
    let mut gone: HashMap<Told<'_>, (Key<'_>, HashSet<&str>, HashSet<&str>)> = HashMap::new();
    for (name, known, is_finding) in of_findings.chain(of_skips) {
        // (A guid can look like the id of a row : what a finding is called now is no name of before.)
        let Some(key) = Key::read(name).filter(|key| key.is_by_row() && !of_now.contains(name)) else { continue };
        match items.guid_of(key) {
            Some("") => {}
            Some(guid) => {
                moved.insert(name.to_owned(), key.naming(guid));
            }
            None => {
                let Some(told) = told(key, target(known)) else { continue };
                let (_, keys, findings) = gone.entry(told).or_insert_with(|| (key, HashSet::new(), HashSet::new()));
                keys.insert(name);
                if is_finding {
                    findings.insert(name);
                }
            }
        }
    }
    if gone.is_empty() {
        return moved;
    }
    let mut now: HashMap<Told<'_>, Vec<&str>> = HashMap::new();
    for finding in current {
        let name = text(finding, "key");
        if let Some(told) = Key::read(name).and_then(|key| told(key, target(finding))) {
            now.entry(told).or_default().push(name);
        }
    }
    for (told, (key, keys, findings)) in gone {
        // Two items of one name, now or in the report before : nothing says which of them was meant.
        if findings.len() > 1 || !items.is_one(key, told.2) {
            continue;
        }
        if let Some([one]) = now.get(&told).map(Vec::as_slice) {
            moved.extend(keys.into_iter().map(|name| (name.to_owned(), (*one).to_owned())));
        }
    }
    moved
}

/// What somebody accepted, under the keys of now. Of two words about one finding the later one holds.
pub(super) fn under_new_keys(skipped: &Document, moved: &HashMap<String, String>) -> Document {
    let mut out = Document::new();
    for (key, skip) in skipped {
        let mut skip = skip.clone();
        let now = moved.get(key);
        if let (Some(now), Bson::Document(skip)) = (now, &mut skip) {
            skip.insert("key", now.clone());
        }
        let key = now.unwrap_or(key);
        if out.get(key).is_none_or(|known| said_at(known) <= said_at(&skip)) {
            out.insert(key.clone(), skip);
        }
    }
    out
}

fn said_at(skip: &Bson) -> Option<bson::DateTime> {
    as_date(skip.as_document()?.get("at")?)
}

/// The findings of the report before under the keys of now.
pub(super) fn rename_findings(report: &mut Document, moved: &HashMap<String, String>) {
    let Ok(findings) = report.get_array_mut("findings") else { return };
    for finding in findings.iter_mut().filter_map(Bson::as_document_mut) {
        if let Some(key) = moved.get(text(finding, "key")) {
            finding.insert("key", key.clone());
        }
    }
}

/// What somebody accepted of the open findings of a report, by their keys. For a pull, which brings the accepted ones to the report
/// as it is : one side can have the keys of before, and the next scan decides it with the items at hand ([`moved`]).
pub(crate) fn accepted<'a>(findings: &[Document], skipped: &'a Document) -> HashMap<String, &'a Document> {
    let mut out: HashMap<String, &Document> = HashMap::new();
    let mut by_name: HashMap<Told<'_>, Vec<(&str, Key<'_>)>> = HashMap::new();
    for finding in findings.iter().filter(|finding| !is_fixed(finding)) {
        let name = text(finding, "key");
        if let Ok(skip) = skipped.get_document(name) {
            out.insert(name.to_owned(), skip);
        }
        if let Some(key) = Key::read(name)
            && let Some(told) = told(key, target(finding))
        {
            by_name.entry(told).or_default().push((name, key));
        }
    }
    for (name, skip) in skipped {
        let (Some(key), Some(skip)) = (Key::read(name), skip.as_document()) else { continue };
        let Some(told) = told(key, target(skip)) else { continue };
        let Some([(finding, now)]) = by_name.get(&told).map(Vec::as_slice) else { continue };
        if skipped.contains_key(finding) || !(key.is_by_row() || now.is_by_row()) {
            continue;
        }
        let at = |skip: &Document| skip.get("at").and_then(as_date);
        if out.get(*finding).is_none_or(|known| at(known) <= at(skip)) {
            out.insert((*finding).to_owned(), skip);
        }
    }
    out
}

#[cfg(test)]
#[path = "known_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "known_live_tests.rs"]
mod live_tests;
