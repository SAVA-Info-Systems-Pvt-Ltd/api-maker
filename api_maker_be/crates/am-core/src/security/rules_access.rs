//! The rules of the tables whose settings say who reaches their rows (`rowAccess`), what the report writes into those
//! settings, and who sees every row of a table which is limited : the exceptions of its hooks and of its settings.

use super::super::code::exceptions;
use super::writes::{self, Writers};
use super::*;
use crate::instance::row_owner::{self, RowOwner};

/// Names of columns which hold something of a person : a table with one of them is no list everybody may read.
const PERSONAL: [&str; 40] = [
    "email",
    "mail",
    "phone",
    "mobile",
    "telephone",
    "address",
    "street",
    "birth",
    "birthday",
    "birthdate",
    "dob",
    "gender",
    "salary",
    "password",
    "passport",
    "ssn",
    "iban",
    "card",
    "secret",
    "token",
    "firstname",
    "lastname",
    "fullname",
    "surname",
    "nickname",
    "username",
    "person",
    "patient",
    "employee",
    "contact",
    "message",
    "comment",
    "note",
    "notes",
    "signature",
    "ip",
    "latitude",
    "longitude",
    "invoice",
    "account",
];

/// Whether a column looks like it holds something of a person.
fn looks_personal(column: &str) -> bool {
    let name = owner_column::normalize(column);
    let words: Vec<&str> = name.split('_').filter(|word| !word.is_empty()).collect();
    words.iter().any(|word| PERSONAL.contains(word))
        || words.windows(2).any(|two| PERSONAL.contains(&two.concat().as_str()))
}

/// Whether a table looks like one everybody may read : countries, products. Nothing of it leads to a person, not even
/// through other tables, and no column looks personal.
fn looks_shared(reached: &Reached<'_>) -> bool {
    let collection = reached.collection;
    !collection.columns.is_empty()
        && reached.owner_choices.iter().all(|choice| choice.score < 40)
        && reached.through.is_none()
        && !collection.columns.iter().any(|column| looks_personal(column))
}

/// The action which says in the settings of a table what a row scoping hook does in code (`SET_ROW_ACCESS`) : made of the
/// action which adds the hook, whose owner, way and token it takes.
pub(super) fn owner_action(
    collection: &Collection,
    hook: &Document,
    label: Option<String>,
    recommended: bool,
) -> Document {
    let given = hook.get_document("params").cloned().unwrap_or_default();
    let mut params = doc! {
        "rowAccess": row_owner::OWNER,
        "instanceName": &collection.instance_name,
        "databaseName": &collection.database_name,
    };
    for name in ["ownerColumn", "through", "authorColumn", "identity", "identityField"] {
        if let Some(value) = given.get(name) {
            params.insert(name, value.clone());
        }
    }
    let through = given.get_array("through").ok().and_then(|steps| steps.first()).and_then(Bson::as_document);
    let whose = match (through, text_at(&given, "ownerColumn")) {
        (Some(owned), _) => format!("the rows which hang on their rows of \"{}\"", text_at(owned, "collection")),
        (None, column) if !column.is_empty() && column != "undefined" => {
            format!("the rows whose \"{column}\" is the person")
        }
        _ => "their own rows".to_owned(),
    };
    let given_choices = hook.get_document("choices").cloned().unwrap_or_default();
    let mut choices = Document::new();
    for name in ["ownerColumns", "identities", "columns"] {
        if let Some(value) = given_choices.get(name) {
            choices.insert(name, value.clone());
        }
    }
    doc! {
        "kind": "SET_ROW_ACCESS",
        "label": label.unwrap_or_else(|| "Limit persons to their own rows".to_owned()),
        "description": format!(
            "Writes rowAccess: 'owner' into the settings of the table : through every API a person reads, changes and removes {whose} only, and what they save is theirs. API Maker does it before the hooks run, there is no code to keep. Calls of your code (g.sys.db) see every row, as before."
        ),
        "isRecommended": recommended,
        "params": params,
        "choices": choices,
    }
}

/// The action which says that everybody may read a table (`SET_ROW_ACCESS`).
fn shared_action(recommended: bool) -> Document {
    doc! {
        "kind": "SET_ROW_ACCESS",
        "label": "Everybody may read these rows",
        "description": "Writes rowAccess: 'shared' into the settings of the table, for a list everybody may read (countries, products). It is kept in git, so a review sees it. The report still tells when persons may write the table.",
        "isRecommended": recommended,
        "params": { "rowAccess": row_owner::SHARED },
    }
}

/// Puts the settings before each hook a finding offers : the settings do the same without code, and are recommended where
/// the hook was. `scopes` : the findings of a table nothing scopes, which may also be one everybody reads.
pub(super) fn offer_settings(reached: &Reached<'_>, actions: Vec<Document>, nothing_scopes: bool) -> Vec<Document> {
    let is_hook = |action: &Document| action.get_str("kind").ok() == Some("ADD_ROW_SCOPE_HOOK");
    let of_everybody = nothing_scopes && looks_shared(reached);
    let mut out = Vec::with_capacity(actions.len() + 2);
    if of_everybody {
        out.push(shared_action(true));
    }
    let several = actions.iter().filter(|action| is_hook(action)).count() > 1;
    let mut hooks = Vec::new();
    let mut rest = Vec::new();
    for mut action in actions {
        if !is_hook(&action) {
            // What stood before the hook (a hook to switch on, a field the token needs first) stands before the settings.
            if hooks.is_empty() {
                out.push(action);
            } else {
                rest.push(action);
            }
            continue;
        }
        let recommended = action.get_bool("isRecommended").unwrap_or(false) && !of_everybody;
        let label = action.get_str("label").ok().filter(|_| several).map(|label| format!("{label}, in the settings"));
        out.push(owner_action(reached.collection, &action, label, recommended));
        action.insert("isRecommended", false);
        if several {
            let label = format!("{}, with a hook", text_at(&action, "label"));
            action.insert("label", label);
        }
        hooks.push(action);
    }
    // A table of nobody we know may still be one everybody reads : said last.
    if nothing_scopes && !of_everybody && reached.owner().is_none() && reached.through.is_none() {
        hooks.push(shared_action(false));
    }
    out.extend(hooks);
    out.extend(rest);
    out
}

/// What the settings of a table say of its rows is checked : a list everybody reads which persons may write
/// (`SHARED_TABLE_WRITABLE`), an owner which can not be found (`ROW_OWNER_NOT_READY`).
pub(super) fn of_the_settings(reached: &Reached<'_>, settings: &ApiSetting) -> Option<Finding<'static>> {
    match row_owner::declared(&settings.given)? {
        Ok(owner) => not_ready(reached, &owner),
        Err(problem) => Some(ready_finding(reached, &format!("They can not be read : {problem}"), Vec::new())),
    }
}

/// Whether an instance API changes or removes rows.
fn changes_rows(api: &str) -> bool {
    writes_rows(api) || api.ends_with("DELETE_BY_ID") || api.ends_with("POST_QUERY_DELETE")
}

/// A table everybody may read, which the groups may also write : one person changes what all the others read.
pub(super) fn shared_table_writable(reached: &Reached<'_>) -> Option<Finding<'static>> {
    let Reached { gate, exposure, collection, .. } = reached;
    let writes: Vec<String> =
        exposure.apis.iter().map(|(api, _)| api.clone()).filter(|api| changes_rows(api)).collect();
    if writes.is_empty() {
        return None;
    }
    let name = &collection.collection_name;
    let mut actions = Vec::new();
    for (group_name, grants) in &exposure.explicit_grants {
        let values: Vec<String> =
            grants.iter().filter(|grant| changes_rows(grant.rsplit(':').next().unwrap_or_default())).cloned().collect();
        if let Some(group) = gate.group_named.get(group_name.as_str())
            && !values.is_empty()
        {
            actions.push(doc! {
                "kind": "REVOKE_GRANT",
                "label": format!("Revoke the writes of \"{group_name}\""),
                "isRecommended": true,
                "params": { "groupId": &group.id, "grantField": "supportedApiNames", "grantValues": values },
            });
        }
    }
    actions.push(open_page("Open the collection", PAGE_DB_API));
    let mut target = reached.target.clone();
    target.insert("apiIds", writes.clone());
    let mut proof = reached.evidence.clone();
    proof.push(evidence("Settings", "rowAccess: 'shared'"));
    proof.push(evidence("APIs which change it", writes.join(", ")));
    Some(Finding {
        kind: "SHARED_TABLE_WRITABLE",
        category: "ROW_GATE",
        severity: "HIGH",
        title: format!("Everybody who reads \"{name}\" may change it too"),
        description: format!(
            "The settings of \"{name}\" say that its rows are for everybody (rowAccess: 'shared'), and the groups below may also write or remove them : one person changes what all the others read."
        ),
        target,
        evidence: proof,
        remediation: "Take the APIs which write the table from the groups of persons. Change such a list from your back office, or in a custom API which checks who calls it. A table whose rows persons write is no shared one : say whose its rows are (rowAccess: 'owner').",
        actions,
        key: reached.key("SHARED_TABLE_WRITABLE"),
        docs: Some(DOCS_COLLECTION_SETTINGS),
        attack: None,
        code: None,
        reviews: None,
    })
}

/// An owner the settings name which is not there : a column the table does not have, a token its APIs do not ask for. The
/// APIs answer nobody then, or nothing.
fn not_ready(reached: &Reached<'_>, owner: &RowOwner) -> Option<Finding<'static>> {
    let Reached { gate, collection, token, .. } = reached;
    let known = |collection: &Collection, column: &str| {
        let first = column.split('.').next().unwrap_or(column);
        collection.columns.is_empty() || collection.columns.iter().any(|known| known == column || known == first)
    };
    let mut problems: Vec<String> = Vec::new();
    for column in [Some(&owner.column), owner.author.as_ref()].into_iter().flatten() {
        if !known(collection, column) {
            problems.push(format!("\"{}\" has no column \"{column}\"", collection.collection_name));
        }
    }
    for step in &owner.way {
        let instance = step.instance.as_deref().unwrap_or(&collection.instance_name);
        let database = step.database.as_deref().unwrap_or(&collection.database_name);
        let table = gate.snapshot.collections.iter().find(|table| {
            table.instance_name == instance
                && table.database_name == database
                && same_collection(&table.collection_name, &step.table)
        });
        if let Some(table) = table
            && !known(table, &step.by)
        {
            problems.push(format!("\"{}\" has no column \"{}\"", step.table, step.by));
        }
    }
    let identity = owner.identity.split('.').next().unwrap_or_default();
    let mut actions = Vec::new();
    if identity != "authAMUser" && !token.identities.contains(&identity) {
        problems.push(format!("the APIs of the table do not ask for a token of {identity}, so no person is known"));
        let of_identity: Vec<&str> = gate
            .active
            .iter()
            .filter(|provider| identity_of(&provider.generator_type) == Some(identity))
            .map(|provider| provider.name.as_str())
            .collect();
        if let Some(first) = of_identity.first() {
            actions.push(doc! {
                "kind": "REQUIRE_PERSON_TOKEN",
                "label": "Require a person token on this collection",
                "description": "Names the auth provider in the settings of the table, so that every API of it needs the token of a person.",
                "isRecommended": true,
                "params": { "providerNames": [*first] },
                "choices": { "providers": of_identity.iter().map(|name| doc! { "name": *name }).collect::<Vec<_>>() },
            });
        }
    }
    if let (true, Some(field)) = (problems.is_empty(), owner.identity.split_once('.').map(|(_, field)| field))
        && identity == "authAMDB"
    {
        let carried: Vec<String> = token
            .providers
            .iter()
            .filter(|provider| provider.is_db_token_generator())
            .flat_map(|provider| token_fields_of_provider(provider, &collection.instance_type))
            .collect();
        if !carried.is_empty() && !carried.iter().any(|known| known == field) {
            problems.push(format!("the token does not carry \"{field}\" (it carries {})", carried.join(", ")));
        }
    }
    (!problems.is_empty()).then(|| ready_finding(reached, &format!("{}.", problems.join(" ; ")), actions))
}

fn ready_finding(reached: &Reached<'_>, problem: &str, mut actions: Vec<Document>) -> Finding<'static> {
    let name = &reached.collection.collection_name;
    actions.push(open_page("Open the collection", PAGE_DB_API));
    let mut proof = reached.evidence.clone();
    proof.push(evidence("What is wrong", problem));
    Finding {
        kind: "ROW_OWNER_NOT_READY",
        category: "ROW_GATE",
        severity: "MEDIUM",
        title: format!("The settings of \"{name}\" name an owner which is not found"),
        description: format!(
            "The settings of \"{name}\" limit persons to their own rows (rowAccess: 'owner'), and the owner they name is not there : {problem} Nothing is open by it : the APIs of the table refuse persons, or answer them no row."
        ),
        target: reached.target.clone(),
        evidence: proof,
        remediation: "Name a column of the table and a field the token of a person carries (rowOwner in the settings of the table), and require that token.",
        actions,
        key: reached.key("ROW_OWNER_NOT_READY"),
        docs: Some(DOCS_COLLECTION_SETTINGS),
        attack: None,
        code: None,
        reviews: None,
    }
}

// ---------------------------------------------------------------------------------------------------- who sees all rows

/// Persons who reach every row of a table which is limited for the others.
#[derive(Debug, Clone)]
pub(super) struct SeesAll {
    table: String,
    target: Document,
    /// `persons whose userType is ROOT`
    who: String,
    /// What says so : `the hook "Row scope"`, `the settings of the table`.
    by: String,
    /// The field of the token which decides it.
    identity: String,
    field: String,
}

impl SeesAll {
    /// As the report keeps it.
    pub(super) fn to_document(&self) -> Document {
        let mut out = doc! { "table": &self.table, "who": &self.who, "by": &self.by };
        for name in ["instanceName", "databaseName", "collectionName", "gitPath"] {
            if let Some(value) = self.target.get(name).filter(|value| !matches!(value, Bson::Undefined)) {
                out.insert(name, value.clone());
            }
        }
        out
    }

    fn token(who: &str) -> String {
        format!("{who} (from the token)")
    }
}

/// The exceptions of the hooks which scope a table, and the groups they do not run for.
pub(super) fn of_the_hooks(reached: &Reached<'_>, scoping: &[&Hook], ungated: &[String]) -> Vec<SeesAll> {
    let mut found = Vec::new();
    let table = format!("{}.{}", reached.collection.database_name, reached.collection.collection_name);
    for hook in scoping {
        let Some(family) = hook.family() else { continue };
        for exception in exceptions::of(&hook.code, family) {
            found.push(SeesAll {
                table: table.clone(),
                target: reached.hook_target(hook),
                who: SeesAll::token(&exception.who()),
                by: format!("the hook \"{}\"", hook.name),
                identity: exception.identity,
                field: exception.field,
            });
        }
    }
    if let (Some(first), false) = (scoping.first(), ungated.is_empty()) {
        found.push(SeesAll {
            table,
            target: reached.hook_target(first),
            who: format!(
                "whoever has the {} {}",
                if ungated.len() == 1 { "group" } else { "groups" },
                ungated.join(", ")
            ),
            by: "no scoping hook runs for them".to_owned(),
            identity: String::new(),
            field: String::new(),
        });
    }
    found
}

/// The persons the settings of a table let reach every row.
pub(super) fn of_the_owner(reached: &Reached<'_>, settings: &ApiSetting) -> Vec<SeesAll> {
    let Some(Ok(owner)) = row_owner::declared(&settings.given) else { return Vec::new() };
    let table = format!("{}.{}", reached.collection.database_name, reached.collection.collection_name);
    owner
        .everybody
        .iter()
        .map(|rule| {
            let (identity, field) = rule.field.split_once('.').unwrap_or(("", rule.field.as_str()));
            let values: Vec<String> = rule.values.iter().map(to_text).collect();
            SeesAll {
                table: table.clone(),
                target: reached.target.clone(),
                who: SeesAll::token(&format!("persons whose {field} is {}", values.join(" or "))),
                by: "the settings of the table".to_owned(),
                identity: identity.to_owned(),
                field: field.to_owned(),
            }
        })
        .collect()
}

/// A person can write the field which says that they see every row (`ROW_SCOPE_EXCEPTION_WRITABLE`) : the value of the token
/// is the one of their row in the users table, and an API of that table lets them change it.
pub(super) fn exceptions_writable(
    gate: &RowGate<'_>,
    exposures: &[(String, Exposure)],
    sees_all: &[SeesAll],
) -> Vec<Finding<'static>> {
    let mut told: Vec<(String, String)> = Vec::new();
    let mut findings = Vec::new();
    for exception in sees_all.iter().filter(|exception| exception.identity == "authAMDB" && !exception.field.is_empty())
    {
        // `groups.0`, `profile.role` : the column is the first part.
        let column = exception.field.split('.').next().unwrap_or(&exception.field);
        for provider in gate.active.iter().filter(|provider| provider.is_db_token_generator()) {
            let of_users = exposures.iter().find(|(_, exposure)| {
                let table = &exposure.collection;
                provider.instance.as_deref() == Some(table.instance_name.as_str())
                    && provider.database.as_deref() == Some(table.database_name.as_str())
                    && same_optional_collection(provider.collection.as_deref(), &table.collection_name)
            });
            let Some((id, exposure)) = of_users else { continue };
            if told.contains(&(id.clone(), column.to_owned())) {
                continue;
            }
            let users = Reached::of(gate, id, exposure);
            let hooks: Vec<&Hook> = gate
                .snapshot
                .hooks
                .iter()
                .filter(|hook| hook.is_active && hook_applies(hook, &exposure.collection, gate.snapshot))
                .collect();
            let Some(writers) = writes::writers(&users, column, &hooks).filter(Writers::is_open) else { continue };
            told.push((id.clone(), column.to_owned()));
            let name = &exposure.collection.collection_name;
            let tables: Vec<String> = sees_all
                .iter()
                .filter(|other| other.identity == exception.identity && other.field == exception.field)
                .map(|other| format!("{} ({})", other.table, other.by))
                .collect();
            let mut proof = users.evidence.clone();
            proof.push(evidence("Who sees all rows", exception.who.clone()));
            proof.push(evidence("In the tables", tables.join(", ")));
            proof.push(evidence("APIs which write the field", writers.apis.join(", ")));
            proof.push(evidence("Groups which may", writers.groups.join(", ")));
            let mut target = users.target.clone();
            target.insert("apiIds", writers.apis.clone());
            target.insert("columns", vec![column]);
            let mut actions = writes::close_actions(&users, &writers.groups, &[column]);
            actions.push(open_page("Open the collection", PAGE_DB_API));
            findings.push(Finding {
                kind: "ROW_SCOPE_EXCEPTION_WRITABLE",
                category: "ROW_GATE",
                severity: "CRITICAL",
                title: format!("Persons can give themselves the right to see all rows (\"{name}.{column}\")"),
                description: format!(
                    "In {}, {} see every row, and the token takes \"{column}\" from their row in \"{name}\". The groups below let a person write that column : they change it, log in again, and read the rows of everybody.",
                    if tables.len() == 1 { "one table".to_owned() } else { format!("{} tables", tables.len()) },
                    exception.who.trim_end_matches(" (from the token)"),
                ),
                target,
                evidence: proof,
                remediation: "Nobody writes the column which says who sees all rows but your back office : keep it read-only for the groups of persons (allowWrite: false), or take the APIs which write the users table from them.",
                actions,
                key: vec!["ROW_SCOPE_EXCEPTION_WRITABLE".to_owned(), id.clone(), column.to_owned()],
                docs: Some(DOCS_RBAC),
                attack: None,
                code: None,
                reviews: None,
            });
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_for_everybody_has_no_personal_column() {
        for column in ["email", "customerEmail", "first_name", "phoneNo", "home_address", "ip_address", "note"] {
            assert!(looks_personal(column), "{column}");
        }
        for column in ["name", "code", "iso2", "price", "title", "is_active", "description", "country_id", "shipping"] {
            assert!(!looks_personal(column), "{column}");
        }
    }
}
