//! Settings somebody wrote into the YAML of an item although the code next to it says them (`orders.config.ts`).
//!
//! The YAML of an item holds what its row has, so a setting which its code gives is there to read too : a longer timeout
//! typed into the YAML looks right, and is never used, as a save takes what the code says. The local client is told so,
//! with the name of the file which counts.

use bson::{Bson, Document};

use am_value::js::value::is_truthy;

use super::kinds;
use crate::sites::hooks::given_by_code;
use crate::sites::models::Model;

/// The file which gives the settings of an item, by the name of its files : `None` for an item whose YAML says it all.
fn file_of_settings(model: Model, stem: &str) -> Option<String> {
    match model {
        Model::CustomApis | Model::InstanceApiSettings | Model::SystemApiSettings => {
            Some(format!("{stem}{}", kinds::CONFIG_TS))
        }
        Model::TokenGenerators => Some(format!("{stem}{}", kinds::SETTINGS_EXTENSION)),
        _ => None,
    }
}

/// What the YAML of an item says of the settings its code gives, before the save takes them from the code.
pub(super) fn said_in_yaml(model: Model, item: &Document) -> Document {
    let said = given_by_code(model).into_iter().filter_map(|key| Some((key, item.get(key)?)));
    said.filter(|(_, value)| !is_nothing(value)).map(|(key, value)| (key.to_owned(), value.clone())).collect()
}

/// What the local client is told of the settings its person changed in the YAML and which nothing reads. `before` : the row
/// as it was (a value which is still the one of before was not typed in : the code changed). `after` : as it was saved.
pub(super) fn warning(
    model: Model,
    stem: &str,
    said: &Document,
    before: Option<&Document>,
    after: &Document,
) -> Option<String> {
    let file = file_of_settings(model, stem)?;
    let is_of = |row: &Document, key: &str, value: &Bson| row.get(key).is_some_and(|kept| is_same(kept, value));
    let unused: Vec<&str> = said
        .iter()
        .filter(|(key, value)| !is_of(after, key, value) && !before.is_some_and(|row| is_of(row, key, value)))
        .map(|(key, _)| key.as_str())
        .collect();
    if unused.is_empty() {
        return None;
    }
    let (are, them) = if unused.len() == 1 { ("is", "it") } else { ("are", "them") };
    Some(format!(
        "{} in {stem}{} {are} not used : {file} gives {them}. Write {them} there.",
        unused.iter().map(|key| format!("`{key}`")).collect::<Vec<_>>().join(", "),
        kinds::YAML,
    ))
}

/// Whether two values say the same setting : a number is one however it is kept, and an empty list or object is none.
fn is_same(one: &Bson, other: &Bson) -> bool {
    (is_nothing(one) && is_nothing(other)) || am_value::json::to_string(one) == am_value::json::to_string(other)
}

/// A value which sets nothing.
fn is_nothing(value: &Bson) -> bool {
    match value {
        Bson::Array(items) => items.is_empty(),
        Bson::Document(fields) => fields.values().all(is_nothing),
        other => !is_truthy(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bson::doc;

    #[test]
    fn a_setting_typed_into_the_yaml_is_told_with_the_file_which_counts() {
        let yaml = doc! { "name": "orders", "customApiTimeoutInSeconds": 120, "apiAccessType": Bson::Null, "active": true, "guid": "g" };
        let said = said_in_yaml(Model::CustomApis, &yaml);
        assert_eq!(said, doc! { "name": "orders", "customApiTimeoutInSeconds": 120 }, "only what the code gives");
        let row = |timeout: Bson| doc! { "name": "orders", "customApiTimeoutInSeconds": timeout };
        let told =
            |before: Option<&Document>, after: &Document| warning(Model::CustomApis, "orders", &said, before, after);
        assert_eq!(
            told(Some(&row(Bson::Int32(30))), &row(Bson::Int32(30))).as_deref(),
            Some("`customApiTimeoutInSeconds` in orders.yaml is not used : orders.config.ts gives it. Write it there.")
        );
        // The code gives none : the row has none.
        assert!(told(None, &row(Bson::Null)).is_some());
        // The code says the same, and a number is one however it is kept.
        assert_eq!(told(None, &row(Bson::Double(120.0))), None);
        // The code was changed, the YAML is the one the server wrote before.
        assert_eq!(told(Some(&row(Bson::Int64(120))), &row(Bson::Int32(30))), None);
    }

    #[test]
    fn each_kind_of_item_names_its_own_file() {
        let row = doc! { "name": "Shop", "clientId": "a", "expiresInSeconds": 60 };
        let yaml = doc! { "name": "Shop 2", "clientId": "b", "expiresInSeconds": 60, "description": "x" };
        let said = said_in_yaml(Model::TokenGenerators, &yaml);
        assert_eq!(
            warning(Model::TokenGenerators, "Shop", &said, Some(&row), &row).as_deref(),
            Some("`name`, `clientId` in Shop.yaml are not used : Shop.ts gives them. Write them there.")
        );
        let settings = doc! { "rowOwner": { "column": Bson::Null }, "acceptOnlyEncryptedData": true };
        let said = said_in_yaml(Model::InstanceApiSettings, &settings);
        assert_eq!(said, doc! { "acceptOnlyEncryptedData": true }, "an owner which names nothing is none");
        let told = warning(Model::InstanceApiSettings, "orders", &said, None, &doc! {}).expect("told");
        assert!(told.contains("orders.config.ts"), "{told}");
        // The YAML of a group is the group : nothing in it is unused.
        assert!(said_in_yaml(Model::Groups, &doc! { "name": "a" }).is_empty());
        assert_eq!(warning(Model::Groups, "a", &doc! { "name": "a" }, None, &doc! {}), None);
    }
}
