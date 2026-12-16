//! Which column of a collection says who owns each row (`SecurityOwnerColumn`).
//!
//! Nothing in a database declares that, so this is a guess, scored so the page can show the best one first and let
//! the user pick another : a relation to a users table of an auth provider is the surest sign, then a column named
//! after that table (`customers` → `customer_id`), then the usual suspects (`user_id`, `owner`, `created_by` ...).

use std::collections::HashMap;

use crate::sorting::locale_compare;
use bson::{Document, doc};

/// What is known about a collection when its owner column is looked for (`IOwnerColumnContext`).
#[derive(Debug, Clone, Default)]
pub struct Context {
    /// The columns of the collection.
    pub columns: Vec<String>,
    /// Columns which point at another collection : (column, that collection).
    pub relations: Vec<(String, String)>,
    /// The users tables of the auth providers of the account.
    pub users_collections: Vec<String>,
    /// The columns of those users tables, by users table.
    pub users_columns: HashMap<String, Vec<String>>,
}

impl Context {
    /// A context as the Node.js backend passes it.
    #[must_use]
    pub fn of(given: &Document) -> Self {
        let texts = |value: Option<&bson::Bson>| -> Vec<String> {
            value
                .and_then(bson::Bson::as_array)
                .map(|items| items.iter().map(am_value::js::value::to_text).collect())
                .unwrap_or_default()
        };
        Self {
            columns: texts(given.get("columns")),
            relations: given
                .get_array("relations")
                .map(|items| {
                    items
                        .iter()
                        .filter_map(bson::Bson::as_document)
                        .map(|relation| {
                            let text =
                                |name: &str| relation.get(name).map(am_value::js::value::to_text).unwrap_or_default();
                            (text("column"), text("targetCollection"))
                        })
                        .collect()
                })
                .unwrap_or_default(),
            users_collections: texts(given.get("usersCollections")),
            users_columns: given
                .get_document("usersColumns")
                .map(|map| map.iter().map(|(table, columns)| (table.clone(), texts(Some(columns)))).collect())
                .unwrap_or_default(),
        }
    }
}

/// A column which may say who owns the rows (`ISecurityOwnerColumnChoice`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// The column.
    pub name: String,
    /// 0 to 100 : how sure the guess is.
    pub score: i64,
    /// Why.
    pub reason: String,
}

impl Choice {
    /// As the report has it.
    #[must_use]
    pub fn to_document(&self) -> Document {
        doc! { "name": &self.name, "score": self.score, "reason": &self.reason }
    }
}

/// The columns which may say who owns the rows, the best first (`suggest`).
#[must_use]
pub fn suggest(context: &Context) -> Vec<Choice> {
    let mut choices: Vec<Choice> = Vec::new();
    let mut add = |name: &str, score: i64, reason: String| match choices.iter_mut().find(|choice| choice.name == name) {
        Some(existing) if existing.score < score => {
            existing.score = score;
            existing.reason = reason;
        }
        Some(_) => {}
        None => choices.push(Choice { name: name.to_owned(), score, reason }),
    };

    let users_collections: Vec<String> = context.users_collections.iter().map(|table| base_name(table)).collect();
    for (column, target) in &context.relations {
        if users_collections.contains(&base_name(target)) {
            add(column, 100, format!("References the users table \"{target}\" of an auth provider."));
        } else {
            add(column, 30, format!("References \"{target}\"."));
        }
    }

    for column in &context.columns {
        let normalized = normalize(column);
        for users_collection in &users_collections {
            for singular in singulars(users_collection) {
                if normalized == format!("{singular}_id")
                    || normalized == format!("{singular}id")
                    || normalized == singular
                {
                    add(column, 90, format!("Named after the users table \"{users_collection}\" of an auth provider."));
                }
            }
            let same_name_in_users = context
                .users_columns
                .get(users_collection)
                .is_some_and(|columns| columns.iter().any(|other| normalize(other) == normalized));
            if same_name_in_users && normalized != "id" && normalized != "_id" && !is_audit_column(&normalized) {
                add(column, 70, format!("Also a column of the users table \"{users_collection}\"."));
            }
        }
        if let Some(index) = super::OWNER_COLUMN_HINTS.iter().position(|hint| *hint == normalized) {
            add(
                column,
                80 - i64::try_from(index.min(30)).unwrap_or(30),
                "A common name for the owner of a row.".to_owned(),
            );
        } else if normalized.ends_with("_id") && normalized != "_id" && normalized != "id" && !is_thing_id(&normalized)
        {
            add(column, 20, "Ends with \"_id\", so it may point at a person.".to_owned());
        }
    }

    choices.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| locale_compare(&a.name, &b.name)));
    choices
}

/// The best guess, when it is good enough to act on (`best`).
#[must_use]
pub fn best(context: &Context) -> Option<Choice> {
    suggest(context).into_iter().next().filter(|choice| choice.score >= 50)
}

/// Whether a collection looks like it holds rows which belong to persons (`looksUserOwned`).
#[must_use]
pub fn looks_user_owned(context: &Context) -> bool {
    best(context).is_some()
}

/// `^(product|item|order|...)_id$` : ids of things, not of persons.
fn is_thing_id(normalized: &str) -> bool {
    const THINGS: [&str; 13] = [
        "product", "item", "order", "category", "status", "type", "country", "state", "city", "parent", "shipping",
        "payment", "invoice",
    ];
    normalized.strip_suffix("_id").is_some_and(|thing| THINGS.contains(&thing))
}

/// `isAuditColumn`
#[must_use]
pub fn is_audit_column(normalized: &str) -> bool {
    [
        "created_at",
        "updated_at",
        "createdat",
        "updatedat",
        "active",
        "name",
        "status",
        "type",
        "email",
        "password",
        "last_update",
    ]
    .contains(&normalized)
}

/// `customerId` → `customer_id` (`normalize`) : `/([a-z0-9])([A-Z])/g` then lower case.
#[must_use]
pub fn normalize(column: &str) -> String {
    let letters: Vec<char> = column.chars().collect();
    let mut out = String::with_capacity(column.len() + 4);
    let mut at = 0;
    while at < letters.len() {
        let letter = letters[at];
        if (letter.is_ascii_lowercase() || letter.is_ascii_digit())
            && letters.get(at + 1).is_some_and(char::is_ascii_uppercase)
        {
            out.push(letter);
            out.push('_');
            out.push(letters[at + 1]);
            at += 2;
        } else {
            out.push(letter);
            at += 1;
        }
    }
    out.to_lowercase()
}

/// `shop.customers` → `customers` (`baseName`).
#[must_use]
pub fn base_name(collection: &str) -> String {
    collection.rsplit('.').next().unwrap_or_default().to_lowercase()
}

/// `customers` → `customer`, `people` → `person`, `erp_users` → `erp_user`, `user` (`singulars`).
#[must_use]
pub fn singulars(collection: &str) -> Vec<String> {
    let singular = |word: &str| -> String {
        if word == "people" {
            return "person".to_owned();
        }
        if let Some(stem) = word.strip_suffix("ies") {
            return format!("{stem}y");
        }
        if ["ses", "xes", "zes", "ches", "shes"].iter().any(|ending| word.ends_with(ending)) {
            return word[..word.len() - 2].to_owned();
        }
        if word.ends_with('s') && !word.ends_with("ss") {
            return word[..word.len() - 1].to_owned();
        }
        word.to_owned()
    };
    let mut out: Vec<String> = Vec::new();
    let mut push = |word: String| {
        if !word.is_empty() && !out.contains(&word) {
            out.push(word);
        }
    };
    push(singular(collection));
    push(collection.to_owned());
    let parts: Vec<&str> = collection.split('_').collect();
    if parts.len() > 1 {
        push(singular(parts[parts.len() - 1]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relations_names_and_hints() {
        let context = Context {
            columns: vec![
                "customerId".to_owned(),
                "product_id".to_owned(),
                "created_by".to_owned(),
                "note_id".to_owned(),
            ],
            relations: vec![("customerId".to_owned(), "shop.Customers".to_owned())],
            users_collections: vec!["customers".to_owned()],
            users_columns: HashMap::new(),
        };
        let choices = suggest(&context);
        assert_eq!(
            choices[0],
            Choice {
                name: "customerId".to_owned(),
                score: 100,
                reason: "References the users table \"shop.Customers\" of an auth provider.".to_owned()
            }
        );
        assert_eq!(choices[1].name, "created_by");
        assert_eq!(choices[1].score, 75);
        assert_eq!(choices[2].name, "note_id");
        assert_eq!(choices.len(), 3, "product_id is the id of a thing");
        assert!(looks_user_owned(&context));
        assert_eq!(normalize("aBC"), "a_bc");
        assert_eq!(singulars("erp_users"), vec!["erp_user".to_owned(), "erp_users".to_owned(), "user".to_owned()]);
        assert_eq!(singulars("boxes"), vec!["box".to_owned(), "boxes".to_owned()]);
    }
}
