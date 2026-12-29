//! The columns persons may write and only the system should decide (`ROW_WRITE_TRUSTED_COLUMN`) : a balance, a role, the
//! state of a payment, the day a licence ends. A row scoping hook keeps a person to their own rows, and says nothing of
//! what they write into them : a credit of any amount on their own wallet is a row of their own.

use super::super::code::reader::Source;
use super::*;

/// What a column of a table holds, and why nobody but the system decides it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trusted {
    Money,
    Rights,
    State,
    Date,
}

impl Trusted {
    fn severity(self) -> &'static str {
        match self {
            Self::Money | Self::Rights => "HIGH",
            Self::State | Self::Date => "MEDIUM",
        }
    }

    fn says(self) -> &'static str {
        match self {
            Self::Money => "money or a quantity somebody is charged or paid for",
            Self::Rights => "what a person may do",
            Self::State => "a state somebody else decides",
            Self::Date => "how long something is valid",
        }
    }
}

const MONEY: [&str; 18] = [
    "amount",
    "balance",
    "credit",
    "credits",
    "debit",
    "price",
    "total",
    "subtotal",
    "discount",
    "quota",
    "cost",
    "fee",
    "tax",
    "salary",
    "payout",
    "refund",
    "commission",
    "points",
];
const RIGHTS: [&str; 14] = [
    "role",
    "roles",
    "user_type",
    "usertype",
    "groups",
    "is_admin",
    "admin",
    "is_staff",
    "is_superuser",
    "superuser",
    "permission",
    "permissions",
    "access_level",
    "privileges",
];
const STATES: [&str; 11] = [
    "status",
    "paid",
    "verified",
    "approved",
    "active",
    "enabled",
    "blocked",
    "banned",
    "suspended",
    "confirmed",
    "locked",
];
const DATES: [&str; 8] =
    ["expires_at", "expires", "expiry", "expiry_date", "expiration", "valid_until", "valid_till", "expire_at"];
/// Endings which say that a column speaks of the word before, and is not it : `price_id`, `credit_note`, `total_text`.
const SPEAKS_OF_IT: [&str; 18] = [
    "id", "type", "name", "code", "currency", "note", "notes", "label", "reason", "text", "words", "title", "at", "by",
    "date", "number", "url", "key",
];

/// What the name of a column, and its type when the database tells it, say of it.
fn trusted(column: &str, kind: Option<&str>) -> Option<Trusted> {
    let name = owner_column::normalize(column);
    if RIGHTS.contains(&name.as_str()) {
        return Some(Trusted::Rights);
    }
    if DATES.iter().any(|date| name == *date || name.ends_with(&format!("_{date}"))) {
        return Some(Trusted::Date);
    }
    let words: Vec<&str> = name.split('_').filter(|word| !word.is_empty()).collect();
    let last = *words.last()?;
    if STATES.contains(&last) {
        return Some(Trusted::State);
    }
    let is_number = kind.is_none_or(|kind| {
        ["int", "number", "numeric", "decimal", "float", "double", "real", "money"]
            .iter()
            .any(|word| kind.contains(word))
    });
    (is_number && !SPEAKS_OF_IT.contains(&last) && words.iter().any(|word| MONEY.contains(word)))
        .then_some(Trusted::Money)
}

/// Whether the writes of a group can not reach a column of a table : the group lists what its users may do with the
/// columns of the table, and does not let them write this one (`allowWrite`), and opens nothing whole.
fn closes(group: &Group, collection: &Collection, column: &str) -> bool {
    let Ok(columns) = group
        .fields
        .get_document(&collection.instance_name)
        .and_then(|fields| fields.get_document(&collection.database_name))
        .and_then(|fields| fields.get_document(&collection.collection_name))
    else {
        return false;
    };
    if columns.is_empty() || opens_every_column(group, collection) {
        return false;
    }
    !columns.get_document(column).is_ok_and(|allowed| truthy_at(allowed, "allowWrite"))
}

/// Whether what a group lists of the columns of a table counts for nothing, because the group opens the table whole.
pub(super) fn opens_every_column(group: &Group, collection: &Collection) -> bool {
    let lists = |list: &str, id: &str| group.granted(list).iter().any(|known| known == id);
    let database = format!("{}:{}", collection.instance_name, collection.database_name);
    let table = collection_id(&collection.instance_name, &collection.database_name, &collection.collection_name);
    let of_instance = lists("instanceNames", &collection.instance_name);
    let of_database = of_instance && lists("databaseNames", &database);
    let of_table = of_database && lists("collectionNames", &table);
    group.flag("allInstances")
        || (of_instance && group.flag("allDatabases"))
        || (of_database && group.flag("allCollections"))
        || (of_table && group.flag("allFields"))
}

/// What a pre-hook does with a column of the rows a caller sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Handled {
    /// It writes the column itself, or takes it out : what the caller sent is gone.
    Decides,
    /// It speaks of it : a check, perhaps.
    SpeaksOfIt,
    No,
}

fn handled_by(hook: &Hook, column: &str) -> Handled {
    const TAKES_OUT: [&str; 5] = ["unset", "pop", "remove", "delete", "omit"];
    let Some(family) = hook.family() else { return Handled::No };
    let source = Source::read(&hook.code, family);
    let wanted = super::super::code::reader::norm(column);
    // Wherever it stands : a property (`row.amount`), a key, a text. The names of variables are another question
    // ([`Source::names_any`]).
    let names_it = |range: &std::ops::Range<usize>| {
        let is_it = |token: &super::super::code::lexer::Token| {
            let said = if token.is_literal() { &token.value } else { &token.text };
            super::super::code::reader::norm(said) == wanted
        };
        source.tokens[range.clone()].iter().any(|token| is_it(token) || token.holes.iter().flatten().any(is_it))
    };
    let all = 0..source.tokens.len();
    let written = source.assignments().iter().any(|assignment| {
        assignment.chain.as_ref().is_some_and(|chain| chain.path.len() > 1 && chain.path.last() == Some(&wanted))
    });
    let taken_out =
        source.calls().iter().any(|call| TAKES_OUT.contains(&call.method.as_str()) && names_it(&call.all_args()))
            || all.clone().any(|at| {
                ["delete", "del"].iter().any(|word| source.tokens[at].is_name(word))
                    && names_it(&(at + 1..source.statement_end(at)))
            });
    if written || taken_out {
        Handled::Decides
    } else if names_it(&all) {
        Handled::SpeaksOfIt
    } else {
        Handled::No
    }
}

/// Who may write a column of a table : the groups which let a caller write it, and the APIs they do it with.
#[derive(Debug, Clone, Default)]
pub(super) struct Writers {
    pub(super) groups: Vec<String>,
    pub(super) apis: Vec<String>,
    /// A pre-hook decides the column itself, or speaks of it.
    decides: bool,
    speaks: bool,
}

impl Writers {
    /// Whether what a caller sends for the column reaches the table.
    pub(super) fn is_open(&self) -> bool {
        !self.groups.is_empty() && !self.decides
    }
}

/// [`Writers`] of a column of a table, past the rules of the columns of the groups and the pre-hooks which run (`hooks`).
/// `None` when no group writes the table at all.
pub(super) fn writers(reached: &Reached<'_>, column: &str, hooks: &[&Hook]) -> Option<Writers> {
    let Reached { gate, exposure, collection, .. } = reached;
    let writes: Vec<(&str, &[String])> = exposure
        .apis
        .iter()
        .filter(|(api, _)| writes_rows(api))
        .map(|(api, groups)| (api.as_str(), groups.as_slice()))
        .collect();
    if writes.is_empty() {
        return None;
    }
    let mut found = Writers::default();
    for (api, groups) in &writes {
        for group in *groups {
            if is_closed(gate, collection, group, api, column) {
                continue;
            }
            if !found.groups.contains(group) {
                found.groups.push(group.clone());
            }
            if !found.apis.iter().any(|known| known == api) {
                found.apis.push((*api).to_owned());
            }
        }
    }
    for hook in hooks.iter().filter(|hook| writes.iter().any(|(api, _)| hook.runs_on(api))) {
        match handled_by(hook, column) {
            Handled::Decides => found.decides = true,
            Handled::SpeaksOfIt => found.speaks = true,
            Handled::No => {}
        }
    }
    Some(found)
}

/// Whether the rules of the columns keep the users of a group from writing a column with an API. Only an API which follows
/// a schema asks for them. An API user can be in several groups : what one of them closes is closed for it.
fn is_closed(gate: &RowGate<'_>, collection: &Collection, group: &str, api: &str, column: &str) -> bool {
    let Some(of_api) = gate.group_named.get(group).filter(|_| api.starts_with("SCHEMA_")) else { return false };
    if closes(of_api, collection, column) {
        return true;
    }
    let users: Vec<&ApiUser> = gate
        .snapshot
        .api_users
        .iter()
        .filter(|user| user.active && user.group_names.iter().any(|name| name == group))
        .collect();
    let closed_for = |user: &&ApiUser| {
        let groups = user.group_names.iter().filter_map(|name| gate.group_named.get(name.as_str()));
        groups.into_iter().any(|group| closes(group, collection, column))
    };
    !users.is_empty() && users.iter().all(closed_for)
}

/// The columns of a table the persons of its groups may write and only the system should. `hooks` : the pre-hooks which run
/// for the table.
pub(super) fn trusted_columns(reached: &Reached<'_>, hooks: &[&Hook]) -> Option<Finding<'static>> {
    let Reached { gate, collection, .. } = reached;
    if !reached.token.required {
        return None;
    }
    let settings = gate.snapshot.table_settings(collection);
    let mut groups: Vec<String> = Vec::new();
    let mut apis: Vec<String> = Vec::new();
    let mut columns: Vec<(String, Trusted, Handled)> = Vec::new();
    for column in &collection.columns {
        let kind = collection.types.get(column).map(String::as_str);
        let Some(what) = trusted(column, kind) else { continue };
        let is_the_owner = reached.owner().is_some_and(|owner| owner.name == *column);
        // The groups and the password of a users table have a finding of their own.
        let of_the_login = reached.users_provider.is_some_and(|provider| {
            [&provider.groups_column, &provider.password_column]
                .iter()
                .any(|known| known.as_deref() == Some(column.as_str()))
        });
        let is_said = settings.is_some_and(|settings| {
            settings.persons_may_write().contains(column) || settings.server_writes().contains(column)
        });
        if is_the_owner || of_the_login || is_said {
            continue;
        }
        let Some(writers) = writers(reached, column, hooks).filter(Writers::is_open) else { continue };
        for (known, more) in [(&mut groups, &writers.groups), (&mut apis, &writers.apis)] {
            for name in more {
                if !known.contains(name) {
                    known.push(name.clone());
                }
            }
        }
        columns.push((column.clone(), what, if writers.speaks { Handled::SpeaksOfIt } else { Handled::No }));
    }
    let worst = columns.iter().map(|(_, what, handled)| {
        // A hook which speaks of the column may check it : worth a look, one step less.
        match (what.severity(), handled) {
            ("HIGH", Handled::SpeaksOfIt) => "MEDIUM",
            ("MEDIUM", Handled::SpeaksOfIt) => "LOW",
            (severity, _) => severity,
        }
    });
    let severity = worst.min_by_key(|severity| super::super::severity_index(severity))?;
    Some(finding_of(reached, &columns, severity, (&groups, &apis)))
}

/// The fixes which keep the persons of some groups from writing columns : the server writes them, the rules of the columns of a
/// group, where they count, and the writes of the table taken from it.
///
/// A column a row has to have can not be taken from who saves the rows : with it the save is refused (403), without it too
/// (400). The server writes such a one.
pub(super) fn close_actions(reached: &Reached<'_>, groups: &[String], columns: &[&str]) -> Vec<Document> {
    let Reached { gate, exposure, collection, .. } = reached;
    let name = &collection.collection_name;
    let saves = |api: &str| api.ends_with("POST_BULK_INSERT") || api.ends_with("MASTER_SAVE");
    let persons_save =
        exposure.apis.iter().any(|(api, of)| saves(api) && of.iter().any(|group| groups.contains(group)));
    let needed: Vec<&str> = columns
        .iter()
        .copied()
        .filter(|column| persons_save && collection.required.iter().any(|required| required == column))
        .collect();
    let mut actions: Vec<Document> = vec![server_writes_action(collection, columns, !needed.is_empty())];
    for group in groups.iter().filter_map(|name| gate.group_named.get(name.as_str())) {
        // The rules of the columns count for a group which opens nothing whole : `allFields` is the one flag which can go
        // off with them, as long as the group says nothing of the columns of other tables.
        let mut narrow = (*group).clone();
        narrow.flags.insert("allFields", false);
        let only_these = group.fields.is_empty() || !group.flag("allFields");
        if !opens_every_column(&narrow, collection) && only_these && collection.has_schema {
            // The APIs without a schema do not ask for these rules.
            let without_schema: Vec<&str> = exposure
                .apis
                .iter()
                .filter(|(api, of)| writes_rows(api) && !api.starts_with("SCHEMA_") && of.contains(&group.name))
                .map(|(api, _)| api.as_str())
                .collect();
            // They are taken from the group with the rules, where the group names them one by one.
            let table = collection_id(&collection.instance_name, &collection.database_name, name);
            let named =
                exposure.explicit_grants.iter().find(|(of, _)| *of == group.name).map(|(_, grants)| grants.as_slice());
            let revokes: Vec<String> = without_schema.iter().map(|api| format!("{table}:{api}")).collect();
            let are_named = revokes.iter().all(|value| named.is_some_and(|grants| grants.contains(value)));
            let not_needed = needed.is_empty();
            let breaks = if not_needed {
                String::new()
            } else {
                format!(
                    " A row needs {} : who leaves {} out gets 400 then, and who sends {} 403, so nobody of the group saves a row any more.",
                    needed.join(", "),
                    if needed.len() == 1 { "it" } else { "them" },
                    if needed.len() == 1 { "it" } else { "them" },
                )
            };
            let note = match (without_schema.is_empty(), are_named) {
                (true, _) => String::new(),
                (_, true) => format!(
                    " The APIs which follow no schema do not ask for these rules, so the group loses the ones which write : {}.",
                    without_schema.join(", ")
                ),
                _ => format!(
                    " The APIs which follow no schema do not ask for these rules : take {} from the group too.",
                    without_schema.join(", ")
                ),
            };
            actions.push(doc! {
                "kind": "SET_COLUMN_RULES",
                "label": format!("Make {} read-only for \"{}\"", if columns.len() == 1 { "it" } else { "them" }, group.name),
                "description": format!(
                    "Writes the rules of the columns of \"{name}\" into the group : every column is read and written as today, {} only read. An API which writes one of them is refused with 403.{breaks}{note}",
                    if columns.len() == 1 { "this one is" } else { "these are" }
                ),
                "isRecommended": actions.len() == 1 && are_named && not_needed,
                "params": { "groupId": &group.id, "groupName": &group.name, "columns": columns.to_vec() },
            });
            if are_named
                && !revokes.is_empty()
                && let Some(params) = actions.last_mut().and_then(|action| action.get_document_mut("params").ok())
            {
                params.insert("revokes", revokes);
            }
        }
    }
    for (group_name, grants) in &exposure.explicit_grants {
        let values: Vec<String> =
            grants.iter().filter(|grant| writes_rows(grant.rsplit(':').next().unwrap_or_default())).cloned().collect();
        if let Some(group) = gate.group_named.get(group_name.as_str())
            && groups.contains(group_name)
            && !values.is_empty()
        {
            actions.push(doc! {
                "kind": "REVOKE_GRANT",
                "label": format!("Revoke the writes of \"{group_name}\""),
                "description": "Persons write these rows through a custom API then, where the code decides the values.",
                "isRecommended": !actions.iter().any(|action| action.get_bool("isRecommended").unwrap_or(false)),
                "params": { "groupId": &group.id, "grantField": "supportedApiNames", "grantValues": values },
            });
        }
    }
    actions
}

/// `SET_SERVER_WRITES` : the columns are written by the server, into every new row. Which values, whoever presses it says.
fn server_writes_action(collection: &Collection, columns: &[&str], is_recommended: bool) -> Document {
    let it = if columns.len() == 1 { "it" } else { "them" };
    let mut types = Document::new();
    let mut values = Document::new();
    for column in columns {
        let kind = collection.types.get(*column).map(String::as_str);
        if let Some(kind) = kind {
            types.insert(*column, kind);
        }
        if let Some(value) = first_value(column, kind) {
            values.insert(*column, value);
        }
    }
    doc! {
        "kind": "SET_SERVER_WRITES",
        "label": format!("The server writes {it}"),
        "description": format!(
            "Writes the values of a new row into the settings of the table (`serverWrites`, kept in git). What a person sends for {} is thrown away then : a new row gets these values, and a change leaves {it} as {}. Custom APIs and schedulers write {it} as before.",
            columns.join(", "),
            if columns.len() == 1 { "it is" } else { "they are" },
        ),
        "isRecommended": is_recommended,
        "params": { "columns": columns.to_vec(), "types": types },
        "choices": { "columns": columns.to_vec(), "values": values },
    }
}

/// The value a new row most likely has in a column, for who has to say it : nothing of money, not paid yet, active.
fn first_value(column: &str, kind: Option<&str>) -> Option<&'static str> {
    let is_a_yes_or_no = kind.is_some_and(|kind| kind.contains("bool") || kind.contains("bit"));
    let name = owner_column::normalize(column);
    let last = name.rsplit('_').next().unwrap_or_default();
    match trusted(column, kind) {
        Some(Trusted::Money) => Some("0"),
        Some(Trusted::State) if is_a_yes_or_no => {
            Some(if ["active", "enabled"].contains(&last) { "true" } else { "false" })
        }
        Some(Trusted::Rights) if is_a_yes_or_no => Some("false"),
        _ => None,
    }
}

/// Names the custom APIs which write the tables of these findings : the rules of the columns of a group bind them as well, when a
/// person of the group calls them.
pub(super) fn name_the_code_which_writes(findings: &mut [Document], scanned: &ScannedCode<'_>) {
    for finding in findings.iter_mut() {
        let is_one =
            ["ROW_WRITE_TRUSTED_COLUMN", "ROW_SCOPE_EXCEPTION_WRITABLE"].contains(&text_at(finding, "type").as_str());
        let Some(target) = finding.get_document("target").ok().filter(|_| is_one).cloned() else { continue };
        let (table, columns) = (text_at(&target, "collectionName"), texts_at(&target, "columns"));
        let writers: Vec<(&CodeUnit, usize)> = scanned
            .units
            .iter()
            .filter(|(unit, _)| unit.kind == "CUSTOM_API")
            .filter_map(|(unit, found)| {
                let mut touched = found.caller_check.touched.iter();
                let is_it = |touched: &&super::super::code::scanner::Touched| {
                    touched.writes && touched.table.as_deref().is_some_and(|known| same_collection(known, &table))
                };
                Some((*unit, touched.find(is_it)?.line))
            })
            .collect();
        if writers.is_empty() {
            continue;
        }
        let shown: Vec<String> =
            writers.iter().take(8).map(|(unit, line)| format!("{} (line {line})", unit.name)).collect();
        let more = writers.len().saturating_sub(shown.len());
        if let Ok(proof) = finding.get_array_mut("evidence") {
            proof.push(evidence(
                "Custom APIs which write the table",
                format!(
                    "{}{} : the rules of the columns of a group bind them as well, when a person of the group calls them",
                    shown.join(", "),
                    if more > 0 { format!(" and {more} more") } else { String::new() }
                ),
            ));
        }
        // One which names a column would be refused : in its own code, or in a utility class it may save the row with.
        let names_one = |unit: &CodeUnit| columns.iter().any(|column| names_as_a_word(&unit.code, column));
        let classes = scanned.units.iter().map(|(unit, _)| *unit).filter(|unit| unit.is_utility_class());
        if !writers.iter().map(|(unit, _)| *unit).chain(classes).any(names_one) {
            continue;
        }
        let Ok(actions) = finding.get_array_mut("actions") else { continue };
        let mut was_recommended = false;
        for action in actions.iter_mut().filter_map(Bson::as_document_mut) {
            if text_at(action, "kind") == "SET_COLUMN_RULES" {
                was_recommended |= action.get_bool("isRecommended").unwrap_or(false);
                action.insert("isRecommended", false);
            }
        }
        let writes = actions
            .iter_mut()
            .filter_map(Bson::as_document_mut)
            .find(|action| text_at(action, "kind") == "SET_SERVER_WRITES");
        if let Some(action) = writes.filter(|_| was_recommended) {
            action.insert("isRecommended", true);
        }
    }
}

/// The columns persons write with a text of their own : through the APIs of the tables, by the rights of their groups, and
/// through the custom APIs, by their code. An address which stands in such a column is one a person chose.
#[derive(Debug, Default)]
pub(super) struct WrittenByPersons {
    /// The table, the column (`*` : any) and who writes it, in words.
    columns: Vec<(String, String, String)>,
}

impl WrittenByPersons {
    /// Who writes the column a value comes from. `None` : nobody but the system, as far as the report can tell.
    pub(super) fn of(&self, stored: &super::super::code::scanner::Stored) -> Option<String> {
        let Some(column) = &stored.column else {
            return Some(
                "The code works it out from a row of the person : look which columns it takes, and who writes them."
                    .to_owned(),
            );
        };
        let wanted = super::super::code::reader::norm(column);
        let found = self.columns.iter().find(|(table, written, _)| {
            stored.table.as_ref().is_none_or(|known| same_collection(known, table))
                && (super::super::code::reader::norm(written) == wanted || (written == "*" && stored.table.is_some()))
        });
        found.map(|(table, _, who)| {
            let is_a_guess =
                if stored.table.is_none() { "the code does not tell which table it is, one is " } else { "" };
            format!("{is_a_guess}\"{column}\" of \"{table}\" : {who}")
        })
    }
}

/// [`WrittenByPersons`] of an account.
pub(super) fn written_by_persons(
    snapshot: &Snapshot,
    exposures: &[(String, Exposure)],
    scanned: &ScannedCode<'_>,
) -> WrittenByPersons {
    // Nothing asks : most accounts call no address of a table.
    if !scanned.units.iter().any(|(_, found)| found.issues.iter().any(|issue| issue.stored.is_some())) {
        return WrittenByPersons::default();
    }
    let mut columns: Vec<(String, String, String)> = Vec::new();
    for (unit, found) in scanned.units.iter().filter(|(unit, _)| unit.kind == "CUSTOM_API") {
        for touched in &found.caller_check.touched {
            let Some(table) = &touched.table else { continue };
            for column in &touched.columns {
                let who =
                    format!("the custom API \"{}\" (line {}) saves what the caller sends", unit.name, touched.line);
                columns.push((table.clone(), column.clone(), who));
            }
        }
    }
    for (_, exposure) in exposures {
        let table = &exposure.collection;
        let writers: Vec<&Group> = exposure
            .apis
            .iter()
            .filter(|(api, _)| writes_rows(api))
            .flat_map(|(_, groups)| groups)
            .filter_map(|name| snapshot.groups.iter().find(|group| group.name == *name))
            .collect();
        if writers.is_empty() {
            continue;
        }
        let of_the_server = snapshot.table_settings(table).map(ApiSetting::server_writes).unwrap_or_default();
        for column in table.columns.iter().filter(|column| !of_the_server.contains(column)) {
            if let Some(group) = writers.iter().find(|group| !closes(group, table, column)) {
                let who = format!("the group \"{}\" lets a person write it through the APIs of the table", group.name);
                columns.push((table.collection_name.clone(), column.clone(), who));
            }
        }
    }
    WrittenByPersons { columns }
}

/// Whether a text has a word : `status` of `{ status: 'CLOSED' }`, not of `statusCode`.
fn names_as_a_word(text: &str, word: &str) -> bool {
    let is_part = |letter: Option<char>| letter.is_some_and(|letter| letter.is_alphanumeric() || letter == '_');
    text.match_indices(word)
        .any(|(at, _)| !is_part(text[..at].chars().next_back()) && !is_part(text[at + word.len()..].chars().next()))
}

fn finding_of(
    reached: &Reached<'_>,
    columns: &[(String, Trusted, Handled)],
    severity: &'static str,
    (groups, apis): (&[String], &[String]),
) -> Finding<'static> {
    let Reached { exposure, collection, .. } = reached;
    let name = &collection.collection_name;
    let named = |columns: &[&str]| columns.iter().map(|column| format!("\"{column}\"")).collect::<Vec<_>>().join(", ");
    let all: Vec<&str> = columns.iter().map(|(column, ..)| column.as_str()).collect();
    let mut proof = reached.evidence.clone();
    for what in [Trusted::Money, Trusted::Rights, Trusted::State, Trusted::Date] {
        let of_kind: Vec<&str> =
            columns.iter().filter(|(_, kind, _)| *kind == what).map(|(column, ..)| column.as_str()).collect();
        if !of_kind.is_empty() {
            proof.push(evidence(&format!("Columns with {}", what.says()), of_kind.join(", ")));
        }
    }
    let spoken: Vec<&str> = columns
        .iter()
        .filter(|(.., handled)| *handled == Handled::SpeaksOfIt)
        .map(|(column, ..)| column.as_str())
        .collect();
    if !spoken.is_empty() {
        proof.push(evidence(
            "A pre-hook speaks of",
            format!("{} : look whether it refuses what a person may not send", spoken.join(", ")),
        ));
    }
    proof.push(evidence("APIs which write them", apis.join(", ")));
    proof.push(evidence("Groups which may", groups.join(", ")));
    let mut actions = close_actions(reached, groups, &all);
    actions.push(doc! {
        "kind": "MARK_WRITABLE_COLUMNS",
        "label": if all.len() == 1 { "Persons may write it" } else { "Persons may write some of them" },
        "description": "Notes in the settings of the table (`personsMayWrite`, kept in git) that persons decide these columns themselves : the report asks about them once.",
        "params": { "columns": all.clone() },
        "choices": { "columns": all.clone() },
    });
    actions.push(open_page("Open the collection", PAGE_DB_API));
    let mut target = reached.target.clone();
    target.insert("apiIds", apis.to_vec());
    target.insert("columns", all.clone());
    let update = apis.iter().find(|api| api.ends_with("PUT_UPDATE_BY_ID"));
    let insert = apis.iter().find(|api| api.ends_with("POST_BULK_INSERT"));
    let example = columns.iter().find(|(_, what, _)| what.severity() == severity).or(columns.first());
    // A value of the type of the column : `"paid"` in a column of yes and no shows nothing.
    let kind = |column: &str| collection.types.get(column).map(|kind| kind.to_lowercase()).unwrap_or_default();
    let value = example.map_or("1", |(column, what, _)| {
        let kind = kind(column);
        let is_a_yes_or_no = kind.contains("bool") || kind == "bit";
        let is_a_number =
            ["int", "number", "numeric", "decimal", "float", "double"].iter().any(|word| kind.contains(word));
        match what {
            _ if is_a_yes_or_no => "true",
            Trusted::Money => "1000000",
            _ if is_a_number => "1",
            Trusted::Rights => "\"admin\"",
            Trusted::State => "\"paid\"",
            Trusted::Date => "\"2099-12-31\"",
        }
    });
    let column = example.map_or("", |(column, ..)| column.as_str());
    let headers = "-H \"x-am-authorization: $APP_TOKEN\" -H \"x-am-user-authorization: $PERSON_TOKEN\" -H \"content-type: application/json\"";
    let attack = match (insert, update) {
        (Some(api), _) => Some(format!(
            "# a row of your own, with a value of your choice :\ncurl -X POST \"{}/save-single-or-multiple\" {headers} -d '{{\"{column}\": {value}}}'",
            api_url(exposure, Some(api))
        )),
        (None, Some(api)) => Some(format!(
            "# your own row, with a value of your choice :\ncurl -X PUT \"{}/update-by-id/<your id>\" {headers} -d '{{\"{column}\": {value}}}'",
            api_url(exposure, Some(api))
        )),
        _ => None,
    };
    Finding {
        kind: "ROW_WRITE_TRUSTED_COLUMN",
        category: "ROW_GATE",
        severity,
        title: format!("Persons decide {} of their rows of \"{name}\"", named(&all[..all.len().min(3)])),
        description: format!(
            "The groups below let a person write rows of \"{name}\", and the APIs take {} as the person sends {} : {}. A row scoping hook does not help : the row is their own, and so is the value.",
            named(&all),
            if all.len() == 1 { "it" } else { "them" },
            {
                let mut says: Vec<&str> = Vec::new();
                for (_, what, _) in columns {
                    if !says.contains(&what.says()) {
                        says.push(what.says());
                    }
                }
                says.join(", ")
            }
        ),
        target,
        evidence: proof,
        remediation: "Let the system decide these values : the server writes them into every new row (serverWrites in the settings of the table), or a custom API which works them out writes the rows, and the APIs which write the table are taken from the groups of persons. Read-only columns of a group (allowWrite: false) are for columns a row can go without. A column persons may decide themselves is noted in the settings of the table.",
        actions,
        key: reached.key("ROW_WRITE_TRUSTED_COLUMN"),
        docs: Some(DOCS_GROUPS),
        attack,
        code: None,
        reviews: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_only_the_system_decides_are_known_by_their_names_and_types() {
        for (column, kind, expected) in [
            ("amount", None, Some(Trusted::Money)),
            ("creditAmount", Some("numeric(10,2)"), Some(Trusted::Money)),
            ("total_price", Some("decimal"), Some(Trusted::Money)),
            ("wallet_balance", Some("double"), Some(Trusted::Money)),
            ("discount_percent", None, Some(Trusted::Money)),
            ("role", Some("text"), Some(Trusted::Rights)),
            ("userType", None, Some(Trusted::Rights)),
            ("isAdmin", Some("boolean"), Some(Trusted::Rights)),
            ("payment_status", None, Some(Trusted::State)),
            ("isVerified", None, Some(Trusted::State)),
            ("licence_expires_at", Some("timestamp"), Some(Trusted::Date)),
            ("validUntil", None, Some(Trusted::Date)),
            // The word is there, the column speaks of something else.
            ("price_id", None, None),
            ("credit_note", None, None),
            ("total", Some("text"), None),
            ("amount_in_words", None, None),
            ("statusChangedBy", None, None),
            ("activity", None, None),
            ("first_name", None, None),
            ("costume", None, None),
        ] {
            assert_eq!(trusted(column, kind), expected, "{column}");
        }
    }
}
