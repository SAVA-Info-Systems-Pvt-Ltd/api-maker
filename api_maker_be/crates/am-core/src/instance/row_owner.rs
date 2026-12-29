//! Whose the rows of a table are, said in the settings of the table instead of in a hook.
//!
//! ```ts
//! rowAccess: 'owner',
//! rowOwner: { column: 'customer_id', identity: 'authAMDB._id' },
//! ```
//!
//! A person then reaches their own rows only, through every API of the table : the owner goes into the filter of the request
//! (`$and`), and onto every row it writes. The rows of a table can hang on rows of another one (`through` : the messages
//! of a ticket), and some persons can reach all of them (`everybody` : the support, by a field of their token). What can
//! not be limited (a pipeline which reads another collection) is refused.
//!
//! It is for the callers of the APIs, as the hooks are : code of the account (`g.sys.db` of a custom API, a scheduler) and
//! what API Maker does for itself run under their own rules, and the rows of a `deep`, of a join or of a master save are
//! read and written as the caller. It is done before the hooks, which see the request as it goes on, and looked at once
//! more after them : a hook adds conditions, and takes this one not away.
//!
//! A table without it costs nothing : what the settings say is read once, with the table ([`super::context`]).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use am_value::js::value::{get_in, is_nullish, is_truthy, to_text};
use bson::{Bson, Document, doc};

use super::hooks::Query;
use super::{context, deep, pipeline, schema};
use crate::app::App;
use crate::consts::status;
use crate::error::{Outcome, Thrown};
use crate::request::{ApiRequest, Common, Internals};
use crate::security::api_family;

/// The names of the settings.
pub(crate) const ROW_ACCESS: &str = "rowAccess";
/// See [`ROW_ACCESS`].
pub(crate) const ROW_OWNER: &str = "rowOwner";
/// Everybody who may call an API of the table may read all of its rows.
pub(crate) const SHARED: &str = "shared";
/// Each person reaches their own rows only.
pub(crate) const OWNER: &str = "owner";

/// What the settings of a table say of its owner, or what is wrong with them : the APIs answer nobody then.
pub(crate) type Declared = Result<RowOwner, String>;

/// Whose a row is (`rowOwner`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RowOwner {
    /// The column of the table which holds the person, or the key of the row it hangs on (`through`).
    pub(crate) column: String,
    /// The tables on the way to the rows of the person, the one persons own first.
    pub(crate) way: Vec<Step>,
    /// With `through` : the column which says who wrote a row. The person is written into it.
    pub(crate) author: Option<String>,
    /// The field of the token which is the person : `authAMDB._id`.
    pub(crate) identity: String,
    /// The persons who reach every row.
    pub(crate) everybody: Vec<Everybody>,
}

/// A table on the way to the rows of the person.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Step {
    /// The table, in the instance and the database of the table of the settings when none are named.
    pub(crate) instance: Option<String>,
    pub(crate) database: Option<String>,
    pub(crate) table: String,
    /// The column a row is found by : the person on the first table, the key of a row of the table before on the others.
    pub(crate) by: String,
    /// The column whose values the next table holds : the primary key when none is named.
    pub(crate) key: Option<String>,
}

/// Persons who reach every row, by a field of their token.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Everybody {
    pub(crate) field: String,
    pub(crate) values: Vec<Bson>,
}

/// What the settings of a table say. `None` : nothing of an owner.
pub(crate) fn declared(settings: &Document) -> Option<Declared> {
    let access = settings.get(ROW_ACCESS).filter(|access| !is_nullish(access))?;
    match access.as_str() {
        Some(SHARED) => None,
        Some(OWNER) => Some(RowOwner::of(settings.get(ROW_OWNER))),
        _ => Some(Err(format!("rowAccess is '{SHARED}' or '{OWNER}', not {}.", am_value::json::to_string(access)))),
    }
}

fn text(document: &Document, name: &str) -> Option<String> {
    let text = document.get(name)?.as_str()?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// `authAMDB._id` : a token, and a field of what it says.
fn field_of_a_token(document: &Document, name: &str) -> Result<String, String> {
    let field = text(document, name).ok_or_else(|| format!("rowOwner names no {name}, ex : 'authAMDB._id'."))?;
    let mut parts = field.split('.');
    let is_a_token = parts.next().is_some_and(|token| token.len() > 4 && token.starts_with("auth"));
    if is_a_token && parts.clone().count() > 0 && parts.all(|part| !part.is_empty()) {
        Ok(field)
    } else {
        Err(format!("rowOwner : {name} is a field of the token of a person, ex : 'authAMDB._id', not '{field}'."))
    }
}

impl RowOwner {
    /// The columns of the table it names.
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        [Some(&self.column), self.author.as_ref()].into_iter().flatten().map(String::as_str)
    }

    /// The owner as the settings write it.
    ///
    /// # Errors
    ///
    /// What is missing or can not be read, for who writes the settings.
    pub(crate) fn of(given: Option<&Bson>) -> Declared {
        let Some(given) = given.and_then(Bson::as_document) else {
            return Err("rowAccess 'owner' needs rowOwner, ex : { column: 'customer_id', identity: 'authAMDB._id' }."
                .to_owned());
        };
        let identity = field_of_a_token(given, "identity")?;
        let (column, way) = match (text(given, "column"), given.get("through").filter(|through| !is_nullish(through))) {
            (Some(column), None) => (column, Vec::new()),
            (None, Some(through)) => Self::way(through)?,
            (Some(_), Some(_)) => return Err("rowOwner names column or through, not both.".to_owned()),
            (None, None) => return Err("rowOwner names neither column nor through.".to_owned()),
        };
        let rules: Vec<&Bson> = match given.get("everybody") {
            Some(Bson::Array(rules)) => rules.iter().collect(),
            Some(rule) if !is_nullish(rule) => vec![rule],
            _ => Vec::new(),
        };
        let mut everybody = Vec::new();
        for rule in rules {
            let rule = rule.as_document().ok_or("rowOwner : everybody is { field, values }.")?;
            let values = rule.get_array("values").cloned().unwrap_or_default();
            if values.is_empty() || values.iter().any(|value| to_text(value).trim().is_empty()) {
                return Err("rowOwner : everybody names the values of its field, ex : { field: 'authAMDB.user_type', values: ['ROOT'] }.".to_owned());
            }
            everybody.push(Everybody { field: field_of_a_token(rule, "field")?, values });
        }
        Ok(Self { column, way, author: text(given, "authorColumn"), identity, everybody })
    }

    /// `through` : the table the rows hang on, or the tables on the way, from the closest to the one persons own.
    fn way(through: &Bson) -> Result<(String, Vec<Step>), String> {
        const EXAMPLE: &str = "ex : { column: 'ticket_id', table: 'tickets', ownerColumn: 'user_id' }.";
        let steps: Vec<&Document> = match through {
            Bson::Array(steps) => steps.iter().filter_map(Bson::as_document).collect(),
            Bson::Document(step) => vec![step],
            _ => Vec::new(),
        };
        let mut way = Vec::new();
        let last = steps.len().checked_sub(1).ok_or_else(|| format!("rowOwner : through names a table, {EXAMPLE}"))?;
        for (at, step) in steps.iter().enumerate() {
            let table = text(step, "table").or_else(|| text(step, "collection"));
            // The rows of a table are found by the link of the table after it, the first one's by the person.
            let by = if at == last { text(step, "ownerColumn") } else { text(steps[at + 1], "column") };
            let (Some(table), Some(by)) = (table, by) else {
                return Err(format!("rowOwner : through names a table, its link and its owner, {EXAMPLE}"));
            };
            way.push(Step {
                instance: text(step, "instance"),
                database: text(step, "database"),
                table,
                by,
                key: text(step, "key"),
            });
        }
        let column = text(steps[0], "column")
            .ok_or_else(|| format!("rowOwner : through names the column of the link, {EXAMPLE}"))?;
        way.reverse();
        Ok((column, way))
    }

    /// The person of a token.
    fn person(&self, auth: &Document) -> Option<Bson> {
        get_in(auth, &self.identity)
            .filter(|me| !is_nullish(me) && !matches!(me, Bson::Document(_) | Bson::Array(_)))
            .map(plain)
            .filter(|me| me.as_str() != Some(""))
    }

    /// What these settings look at in the tokens of a caller, and nothing else of them : enough to say later whose rows the
    /// caller reaches, by [`reach_of`].
    ///
    /// # Errors
    ///
    /// Tokens without a person (401), of a caller who does not reach every row.
    pub(crate) fn looked_at(&self, auth: &Document) -> Outcome<Document> {
        if !self.is_for_everybody(auth) && self.person(auth).is_none() {
            return Err(no_person());
        }
        let mut looked_at = Document::new();
        for field in std::iter::once(&self.identity).chain(self.everybody.iter().map(|rule| &rule.field)) {
            if let Some(value) = get_in(auth, field) {
                write(&mut looked_at, field, &plain(value))?;
            }
        }
        Ok(looked_at)
    }

    /// Whether the person of a token reaches every row.
    pub(super) fn is_for_everybody(&self, auth: &Document) -> bool {
        self.everybody.iter().any(|rule| {
            let Some(held) = get_in(auth, &rule.field) else { return false };
            // A column of groups holds a list, or a text with commas.
            let held: Vec<String> = match held {
                Bson::Array(items) => items.iter().map(to_text).collect(),
                Bson::Null | Bson::Undefined => Vec::new(),
                other => to_text(other).split(',').map(|part| part.trim().to_owned()).collect(),
            };
            rule.values.iter().any(|value| held.contains(&to_text(value)))
        })
    }
}

/// A value as a filter and a row take it : an id is its text, which gets the type of its column where the others do.
fn plain(value: &Bson) -> Bson {
    match value {
        Bson::ObjectId(id) => Bson::String(id.to_hex()),
        other => other.clone(),
    }
}

pub(super) fn refused(message: impl Into<String>) -> Thrown {
    Thrown::Errors(vec![doc! { "code": status::FORBIDDEN, "message": message.into() }])
}

/// The owner the settings name.
///
/// # Errors
///
/// Settings which can not be read (500) : the APIs of the table answer nobody.
pub(crate) fn read(declared: &Declared) -> Outcome<&RowOwner> {
    declared.as_ref().map_err(|problem| {
        let message =
            format!("The settings of this table say whose its rows are in a way which can not be read : {problem}");
        Thrown::Errors(vec![doc! { "code": status::INTERNAL_SERVER_ERROR, "message": message }])
    })
}

fn no_person() -> Thrown {
    Thrown::Errors(vec![doc! { "code": status::UNAUTHORIZED, "message": "A person token is required for this API." }])
}

/// Which rows of a table a caller reaches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reach {
    /// All of them.
    Every,
    /// The ones of this person, as a text.
    Of(String),
    /// None : its tokens name nobody.
    None,
}

/// Which rows of a table a caller reaches, by what its tokens say, or by what was kept of them ([`RowOwner::looked_at`]).
pub(crate) fn reach_of(owner: &RowOwner, auth: &Document) -> Reach {
    if owner.is_for_everybody(auth) {
        return Reach::Every;
    }
    owner.person(auth).map_or(Reach::None, |me| Reach::Of(to_text(&me)))
}

/// The person whose rows alone the request of a caller reaches : what it is answered is of nobody else. `None` for a table without
/// an owner, for the calls of code and of API Maker itself, and for a person who reaches every row, as in [`scope`].
pub(crate) fn person_of(am: &Common) -> Option<String> {
    let owner = am.hooks.row_owner.as_deref()?.as_ref().ok()?;
    match reach_of(owner, &am.auth) {
        Reach::Of(me) if am.internals.serves_a_caller() => Some(me),
        _ => None,
    }
}

/// What one request is limited to.
#[derive(Debug, Clone)]
pub(super) struct Scope {
    declared: Arc<Declared>,
    /// The person.
    me: Bson,
    /// With `through` : the keys of the rows the rows of the person hang on.
    keys: Vec<Bson>,
    /// The condition.
    find: Document,
}

/// What the request of a caller is limited to by the settings of its table. `None` for a table without an owner, for the
/// calls of code and of API Maker itself, and for a person who reaches every row.
///
/// # Errors
///
/// No person (401), settings which can not be read (500), and what reading the rows the others hang on throws.
pub(super) async fn scope(app: &Arc<App>, am: &Common) -> Outcome<Option<Scope>> {
    let Some(declared) = am.hooks.row_owner.clone() else { return Ok(None) };
    if !am.internals.serves_a_caller() {
        return Ok(None);
    }
    let owner = read(&declared)?;
    if owner.is_for_everybody(&am.auth) {
        return Ok(None);
    }
    let me = owner.person(&am.auth).ok_or_else(no_person)?;
    let mut keys = vec![me.clone()];
    for step in &owner.way {
        keys = keys_of(app, am, step, &keys).await?;
        if keys.is_empty() {
            break;
        }
    }
    let find = if owner.way.is_empty() {
        doc! { &owner.column: me.clone() }
    } else {
        doc! { &owner.column: { "$in": keys.clone() } }
    };
    Ok(Some(Scope { declared: Arc::clone(&declared), me, keys, find }))
}

/// Where a table is : the tables on the way are there too, unless the settings name another place.
#[derive(Debug, Clone)]
pub(crate) struct Place<'a> {
    pub(crate) api_path: &'a str,
    pub(crate) instance: &'a str,
    pub(crate) database: &'a str,
}

/// The rows of a table on the way which `asked` picks, with the name of the column their key is in.
async fn rows_of(
    app: &Arc<App>,
    place: &Place<'_>,
    step: &Step,
    internals: Internals,
    asked: impl FnOnce(&str) -> Document + Send,
) -> Outcome<(String, Vec<Bson>)> {
    let instance = step.instance.as_deref().unwrap_or(place.instance);
    let database = step.database.as_deref().unwrap_or(place.database);
    let table = deep::Table { api_path: place.api_path, instance, database, collection: &step.table };
    let of_table = context::schema(app, place.api_path, instance, database, &step.table).await?;
    let key = step
        .key
        .clone()
        .or_else(|| of_table.as_deref().and_then(schema::primary_key))
        .unwrap_or_else(|| "_id".to_owned());
    let asked = deep::Asked { headers: Document::new(), body: asked(&key), with_schema: of_table.is_some(), internals };
    let rows = deep::query_table(app, &table, asked).await?;
    Ok((key, rows))
}

/// A call API Maker makes itself, to read which rows belong to whom.
fn by_itself() -> Internals {
    Internals {
        is_internal_api_call: true,
        skip_hook_execution: true,
        skip_api_access_check: true,
        ..Internals::default()
    }
}

/// The keys of the rows of a table on the way which are found by `values`. An answer which is kept goes by that table too.
async fn keys_of(app: &Arc<App>, am: &Common, step: &Step, values: &[Bson]) -> Outcome<Vec<Bson>> {
    let place = Place {
        api_path: am.base_param("apiPath"),
        instance: am.base_param("instanceName"),
        database: am.base_param("dbEnvironment"),
    };
    let internals = crate::cache::rows_for(am, Internals { sender: am.internals.sender, ..by_itself() });
    let asked = |key: &str| doc! { "find": { &step.by: { "$in": values } }, "select": key };
    let (key, rows) = rows_of(app, &place, step, internals, asked).await?;
    let mut seen = HashSet::new();
    let keys = rows.iter().filter_map(|row| row.as_document()?.get(&key)).filter(|key| !is_nullish(key)).map(plain);
    Ok(keys.filter(|key| seen.insert(to_text(key))).collect())
}

/// The persons whose rows hang on rows of another table (`through`), by what these rows say of the row they hang on : the tables
/// of the way are asked from the closest to the one persons own. Both as texts. A link to no row of a person leads to nobody.
///
/// # Errors
///
/// What reading the tables throws.
pub(crate) async fn persons_by_link(
    app: &Arc<App>,
    place: &Place<'_>,
    owner: &RowOwner,
    links: &[Bson],
) -> Outcome<HashMap<String, Vec<String>>> {
    // Where each link leads so far.
    let mut leads: HashMap<String, Vec<Bson>> =
        links.iter().map(plain).map(|link| (to_text(&link), vec![link])).collect();
    for step in owner.way.iter().rev() {
        let mut seen = HashSet::new();
        let values: Vec<Bson> = leads.values().flatten().filter(|value| seen.insert(to_text(value))).cloned().collect();
        if values.is_empty() {
            break;
        }
        let asked = |key: &str| doc! { "find": { key: { "$in": &values } }, "select": { key: 1, &step.by: 1 } };
        let (key, rows) = rows_of(app, place, step, by_itself(), asked).await?;
        let mut next: HashMap<String, Vec<Bson>> = HashMap::new();
        for row in rows.iter().filter_map(Bson::as_document) {
            if let (Some(at), Some(by)) = (value_at(row, &key), value_at(row, &step.by))
                && !is_nullish(by)
            {
                next.entry(to_text(at)).or_default().push(plain(by));
            }
        }
        for led in leads.values_mut() {
            *led = led.iter().filter_map(|value| next.get(&to_text(value))).flatten().cloned().collect();
        }
    }
    Ok(leads.into_iter().map(|(link, persons)| (link, persons.iter().map(to_text).collect())).collect())
}

impl Scope {
    /// The condition the rows of the person meet.
    pub(super) fn condition(&self) -> &Document {
        &self.find
    }

    /// The condition the rows of the person meet, for a pipeline of another table which reads them. A value of the person is a
    /// text : one which reads as an id stands for the id and for the text.
    pub(super) fn seen_rows(&self) -> Document {
        let mut find = self.find.clone();
        super::read::ids_as_both(&mut find);
        find
    }

    /// Always one which was read : [`scope`] gives no other.
    fn owner(&self) -> &RowOwner {
        match &*self.declared {
            Ok(owner) => owner,
            Err(_) => unreachable!("a scope is made of settings which can be read"),
        }
    }

    fn is_through(&self) -> bool {
        !self.owner().way.is_empty()
    }

    /// Limits the request of an API to the rows of the person : its filter, and what it writes. Doing it once more changes
    /// nothing.
    ///
    /// # Errors
    ///
    /// What can not be limited, and a row which is written for somebody else (403).
    pub(super) fn on(&self, request: &mut ApiRequest, api: &str, query: &mut Query<'_>) -> Outcome<()> {
        match api_family(api) {
            Some("QUERY_FIND") => {
                let mut upsert = false;
                if let Query::Read(read) = query {
                    self.narrow(read);
                    upsert = read.get("upsert").is_some_and(is_truthy);
                }
                if api.ends_with("PUT_UPDATE_BY_ID") {
                    self.change(&mut request.body, upsert)
                } else if api.ends_with("PUT_REPLACE_BY_ID") {
                    self.rows(&mut request.body)
                } else {
                    Ok(())
                }
            }
            Some("BODY_FIND") => match &mut request.body {
                Bson::Document(body) => self.on_body(api, body),
                _ => Ok(()),
            },
            Some("STAMP_OWNER") => {
                if !is_truthy(&request.body) {
                    request.body = Bson::Document(Document::new());
                }
                self.rows(&mut request.body)
            }
            _ if api.ends_with("_AGGREGATE") => self.pipeline(&mut request.body),
            _ => {
                if let Query::Read(read) = query {
                    self.narrow(read);
                }
                Ok(())
            }
        }
    }

    /// [`Self::on`] for an API whose filter is in its body.
    pub(super) fn on_body(&self, api: &str, body: &mut Document) -> Outcome<()> {
        let is_empty =
            body.get("find").is_none_or(|find| !is_truthy(find) || find.as_document().is_some_and(Document::is_empty));
        // Leaving the filter out removes nothing : the API says so, and not the rows of the person.
        if is_empty && api.ends_with("POST_QUERY_DELETE") {
            return Ok(());
        }
        self.narrow(body);
        if api.ends_with("UPDATE_MANY")
            && let Some(changes) = body.get_mut("updateData")
        {
            self.change(changes, false)?;
        }
        if api.ends_with("ARRAY_OPERATIONS")
            && let Ok(operations) = body.get_array("operations")
        {
            operations.iter().filter_map(Bson::as_document).try_for_each(|operation| self.list_operation(operation))?;
        }
        Ok(())
    }

    /// The condition beside the ones the caller asks for.
    fn narrow(&self, holder: &mut Document) {
        let scope = am_value::json::document_to_string(&self.find);
        let is_scope = |find: &Bson| am_value::json::to_string(find) == scope;
        let asked = holder.get("find").filter(|find| is_truthy(find));
        let find = match asked {
            Some(find) if is_scope(find) => return,
            Some(Bson::Document(find)) if find.is_empty() => self.find.clone(),
            Some(Bson::Document(find)) if find.get_array("$and").is_ok_and(|all| all.iter().any(is_scope)) => return,
            Some(find) => doc! { "$and": [find.clone(), self.find.clone()] },
            None => self.find.clone(),
        };
        holder.insert("find", find);
    }

    /// The rows of a save : each one is the person's.
    fn rows(&self, body: &mut Bson) -> Outcome<()> {
        match body {
            Bson::Array(rows) => rows.iter_mut().try_for_each(|row| match row {
                Bson::Document(row) => self.columns(row, true),
                _ => Ok(()),
            }),
            Bson::Document(row) => self.columns(row, true),
            _ => Ok(()),
        }
    }

    /// The columns of an update : a row stays the person's.
    fn change(&self, changes: &mut Bson, inserts: bool) -> Outcome<()> {
        match changes {
            Bson::Document(changes) if changes.keys().any(|key| key.starts_with('$')) => {
                self.operators(changes)?;
                let names_link = |of: &str| changes.get_document(of).is_ok_and(|of| touches(of, &self.owner().column));
                if inserts && self.is_through() && !names_link("$set") && !names_link("$setOnInsert") {
                    return Err(self.not_yours());
                }
                Ok(())
            }
            Bson::Document(changes) => self.columns(changes, inserts),
            // A pipeline works its values out in the database.
            Bson::Array(stages) if !stages.is_empty() => Err(refused(
                "An update by a pipeline can not be limited to your own rows : send the columns to change.",
            )),
            _ => Ok(()),
        }
    }

    /// The columns of a row : the person in the one which says whose it is, or a row of theirs in the one which says what it
    /// hangs on. A row which is `new` has to say it.
    fn columns(&self, row: &mut Document, new: bool) -> Outcome<()> {
        let owner = self.owner();
        if self.is_through() {
            if new || touches(row, &owner.column) {
                let link =
                    value_at(row, &owner.column).and_then(|link| self.own(link)).ok_or_else(|| self.not_yours())?;
                write(row, &owner.column, &link)?;
            }
            if let Some(author) = &owner.author
                && (new || touches(row, author))
            {
                write(row, author, &self.me)?;
            }
            return Ok(());
        }
        if new || touches(row, &owner.column) { write(row, &owner.column, &self.me) } else { Ok(()) }
    }

    /// The operators of an update of MongoDB : `$set` and `$setOnInsert` write the person, the others leave the columns
    /// which say whose a row is alone.
    fn operators(&self, changes: &mut Document) -> Outcome<()> {
        let owner = self.owner();
        let kept: Vec<&str> =
            [Some(&owner.column), owner.author.as_ref()].into_iter().flatten().map(String::as_str).collect();
        for (operator, fields) in changes.iter_mut().filter(|(operator, _)| operator.starts_with('$')) {
            let Bson::Document(fields) = fields else { continue };
            if operator == "$set" || operator == "$setOnInsert" {
                self.columns(fields, false)?;
                continue;
            }
            let renames = |column: &str| {
                operator == "$rename" && fields.values().any(|to| to.as_str().is_some_and(|to| overlaps(to, column)))
            };
            if let Some(column) = kept.iter().find(|column| touches(fields, column) || renames(column)) {
                return Err(refused(format!("\"{column}\" says whose a row is : {operator} can not change it.")));
            }
        }
        Ok(())
    }

    /// An operation on the lists of the rows : none on the column which says whose a row is.
    fn list_operation(&self, operation: &Document) -> Outcome<()> {
        let owner = self.owner();
        let path = operation.get("path").map(to_text).unwrap_or_default();
        let set = operation.get_document("dataToSet").ok();
        for column in [Some(&owner.column), owner.author.as_ref()].into_iter().flatten() {
            if overlaps(&path, column) || set.is_some_and(|set| touches(set, column)) {
                return Err(refused(format!(
                    "\"{column}\" says whose a row is : an array operation can not change it."
                )));
            }
        }
        if self.is_through() && operation.get("upsert").is_some_and(is_truthy) {
            return Err(refused("An array operation can not insert a row here : save it first."));
        }
        Ok(())
    }

    /// The pipeline of an aggregation : it starts from the rows of the person, and reads no other collection.
    fn pipeline(&self, body: &mut Bson) -> Outcome<()> {
        let Bson::Array(stages) = body else { return Ok(()) };
        let documents: Vec<Document> = stages.iter().filter_map(Bson::as_document).cloned().collect();
        if !pipeline::read_by(&documents).is_empty() || pipeline::written_by(&documents).is_some() {
            return Err(refused(
                "An aggregation which reads or writes another collection can not be limited to your own rows.",
            ));
        }
        // A stage which has to be the first one reads more than rows of the collection, or finds them by itself. (A search of
        // text is a condition : the one of the person goes beside it.)
        if let Some(stage) =
            documents.iter().flat_map(Document::keys).find(|stage| pipeline::First::of(stage).is_some())
        {
            return Err(refused(format!("The stage {stage} can not be limited to your own rows.")));
        }
        if let Some(matching) =
            stages.first_mut().and_then(Bson::as_document_mut).and_then(|stage| stage.get_mut("$match"))
        {
            let mut holder = doc! { "find": std::mem::take(matching) };
            self.narrow(&mut holder);
            *matching = holder.remove("find").unwrap_or(Bson::Null);
        } else {
            stages.insert(0, Bson::Document(doc! { "$match": self.find.clone() }));
        }
        Ok(())
    }

    /// The key of a row of the person a link names, as its table holds it.
    fn own(&self, link: &Bson) -> Option<Bson> {
        if is_nullish(link) || matches!(link, Bson::Document(_) | Bson::Array(_)) {
            return None;
        }
        let link = to_text(&plain(link));
        self.keys.iter().find(|key| to_text(key) == link).cloned()
    }

    fn not_yours(&self) -> Thrown {
        let owner = self.owner();
        let table = owner.way.last().map_or("", |step| step.table.as_str());
        refused(format!("\"{}\" does not name a row of \"{table}\" which is yours.", owner.column))
    }
}

/// Whether two paths of columns are the same, or one is a part of the other : `address`, `address.city`.
pub(super) fn overlaps(a: &str, b: &str) -> bool {
    let is_below = |of: &str, below: &str| below.strip_prefix(of).is_some_and(|rest| rest.starts_with('.'));
    a == b || is_below(a, b) || is_below(b, a)
}

/// Whether a row, or the fields of an operator, write a column, or something it is a part of.
pub(super) fn touches(row: &Document, column: &str) -> bool {
    row.keys().any(|key| overlaps(key, column))
}

/// The value a row gives a column : by its name as it is, or by its path.
fn value_at<'a>(row: &'a Document, column: &str) -> Option<&'a Bson> {
    row.get(column).or_else(|| {
        column
            .match_indices('.')
            .find_map(|(at, _)| value_at(row.get(&column[..at])?.as_document()?, &column[at + 1..]))
    })
}

/// Writes a column of a row, whatever the row says of it : in the place the row has it (`address.city`, `address: { city }`),
/// else as a nested row.
fn write(row: &mut Document, column: &str, value: &Bson) -> Outcome<()> {
    // `address.city.name` : written through a part of the column, it would no longer be what the filter asks for.
    if row.keys().any(|key| key != column && overlaps(key, column) && key.len() > column.len()) {
        return Err(refused(format!("\"{column}\" says whose a row is : a part of it can not be written.")));
    }
    if row.contains_key(column) {
        row.insert(column, value.clone());
        return Ok(());
    }
    for (at, _) in column.match_indices('.') {
        let (above, below) = (&column[..at], &column[at + 1..]);
        match row.get_mut(above) {
            None => {}
            Some(Bson::Document(inner)) => return write(inner, below, value),
            Some(_) => {
                return Err(refused(format!(
                    "\"{column}\" says whose a row is : \"{above}\" can not be written over."
                )));
            }
        }
    }
    match column.split_once('.') {
        Some((first, rest)) => {
            let mut inner = Document::new();
            write(&mut inner, rest, value)?;
            row.insert(first, inner);
        }
        None => {
            row.insert(column, value.clone());
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "row_owner_tests.rs"]
mod tests;
