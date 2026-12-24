//! Which column of a collection says who owns each row (`SecurityOwnerColumn`).
//!
//! Nothing in a database declares that, so this is a guess, scored so the page can show the best one first and let
//! the user pick another : a relation to a users table of an auth provider is the surest sign, then a column named
//! after that table (`customers` → `customer_id`), then the usual suspects (`user_id`, `owner`, `created_by` ...).
//!
//! A column which says who did something (`statusChangedBy`, `approved_by`) refers to a person as well, and says nothing
//! of whose the row is. Where two columns are about as likely, the report does not choose ([`doubt`]) : it asks.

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
    /// The ones of them which name one person : a unique column, and the column persons sign in with. By users table.
    pub users_keys: HashMap<String, Vec<String>>,
    /// The columns of the collection which always have a value (`required`, `NOT NULL`).
    pub required: Vec<String>,
    /// The columns of the collection an index starts with.
    pub indexed: Vec<String>,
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
            required: texts(given.get("requiredColumns")),
            indexed: texts(given.get("indexedColumns")),
            ..Self::default()
        }
    }

    /// Whether a users table (by its name without its schema) has a column of this name in one of the lists by users
    /// table.
    fn has(lists: &HashMap<String, Vec<String>>, users_collection: &str, normalized: &str) -> bool {
        lists
            .iter()
            .filter(|(table, _)| base_name(table) == users_collection)
            .any(|(_, columns)| columns.iter().any(|column| normalize(column) == normalized))
    }
}

/// The score of a guess which is good enough to act on.
pub const LIKELY: i64 = 50;
/// How far the best guess has to be from the next one to be taken without asking.
const CLEAR: i64 = 15;
/// The score of a relation to a users table, by its name and by what the database says of the column.
const NAMED_RELATION: i64 = 100;
const REQUIRED_RELATION: i64 = 90;
const INDEXED_RELATION: i64 = 85;
const RELATION: i64 = 80;
/// The most a column which says who made the row gets : it is the owner when nothing better is there.
const MADE_BY: i64 = 60;
/// The most a column which says who did something with the row gets.
const DONE_BY: i64 = 40;
/// The most a column gets which only has the name of a column of the users table.
const SAME_NAME: i64 = 30;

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

/// What a column says which holds a value one person has (an e-mail address), and refers to nobody.
const SHARED_VALUE: &str = "Names one person in the users table";

impl Choice {
    /// Whether the column only shares a value with the persons, and does not refer to one.
    #[must_use]
    pub fn is_a_shared_value(&self) -> bool {
        self.reason.starts_with(SHARED_VALUE)
    }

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
    let mut add = |name: &str, score: i64, reason: String| {
        let normalized = normalize(name);
        let (score, reason) = match most_of(&normalized) {
            Some((most, says)) if score > most => (most, format!("{reason} {says}")),
            _ => (score, reason),
        };
        match choices.iter_mut().find(|choice| choice.name == name) {
            Some(existing) if existing.score < score => {
                existing.score = score;
                existing.reason = reason;
            }
            Some(_) => {}
            None => choices.push(Choice { name: name.to_owned(), score, reason }),
        }
    };

    let users_collections: Vec<String> = context.users_collections.iter().map(|table| base_name(table)).collect();
    let is_named_after = |normalized: &str, users_collection: &str| {
        singulars(users_collection).iter().any(|singular| {
            normalized == format!("{singular}_id") || normalized == format!("{singular}id") || normalized == *singular
        })
    };
    let is_required = |column: &str| context.required.iter().any(|known| known == column);
    let is_indexed = |column: &str| context.indexed.iter().any(|known| known == column);
    for (column, target) in &context.relations {
        if users_collections.contains(&base_name(target)) {
            let normalized = normalize(column);
            let score = if hint_of(&normalized).is_some() || is_named_after(&normalized, &base_name(target)) {
                NAMED_RELATION
            } else if is_required(column) {
                REQUIRED_RELATION
            } else if is_indexed(column) {
                INDEXED_RELATION
            } else {
                RELATION
            };
            add(column, score, format!("References the users table \"{target}\" of an auth provider."));
        } else {
            add(column, 30, format!("References \"{target}\"."));
        }
    }

    for column in &context.columns {
        let normalized = normalize(column);
        for users_collection in &users_collections {
            if is_named_after(&normalized, users_collection) {
                add(column, 90, format!("Named after the users table \"{users_collection}\" of an auth provider."));
            }
            if normalized == "id" || normalized == "_id" {
                continue;
            }
            // A column which names one person there (an e-mail address persons sign in with) names that person here ;
            // a name, a company, a phone number which both tables happen to have says nothing.
            if Context::has(&context.users_keys, users_collection, &normalized) {
                add(column, 70, format!("{SHARED_VALUE} \"{users_collection}\" too."));
            } else if Context::has(&context.users_columns, users_collection, &normalized)
                && !is_audit_column(&normalized)
            {
                add(column, SAME_NAME, format!("Also a column of the users table \"{users_collection}\"."));
            }
        }
        if let Some(index) = hint_of(&normalized) {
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

    // Between equals : the column which always has a value, then the one with an index, then the alphabet.
    let of_the_database = |choice: &Choice| (!is_required(&choice.name), !is_indexed(&choice.name));
    choices.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| of_the_database(a).cmp(&of_the_database(b)))
            .then_with(|| locale_compare(&a.name, &b.name))
    });
    choices
}

/// The columns the report can not choose between, the likelier first : the best guess and the ones which are about as
/// likely. Nothing when the best one is clear, or when there is none.
#[must_use]
pub fn doubt(choices: &[Choice]) -> Vec<&Choice> {
    let Some(best) = choices.first().filter(|best| best.score >= LIKELY) else { return Vec::new() };
    let near: Vec<&Choice> =
        choices.iter().take_while(|choice| choice.score >= LIKELY && best.score - choice.score < CLEAR).collect();
    if near.len() > 1 { near } else { Vec::new() }
}

/// The place of a name in the usual ones of an owner.
fn hint_of(normalized: &str) -> Option<usize> {
    super::OWNER_COLUMN_HINTS.iter().position(|hint| *hint == normalized)
}

/// The most a column gets which says who did something, with what it says : who made the row (`created_by`), or who
/// changed it later (`status_changed_by`, `approved_by_id`, `last_user_id`). `None` for any other column.
fn most_of(normalized: &str) -> Option<(i64, &'static str)> {
    const DONE: [&str; 11] = [
        "updated", "modified", "changed", "approved", "verified", "reviewed", "deleted", "closed", "assigned", "last",
        "status",
    ];
    const MADE: [&str; 9] =
        ["created", "submitted", "added", "inserted", "placed", "ordered", "requested", "posted", "owned"];
    let by = ["_by", "_by_id"].iter().find_map(|end| normalized.strip_suffix(end)).or_else(|| {
        // `createdby` and `createdbyid`, written in one word.
        let word = normalized.strip_suffix("byid").or_else(|| normalized.strip_suffix("by"))?;
        (word.ends_with("ed") && !normalized.contains('_')).then_some(word)
    });
    if let Some(verb) = by {
        return Some(if MADE.contains(&verb) {
            (MADE_BY, "It says who made the row : the owner when no other column says it.")
        } else {
            (DONE_BY, "It says who did something with the row, not whose it is.")
        });
    }
    let starts = DONE.iter().any(|word| {
        normalized.strip_prefix(word).is_some_and(|rest| {
            rest.is_empty() || rest.starts_with('_') || rest.starts_with("by") || rest.starts_with("to")
        })
    });
    starts.then_some((DONE_BY, "It says who did something with the row, not whose it is."))
}

/// The best guess, when it is good enough to act on (`best`).
#[must_use]
pub fn best(context: &Context) -> Option<Choice> {
    suggest(context).into_iter().next().filter(|choice| choice.score >= LIKELY)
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
            ..Context::default()
        };
        let choices = suggest(&context);
        assert!(doubt(&choices).is_empty(), "the relation is clear");
        assert_eq!(
            choices[0],
            Choice {
                name: "customerId".to_owned(),
                score: 100,
                reason: "References the users table \"shop.Customers\" of an auth provider.".to_owned()
            }
        );
        assert_eq!(choices[1].name, "created_by");
        assert_eq!(choices[1].score, 60, "who made the row is the owner when nothing better is there");
        assert_eq!(choices[2].name, "note_id");
        assert_eq!(choices.len(), 3, "product_id is the id of a thing");
        assert!(looks_user_owned(&context));
        assert_eq!(normalize("aBC"), "a_bc");
        assert_eq!(singulars("erp_users"), vec!["erp_user".to_owned(), "erp_users".to_owned(), "user".to_owned()]);
        assert_eq!(singulars("boxes"), vec!["box".to_owned(), "boxes".to_owned()]);
    }

    fn of(columns: &[&str], relations: &[(&str, &str)]) -> Context {
        Context {
            columns: columns.iter().map(|column| (*column).to_owned()).collect(),
            relations: relations.iter().map(|(column, to)| ((*column).to_owned(), (*to).to_owned())).collect(),
            users_collections: vec!["users".to_owned()],
            ..Context::default()
        }
    }

    fn scores(context: &Context) -> Vec<(String, i64)> {
        suggest(context).into_iter().map(|choice| (choice.name, choice.score)).collect()
    }

    #[test]
    fn who_changed_a_row_is_not_whose_it_is() {
        // Both refer to the users table, whatever their order and however the database writes its names.
        for (owner, changed) in [
            ("userId", "statusChangedBy"),
            ("customer_id", "status_changed_by"),
            ("user_id", "approved_by_id"),
            ("user_id", "last_user_id"),
            ("userid", "updatedby"),
            ("owner_id", "assigned_to"),
            ("customer_id", "verifiedById"),
        ] {
            for columns in [[owner, changed], [changed, owner]] {
                let context = of(&columns, &[(columns[0], "users"), (columns[1], "users")]);
                let choices = suggest(&context);
                assert_eq!((choices[0].name.as_str(), choices[0].score), (owner, 100), "{columns:?}");
                assert_eq!((choices[1].name.as_str(), choices[1].score), (changed, 40), "{columns:?}");
                assert!(choices[1].reason.contains("who did something"), "{}", choices[1].reason);
                assert!(doubt(&choices).is_empty(), "{columns:?}");
            }
        }
        // Alone it is no owner : a row of settings of the staff.
        assert!(best(&of(&["updatedBy", "theme"], &[("updatedBy", "users")])).is_none());
        // Who made the row is one, when no other column is there.
        let made = of(&["created_by", "title"], &[("created_by", "users")]);
        assert_eq!(best(&made).map(|choice| (choice.name, choice.score)), Some(("created_by".to_owned(), 60)));
        // Words which only look like it.
        for (column, score) in [("lastname_user", 0), ("standby_user_id", 20), ("statuses_id", 20)] {
            let found = scores(&of(&[column], &[])).first().map_or(0, |(_, score)| *score);
            assert_eq!(found, score, "{column}");
        }
    }

    #[test]
    fn between_two_relations_the_database_decides() {
        // The usual name of an owner, then a column which always has a value, then one with an index, then the alphabet.
        let columns = ["approver", "contact", "manager", "user_id"];
        let mut context = of(&columns, &columns.map(|column| (column, "users")));
        context.required = vec!["manager".to_owned()];
        context.indexed = vec!["contact".to_owned(), "manager".to_owned()];
        let expected = [("user_id", 100), ("manager", 90), ("contact", 85), ("approver", 80)]
            .map(|(name, score)| (name.to_owned(), score));
        assert_eq!(scores(&context), expected);
        // Two of the same worth.
        let mut context = of(&["buyer_id", "seller_id"], &[("buyer_id", "users"), ("seller_id", "users")]);
        assert_eq!(suggest(&context)[0].name, "buyer_id");
        context.required = vec!["seller_id".to_owned()];
        assert_eq!(suggest(&context)[0].name, "seller_id");
    }

    #[test]
    fn the_name_of_a_column_of_the_users_table_says_little() {
        let mut context = of(&["companyName", "mobileNo", "email", "addressLine1"], &[]);
        let users = ["id", "companyName", "mobileNo", "email", "addressLine1", "password"].map(str::to_owned).to_vec();
        for table in ["users", "public.users"] {
            context.users_collections = vec![table.to_owned()];
            context.users_columns = HashMap::from([(table.to_owned(), users.clone())]);
            context.users_keys = HashMap::new();
            assert_eq!(best(&context), None, "{table}");
            assert_eq!(suggest(&context)[0].score, 30, "{table}");
            // The column persons sign in with names one person.
            context.users_keys = HashMap::from([(table.to_owned(), vec!["email".to_owned()])]);
            assert_eq!(best(&context).map(|choice| choice.name).as_deref(), Some("email"), "{table}");
        }
    }

    #[test]
    fn two_columns_about_as_likely_are_a_doubt() {
        let near = |context: &Context| -> Vec<String> {
            doubt(&suggest(context)).into_iter().map(|choice| choice.name.clone()).collect()
        };
        let both = of(&["buyer_id", "seller_id"], &[("buyer_id", "users"), ("seller_id", "users")]);
        assert_eq!(near(&both), ["buyer_id", "seller_id"]);
        assert_eq!(near(&of(&["customer_id", "account_id"], &[])), ["customer_id", "account_id"]);
        // Named after the users table : clear.
        assert_eq!(near(&of(&["user_id", "account_id"], &[])), Vec::<String>::new());
        assert_eq!(near(&of(&["user_id", "created_by"], &[])), Vec::<String>::new());
        assert_eq!(near(&of(&["title"], &[])), Vec::<String>::new());
    }
}
