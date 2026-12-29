//! What the clients of the events of the APIs of a table are told, on every kind of database : each what its own call would have
//! been answered ([`crate::instance::heard`]). The persons are rows of a table, with tokens as the login gives them ; the calls
//! go the way of a request, and a client is what the server of the sockets hands one over as.
//!
//! The tests need a MongoDB and a Redis (`AM_TEST_MONGODB`, `AM_TEST_REDIS`) and the servers they are about
//! (`AM_TEST_MYSQL`, `AM_TEST_MARIADB`, `AM_TEST_PERCONA`, `AM_TEST_TIDB`, `AM_TEST_POSTGRESQL`) : one which is
//! not named is not tested.

use std::collections::HashMap;

use super::on_an_installation::Socket;
use super::*;
use crate::consts::{InstanceApi, InstanceApiKind as K};
use crate::instance::Handled;
use crate::instance::row_owner_live_tests::Site;
use crate::request::Internals;

/// What a call sends besides the table : the row it is about, its query, its body.
type Sends = (Option<u8>, Document, Bson);

/// The events of a site with their clients.
struct Clients {
    site: Site,
    /// Each with a name for the test.
    sockets: Vec<(&'static str, Socket)>,
    /// What each registration is called, by its id.
    events: HashMap<String, &'static str>,
    wrong: Vec<String>,
}

const fn api(kind: K) -> InstanceApi {
    InstanceApi { kind, schema: true }
}

/// An event for each of these APIs of a table.
async fn events(site: &Site, table: &str, kinds: &[K]) {
    let of = |kind: &K| {
        doc! {
            "_id": ObjectId::new(), "guid": ObjectId::new().to_hex(), "user": site.account, "active": true, "apiCategory": "INSTANCES",
            "instanceName": "db", "databaseName": &site.database, "collectionName": site.table(table), "instanceApiName": api(*kind).id(),
        }
    };
    site.store(collection::WEB_SOCKET_EVENTS, kinds.iter().map(of).collect()).await;
}

fn on(site: &Site, table: &str, kind: K, more: Document) -> Document {
    let mut on_event = doc! {
        "eventType": "INSTANCES", "apiName": api(kind).id(), "instance": "db", "database": &site.database,
        "collection": site.table(table), "getEventData": true,
    };
    on_event.extend(more);
    on_event
}

const OF_ORDERS: [K; 8] =
    [K::BulkInsert, K::UpdateById, K::UpdateMany, K::DeleteById, K::QueryDelete, K::Query, K::Count, K::GetAll];
const OF_MESSAGES: [K; 2] = [K::BulkInsert, K::Query];

impl Clients {
    async fn open(name: &str, kind: &'static str, variable: &str) -> Option<Self> {
        let site = Box::pin(Site::open(name, kind, variable)).await?;
        let groups = site.app.meta.database().collection::<Document>(collection::GROUPS);
        let every = doc! { "$set": { "apisRegex.allWebSocketEvents": true } };
        groups.update_one(doc! { "user": site.account }, every).await.expect("the group opens the events");
        site.app.meta.cache().invalidate(collection::GROUPS);
        events(&site, "orders", &OF_ORDERS).await;
        events(&site, "ticket_messages", &OF_MESSAGES).await;
        Some(Self { site, sockets: Vec::new(), events: HashMap::new(), wrong: Vec::new() })
    }

    /// A client with the token of an API user and the one of a person.
    async fn connects(&mut self, name: &'static str, api_user: &str, person: &str) {
        let query = format!("x-am-authorization={api_user}&x-am-user-authorization={}", self.site.token_of(person));
        self.sockets.push((name, Socket::connected(&self.site.app, &query).await));
    }

    /// The last client registers for these events, by the name each goes by here.
    async fn hears(&mut self, events: Vec<(&'static str, Document)>) {
        let (names, events): (Vec<&'static str>, Vec<Document>) = events.into_iter().unzip();
        let (_, socket) = self.sockets.last_mut().expect("a client");
        let (valid, invalid) = socket.registers(&self.site.app, events).await;
        assert_eq!(invalid, [], "{}", self.site.kind);
        for (event, name) in valid.iter().zip(names) {
            if event.contains_key(keys::WHO) {
                self.wrong.push(format!("{} : who a client is stays with the server : {event}", self.site.kind));
            }
            self.events.insert(event.get_str("eventId").expect("an id").to_owned(), name);
        }
    }

    /// A number, or the rows by their ids : `rows [1, 2]`, and what an answer of a removal says beside them.
    fn shown(&self, data: Option<&Bson>) -> String {
        let Some(data) = data else { return "that it happened".to_owned() };
        for (rows, count) in [("updatedRows", "updatedRowsCount"), ("deletedRows", "deletedRowsCount")] {
            let Some(told) = data.as_document().filter(|told| told.contains_key(count)) else { continue };
            let of = |name: &str| told.get(name).map(am_value::json::to_string).unwrap_or_default();
            let rows = told.get(rows).map(|rows| self.site.ids(rows));
            return format!("{} : {rows:?} {}", of(count), of("ids"));
        }
        if matches!(data, Bson::Document(_) | Bson::Array(_)) {
            return format!("rows {:?}", self.site.ids(data));
        }
        am_value::json::to_string(data)
    }

    /// What each client was told since the last look, in the order of the clients.
    async fn told(&mut self) -> Vec<Vec<(String, Option<Bson>)>> {
        self.site.app.background.wait_for_all().await;
        let mut told = Vec::new();
        for (_, socket) in &mut self.sockets {
            let mut of_client = Vec::new();
            for frame in socket.told() {
                let text = match frame {
                    Frame::Text(text) => text,
                    Frame::Shared(bytes) => String::from_utf8(bytes.to_vec()).expect("UTF-8"),
                    other => panic!("no message : {other:?}"),
                };
                let Ok(Bson::Document(message)) = am_value::json::parse(&text) else { panic!("no JSON : {text}") };
                assert_eq!(message.get_str("type").ok(), Some("NOTIFICATION"), "{message}");
                let response = message.get_document("response").expect("a response");
                let event = response.get_str("eventId").expect("an id");
                let name = self.events.get(event).copied().unwrap_or("one which had to be refused");
                of_client.push((name.to_owned(), response.get("eventData").cloned()));
            }
            told.push(of_client);
        }
        told
    }

    /// The clients are told these things of a call (`""` : nothing), in the order of the clients.
    async fn are_told(&mut self, what: &str, wanted: &[&str]) {
        let told = self.told().await;
        for (at, wanted) in wanted.iter().enumerate() {
            let heard: Vec<String> = told[at].iter().map(|(_, data)| self.shown(data.as_ref())).collect();
            if heard.join(", ") != *wanted {
                let name = self.sockets[at].0;
                self.wrong.push(format!("{} : {what} : {name} was told {heard:?}, not \"{wanted}\"", self.site.kind));
            }
        }
    }

    /// A person calls an API.
    async fn calls(&mut self, what: &str, person: &str, table: &str, kind: K, sends: Sends, wanted: &[&str]) {
        let request = self.site.request(person, table, api(kind), sends);
        let handled = Box::pin(crate::instance::handle(&self.site.app, request, api(kind))).await;
        let Handled::Answer(answer) = handled else { panic!("{} : {what} : {handled:?}", self.site.kind) };
        let said = String::from_utf8_lossy(&answer.body);
        assert!(answer.status < 300, "{} : {what} : {} {said}", self.site.kind, answer.status);
        self.are_told(what, wanted).await;
    }
}

/// The rows of two persons, and a third who reaches all of them.
async fn rows(clients: &mut Clients) {
    let [diya, kabir] = [1, 2].map(|person| clients.site.id(person));
    let key = clients.site.key();
    let sent = |body: Bson| (None, doc! {}, body);
    let order = |clients: &Clients, id: u8, of: &str| {
        let mut order = doc! { "customer_id": of, "total": 10, "status": "new" };
        order.insert(key, clients.site.id(id));
        order
    };

    // Saved for two persons at once, by who reaches all rows.
    let both = Bson::from(vec![order(clients, 10, &diya), order(clients, 11, &kabir)]);
    let wanted = ["rows [10]", "rows [11]", "rows [10, 11]"];
    clients.calls("saved for both", "root", "orders", K::BulkInsert, sent(both), &wanted).await;
    // By a person : theirs, and nothing for the others, whoever the body names.
    let mine = Bson::from(order(clients, 12, &diya));
    clients.calls("saved by one", "kabir", "orders", K::BulkInsert, sent(mine), &["", "rows [12]", "rows [12]"]).await;
    let quiet = bson::bson!({ "status": "seen" });
    let of = |id: u8, body: Bson| (Some(id), doc! {}, body);
    clients
        .calls("changed", "root", "orders", K::UpdateById, of(3, quiet.clone()), &["", "rows [3]", "rows [3]"])
        .await;
    clients.calls("changed by one", "diya", "orders", K::UpdateById, of(1, quiet), &["rows [1]", "", "rows [1]"]).await;

    // Many rows : each person their own of them, and how many those are. An answer which only counts says that it happened.
    let many = |total: i32, with_rows: bool| {
        sent(bson::bson!({ "find": { "status": "seen" }, "updateData": { "total": total }, "returnData": with_rows }))
    };
    let wanted = ["1 : Some([1]) ", "1 : Some([3]) ", "2 : Some([1, 3]) "];
    clients.calls("many", "root", "orders", K::UpdateMany, many(20, true), &wanted).await;
    let wanted = ["that it happened", "that it happened", "2 : None "];
    clients.calls("many, counted", "root", "orders", K::UpdateMany, many(21, false), &wanted).await;
    let wanted = ["1 : None ", "", "1 : None "];
    clients.calls("many of one, counted", "diya", "orders", K::UpdateMany, many(22, false), &wanted).await;

    // What is read.
    let all = (None, doc! { "sort": key }, Bson::Undefined);
    let wanted = ["rows [1, 2, 10]", "rows [3, 11, 12]", "rows [1, 2, 3, 10, 11, 12]"];
    clients.calls("read", "root", "orders", K::GetAll, all.clone(), &wanted).await;
    let wanted = ["", "rows [3, 11, 12]", "rows [3, 11, 12]"];
    clients.calls("read by one", "kabir", "orders", K::GetAll, all, &wanted).await;
    // Without the column which says whose they are : nobody can say it any more, but of the rows of one person.
    let bare = |find: Bson| sent(bson::bson!({ "find": find, "select": "total", "sort": key }));
    let wanted = ["that it happened", "that it happened", "rows [1, 2, 3, 10, 11, 12]"];
    clients.calls("read bare", "root", "orders", K::Query, bare(bson::bson!({})), &wanted).await;
    let wanted = ["rows [1, 2, 10]", "", "rows [1, 2, 10]"];
    clients.calls("read bare by one", "diya", "orders", K::Query, bare(bson::bson!({})), &wanted).await;
    let nothing = bare(bson::bson!({ "status": "no such" }));
    clients.calls("nothing read", "root", "orders", K::Query, nothing, &["", "", "rows []"]).await;
    let count = || sent(bson::bson!({ "find": {} }));
    let wanted = ["that it happened", "that it happened", "6"];
    clients.calls("counted", "root", "orders", K::Count, count(), &wanted).await;
    clients.calls("counted by one", "diya", "orders", K::Count, count(), &["3", "", "3"]).await;

    // Removed : one row, and the ones a query finds with their ids.
    let one = (Some(10), doc! {}, Bson::Undefined);
    clients.calls("removed", "root", "orders", K::DeleteById, one, &["rows [10]", "", "rows [10]"]).await;
    let gone = |with_rows: bool, ids: &[String]| {
        sent(bson::bson!({ "find": { key: { "$in": ids.to_vec() } }, "returnData": with_rows }))
    };
    let ids = [2, 11].map(|id| clients.site.id(id));
    let said = |ids: &[String]| {
        let ids: Vec<Bson> =
            ids.iter().map(|id| id.parse::<i32>().map_or_else(|_| Bson::from(id.as_str()), Bson::from)).collect();
        am_value::json::to_string(&Bson::Array(ids))
    };
    let wanted = [
        format!("1 : Some([2]) {}", said(&ids[..1])),
        format!("1 : Some([11]) {}", said(&ids[1..])),
        format!("2 : Some([2, 11]) {}", said(&ids)),
    ];
    let wanted = wanted.each_ref().map(String::as_str);
    clients.calls("removed by a query", "root", "orders", K::QueryDelete, gone(true, &ids), &wanted).await;
    let wanted = ["", "1 : None ", "1 : None "];
    let last = [clients.site.id(12)];
    clients.calls("removed by one, counted", "kabir", "orders", K::QueryDelete, gone(false, &last), &wanted).await;

    // Code of the account reaches every row : its calls tell each person theirs too.
    let mut request =
        clients.site.request("nobody", "orders", api(K::UpdateById), of(3, bson::bson!({ "status": "by code" })));
    request.internals =
        Internals { is_api_request_from_user: Some(false), skip_api_access_check: true, ..Internals::default() };
    Box::pin(crate::instance::call_from_code(&clients.site.app, request, api(K::UpdateById))).await.expect("changed");
    clients.are_told("changed by code", &["", "rows [3]", "rows [3]"]).await;
}

/// Rows which hang on rows of another table : whose these are now, not when the clients registered.
async fn rows_through(clients: &mut Clients) {
    let sent = |body: Bson| (None, doc! {}, body);
    let key = clients.site.key();
    let site = &clients.site;
    let message = |id: u8, ticket: u8| {
        let mut message = doc! { "ticket_id": site.id(ticket), "user_id": site.id(3), "words": "hello" };
        message.insert(key, site.id(id));
        message
    };
    let both = Bson::from(vec![message(10, 1), message(11, 2)]);
    let later = Bson::from(message(12, 5));
    let last = Bson::from(vec![message(13, 5), message(14, 1)]);
    let mut ticket = doc! { "user_id": site.id(2), "title": "a new one" };
    ticket.insert(key, site.id(5));
    let bare = bson::bson!({ "find": {}, "select": "ticket_id", "sort": key });
    let farther = vec![
        doc! { "column": "ticket_id", "table": site.table("tickets") },
        doc! { "column": "user_id", "table": site.table("people"), "ownerColumn": key },
    ];

    let wanted = ["rows [10]", "rows [11]", "rows [10, 11]"];
    clients.calls("messages for both", "root", "ticket_messages", K::BulkInsert, sent(both), &wanted).await;
    clients.calls("a ticket", "kabir", "tickets", K::BulkInsert, sent(Bson::from(ticket)), &["", "", ""]).await;
    let wanted = ["", "rows [12]", "rows [12]"];
    clients.calls("a message to a new ticket", "root", "ticket_messages", K::BulkInsert, sent(later), &wanted).await;
    let wanted = ["rows [1, 2, 10]", "rows [3, 11, 12]", "rows [1, 2, 3, 10, 11, 12]"];
    clients.calls("messages read", "root", "ticket_messages", K::Query, sent(bare), &wanted).await;
    // The settings go one table farther, to the person itself : what the clients are told goes by the settings of now.
    let settings = clients.site.app.meta.database().collection::<Document>(collection::INSTANCE_API_SETTINGS);
    let messages = doc! { "collectionName": clients.site.table("ticket_messages") };
    settings.update_one(messages, doc! { "$set": { "rowOwner.through": farther } }).await.expect("changed");
    clients.site.app.meta.cache().invalidate(collection::INSTANCE_API_SETTINGS);
    let wanted = ["rows [14]", "rows [13]", "rows [13, 14]"];
    clients.calls("two tables away", "root", "ticket_messages", K::BulkInsert, sent(last), &wanted).await;
}

/// What a client asks for with its registration opens nothing.
async fn registrations(clients: &mut Clients) {
    let of = |id: u8, body: Bson| (Some(id), doc! {}, body);
    let kabir = clients.site.id(2);
    let token = clients.site.app_token.clone();
    clients.sockets.clear();
    clients.connects("diya", &token, "diya").await;
    let paid = doc! { "condition": { "criteria": { "status": "paid" } } };
    let says_kabir = doc! { keys::WHO: { "apiUser": "app", "auth": { "authAMDB": { clients.site.key(): &kabir } } } };
    let mut paid_as_kabir = paid.clone();
    paid_as_kabir.extend(says_kabir.clone());
    let waits_for_kabir = doc! { "condition": { "criteria": { "customer_id": &kabir } } };
    let events = [
        ("as kabir", says_kabir),
        ("paid", paid),
        ("paid as kabir", paid_as_kabir),
        ("of kabir", waits_for_kabir),
        ("without data", doc! { "getEventData": false }),
    ];
    let events =
        events.into_iter().map(|(name, more)| (name, on(&clients.site, "orders", K::UpdateById, more))).collect();
    clients.hears(events).await;
    // An order of Kabir is paid : nothing for Diya, whatever she waits for.
    clients
        .calls("paid by another", "root", "orders", K::UpdateById, of(3, bson::bson!({ "status": "paid" })), &[""])
        .await;
    // Hers is : told by what she waits for.
    let request = clients.site.request("root", "orders", api(K::UpdateById), of(1, bson::bson!({ "status": "paid" })));
    Box::pin(crate::instance::handle(&clients.site.app, request, api(K::UpdateById))).await;
    let told = clients.told().await.remove(0);
    let mut names: Vec<&str> = told.iter().map(|(name, _)| name.as_str()).collect();
    names.sort_unstable();
    if names != ["as kabir", "paid", "paid as kabir", "without data"] {
        clients.wrong.push(format!("{} : her order is paid : told of {names:?}", clients.site.kind));
    }

    // A token which names nobody the settings know : the event of the table is refused as its calls are.
    let settings = clients.site.app.meta.database().collection::<Document>(collection::INSTANCE_API_SETTINGS);
    let orders = doc! { "collectionName": clients.site.table("orders") };
    let own = settings.find_one(orders.clone()).await.expect("read").expect("the settings");
    for (change, code) in
        [(doc! { "rowOwner.identity": "authGoogle.sub" }, 401), (doc! { "rowOwner": { "column": "customer_id" } }, 500)]
    {
        settings.update_one(orders.clone(), doc! { "$set": change.clone() }).await.expect("changed");
        clients.site.app.meta.cache().invalidate(collection::INSTANCE_API_SETTINGS);
        // The clients which are registered : who they are to these settings was never asked.
        let by_code = Internals { is_api_request_from_user: Some(false), ..Internals::default() };
        let mut request =
            clients.site.request("nobody", "orders", api(K::UpdateById), of(1, bson::bson!({ "status": "paid" })));
        request.internals = Internals { skip_api_access_check: true, ..by_code };
        Box::pin(crate::instance::call_from_code(&clients.site.app, request, api(K::UpdateById)))
            .await
            .expect("changed");
        clients.are_told(&format!("{change}"), &[""]).await;
        let event = on(&clients.site, "orders", K::UpdateById, doc! {});
        let (valid, invalid) = clients.sockets[0].1.registers(&clients.site.app, vec![event]).await;
        if !valid.is_empty() || invalid.first().is_none_or(|(given, _)| *given != Some(code)) {
            clients.wrong.push(format!("{} : {change} : {valid:?} {invalid:?}", clients.site.kind));
        }
    }
    settings.replace_one(orders, own).await.expect("as they were");
    clients.site.app.meta.cache().invalidate(collection::INSTANCE_API_SETTINGS);
}

/// The columns the groups of an API user hide are not in what its clients are told, and a condition on one finds nothing.
async fn columns(clients: &mut Clients) {
    let site = &clients.site;
    let key = site.key();
    let groups = site.app.meta.database().collection::<Document>(collection::GROUPS);
    let may = |read: bool| doc! { "allowRead": read, "allowWrite": true };
    let (mut tables, mut databases) = (Document::new(), Document::new());
    tables.insert(
        site.table("orders"),
        doc! { key: may(true), "customer_id": may(true), "status": may(true), "total": may(false) },
    );
    databases.insert(site.database.clone(), tables);
    let group = doc! {
        "user": site.account, "active": true, "name": "narrow",
        "apisRegex": { "allInstanceApis": true, "allWebSocketEvents": true },
        "queryParams": {
            "instanceNames": ["db"], "databaseNames": [format!("db:{}", site.database)],
            "collectionNames": [format!("db:{}:{}", site.database, site.table("orders"))],
        },
        "fields": { "db": databases },
    };
    groups.insert_one(group).await.expect("the group");
    let api_user = doc! {
        "_id": ObjectId::new(), "guid": "narrow", "user": site.account, "active": true, "name": "narrow", "username": "narrow",
        "apiPath": "shop", "groupNames": ["narrow"], "apiUserPasswordChangedAt": bson::DateTime::now(),
    };
    site.store(collection::API_USERS, vec![api_user.clone()]).await;
    site.app.meta.cache().invalidate(collection::GROUPS);
    let token = crate::system::token::for_api_user(&site.app, &api_user).await.expect("signed").expect("a token");
    clients.sockets.clear();
    clients.connects("root, some columns", &token, "root").await;
    let by_total = doc! { "condition": { "criteria": { "total": 55 } } };
    let mut events: Vec<(&'static str, Document)> = [K::UpdateById, K::UpdateMany, K::GetAll]
        .into_iter()
        .map(|kind| ("rows", on(&clients.site, "orders", kind, doc! {})))
        .collect();
    events.push(("of 55", on(&clients.site, "orders", K::UpdateById, by_total)));
    clients.hears(events).await;

    let of = |id: Option<u8>, body: Bson| (id, doc! {}, body);
    let many = bson::bson!({ "find": { "status": "open" }, "updateData": { "total": 55 }, "returnData": true });
    let mut shown = [key, "customer_id", "status"];
    shown.sort_unstable();
    for (kind, sends) in [
        (K::UpdateById, of(Some(3), bson::bson!({ "total": 55, "status": "open" }))),
        (K::UpdateMany, of(None, many)),
        (K::GetAll, of(None, Bson::Undefined)),
    ] {
        let request = clients.site.request("root", "orders", api(kind), sends);
        Box::pin(crate::instance::handle(&clients.site.app, request, api(kind))).await;
        let told = clients.told().await.remove(0);
        let rows = |data: &Bson| match data {
            Bson::Array(rows) => rows.clone(),
            Bson::Document(told) => told.get_array("updatedRows").cloned().unwrap_or_else(|_| vec![data.clone()]),
            other => vec![other.clone()],
        };
        let all: Vec<Bson> = told.iter().filter_map(|(_, data)| data.as_ref()).flat_map(rows).collect();
        let names = |row: &Bson| {
            let mut names: Vec<String> =
                row.as_document().into_iter().flatten().map(|(name, _)| name.clone()).collect();
            names.sort_unstable();
            names
        };
        if told.len() != 1 || all.is_empty() || all.iter().any(|row| names(row) != shown) {
            clients.wrong.push(format!("{} : {kind:?} : told {told:?}", clients.site.kind));
        }
    }
    // The group opens the column : what a client is told goes by the groups as they are then.
    let path = format!("fields.db.{}", clients.site.database);
    let mut opened = Document::new();
    opened.insert(
        path,
        doc! { clients.site.table("orders"): { key: may(true), "customer_id": may(true), "total": may(true) } },
    );
    groups.update_one(doc! { "name": "narrow" }, doc! { "$set": opened }).await.expect("changed");
    clients.site.app.meta.cache().invalidate(collection::GROUPS);
    let sends = of(Some(3), bson::bson!({ "total": 56 }));
    let request = clients.site.request("root", "orders", api(K::UpdateById), sends);
    Box::pin(crate::instance::handle(&clients.site.app, request, api(K::UpdateById))).await;
    let told = clients.told().await.remove(0);
    let is_right = matches!(&told[..], [(_, Some(Bson::Document(row)))]
        if row.get("total").map(to_text).as_deref() == Some("56") && !row.contains_key("status"));
    if !is_right {
        clients.wrong.push(format!("{} : after the group changed : told {told:?}", clients.site.kind));
    }
}

async fn on_database(name: &str, kind: &'static str, variable: &str) {
    let Some(mut clients) = Clients::open(name, kind, variable).await else { return };
    let token = clients.site.app_token.clone();
    for person in ["diya", "kabir", "root"] {
        clients.connects(person, &token, person).await;
        let of = |table: &'static str, kinds: &[K]| {
            kinds.iter().map(|kind| (table, on(&clients.site, table, *kind, doc! {}))).collect::<Vec<_>>()
        };
        let events = [of("orders", &OF_ORDERS), of("ticket_messages", &OF_MESSAGES)].concat();
        clients.hears(events).await;
    }
    Box::pin(rows(&mut clients)).await;
    Box::pin(rows_through(&mut clients)).await;
    let first = std::mem::take(&mut clients.sockets);
    for (_, socket) in first {
        socket.leaves(&clients.site.app).await;
    }
    Box::pin(registrations(&mut clients)).await;
    Box::pin(columns(&mut clients)).await;
    let Clients { site, sockets, wrong, .. } = clients;
    for (_, socket) in sockets {
        socket.leaves(&site.app).await;
    }
    site.close().await;
    assert!(wrong.is_empty(), "{} wrong :\n{}", wrong.len(), wrong.join("\n"));
}

macro_rules! on_each {
    ($($test:ident $kind:literal $variable:literal),* $(,)?) => {
        $(#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
        async fn $test() {
            on_database(stringify!($test), $kind, $variable).await;
        })*
    };
}

on_each! {
    heard_mongo "MONGO_DB" "AM_TEST_MONGODB",
    heard_mysql "MYSQL_DB" "AM_TEST_MYSQL",
    heard_percona "MYSQL_DB" "AM_TEST_PERCONA",
    heard_tidb "MYSQL_DB" "AM_TEST_TIDB",
    heard_maria "MARIA_DB" "AM_TEST_MARIADB",
    heard_pg "POSTGRE_SQL_DB" "AM_TEST_POSTGRESQL",
}
