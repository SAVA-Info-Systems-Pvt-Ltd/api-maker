//! What a client of the web socket event of an API of a table is told of an answer of that API.
//!
//! An answer is made for its caller : an application which reads every row, another person, code of the account. A client of
//! the event is told what its own call would have been answered of it : the rows of its person, where the settings of the
//! table say whose its rows are ([`super::row_owner`]), and the columns the groups of its API user let it read
//! ([`super::columns`]).
//!
//! Both are looked at when the clients are told, with the settings and the groups as they are then. A registration says who its
//! client is ([`who`]), and nothing of what it may read.
//!
//! An answer which does not say whose its rows are (how many rows were changed, rows without the column which says it) tells a
//! person that the API was called, without what it answered. (The call of another person tells nothing : it reached their own
//! rows only.)

use std::collections::HashMap;
use std::sync::Arc;

use am_value::js::value::{is_nullish, to_text};
use bson::{Bson, Document, doc};
use tokio::sync::OnceCell;

use super::columns::{self, Sending};
use super::context::{self, Context, Names};
use super::row_owner::{self, Reach, RowOwner};
use crate::app::{App, collection};
use crate::consts::{AccessType, InstanceApi, InstanceApiKind as K};
use crate::error::Outcome;
use crate::request::ApiUser;
use crate::ws::keys::{Event, WHO};

/// What a registration says of its client ([`who`]) : the API user, by its `guid`.
const API_USER: &str = "apiUser";
/// And what the settings of the table look at in the token of its person ([`RowOwner::looked_at`]).
const AUTH: &str = "auth";

/// What a client is told of the rows of an answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// All of them, as they are.
    All,
    /// These, in the place of the ones of the answer.
    Rows(Vec<Bson>),
    /// That the API was called, and nothing of what it answered.
    Happened,
    /// Nothing : it is not told that the API was called.
    Nothing,
}

/// Who a client is, as its registration for the event of an API of a table says it : its API user, and its person as far as
/// the settings of the table ask for one.
///
/// # Errors
///
/// What the calls of the client would be answered : a table whose rows belong to persons, and a client without a token of one
/// (401), or settings which can not be read (500). And what reading the settings throws.
pub(crate) async fn who(
    app: &App,
    api_path: &str,
    event: &Event,
    api_user: &Document,
    auth: &Document,
) -> Outcome<Document> {
    let mut who = doc! { API_USER: api_user.get("guid").cloned().unwrap_or(Bson::Null) };
    let table = table_of(app, api_path, event).await?;
    if let Some(declared) = table.as_ref().and_then(|table| table.row_owner.as_deref()) {
        who.insert(AUTH, row_owner::read(declared)?.looked_at(auth)?);
    }
    Ok(who)
}

/// What is known of the table of an event. `None` for an API which is none of a table.
async fn table_of(app: &App, api_path: &str, event: &Event) -> Outcome<Option<Arc<Context>>> {
    let Some(kind) = InstanceApi::of_id(&event.api_name) else { return Ok(None) };
    let instance = event.instance.as_str();
    let names = Names { api_path, instance, database: &event.database, collection: &event.table };
    context::resolve_kept(app, names, kind).await.map(Some)
}

/// The answer of one call of an API of a table, for the clients of its event. What the clients have in common is looked up once,
/// with the first one which needs it.
#[derive(Debug)]
pub(crate) struct Answer<'a> {
    app: &'a Arc<App>,
    event: &'a Event,
    /// The path of the account.
    api_path: &'a str,
    /// The person whose rows alone the call reached ([`row_owner::person_of`]).
    person: Option<&'a str>,
    table: OnceCell<Option<Arc<Context>>>,
    owners: OnceCell<Owners>,
    api_users: tokio::sync::Mutex<HashMap<String, Option<Arc<ApiUser>>>>,
}

impl<'a> Answer<'a> {
    pub(crate) fn of(app: &'a Arc<App>, event: &'a Event, api_path: &'a str, person: Option<&'a str>) -> Self {
        Self {
            app,
            event,
            api_path,
            person,
            table: OnceCell::new(),
            owners: OnceCell::new(),
            api_users: tokio::sync::Mutex::default(),
        }
    }

    /// What the client which registered this is told of the rows of the answer.
    pub(crate) async fn heard_by(&self, registered: &Document, answered: &[Bson]) -> Heard {
        let table = self.table.get_or_init(|| async {
            let table = table_of(self.app, self.api_path, self.event).await;
            table.unwrap_or_else(|thrown| {
                tracing::warn!(error = ?thrown, api = %self.event.api_name, "what the clients of an event may read is not known");
                None
            })
        });
        let (Some(table), Some(kind)) = (table.await, InstanceApi::of_id(&self.event.api_name)) else {
            return Heard::Happened;
        };
        let who = registered.get_document(WHO).ok();
        let heard = match table.row_owner.as_deref() {
            None => Heard::All,
            // The APIs of a table whose settings can not be read answer nobody.
            Some(Err(_)) => return Heard::Nothing,
            Some(Ok(owner)) => match who.and_then(|who| who.get_document(AUTH).ok()) {
                Some(auth) => self.of_reach(owner, &row_owner::reach_of(owner, auth), kind.kind, answered).await,
                // The settings say whose the rows are since the client registered : who it is was not asked.
                None => return Heard::Nothing,
            },
        };
        let is_public = table.api.as_ref().is_some_and(|api| api.access_type == AccessType::Public);
        let (Some(schema), Some(api_user), false) =
            (table.schema.as_deref(), who.and_then(|who| who.get_str(API_USER).ok()), is_public)
        else {
            return heard;
        };
        match self.api_user(api_user).await {
            Some(api_user) => without_hidden(&api_user, table, schema, kind.kind, heard, answered),
            // It is not there any more : its clients are about to be closed.
            None => Heard::Nothing,
        }
    }

    /// The rows of the answer a client is told of by whose they are.
    async fn of_reach(&self, owner: &RowOwner, reach: &Reach, kind: K, answered: &[Bson]) -> Heard {
        let me = match reach {
            Reach::Every => return Heard::All,
            Reach::None => return Heard::Nothing,
            Reach::Of(me) => me,
        };
        // A call which reached the rows of one person : what it was answered is theirs, whatever columns it asked for.
        if self.person == Some(me.as_str()) {
            return Heard::All;
        }
        let owners = self.owners.get_or_init(|| async {
            let Some(rows) = rows_in(kind, answered) else { return Owners::default() };
            let links = rows.iter().map(|row| links_of(row, &owner.column)).collect::<Vec<_>>();
            if owner.way.is_empty() {
                return Owners::of(&links, |link| vec![link.to_owned()]);
            }
            let values: Vec<Bson> = links.iter().flatten().flatten().map(|link| Bson::String(link.clone())).collect();
            let place = row_owner::Place {
                api_path: self.api_path,
                instance: &self.event.instance,
                database: &self.event.database,
            };
            match row_owner::persons_by_link(self.app, &place, owner, &values).await {
                Ok(persons) => Owners::of(&links, |link| persons.get(link).cloned().unwrap_or_default()),
                Err(thrown) => {
                    tracing::warn!(error = ?thrown, table = %self.event.table, "whose the rows of an event are is not known");
                    Owners::default()
                }
            }
        });
        let owners = owners.await;
        match owners.rows.get(me) {
            Some(places) => Heard::Rows(only(kind, answered, places)),
            // Every row says whose it is, or the call reached the rows of somebody else only.
            None if owners.says_all || self.person.is_some() => Heard::Nothing,
            None => Heard::Happened,
        }
    }

    /// The API user of a client with its groups, as they are now.
    async fn api_user(&self, guid: &str) -> Option<Arc<ApiUser>> {
        let mut known = self.api_users.lock().await;
        if let Some(api_user) = known.get(guid) {
            return api_user.clone();
        }
        let api_user = api_user_of(self.app, self.api_path, guid).await.unwrap_or_else(|thrown| {
            tracing::warn!(error = ?thrown, "the API user of a client of an event could not be read");
            None
        });
        known.insert(guid.to_owned(), api_user.clone());
        api_user
    }
}

async fn api_user_of(app: &App, api_path: &str, guid: &str) -> Outcome<Option<Arc<ApiUser>>> {
    let Some(account) = app.account_of_path(api_path).await? else { return Ok(None) };
    let user = account.get("_id").cloned().unwrap_or(Bson::Null);
    let filter = doc! { "guid": guid, "user": user.clone(), "active": true };
    let Some(document) = app.find_one(collection::API_USERS, filter).await? else { return Ok(None) };
    let groups = match document.get_array("groupNames") {
        Ok(names) if !names.is_empty() => {
            app.find(collection::GROUPS, doc! { "name": { "$in": names.clone() }, "user": user }).await?
        }
        _ => Arc::from(Vec::new()),
    };
    Ok(Some(Arc::new(ApiUser { document, groups })))
}

/// Whose the rows of an answer are. Nothing is known of it by default.
#[derive(Debug, Default, PartialEq)]
struct Owners {
    /// The places of the rows of each person.
    rows: HashMap<String, Vec<usize>>,
    /// Whether every row says whose it is.
    says_all: bool,
}

impl Owners {
    /// By what each row holds in the column of its owner, and the persons that leads to.
    fn of(links: &[Option<Vec<String>>], persons: impl Fn(&str) -> Vec<String>) -> Self {
        let mut owners = Self { rows: HashMap::new(), says_all: true };
        for (at, links) in links.iter().enumerate() {
            let Some(links) = links else {
                owners.says_all = false;
                continue;
            };
            for person in links.iter().flat_map(|link| persons(link)) {
                let places = owners.rows.entry(person).or_default();
                // A row two links of which lead to one person is told once.
                if places.last() != Some(&at) {
                    places.push(at);
                }
            }
        }
        owners
    }
}

/// The names of the rows, of how many they are and of their ids in an answer which holds more than rows.
fn listed_as(kind: K) -> Option<(&'static str, &'static str, Option<&'static str>)> {
    match kind {
        K::UpdateMany => Some(("updatedRows", "updatedRowsCount", None)),
        K::QueryDelete => Some(("deletedRows", "deletedRowsCount", Some("ids"))),
        _ => None,
    }
}

/// The rows of the table an answer holds. `None` for one which holds none : a number of rows, values, what a pipeline makes.
fn rows_in(kind: K, answered: &[Bson]) -> Option<&[Bson]> {
    if matches!(kind, K::Count | K::Distinct | K::DistinctQuery | K::Aggregate) {
        return None;
    }
    match listed_as(kind) {
        Some((rows, ..)) => answered.first()?.as_document()?.get_array(rows).ok().map(Vec::as_slice),
        None => Some(answered),
    }
}

/// What a row holds in a column, as texts : a list stands for its items, as in the filter of a database of documents. `None` for
/// a row which does not say it : the call did not select the column, or put the row it refers to in its place (`deep`). An empty
/// row stands for an answer without rows, and is nobody's.
fn links_of(row: &Bson, column: &str) -> Option<Vec<String>> {
    fn hold(value: &Bson, path: &str, held: &mut Vec<String>) -> bool {
        match value {
            Bson::Document(row) => {
                let below = |(at, _): (usize, &str)| Some((row.get(&path[..at])?, &path[at + 1..]));
                match row.get(path) {
                    Some(value) => end(value, held),
                    None => path.match_indices('.').filter_map(below).any(|(value, rest)| hold(value, rest, held)),
                }
            }
            Bson::Array(items) => {
                let mut found = false;
                for item in items {
                    found |= hold(item, path, held);
                }
                found
            }
            _ => false,
        }
    }
    fn end(value: &Bson, held: &mut Vec<String>) -> bool {
        match value {
            Bson::Undefined | Bson::Document(_) => false,
            Bson::Array(items) => {
                let mut says = true;
                for item in items {
                    says &= end(item, held);
                }
                says
            }
            value => {
                held.extend((!is_nullish(value)).then(|| to_text(value)));
                true
            }
        }
    }
    let mut held = Vec::new();
    let is_empty = row.as_document().is_some_and(Document::is_empty);
    (hold(row, column, &mut held) || is_empty).then_some(held)
}

/// The answer with these rows of it only.
fn only(kind: K, answered: &[Bson], places: &[usize]) -> Vec<Bson> {
    let picked = |rows: &[Bson]| places.iter().filter_map(|at| rows.get(*at)).cloned().collect::<Vec<Bson>>();
    let rows = picked(rows_in(kind, answered).unwrap_or_default());
    let Some((name, count, ids)) = listed_as(kind) else { return rows };
    let mut told = doc! { count: i64::try_from(rows.len()).unwrap_or(i64::MAX), name: rows };
    let all = answered.first().and_then(Bson::as_document);
    if let Some((ids, Ok(all))) = ids.and_then(|ids| Some((ids, all?.get_array(ids)))) {
        told.insert(ids, picked(all));
    }
    vec![Bson::Document(told)]
}

/// Whether an answer holds how many rows a write took, and nothing else : it has no column anybody may not read.
fn is_count(answered: &[Bson]) -> bool {
    let only = |answer: &Document| answer.len() == 1 && answer.keys().all(|name| name.ends_with("RowsCount"));
    matches!(answered, [Bson::Document(answer)] if only(answer))
}

/// What is told without the columns the groups of an API user do not let it read.
fn without_hidden(
    api_user: &ApiUser,
    table: &Context,
    schema: &Document,
    kind: K,
    heard: Heard,
    answered: &[Bson],
) -> Heard {
    let instance = table.instance.as_deref().and_then(|instance| instance.get_str("name").ok()).unwrap_or_default();
    if columns::rules_of(Some(api_user), instance, schema).is_empty() {
        return heard;
    }
    let mut rows = match (heard, kind) {
        (Heard::All, _) if is_count(answered) => return Heard::All,
        // A number of rows too. (What a pipeline makes of columns has other names than they have.)
        (heard, K::Count) => return heard,
        (Heard::All | Heard::Rows(_), K::Aggregate) => return Heard::Happened,
        (Heard::All, _) => answered.to_vec(),
        (Heard::Rows(rows), _) => rows,
        (heard, _) => return heard,
    };
    let clean = |rows: &mut Bson| columns::of_table(Some(api_user), instance, schema, Sending::User, rows).is_ok();
    let is_clean = match listed_as(kind) {
        Some((name, ..)) => {
            match rows.first_mut().and_then(Bson::as_document_mut).and_then(|told| told.get_mut(name)) {
                Some(listed) => clean(listed),
                None => true,
            }
        }
        None => {
            let mut listed = Bson::Array(std::mem::take(&mut rows));
            let is_clean = clean(&mut listed);
            rows = listed.as_array_mut().map(std::mem::take).unwrap_or_default();
            is_clean
        }
    };
    if is_clean { Heard::Rows(rows) } else { Heard::Happened }
}

#[cfg(test)]
mod tests {
    use bson::bson;
    use bson::oid::ObjectId;

    use super::*;

    fn texts(of: &[&str]) -> Option<Vec<String>> {
        Some(of.iter().map(|text| (*text).to_owned()).collect())
    }

    fn rows(rows: Bson) -> Vec<Bson> {
        let Bson::Array(rows) = rows else { panic!("a list, not {rows}") };
        rows
    }

    #[test]
    fn a_row_says_whose_it_is_in_its_column() {
        let id = ObjectId::new();
        for (row, column, wanted) in [
            (doc! { "customer_id": 1, "total": 5 }, "customer_id", texts(&["1"])),
            (doc! { "customer_id": id }, "customer_id", texts(&[&id.to_hex()])),
            (doc! { "meta": { "owner": "a" } }, "meta.owner", texts(&["a"])),
            (doc! { "meta.owner": "a" }, "meta.owner", texts(&["a"])),
            (doc! { "readers": ["a", 2] }, "readers", texts(&["a", "2"])),
            (doc! { "members": [{ "id": 1 }, { "id": 2 }] }, "members.id", texts(&["1", "2"])),
            // Of nobody.
            (doc! { "customer_id": Bson::Null }, "customer_id", texts(&[])),
            (doc! { "readers": [] }, "readers", texts(&[])),
            (doc! {}, "customer_id", texts(&[])),
            // It does not say : the column was not asked for, the row it refers to stands in its place, it is a number of rows.
            (doc! { "total": 5 }, "customer_id", None),
            (doc! { "customer_id": { "id": 1, "name": "Diya" } }, "customer_id", None),
            (doc! { "savedRowsCount": 2 }, "customer_id", None),
        ] {
            assert_eq!(links_of(&Bson::from(row.clone()), column), wanted, "{row} {column}");
        }
        assert_eq!(links_of(&Bson::Int32(1), "customer_id"), None);
    }

    #[test]
    fn each_person_has_their_rows_of_an_answer() {
        let of = |links: &[Option<Vec<String>>]| Owners::of(links, |link| vec![link.to_owned()]);
        let owners = of(&[texts(&["1"]), texts(&["2", "1"]), texts(&[]), texts(&["2"])]);
        assert_eq!(owners.rows, HashMap::from([("1".to_owned(), vec![0, 1]), ("2".to_owned(), vec![1, 3])]));
        assert!(owners.says_all);
        let owners = of(&[None, texts(&["1"])]);
        assert_eq!((owners.rows.get("1"), owners.says_all), (Some(&vec![1]), false));
        assert_eq!(of(&[]), Owners { rows: HashMap::new(), says_all: true });
        // Rows which hang on others : two tickets of one person, and one which is not there any more.
        let person = |link: &str| if link == "gone" { Vec::new() } else { vec!["1".to_owned()] };
        let owners = Owners::of(&[texts(&["7", "8"]), texts(&["gone"])], person);
        assert_eq!((owners.rows, owners.says_all), (HashMap::from([("1".to_owned(), vec![0])]), true));
    }

    #[test]
    fn an_answer_holds_its_rows_where_its_api_puts_them() {
        let list = rows(bson!([{ "id": 1 }, { "id": 2 }, { "id": 3 }]));
        for kind in [K::GetAll, K::Query, K::BulkInsert, K::MasterSave, K::UpdateById, K::DeleteById] {
            assert_eq!(rows_in(kind, &list), Some(&list[..]), "{kind:?}");
            assert_eq!(only(kind, &list, &[0, 2]), rows(bson!([{ "id": 1 }, { "id": 3 }])), "{kind:?}");
        }
        // The rows an update of many changed, and how many of them are told.
        let changed = [bson!({ "updatedRowsCount": 3, "updatedRows": list.clone(), "took": "9ms" })];
        assert_eq!(rows_in(K::UpdateMany, &changed), Some(&list[..]));
        assert_eq!(
            only(K::UpdateMany, &changed, &[1]),
            [bson!({ "updatedRowsCount": (1_i64), "updatedRows": [{ "id": 2 }] })]
        );
        assert_eq!(rows_in(K::UpdateMany, &[bson!({ "updatedRowsCount": 3 })]), None);
        // The rows a removal took, with the ids of the ones which are told.
        let removed = [bson!({ "deletedRows": list, "deletedRowsCount": 3, "ids": [1, 2, 3] })];
        assert_eq!(
            only(K::QueryDelete, &removed, &[0, 2]),
            [bson!({ "deletedRowsCount": (2_i64), "deletedRows": [{ "id": 1 }, { "id": 3 }], "ids": [1, 3] })]
        );
        assert_eq!(rows_in(K::QueryDelete, &[bson!({ "deletedRowsCount": 3 })]), None);
        // What is no row of the table, whatever it looks like.
        for kind in [K::Count, K::Distinct, K::DistinctQuery, K::Aggregate] {
            assert_eq!(rows_in(kind, &[bson!({ "customer_id": 1 })]), None, "{kind:?}");
        }
        assert_eq!(rows_in(K::UpdateMany, &[]), None);
    }

    #[test]
    fn what_is_told_has_no_column_the_groups_hide() {
        let may = |read: bool| doc! { "allowRead": read, "allowWrite": true };
        let group = |columns: Document| {
            let group = doc! { "name": "some columns", "fields": { "db": { "shop": { "orders": columns } } } };
            ApiUser { document: Arc::default(), groups: Arc::from(vec![Arc::new(group)]) }
        };
        let table = Context { instance: Some(Arc::new(doc! { "name": "db" })), ..Context::default() };
        let schema = doc! { "databaseName": "shop", "collectionName": "orders" };
        let narrow = group(doc! { "id": may(true), "status": may(true), "cost": may(false) });
        let told = |api_user: &ApiUser, kind: K, heard: Heard, answered: &[Bson]| {
            without_hidden(api_user, &table, &schema, kind, heard, answered)
        };
        let row = || bson!({ "id": 1, "status": "new", "cost": 5, "margin": 2 });
        let clean = || bson!({ "id": 1, "status": "new" });
        // All of an answer, and the rows of one person.
        assert_eq!(told(&narrow, K::GetAll, Heard::All, &[row(), row()]), Heard::Rows(vec![clean(), clean()]));
        assert_eq!(told(&narrow, K::GetAll, Heard::Rows(vec![row()]), &[]), Heard::Rows(vec![clean()]));
        let changed = |row: Bson| bson!({ "updatedRowsCount": 1, "updatedRows": [row] });
        assert_eq!(told(&narrow, K::UpdateMany, Heard::All, &[changed(row())]), Heard::Rows(vec![changed(clean())]));
        let removed = |row: Bson| bson!({ "deletedRows": [row], "deletedRowsCount": 1, "ids": [1] });
        assert_eq!(told(&narrow, K::QueryDelete, Heard::All, &[removed(row())]), Heard::Rows(vec![removed(clean())]));
        // Numbers of rows have no columns ; what a pipeline makes of columns has names of its own.
        for (kind, count) in [
            (K::UpdateMany, "updatedRowsCount"),
            (K::BulkInsert, "savedRowsCount"),
            (K::QueryDelete, "deletedRowsCount"),
        ] {
            assert_eq!(told(&narrow, kind, Heard::All, &[bson!({ count: 3 })]), Heard::All, "{kind:?}");
        }
        assert_eq!(told(&narrow, K::Count, Heard::All, &[Bson::Int32(3)]), Heard::All);
        assert_eq!(told(&narrow, K::Aggregate, Heard::All, &[bson!({ "sum": 5 })]), Heard::Happened);
        // Who hears nothing hears nothing, and a group which hides nothing changes nothing.
        for heard in [Heard::Happened, Heard::Nothing] {
            assert_eq!(told(&narrow, K::GetAll, heard.clone(), &[row()]), heard);
        }
        let open = ApiUser { document: Arc::default(), groups: Arc::from(vec![Arc::new(doc! { "name": "all" })]) };
        assert_eq!(told(&open, K::GetAll, Heard::All, &[row()]), Heard::All);
    }
}
