//! `EMIT_EVENT_WS` (`emitEventWS`) : the code of an account tells the clients of one of its own web socket events
//! (`g.sys.system.emitEventWS`), with the data it gives.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use crate::app::{App, collection};
use crate::consts::status;
use crate::error::{Outcome, ResponseError, Thrown};
use crate::messages::message_with;
use crate::request::{ApiRequest, Common};
use crate::sites::generic;
use crate::sites::models::Model;

/// Each item names a web socket event of the account and gives its data (`{ name, eventData }`) : the clients
/// of the event are told, and the output is how many of them there were, for each item. A name the account has no
/// event of is an error; the others are told all the same.
///
/// # Errors
///
/// The names which are no event of the account : the answer has what was told as well (`g.res.output`).
pub(super) async fn emit(app: &Arc<App>, request: &ApiRequest, am: &mut Common) -> Outcome<Bson> {
    let (items, is_list) = match &request.body {
        Bson::Array(items) => (items.clone(), true),
        one => (vec![one.clone()], false),
    };
    let user = am.user.get("_id").cloned().unwrap_or(Bson::Null);
    let user_text = to_text(&user);
    let filter = generic::cast_filter(Model::WebSocketEvents, &doc! { "user": user.clone(), "active": true })?;
    let events = app.find_projected(collection::WEB_SOCKET_EVENTS, filter, doc! { "name": 1 }).await?;
    // The names are the keys of a `Map` : a text names an event, nothing else does.
    let names: Vec<String> = events.iter().filter_map(|event| event.get_str("name").ok().map(str::to_owned)).collect();
    let mut outputs = Vec::with_capacity(items.len());
    let mut errors: Vec<ResponseError> = Vec::new();
    for item in &items {
        let empty = Document::new();
        let item = item.as_document().unwrap_or(&empty);
        let name = match item.get("name") {
            Some(Bson::String(name)) if names.contains(name) => name.clone(),
            other => {
                let named = other.map_or_else(|| "undefined".to_owned(), to_text);
                let message = message_with("AM_00100", &[("name", &named)]);
                errors.push(doc! { "code": status::BAD_REQUEST, "message": message });
                continue;
            }
        };
        // The event itself, among the custom ones of the account : one of another kind with that name tells
        // nobody.
        let filter = generic::cast_filter(
            Model::WebSocketEvents,
            &doc! { "apiCategory": "WEB_SOCKET_EVENT", "name": &name, "user": user.clone() },
        )?;
        if app.find_one(collection::WEB_SOCKET_EVENTS, filter).await?.is_none() {
            outputs.push(Bson::Undefined);
            continue;
        }
        let data = item
            .get("eventData")
            .filter(|data| is_truthy(data))
            .cloned()
            .unwrap_or_else(|| Bson::Document(Document::new()));
        let event = crate::ws::keys::Event {
            kind: "CUSTOM_WS_EVENTS".to_owned(),
            api_name: name,
            ..crate::ws::keys::Event::default()
        };
        let told = crate::ws::tell_now(app, &user_text, &event, &doc! { "data": data }).await;
        outputs.push(Bson::Int64(i64::try_from(told).unwrap_or(i64::MAX)));
    }
    let output = if is_list { Bson::Array(outputs) } else { outputs.into_iter().next().unwrap_or(Bson::Undefined) };
    if errors.is_empty() {
        return Ok(output);
    }
    am.code.res.insert("output", output);
    Err(Thrown::Errors(errors))
}

#[cfg(test)]
mod tests {
    use am_sandbox::Called;
    use bson::oid::ObjectId;
    use futures_util::future::BoxFuture;

    use super::*;
    use crate::testing::{installation, person};
    use crate::ws::keys::{self, CLIENTS, CONDITIONS};
    use crate::ws::registry::{self, Entry};

    const NOT_FOUND: &str =
        "WebSocket event not found with name '{name}'. You can create this event in API Info → WebSocket Events.";

    fn not_found(name: &str) -> Document {
        doc! { "code": 400, "message": NOT_FOUND.replace("{name}", name) }
    }

    fn request(body: Bson) -> ApiRequest {
        ApiRequest { method: "POST".to_owned(), body, ..ApiRequest::default() }
    }

    /// A client which waits for an event of an account with a condition, as the server of the sockets keeps one.
    async fn waiting(app: &App, user: &str, name: &str, criteria: Document, member: &str) -> Entry {
        let event =
            keys::Event { kind: "CUSTOM_WS_EVENTS".to_owned(), api_name: name.to_owned(), ..keys::Event::default() };
        let criteria = Bson::Document(criteria);
        let (without, with_values) = (keys::hash(&keys::without_values(&criteria)), keys::hash(&criteria));
        let mut entry = Entry::listed_under(
            &keys::key(CLIENTS, user, &event, &without, &with_values, "", ""),
            member,
            r#"{"condition":{},"select":{},"getEventData":true}"#.to_owned(),
        );
        let shape = keys::js_json(&Bson::Document(doc! { "condition": { "criteria": criteria } }));
        let shape_key = keys::key(CONDITIONS, user, &event, &without, "", "", "");
        app.ws_shapes.set(&shape_key, &shape, 60);
        entry.shape = Some((shape_key, shape));
        assert!(registry::keep(app, &[&entry], 60).await);
        entry
    }

    #[tokio::test]
    async fn the_code_of_an_account_tells_the_clients_of_its_own_events() {
        let Some((app, _root)) = installation("ws_emit").await else { return };
        let shop = person(&app, "ADMIN", "shop@example.com", "the password of shop").await;
        let id = ObjectId::parse_str(shop.get_str("_id").expect("an id")).expect("an id");
        let user = app.find_one(collection::USERS, doc! { "_id": id }).await.expect("read").expect("the account");
        let events = crate::sites::generic::documents(&app, Model::WebSocketEvents).await;
        for row in [
            doc! { "_id": ObjectId::new(), "guid": "e1", "name": "orders", "apiCategory": "WEB_SOCKET_EVENT", "user": id, "active": true },
            doc! { "_id": ObjectId::new(), "guid": "e2", "name": "not-active", "apiCategory": "WEB_SOCKET_EVENT", "user": id, "active": false },
            // An event of an API which happens to have a name : it is no event of the account's own.
            doc! { "_id": ObjectId::new(), "guid": "e3", "name": "of-an-api", "apiCategory": "CUSTOM_APIS", "customApiName": "getOrders", "user": id, "active": true },
            doc! { "_id": ObjectId::new(), "guid": "e4", "name": "of-somebody-else", "apiCategory": "WEB_SOCKET_EVENT", "user": ObjectId::new(), "active": true },
        ] {
            events.insert_one(row).await.expect("stored");
        }
        crate::sites::written(&app, collection::WEB_SOCKET_EVENTS).await;
        let mut am = Common::of_account(Arc::clone(&user));
        let user_text = id.to_hex();

        // Nobody waits : nobody is told.
        let one = |name: &str, data: Document| request(Bson::Document(doc! { "name": name, "eventData": data }));
        assert_eq!(emit(&app, &one("orders", doc! { "status": "paid" }), &mut am).await, Ok(Bson::Int64(0)));
        // Two clients wait for paid orders, one for every order : how many were told is the answer.
        let entries = [
            waiting(&app, &user_text, "orders", doc! { "status": "paid" }, "g1:e1").await,
            waiting(&app, &user_text, "orders", doc! { "status": "paid" }, "g2:e2").await,
            waiting(&app, &user_text, "orders", doc! {}, "g3:e3").await,
        ];
        assert_eq!(
            emit(&app, &one("orders", doc! { "status": "paid", "total": 5 }), &mut am).await,
            Ok(Bson::Int64(3))
        );
        assert_eq!(emit(&app, &one("orders", doc! { "status": "open" }), &mut am).await, Ok(Bson::Int64(1)));
        // Without data the event is told with none : to who waits without a condition.
        assert_eq!(emit(&app, &request(Bson::Document(doc! { "name": "orders" })), &mut am).await, Ok(Bson::Int64(1)));
        assert_eq!(
            emit(&app, &request(Bson::Document(doc! { "name": "orders", "eventData": Bson::Null })), &mut am).await,
            Ok(Bson::Int64(1))
        );
        // A list of events is answered with a list.
        let both = request(Bson::Array(vec![
            Bson::Document(doc! { "name": "orders", "eventData": { "status": "paid" } }),
            Bson::Document(doc! { "name": "orders", "eventData": { "status": "open" } }),
        ]));
        assert_eq!(emit(&app, &both, &mut am).await, Ok(Bson::Array(vec![Bson::Int64(3), Bson::Int64(1)])));
        // An event of an API with that name tells nobody, and is no error.
        assert_eq!(emit(&app, &one("of-an-api", doc! {}), &mut am).await, Ok(Bson::Undefined));

        // A name which is no event of the account : an error which says so, for each of them.
        for (name, shown) in [
            (Bson::String("nothing".to_owned()), "nothing"),
            (Bson::String("not-active".to_owned()), "not-active"),
            (Bson::String("of-somebody-else".to_owned()), "of-somebody-else"),
            (Bson::Int32(5), "5"),
            (Bson::Document(doc! { "$ne": "x" }), "[object Object]"),
        ] {
            let refused = emit(&app, &request(Bson::Document(doc! { "name": name })), &mut am).await;
            assert_eq!(refused, Err(Thrown::Errors(vec![not_found(shown)])), "{shown}");
        }
        assert_eq!(
            emit(&app, &request(Bson::Document(Document::new())), &mut am).await,
            Err(Thrown::Errors(vec![not_found("undefined")]))
        );
        assert_eq!(
            emit(&app, &request(Bson::String("orders".to_owned())), &mut am).await,
            Err(Thrown::Errors(vec![not_found("undefined")]))
        );
        // The others of a list are told all the same, and the answer of the code holds how many.
        let mixed = request(Bson::Array(vec![
            Bson::Document(doc! { "name": "nothing" }),
            Bson::Document(doc! { "name": "orders", "eventData": { "status": "paid" } }),
        ]));
        assert_eq!(emit(&app, &mixed, &mut am).await, Err(Thrown::Errors(vec![not_found("nothing")])));
        assert_eq!(am.code.res.get("output"), Some(&Bson::Array(vec![Bson::Int64(3)])));

        registry::forget(&app, &entries.iter().collect::<Vec<_>>()).await;
        assert_eq!(emit(&app, &one("orders", doc! { "status": "paid" }), &mut am).await, Ok(Bson::Int64(0)));
        crate::testing::drop_database(&app).await;
    }

    /// The runner of the agent : its server started the agent for the sandbox of the account.
    #[derive(Debug)]
    struct Runner(am_sandbox::AgentOf);

    impl am_sandbox::There for Runner {
        fn runtime(&self) -> &str {
            "node"
        }

        fn ask<'a>(&'a self, what: &'a str, _of: Bson) -> BoxFuture<'a, Result<Bson, am_sandbox::Wrong>> {
            Box::pin(async move { Err(am_sandbox::Wrong::said(&format!("nothing is asked here : {what}"))) })
        }

        fn agent(&self) -> Option<&am_sandbox::AgentOf> {
            Some(&self.0)
        }
    }

    /// A server which answers the store of the agent only (API Maker's data is the server's, as the server answers
    /// it) and is asked nothing else : the agent answers the calls of these tests itself.
    #[derive(Debug)]
    struct StoreOnly {
        server: crate::agent::Asked,
        runner: Arc<Runner>,
    }

    impl crate::agent::Backend for StoreOnly {
        fn ask<'a>(&'a self, api: &'a str, args: Vec<Bson>) -> BoxFuture<'a, Called> {
            Box::pin(async move {
                if api != crate::agent::STORE_ELSEWHERE {
                    return Called::refused("asked nothing");
                }
                let there: Arc<dyn am_sandbox::There> = Arc::clone(&self.runner) as Arc<dyn am_sandbox::There>;
                am_sandbox::call(&self.server, api, args, there).await
            })
        }
    }

    /// The agent of a sandbox of the account, started from the brief its server sends.
    async fn agent_of(app: &Arc<App>, account: &str) -> Arc<App> {
        let brief: serde_json::Value =
            serde_json::from_slice(crate::agent::brief(app).json()).expect("the brief is JSON");
        let sandbox = serde_json::json!({ "account": account, "environment": "node", "runtime": "node", "port": 4400 });
        let frame = serde_json::json!({ "t": "agent", "brief": brief, "sandbox": sandbox }).to_string();
        let runner = Arc::new(Runner(am_sandbox::AgentOf { account: account.to_owned(), native: false }));
        let server = StoreOnly { server: crate::agent::Asked::of(app), runner };
        crate::agent::start(&frame, Arc::new(server)).await.expect("the agent starts")
    }

    /// The code of a sandbox with an agent : the agent answers `emitEventWS`, and tells the clients its server
    /// registered, the ones which waited before it started and the ones which come after (spec 13 of the UI tests :
    /// with an agent the browser was told nothing).
    #[tokio::test]
    async fn the_agent_of_a_sandbox_tells_the_clients_its_server_registered() {
        let Some((app, _root)) = installation("ws_emit_agent").await else { return };
        let shop = person(&app, "ADMIN", "shop@example.com", "the password of shop").await;
        let id = ObjectId::parse_str(shop.get_str("_id").expect("an id")).expect("an id");
        let user = app.find_one(collection::USERS, doc! { "_id": id }).await.expect("read").expect("the account");
        let events = crate::sites::generic::documents(&app, Model::WebSocketEvents).await;
        let event = doc! { "_id": ObjectId::new(), "guid": "e1", "name": "orders", "apiCategory": "WEB_SOCKET_EVENT", "user": id, "active": true };
        events.insert_one(event).await.expect("stored");
        crate::sites::written(&app, collection::WEB_SOCKET_EVENTS).await;
        let user_text = id.to_hex();
        let one = |data: Document| request(Bson::Document(doc! { "name": "orders", "eventData": data }));

        // Waits before the sandbox starts.
        let before = waiting(&app, &user_text, "orders", doc! { "status": "paid" }, "g1:e1").await;
        // A client of another account : its shape stays out of the agent.
        let other = ObjectId::new().to_hex();
        let elsewhere = waiting(&app, &other, "orders", doc! {}, "g9:e9").await;
        let agent = agent_of(&app, &user_text).await;
        let mut am = Common::of_account(Arc::clone(&user));
        assert_eq!(emit(&agent, &one(doc! { "status": "paid" }), &mut am).await, Ok(Bson::Int64(1)));
        assert!(agent.ws_shapes.with_prefix(&format!("{}:{other}:", keys::CONDITIONS)).is_empty());

        // Waits once the sandbox runs : the server says so to the other processes, the agent among them.
        let after = waiting(&app, &user_text, "orders", doc! {}, "g2:e2").await;
        let (shape_key, shape) = after.shape.clone().expect("a shape");
        let added = keys::js_json(&Bson::Document(doc! {
            "beType": "AM", "type": "ADD_KEY_WS", "uniqueProcessId": &app.settings.identity.unique_process_id,
            "data": { "key": &shape_key, "value": &shape, "ttl": 60 },
        }));
        let started = std::time::Instant::now();
        while agent.ws_shapes.with_prefix(&shape_key).is_empty() {
            assert!(started.elapsed() < std::time::Duration::from_secs(10), "the agent hears what its server adds");
            app.events.publish("NODE_CACHE_EVENTS_WS", &added).await;
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert_eq!(emit(&agent, &one(doc! { "status": "paid" }), &mut am).await, Ok(Bson::Int64(2)));
        assert_eq!(emit(&agent, &one(doc! { "status": "open" }), &mut am).await, Ok(Bson::Int64(1)));

        registry::forget(&app, &[&before, &after, &elsewhere]).await;
        crate::testing::drop_database(&app).await;
    }
}
