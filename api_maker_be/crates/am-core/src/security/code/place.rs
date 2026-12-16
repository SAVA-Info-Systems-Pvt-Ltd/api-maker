//! Where a piece of code is kept in a document of the account (the `codePlace` of the code units of the report) : a
//! field of the document, of an item of one of its lists (a hook, a listener of an event), or of a hook of a version
//! of a custom API. For a holder with versions, the code of the version in use is the one the save makes the field
//! again, so a change is written there too. The fixes of the report read the code there and write it back there.

use am_value::js::value::{is_truthy, to_text};
use bson::{Bson, Document};

/// Where the code is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Place {
    /// The field which holds the code (`functionCode`, `hookCode`, `apiCodeStr`…).
    pub field: String,
    /// The list of the document the item which holds the code is in (`preHooks`, `postHooks`, `eventListeners`).
    pub list: Option<String>,
    /// The id of that item.
    pub item_id: Option<String>,
    /// The version of a custom API the list is of (its `version`).
    pub version_name: Option<String>,
}

impl Place {
    /// The place a code unit names (`codePlace`), `None` when it names no field, or a list without an item.
    #[must_use]
    pub fn of(place: &Document) -> Option<Self> {
        let text = |name: &str| {
            place.get(name).filter(|value| is_truthy(value)).map(to_text).filter(|text| !text.trim().is_empty())
        };
        let found = Self {
            field: text("field")?,
            list: text("list"),
            item_id: text("itemId"),
            // `0` names a version as well as `-1`.
            version_name: place
                .get("versionName")
                .filter(|name| !matches!(name, Bson::Null | Bson::Undefined))
                .map(to_text),
        };
        (found.list.is_none() || found.item_id.is_some()).then_some(found)
    }

    /// The code of a hook of a document of hooks.
    #[must_use]
    pub fn hook(list: &str, id: &str) -> Self {
        Self {
            field: "hookCode".to_owned(),
            list: Some(list.to_owned()),
            item_id: Some(id.to_owned()),
            version_name: None,
        }
    }

    /// A field of the document itself.
    #[must_use]
    pub fn field(field: &str) -> Self {
        Self { field: field.to_owned(), ..Self::default() }
    }
}

/// Whether an item has an id : its `_id`, as a text or an id of MongoDB.
fn has_id(item: &Document, id: &str) -> bool {
    item.get("_id").is_some_and(|own| to_text(own) == id)
}

/// Whether a version is the one a place names (`version`).
fn is_version(version: &Document, name: &str) -> bool {
    version.get("version").is_some_and(|own| to_text(own) == name)
}

/// The document which holds the code : the document itself, an item of one of its lists, or a hook of a version.
fn holder<'a>(document: &'a Document, place: &Place) -> Option<&'a Document> {
    let Some(list) = &place.list else { return Some(document) };
    let owner = match &place.version_name {
        Some(name) => document
            .get_array("versions")
            .ok()?
            .iter()
            .filter_map(Bson::as_document)
            .find(|version| is_version(version, name))?,
        None => document,
    };
    let id = place.item_id.as_deref()?;
    owner.get_array(list).ok()?.iter().filter_map(Bson::as_document).find(|item| has_id(item, id))
}

/// [`holder`], to change it.
fn holder_mut<'a>(document: &'a mut Document, place: &Place) -> Option<&'a mut Document> {
    let Some(list) = &place.list else { return Some(document) };
    let owner = match &place.version_name {
        Some(name) => document
            .get_array_mut("versions")
            .ok()?
            .iter_mut()
            .filter_map(Bson::as_document_mut)
            .find(|version| is_version(version, name))?,
        None => document,
    };
    let id = place.item_id.as_deref()?;
    owner.get_array_mut(list).ok()?.iter_mut().filter_map(Bson::as_document_mut).find(|item| has_id(item, id))
}

/// Whether a holder of code has versions : the code of the one in use is the code which runs.
fn has_versions(holder: &Document) -> bool {
    holder.get_array("versions").is_ok_and(|versions| !versions.is_empty())
}

/// The code at a place, as the report read it : the text of its field (empty when there is none). `None` when the
/// place is no more : the item or the version was deleted.
#[must_use]
pub fn code_at(document: &Document, place: &Place) -> Option<String> {
    let holder = holder(document, place)?;
    Some(holder.get(&place.field).filter(|code| is_truthy(code)).map(to_text).unwrap_or_default())
}

/// The code of the version in use of the holder of a place, when it has versions.
#[must_use]
pub fn version_code_at(document: &Document, place: &Place) -> Option<String> {
    let holder = holder(document, place)?;
    if !has_versions(holder) {
        return None;
    }
    let versions = holder.get_array("versions").ok()?;
    let in_use =
        versions.iter().filter_map(Bson::as_document).find(|version| version.get("isActive").is_some_and(is_truthy))?;
    Some(in_use.get("apiCodeStr").filter(|code| is_truthy(code)).map(to_text).unwrap_or_default())
}

/// The language the code at a place is written in : the one of what holds it, else the one of the document, else
/// TypeScript (as the scan reads it).
#[must_use]
pub fn language_at(document: &Document, place: &Place) -> String {
    let named = |holder: &Document| {
        holder.get_str("codeLanguage").ok().map(str::trim).filter(|language| !language.is_empty()).map(str::to_owned)
    };
    holder(document, place).and_then(named).or_else(|| named(document)).unwrap_or_else(|| "typescript".to_owned())
}

/// Writes code at a place : into its field and, for a holder with versions, into the version in use, which the save
/// makes the field again. Whether the place was found.
pub fn set_code_at(document: &mut Document, place: &Place, code: &str) -> bool {
    let Some(holder) = holder_mut(document, place) else { return false };
    holder.insert(place.field.clone(), code);
    if !has_versions(holder) {
        return true;
    }
    let in_use = holder.get_array_mut("versions").ok().and_then(|versions| {
        versions
            .iter_mut()
            .filter_map(Bson::as_document_mut)
            .find(|version| version.get("isActive").is_some_and(is_truthy))
    });
    match in_use {
        Some(version) => {
            version.insert("apiCodeStr", code);
            true
        }
        None => false,
    }
}

/// Sets another field of what holds the code at a place (its `codeLanguage`). Whether the place was found.
pub fn set_field_at(document: &mut Document, place: &Place, field: &str, value: impl Into<Bson>) -> bool {
    holder_mut(document, place).map(|holder| holder.insert(field, value.into())).is_some()
}

/// Code with the part between two places of it replaced : `None` when they are no places of the code (past its end,
/// in the middle of a letter, or the wrong way round).
#[must_use]
pub fn replaced(code: &str, start: usize, end: usize, replacement: &str) -> Option<String> {
    if start > end || end > code.len() || !code.is_char_boundary(start) || !code.is_char_boundary(end) {
        return None;
    }
    Some(format!("{}{replacement}{}", &code[..start], &code[end..]))
}

/// Whether code is still the code a fix was made for : the same code (its hash), or code changed elsewhere which
/// still has, at the place of the fix, the text the fix replaces.
#[must_use]
pub fn still_fits(code: &str, hash: &str, start: usize, end: usize, original: &str) -> bool {
    if !hash.is_empty() && am_crypto::hash::sha1_hex(code.as_bytes()) == hash {
        return true;
    }
    !original.is_empty() && code.get(start..end) == Some(original)
}

/// The first line (from 1) where two texts differ, `None` for the same text.
#[must_use]
pub fn first_changed_line(before: &str, after: &str) -> Option<usize> {
    if before == after {
        return None;
    }
    let mut old = before.lines();
    let mut new = after.lines();
    let mut line = 1;
    loop {
        match (old.next(), new.next()) {
            (Some(a), Some(b)) if a == b => line += 1,
            _ => return Some(line),
        }
    }
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    #[test]
    fn a_place_is_read_as_the_scan_wrote_it() {
        assert_eq!(Place::of(&doc! { "field": "functionCode", "versioned": true }), Some(Place::field("functionCode")));
        assert_eq!(
            Place::of(&doc! { "field": "hookCode", "list": "preHooks", "itemId": "h1", "versionName": "-1" }),
            Some(Place { version_name: Some("-1".to_owned()), ..Place::hook("preHooks", "h1") })
        );
        assert_eq!(
            Place::of(&doc! { "field": "hookCode", "list": "preHooks", "itemId": "h1", "versionName": 0 })
                .and_then(|place| place.version_name),
            Some("0".to_owned())
        );
        assert_eq!(Place::of(&doc! { "list": "preHooks", "itemId": "h1" }), None, "no field");
        assert_eq!(Place::of(&doc! { "field": "hookCode", "list": "preHooks" }), None, "a list without its item");
    }

    #[test]
    fn code_is_read_and_written_where_it_is_kept() {
        let id = bson::oid::ObjectId::new();
        let mut api = doc! {
            "functionCode": "old",
            "codeLanguage": "javascript",
            "versions": [
                { "version": "-1", "isActive": false, "apiCodeStr": "older", "preHooks": [] },
                { "version": "2", "isActive": true, "apiCodeStr": "old", "preHooks": [{ "_id": id, "hookCode": "hook", "codeLanguage": "typescript" }] },
            ],
        };
        // The code of the API : the field, and the version in use with it.
        let place = Place::field("functionCode");
        assert_eq!(code_at(&api, &place).as_deref(), Some("old"));
        assert_eq!(version_code_at(&api, &place).as_deref(), Some("old"));
        assert_eq!(language_at(&api, &place), "javascript");
        assert!(set_code_at(&mut api, &place, "new"));
        assert_eq!(code_at(&api, &place).as_deref(), Some("new"));
        assert_eq!(version_code_at(&api, &place).as_deref(), Some("new"));
        let versions = api.get_array("versions").expect("versions");
        assert_eq!(
            versions[0].as_document().and_then(|version| version.get_str("apiCodeStr").ok()),
            Some("older"),
            "only the version in use"
        );
        // A hook of a version, found by the id of MongoDB as by its text.
        let hook = Place { version_name: Some("2".to_owned()), ..Place::hook("preHooks", &id.to_hex()) };
        assert_eq!(code_at(&api, &hook).as_deref(), Some("hook"));
        assert_eq!(version_code_at(&api, &hook), None, "a hook has no versions");
        assert_eq!(language_at(&api, &hook), "typescript");
        assert!(set_code_at(&mut api, &hook, "hook 2"));
        assert_eq!(code_at(&api, &hook).as_deref(), Some("hook 2"));
        // What is gone is no place.
        let gone = Place { version_name: Some("3".to_owned()), ..hook.clone() };
        assert_eq!(code_at(&api, &gone), None);
        assert!(!set_code_at(&mut api, &gone, "x"));
        assert_eq!(code_at(&api, &Place::hook("preHooks", "nope")), None);
        // A listener of an event, with versions of its own.
        let mut event = doc! { "eventListeners": [{ "_id": "l1", "apiCodeStr": "a", "versions": [{ "version": "-1", "isActive": true, "apiCodeStr": "a" }] }] };
        let listener = Place {
            field: "apiCodeStr".to_owned(),
            list: Some("eventListeners".to_owned()),
            item_id: Some("l1".to_owned()),
            version_name: None,
        };
        assert_eq!(language_at(&event, &listener), "typescript");
        assert!(set_code_at(&mut event, &listener, "b"));
        assert_eq!(version_code_at(&event, &listener).as_deref(), Some("b"));
        // An empty field is empty code.
        assert_eq!(code_at(&doc! {}, &Place::field("schedulerCode")).as_deref(), Some(""));
    }

    #[test]
    fn a_fix_fits_the_code_it_was_made_for() {
        let code = "let a = 1;\nlet b = 2;\n";
        let hash = am_crypto::hash::sha1_hex(code.as_bytes());
        assert!(still_fits(code, &hash, 4, 5, "a"));
        assert!(still_fits(code, "", 4, 5, "a"), "the same text at the place");
        assert!(!still_fits(code, "", 4, 5, "b"));
        assert!(!still_fits(code, "", 4, 5, ""), "nothing to compare");
        assert!(!still_fits(code, "", 40, 50, "a"));
        assert_eq!(replaced(code, 4, 5, "alpha").as_deref(), Some("let alpha = 1;\nlet b = 2;\n"));
        assert_eq!(replaced(code, 5, 4, "x"), None);
        assert_eq!(replaced(code, 0, 99, "x"), None);
        assert_eq!(replaced("é", 1, 2, "x"), None, "inside a letter");
        assert_eq!(first_changed_line(code, "let a = 1;\nlet b = 3;\n"), Some(2));
        assert_eq!(first_changed_line(code, code), None);
        assert_eq!(first_changed_line("a", "a\nb"), Some(2));
    }
}
