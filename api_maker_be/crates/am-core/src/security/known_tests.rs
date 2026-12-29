//! What somebody accepted, and since when a finding is there, over a pull from git : the rows are others then, the items the same.

use bson::doc;

use super::*;

const GUID: &str = "01M5RRJ7P2SVB20TX2QA4HE78R";
const OTHER_GUID: &str = "01M5S00000000000000000000B";
/// The id of a row, by its number.
fn row(number: u8) -> String {
    format!("6b336a0b9ca74cbc342b72{number:02x}")
}

/// A utility class as a scan reads it.
fn class(id: &str, guid: &str, name: &str) -> Document {
    doc! {
        "kind": "UTILITY_CLASS", "role": "INTERNAL", "collection": "am_utility_classes", "docId": id, "guid": guid, "name": name,
        "codeLanguage": "typescript", "code": "x", "place": { "field": "utilityClassCode", "versioned": false },
    }
}

/// A hook of a version of a custom API.
fn hook(id: &str, guid: &str, hook: &str, name: &str) -> Document {
    doc! {
        "kind": "CUSTOM_API_HOOK", "role": "POST_HOOK", "collection": "am_custom_apis", "docId": id, "guid": guid, "name": name,
        "codeLanguage": "typescript", "code": "x", "place": { "field": "hookCode", "list": "postHooks", "itemId": hook },
    }
}

fn items(units: &[Document], api_users: &[Document]) -> Items {
    Items::of(&Snapshot::of(&doc! { "codeUnits": units.to_vec(), "apiUsers": api_users.to_vec() }))
}

fn finding(key: &str, name: &str) -> Document {
    doc! { "key": key, "status": "OPEN", "target": { "codeKind": "UTILITY_CLASS", "codeName": name } }
}

fn report(findings: &[Document]) -> Document {
    doc! { "findings": findings.to_vec() }
}

/// A skip as `actions.yaml` keeps it : the name of the code, and nothing of where it is.
fn skip(key: &str, name: &str, day: &str) -> Document {
    doc! {
        "key": key, "type": "CODE_SSRF", "reason": format!("accepted on the {day}"), "at": format!("2026-12-{day}T10:00:00.000Z"), "by": "Diya",
        "target": { "codeKind": "UTILITY_CLASS", "codeName": name, "line": 5 },
    }
}

fn skips(of: &[(&str, &str, &str)]) -> Document {
    of.iter().map(|(key, name, day)| ((*key).to_owned(), Bson::Document(skip(key, name, day)))).collect()
}

fn ssrf(item: &str, line: &str) -> String {
    format!("CODE_SSRF|am_utility_classes|{item}|{line}")
}

/// `moved`, as pairs in order.
fn pairs(items: &Items, previous: &Document, skipped: &Document, current: &[Document]) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = moved(items, Some(previous), skipped, current).into_iter().collect();
    pairs.sort();
    pairs
}

#[test]
fn a_key_says_which_word_names_its_item() {
    let read = |key: &'static str| Key::read(key).map(|key| (key.kept_in(), key.item, key.part(), key.behind));
    assert_eq!(
        read("CODE_SSRF|am_custom_apis|6b336a0b9ca74cbc342b72fe|26a98e875d6e"),
        Some(("am_custom_apis", "6b336a0b9ca74cbc342b72fe", "", "|26a98e875d6e"))
    );
    assert_eq!(
        read("CODE_SSRF|am_custom_apis|01M5|h1|26a98e875d6e-called-2"),
        Some(("am_custom_apis", "01M5", "h1", "|h1|26a98e875d6e-called-2"))
    );
    assert_eq!(read("API_USER_NO_GROUPS|01M5"), Some(("", "01M5", "", "")));
    // Made of names : they are the same after a pull.
    for key in ["CUSTOM_API_PUBLIC|Get Pixel Image", "ROW_SCOPE_MISSING|m:shop:orders", "CODE_SSRF", "", "CODE_SSRF|a"]
    {
        assert_eq!(read(key), None, "{key}");
    }
}

/// The first scan of a new version, with the rows of before : the id says which item it is, whatever else is told of it.
#[test]
fn a_row_which_is_there_says_which_item_it_is() {
    let items = items(&[class(&row(1), GUID, "Tax"), class(&row(2), OTHER_GUID, "Tax")], &[]);
    let (first, second) = (ssrf(&row(1), "aa"), ssrf(&row(2), "aa"));
    let current = [finding(&ssrf(GUID, "aa"), "Tax"), finding(&ssrf(OTHER_GUID, "aa"), "Tax")];
    let previous = report(&[finding(&first, "Tax"), finding(&second, "Tax")]);
    // Two classes of one name in two folders with the same line : each keeps its own. The line of a third skip is gone for now.
    let gone = ssrf(&row(1), "bb");
    let skipped = skips(&[(&first, "Tax", "01"), (&gone, "another name", "02")]);
    let mut expected = vec![(first, ssrf(GUID, "aa")), (gone, ssrf(GUID, "bb")), (second, ssrf(OTHER_GUID, "aa"))];
    expected.sort();
    assert_eq!(pairs(&items, &previous, &skipped, &current), expected);
    // Nothing moves any more once the keys are the ones of now.
    let previous = report(&current);
    assert_eq!(pairs(&items, &previous, &skips(&[(&ssrf(GUID, "aa"), "Tax", "01")]), &current), []);
}

/// A pull made the rows anew before the new version scanned : the name of the item says which one it is.
#[test]
fn a_row_which_is_gone_is_found_by_its_name() {
    let items = items(&[class(&row(9), GUID, "Tax"), class(&row(8), OTHER_GUID, "Mails")], &[]);
    let old = ssrf(&row(1), "aa");
    let now = ssrf(GUID, "aa");
    let current = [finding(&now, "Tax"), finding(&ssrf(OTHER_GUID, "aa"), "Mails"), finding(&ssrf(GUID, "cc"), "Tax")];
    let none = Document::new();
    let expected = [(old.clone(), now.clone())];
    // The finding of the report before (since when it is there), and the skip.
    assert_eq!(pairs(&items, &report(&[finding(&old, "Tax")]), &none, &current), expected);
    assert_eq!(pairs(&items, &report(&[]), &skips(&[(&old, "Tax", "01")]), &current), expected);
    // More pulls since : the skip has the id of one time, the finding the one of another, and both mean this one.
    let later = ssrf(&row(2), "aa");
    let expected = [(old.clone(), now.clone()), (later.clone(), now)];
    let previous = report(&[finding(&later, "Tax")]);
    assert_eq!(pairs(&items, &previous, &skips(&[(&old, "Tax", "01")]), &current), expected);
    // Another line, another name, nothing which says a name, one which was fixed.
    for (key, name) in [(ssrf(&row(1), "dd"), "Tax"), (old.clone(), "Taxes"), (old.clone(), "")] {
        assert_eq!(
            pairs(&items, &report(&[finding(&key, name)]), &skips(&[(&key, name, "01")]), &current),
            [],
            "{key} {name}"
        );
    }
    let mut fixed = finding(&old, "Tax");
    fixed.insert("status", "FIXED");
    assert_eq!(pairs(&items, &report(&[fixed]), &none, &current), []);
    // Something else which was found in the same line.
    let sql = old.replace("CODE_SSRF", "CODE_SQL_INJECTION");
    assert_eq!(pairs(&items, &report(&[finding(&sql, "Tax")]), &skips(&[(&sql, "Tax", "01")]), &current), []);
    // An item without a name is told by nothing.
    let nameless = self::items(&[class(&row(9), GUID, "")], &[]);
    let previous = report(&[finding(&old, "")]);
    assert_eq!(pairs(&nameless, &previous, &skips(&[(&old, "", "01")]), &[finding(&ssrf(GUID, "aa"), "")]), []);
}

/// What was accepted never goes to another code : where two could be meant, the finding stays open.
#[test]
fn nothing_moves_when_two_could_be_meant() {
    let old = ssrf(&row(1), "aa");
    let of = |line: &str| [finding(&ssrf(GUID, line), "Tax"), finding(&ssrf(OTHER_GUID, line), "Tax")];
    let accepted = skips(&[(&old, "Tax", "01")]);
    // Two classes of one name, both with the line, and one of them alone.
    let two = items(&[class(&row(8), GUID, "Tax"), class(&row(9), OTHER_GUID, "Tax")], &[]);
    assert_eq!(pairs(&two, &report(&[finding(&old, "Tax")]), &accepted, &of("aa")), []);
    assert_eq!(pairs(&two, &report(&[finding(&old, "Tax")]), &accepted, &of("aa")[..1]), []);
    let first = items(&[class(&row(8), GUID, "Tax")], &[]);
    assert_eq!(pairs(&first, &report(&[finding(&old, "Tax")]), &accepted, &of("aa")), []);
    // The report before had two of them, one is left : it may be the other one.
    let one = items(&[class(&row(9), OTHER_GUID, "Tax")], &[]);
    let previous = report(&[finding(&old, "Tax"), finding(&ssrf(&row(2), "aa"), "Tax")]);
    assert_eq!(pairs(&one, &previous, &accepted, &of("aa")[1..]), []);
    // A key with a guid means that item and no other : one which is not there any more, with another one of its name.
    let of_a_guid = ssrf(GUID, "aa");
    let previous = report(&[finding(&of_a_guid, "Tax")]);
    assert_eq!(pairs(&one, &previous, &skips(&[(&of_a_guid, "Tax", "01")]), &of("aa")[1..]), []);
}

/// The hooks of the versions of a custom API have one name and often the same code : the id of the hook, which git keeps, tells them
/// apart.
#[test]
fn a_hook_is_told_by_its_id_as_well() {
    let name = "Orders › audit";
    let items = items(&[hook(&row(9), GUID, "h1", name), hook(&row(9), GUID, "h2", name)], &[]);
    let key = |item: &str, hook: &str| format!("CODE_SENSITIVE_LOGGED|am_custom_apis|{item}|{hook}|aa");
    let current = [finding(&key(GUID, "h1"), name), finding(&key(GUID, "h2"), name)];
    let (first, second) = (key(&row(1), "h1"), key(&row(1), "h2"));
    let expected = [(first.clone(), key(GUID, "h1")), (second.clone(), key(GUID, "h2"))];
    let previous = report(&[finding(&first, name), finding(&second, name)]);
    assert_eq!(pairs(&items, &previous, &skips(&[(&first, name, "01")]), &current), expected);
}

/// An item without a guid keeps the id of its row in the key, and goes by its name after each pull.
#[test]
fn an_item_without_a_guid_goes_by_its_name() {
    let (before, after) = (ssrf(&row(1), "aa"), ssrf(&row(2), "aa"));
    let previous = report(&[finding(&before, "Tax")]);
    let accepted = skips(&[(&before, "Tax", "01")]);
    let there = items(&[class(&row(1), "", "Tax")], &[]);
    assert_eq!(pairs(&there, &previous, &accepted, &[finding(&before, "Tax")]), []);
    // The line is not there at the moment : what was accepted waits for it under its key.
    assert_eq!(pairs(&there, &previous, &accepted, &[]), []);
    let anew = items(&[class(&row(2), "", "Tax")], &[]);
    assert_eq!(pairs(&anew, &previous, &accepted, &[finding(&after, "Tax")]), [(before, after)]);
}

/// Somebody can write any guid into a YAML : one which looks like the id of a row is the word for its item all the same.
#[test]
fn a_guid_can_look_like_the_id_of_a_row() {
    let items = items(&[class(&row(9), &row(5), "Tax")], &[]);
    let (now, old) = (ssrf(&row(5), "aa"), ssrf(&row(1), "aa"));
    let current = [finding(&now, "Tax")];
    let accepted = skips(&[(&now, "Tax", "01")]);
    assert_eq!(pairs(&items, &report(&current), &accepted, &current), []);
    // A second word for it in the report before is one of before, and one alone.
    assert_eq!(
        pairs(&items, &report(&[finding(&now, "Tax"), finding(&old, "Tax")]), &accepted, &current),
        [(old, now)]
    );
}

#[test]
fn an_api_user_is_found_as_well() {
    let user = |id: &str, guid: &str, name: &str| doc! { "_id": id, "guid": guid, "username": name, "active": true };
    let of = |item: &str, name: &str| doc! { "key": format!("API_USER_NO_GROUPS|{item}"), "status": "OPEN", "target": { "apiUserName": name } };
    let key = |item: &str| format!("API_USER_NO_GROUPS|{item}");
    let current = [of(GUID, "reports"), of(OTHER_GUID, "mobile")];
    let previous = report(&[of(&row(1), "reports")]);
    let expected = [(key(&row(1)), key(GUID))];
    for id in [row(1), row(7)] {
        let items = items(&[], &[user(&id, GUID, "reports"), user(&row(2), OTHER_GUID, "mobile")]);
        assert_eq!(pairs(&items, &previous, &Document::new(), &current), expected, "{id}");
    }
}

#[test]
fn of_two_words_about_one_finding_the_later_one_holds() {
    let (first, second, now) = (ssrf(&row(1), "aa"), ssrf(&row(2), "aa"), ssrf(GUID, "aa"));
    let moved = HashMap::from([(first.clone(), now.clone()), (second.clone(), now.clone())]);
    let reason = |skipped: &Document| {
        let out = under_new_keys(skipped, &moved);
        let of_now = out.get_document(&now).expect("moved");
        assert_eq!(of_now.get_str("key").ok(), Some(now.as_str()));
        (out.len(), of_now.get_str("reason").expect("a reason").to_owned())
    };
    for order in [[&first, &second], [&second, &first]] {
        let day = |key: &String| if *key == second { "09" } else { "04" };
        let both = skips(&order.map(|key| (key.as_str(), "Tax", day(key))));
        assert_eq!(reason(&both), (1, "accepted on the 09".to_owned()));
    }
    // One which is there under the key of now already, and one about something else.
    let other = "CUSTOM_API_PUBLIC|Get Pixel Image";
    assert_eq!(
        reason(&skips(&[(&now, "Tax", "05"), (&first, "Tax", "04"), (other, "", "01")])),
        (2, "accepted on the 05".to_owned())
    );
    // The notes of the findings a fix closed go the same way.
    let notes = under_new_keys(&doc! { &first: "Fixed by \"Add\" : done", other: "Fixed" }, &moved);
    assert_eq!(notes, doc! { &now: "Fixed by \"Add\" : done", other: "Fixed" });
    let mut before = report(&[finding(&first, "Tax"), finding(other, "")]);
    rename_findings(&mut before, &moved);
    assert_eq!(before, report(&[finding(&now, "Tax"), finding(other, "")]));
}

/// A pull brings `actions.yaml` to a report it does not make anew : the one can be older than the other.
#[test]
fn a_pull_finds_what_was_accepted_in_a_report_of_another_version() {
    let (old, now) = (ssrf(&row(1), "aa"), ssrf(GUID, "aa"));
    let reasons = |findings: &[Document], skipped: &Document| {
        let mut found: Vec<(String, String)> = accepted(findings, skipped)
            .into_iter()
            .map(|(key, skip)| (key, skip.get_str("at").expect("a day")[8..10].to_owned()))
            .collect();
        found.sort();
        found
    };
    let expect = |key: &str, day: &str| vec![(key.to_owned(), day.to_owned())];
    // The same keys on both sides, an older file, an older report.
    for (of_report, of_file) in [(&now, &now), (&old, &old), (&now, &old), (&old, &now)] {
        let findings = [finding(of_report, "Tax"), finding(&ssrf(OTHER_GUID, "aa"), "Mails")];
        assert_eq!(
            reasons(&findings, &skips(&[(of_file, "Tax", "01")])),
            expect(of_report, "01"),
            "{of_report} {of_file}"
        );
    }
    // The key of the finding itself comes first, then the later word.
    let findings = [finding(&now, "Tax")];
    assert_eq!(reasons(&findings, &skips(&[(&now, "Tax", "01"), (&old, "Tax", "09")])), expect(&now, "01"));
    let (second, third) = (ssrf(&row(2), "aa"), ssrf(&row(3), "aa"));
    let several = skips(&[(&old, "Tax", "03"), (&second, "Tax", "05"), (&third, "Tax", "04")]);
    assert_eq!(reasons(&findings, &several), expect(&now, "05"));
    // Two findings of one name, a skip of another item, one which is fixed.
    let two = [finding(&now, "Tax"), finding(&ssrf(OTHER_GUID, "aa"), "Tax")];
    assert_eq!(reasons(&two, &skips(&[(&old, "Tax", "01")])), []);
    assert_eq!(reasons(&findings, &skips(&[(&ssrf(OTHER_GUID, "aa"), "Tax", "01")])), []);
    let mut fixed = finding(&now, "Tax");
    fixed.insert("status", "FIXED");
    assert_eq!(reasons(&[fixed], &skips(&[(&now, "Tax", "01")])), []);
}
