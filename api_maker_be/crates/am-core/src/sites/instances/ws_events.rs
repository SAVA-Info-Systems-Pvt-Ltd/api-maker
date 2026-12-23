//! The page of the web socket events of an account (`WebSocketEventsMUtils`, `CustomApiMUtils`,
//! `APISchemaUtils`) : the events with the names the page shows them by, as a grid and as a tree, and the code of
//! each event which says who may connect, as APIs to try.

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::{js_error, thrown_as_is};
use crate::app::{App, collection};
use crate::error::Thrown;
use crate::request::ApiRequest;
use crate::sites::generic;
use crate::sites::models::Model;

/// The names of the kinds of APIs an event is of, as the page shows them (`EAPICategoryNames`).
const INSTANCES: &str = "Instance APIs";
const CUSTOM_APIS: &str = "Custom APIs";
const SYSTEM_APIS: &str = "System APIs";
const WEB_SOCKET_EVENTS: &str = "WebSocket Events";

/// What the page reads of an account : `findOneCacheOriginal(Users, { apiPath })`, whose id is read right away.
async fn account(app: &App, api_path: &str) -> Result<Document, Thrown> {
    let user = app.person_of_path(api_path).await?;
    user.map(|user| Document::clone(&user))
        .ok_or_else(|| js_error("TypeError", "Cannot read properties of null (reading '_id')"))
}

/// The events of an account as a cached read gives them : with the hashes their compiled code is kept under.
async fn events_of(app: &App, filter: &Document, select: Option<Document>) -> Result<Vec<Document>, Thrown> {
    let filter = generic::cast_filter(Model::WebSocketEvents, filter).map_err(thrown_as_is)?;
    events_found(app, filter, select).await
}

/// The events a filter finds, once it is cast.
async fn events_found(app: &App, filter: Document, select: Option<Document>) -> Result<Vec<Document>, Thrown> {
    let found = match select {
        Some(select) => app.find_projected(collection::WEB_SOCKET_EVENTS, filter, select).await?,
        None => app.find(collection::WEB_SOCKET_EVENTS, filter).await?,
    };
    Ok(found
        .iter()
        .map(|event| {
            let mut event = Document::clone(event);
            generic::add_hash_fields(Model::WebSocketEvents, &mut event);
            event
        })
        .collect())
}

/// `generateFieldsForWebSocketEvent` : the names an event is shown by (`nameUI` with `/`, `id` with `:`, `text`,
/// `categoryUI`, the names of its API), and for the event of a custom API what the tree keeps of it.
#[am_boxed::boxed]
pub(crate) async fn with_names(app: &App, events: &mut [Document], user: &Bson) -> Result<(), Thrown> {
    for event in events.iter_mut() {
        // Names which were found already stay.
        if event.get("id").is_some_and(is_truthy) {
            continue;
        }
        // What the event was : its names are added to it on the way.
        let original = event.clone();
        let text = |name: &str| match original.get(name) {
            None | Some(Bson::Undefined) => "undefined".to_owned(),
            Some(value) => to_text(value),
        };
        let given = |name: &str| original.get(name).cloned().unwrap_or(Bson::Undefined);
        let api_name = |id: &str| crate::consts::api_name_of_id(id).map_or(Bson::Undefined, Bson::from);
        let shown = |name: &Bson| match name {
            Bson::Undefined => "undefined".to_owned(),
            other => to_text(other),
        };
        let git = if original.get("name").is_some_and(is_truthy) { given("name") } else { given("guid") };
        let (category, id, name, label, tree_value): (&str, String, String, Bson, Option<Document>) = match original
            .get_str("apiCategory")
            .unwrap_or_default()
        {
            "INSTANCES" => {
                let filter = doc! { "name": given("instanceName"), "user": user.clone() };
                let filter = generic::cast_filter(Model::Instances, &filter).map_err(thrown_as_is)?;
                let instance = app.find_one(collection::INSTANCES, filter).await?;
                let instance_name = instance
                    .and_then(|instance| instance.get("name").filter(|name| is_truthy(name)).cloned())
                    .unwrap_or_else(|| given("instanceName"));
                let label = api_name(&text("instanceApiName"));
                let parts = [shown(&instance_name), text("databaseName"), text("collectionName"), shown(&label)];
                event.insert("instanceNameUI", instance_name);
                event.insert("apiNameUI", label.clone());
                (
                    INSTANCES,
                    format!("{INSTANCES}:{}", parts.join(":")),
                    format!("{INSTANCES}/{}", parts.join("/")),
                    label,
                    None,
                )
            }
            "CUSTOM_APIS" => {
                let filter = doc! { "name": given("customApiName"), "user": given("user") };
                let filter = generic::cast_filter(Model::CustomApis, &filter).map_err(thrown_as_is)?;
                let found = app.find_one(collection::CUSTOM_APIS, filter).await?;
                let custom_name = found
                    .as_ref()
                    .and_then(|custom| custom.get("name").filter(|name| is_truthy(name)).cloned())
                    .unwrap_or_else(|| given("customApiName"));
                let custom_path = found
                    .as_ref()
                    .and_then(|custom| custom.get("path").filter(|path| is_truthy(path)).cloned())
                    .unwrap_or_else(|| custom_name.clone());
                event.insert("apiNameUI", custom_name.clone());
                let Some(custom) = found else {
                    return Err(js_error("TypeError", "Cannot read properties of null (reading 'requestMethod')"));
                };
                let field = |name: &str| custom.get(name).cloned().unwrap_or(Bson::Undefined);
                let method = field("requestMethod");
                let value = doc! {
                    "_id": given("_id"), "requestMethod": method.clone(), "path": field("path"), "name": field("name"),
                    "apiCategory": "CUSTOM_APIS",
                };
                let name = format!("{CUSTOM_APIS}{}:{}", shown(&custom_path), shown(&method));
                (CUSTOM_APIS, format!("{CUSTOM_APIS}:{}", shown(&custom_name)), name, custom_name, Some(value))
            }
            "SYSTEM_APIS" => {
                let label = api_name(&text("systemApiName"));
                event.insert("apiNameUI", label.clone());
                (
                    SYSTEM_APIS,
                    format!("{SYSTEM_APIS}:{}", shown(&label)),
                    format!("{SYSTEM_APIS}/{}", shown(&label)),
                    label,
                    None,
                )
            }
            "WEB_SOCKET_EVENT" => {
                let Some(Bson::String(name)) = original.get("name").cloned() else {
                    return Err(js_error("TypeError", "Cannot read properties of undefined (reading 'replace')"));
                };
                let label = name.replacen(&format!("{}/", super::trees::dirname(&name)), "", 1);
                event.insert("apiNameUI", name.as_str());
                (
                    WEB_SOCKET_EVENTS,
                    format!("{WEB_SOCKET_EVENTS}:{name}"),
                    format!("{WEB_SOCKET_EVENTS}/{name}"),
                    Bson::String(label),
                    None,
                )
            }
            // An event of no kind the page knows : its names stay unknown.
            _ => {
                for name in ["id", "idGit", "nameUI", "text", "categoryUI", "treeValueObj"] {
                    event.insert(name, Bson::Undefined);
                }
                continue;
            }
        };
        event.insert("id", id);
        event.insert("idGit", git);
        event.insert("nameUI", name);
        event.insert("text", label);
        event.insert("categoryUI", category);
        event.insert("treeValueObj", tree_value.map_or(Bson::Undefined, Bson::Document));
    }
    Ok(())
}

/// `getWebSocketEventsForUIFromAPIPath` : the active events of the account, or the ones the `find` of the body
/// names among the events of the account, with their names for the page.
///
/// The Node.js backend hands the `find` of the body to the database as it came : a person of one account who asks
/// with `{ find: {} }` is answered the events of every account, with their code. Here a filter finds events of
/// the account of the page and no others, whatever it says.
async fn events_for_page(app: &App, api_path: &str, find: Option<&Bson>) -> Result<Vec<Document>, Thrown> {
    let user = app.person_of_path(api_path).await?;
    let Some(id) = user.as_ref().map(|user| user.get("_id").cloned().unwrap_or(Bson::Undefined)) else {
        return Err(js_error("TypeError", "Cannot read properties of null (reading '_id')"));
    };
    let mut events = match find.filter(|find| is_truthy(find)) {
        Some(Bson::Document(find)) => {
            let asked = generic::cast_filter(Model::WebSocketEvents, find).map_err(thrown_as_is)?;
            let of_account = if asked.is_empty() {
                doc! { "user": id.clone() }
            } else {
                doc! { "$and": [asked, { "user": id.clone() }] }
            };
            events_found(app, of_account, None).await?
        }
        Some(_) => events_of(app, &doc! { "user": id.clone() }, None).await?,
        None => events_of(app, &doc! { "user": id.clone(), "active": true }, None).await?,
    };
    with_names(app, &mut events, &id).await?;
    Ok(events)
}

/// `POST /web-socket-events/:apiPath/get-ws-event-kendo-grid` (`getWSEventKendoGrid`).
pub(super) async fn grid(app: &App, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let find = request.body.as_document().and_then(|body| body.get("find"));
    let events = events_for_page(app, api_path, find).await?;
    Ok(Bson::Array(events.into_iter().map(Bson::Document).collect()))
}

/// `POST /functions/:apiPath/get-ws-event-kendo-tree` (`getWSEventKendoTree`) : the events by their names, each
/// node with the id of its event, what the tree keeps of it, and the providers of tokens it names.
pub(super) async fn tree(app: &App, api_path: &str) -> Result<Bson, Thrown> {
    let events = events_for_page(app, api_path, None).await?;
    let mut items: Vec<(String, (String, Bson))> = Vec::with_capacity(events.len());
    for event in events {
        let Some(Bson::String(name)) = event.get("nameUI").cloned() else {
            return Err(js_error("TypeError", "Cannot read properties of undefined (reading 'toLowerCase')"));
        };
        let mut value = doc! { "_id": event.get("_id").cloned().unwrap_or(Bson::Undefined) };
        if let Some(Bson::Document(kept)) = event.get("treeValueObj") {
            value.extend(kept.clone());
        }
        value.insert("id", event.get("id").cloned().unwrap_or(Bson::Undefined));
        value.insert("authProviders", provider_names(&event));
        items.push((name.clone(), (name, Bson::Document(value))));
    }
    super::trees::ordered(&mut items);
    let items: Vec<(String, Bson)> = items.into_iter().map(|(_, item)| item).collect();
    Ok(super::trees::tree("/", &items))
}

/// `getAuthProviderNamesOfWSEvent` : the providers an event names, once each, without the empty ones.
fn provider_names(event: &Document) -> Bson {
    let mut names: Vec<Bson> = Vec::new();
    if let Ok(given) = event.get_array("authProviders") {
        for name in given.iter().filter(|name| is_truthy(name)) {
            if !names.iter().any(|known| am_value::js::value::strict_equals(known, name)) {
                names.push(name.clone());
            }
        }
    }
    Bson::Array(names)
}

/// `POST /web-socket-events/:apiPath/web-socket-user-can-connect-api-list` (`getWebSocketUserCanConnectAPIList`) :
/// the code of each active event which says who may connect, as an API to try.
pub(super) async fn can_connect_list(app: &App, api_path: &str) -> Result<Bson, Thrown> {
    let user = account(app, api_path).await?;
    let user_id = user.get("_id").cloned().unwrap_or(Bson::Undefined);
    let select = doc! {
        "versions.apiCodeStrJS": 0, "versions.apiCodeStrMap": 0,
        "versions.preHooks.hookCodeMap": 0, "versions.postHooks.hookCodeMap": 0,
    };
    let mut events = events_of(app, &doc! { "user": user_id.clone(), "active": true }, Some(select)).await?;
    with_names(app, &mut events, &user_id).await?;
    let access = crate::sites::api_docs::defaults().get("apiAccessTypeSystemApis").cloned().unwrap_or(Bson::Undefined);
    let timeout = crate::sites::api_docs::prebuilt(app, "SandboxRequestTimeout").unwrap_or(Bson::Null);
    let mut listed = Vec::with_capacity(events.len());
    for event in &events {
        let id = event.get("_id").map_or_else(|| "undefined".to_owned(), to_text);
        let field = |name: &str| event.get(name).cloned().unwrap_or(Bson::Undefined);
        let mut api = doc! {
            "guid": field("guid"), "id": id.as_str(), "name": field("nameUI"), "url": id.as_str(), "requestMethod": "POST",
            "apiAccessType": access.clone(), "reqBodyFormData": [], "autoAddReqBodyFormData": true,
            "requestBodyTypeSupported": ["JSON", "FORM_DATA"], "categoryRedis": "GET_DATA",
        };
        api.insert(
            "codeVersions",
            event
                .get("versions")
                .filter(|versions| is_truthy(versions))
                .cloned()
                .unwrap_or_else(|| Bson::Array(Vec::new())),
        );
        api.insert("code", field("canUserConnectViaWSCode"));
        api.insert("headers", vec![timeout.clone()]);
        api.extend(doc! { "params": [], "queryParams": [], "isHavingBody": true, "autoAddHeaders": true, "autoAddParams": true, "autoAddQueryParams": true, "isHavingCode": false });
        listed.push(Bson::Document(api));
    }
    Ok(Bson::Array(listed))
}

#[cfg(test)]
mod tests {
    use bson::oid::ObjectId;

    use super::*;
    use crate::testing::{installation, person};

    /// The message of what a page threw.
    fn thrown(thrown: Thrown) -> String {
        match thrown {
            Thrown::Exception(exception) => exception.message,
            other => format!("{other:?}"),
        }
    }

    fn text<'a>(event: &'a Document, name: &str) -> &'a str {
        event.get_str(name).unwrap_or("(none)")
    }

    #[test]
    fn the_providers_of_an_event_are_named_once() {
        assert_eq!(
            provider_names(&doc! { "authProviders": ["staff", "", "customers", "staff", Bson::Null] }),
            Bson::Array(vec![Bson::String("staff".to_owned()), Bson::String("customers".to_owned())])
        );
        assert_eq!(provider_names(&doc! { "authProviders": [] }), Bson::Array(Vec::new()));
        assert_eq!(provider_names(&doc! { "authProviders": "staff" }), Bson::Array(Vec::new()));
        assert_eq!(provider_names(&Document::new()), Bson::Array(Vec::new()));
    }

    #[tokio::test]
    async fn the_page_of_the_web_socket_events_names_each_event_by_what_it_is_of() {
        let Some((app, _root)) = installation("ws_events_page").await else { return };
        let shop = person(&app, "ADMIN", "shop@example.com", "the password of shop").await;
        let id = ObjectId::parse_str(shop.get_str("_id").expect("an id")).expect("an id");
        let other = ObjectId::new();
        let store = |model: Model, row: Document| {
            let app = std::sync::Arc::clone(&app);
            async move {
                generic::documents(&app, model).await.insert_one(row).await.expect("stored");
                crate::sites::written(&app, model.spec().collection).await;
            }
        };
        store(
            Model::Instances,
            doc! { "_id": ObjectId::new(), "guid": "i1", "name": "mongo", "user": id, "active": true },
        )
        .await;
        store(Model::CustomApis, doc! { "_id": ObjectId::new(), "guid": "c1", "name": "getOrders", "path": "/get-orders", "requestMethod": "GET", "user": id, "active": true }).await;
        let event = |guid: &str, more: Document| {
            let mut row = doc! { "_id": ObjectId::new(), "guid": guid, "user": id, "active": true };
            row.extend(more);
            row
        };
        let of_table = event(
            "w1",
            doc! { "apiCategory": "INSTANCES", "instanceName": "mongo", "databaseName": "shop", "collectionName": "orders", "instanceApiName": "GEN_GET_ALL" },
        );
        let of_custom = event(
            "w2",
            doc! { "apiCategory": "CUSTOM_APIS", "customApiName": "getOrders", "authProviders": ["staff", "staff"] },
        );
        let of_system = event("w3", doc! { "apiCategory": "SYSTEM_APIS", "systemApiName": "ENCRYPT_DATA" });
        let own = event(
            "w4",
            doc! { "apiCategory": "WEB_SOCKET_EVENT", "name": "default/orders", "canUserConnectViaWSCode": "return { canConnect: true };" },
        );
        let mut events = vec![of_table.clone(), of_custom.clone(), of_system.clone(), own.clone()];
        with_names(&app, &mut events, &Bson::ObjectId(id)).await.expect("named");
        let shown: Vec<(&str, &str, &str, &str, &str)> = events
            .iter()
            .map(|event| {
                (
                    text(event, "id"),
                    text(event, "nameUI"),
                    text(event, "text"),
                    text(event, "categoryUI"),
                    text(event, "idGit"),
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                (
                    "Instance APIs:mongo:shop:orders:Get all - gen",
                    "Instance APIs/mongo/shop/orders/Get all - gen",
                    "Get all - gen",
                    "Instance APIs",
                    "w1"
                ),
                ("Custom APIs:getOrders", "Custom APIs/get-orders:GET", "getOrders", "Custom APIs", "w2"),
                ("System APIs:Encrypt data", "System APIs/Encrypt data", "Encrypt data", "System APIs", "w3"),
                (
                    "WebSocket Events:default/orders",
                    "WebSocket Events/default/orders",
                    "orders",
                    "WebSocket Events",
                    "default/orders"
                ),
            ]
        );
        assert_eq!((text(&events[0], "instanceNameUI"), text(&events[0], "apiNameUI")), ("mongo", "Get all - gen"));
        assert_eq!((text(&events[1], "apiNameUI"), text(&events[3], "apiNameUI")), ("getOrders", "default/orders"));
        // What the tree keeps of the event of a custom API.
        let kept = events[1].get_document("treeValueObj").expect("what the tree keeps");
        assert_eq!(
            (text(kept, "requestMethod"), text(kept, "path"), text(kept, "name"), text(kept, "apiCategory")),
            ("GET", "/get-orders", "getOrders", "CUSTOM_APIS")
        );
        assert_eq!(events[0].get("treeValueObj"), Some(&Bson::Undefined));
        // Names which were found already stay ; an event of no kind the page knows has none.
        let before = events.clone();
        with_names(&app, &mut events, &Bson::ObjectId(id)).await.expect("named again");
        assert_eq!(events, before);
        let mut unknown = vec![event("w5", doc! { "apiCategory": "SOMETHING_ELSE" })];
        with_names(&app, &mut unknown, &Bson::ObjectId(id)).await.expect("named");
        assert_eq!(unknown[0].get("id"), Some(&Bson::Undefined));
        assert_eq!(unknown[0].get("nameUI"), Some(&Bson::Undefined));
        // An instance which is not there any more is shown by the name the event has ; an API without a name too.
        let mut orphans = vec![
            event(
                "w6",
                doc! { "apiCategory": "INSTANCES", "instanceName": "gone", "databaseName": "d", "collectionName": "c", "instanceApiName": "NO_SUCH_API" },
            ),
            event("w7", doc! { "apiCategory": "SYSTEM_APIS", "systemApiName": "NO_SUCH_API" }),
        ];
        with_names(&app, &mut orphans, &Bson::ObjectId(id)).await.expect("named");
        assert_eq!(text(&orphans[0], "id"), "Instance APIs:gone:d:c:undefined");
        assert_eq!(text(&orphans[1], "id"), "System APIs:undefined");
        // What the Node.js backend throws for an event whose custom API is gone, and for one of its own without a name.
        let mut no_api = vec![event("w8", doc! { "apiCategory": "CUSTOM_APIS", "customApiName": "gone" })];
        assert_eq!(
            with_names(&app, &mut no_api, &Bson::ObjectId(id)).await.map_err(thrown),
            Err("Cannot read properties of null (reading 'requestMethod')".to_owned())
        );
        let mut no_name = vec![event("w9", doc! { "apiCategory": "WEB_SOCKET_EVENT" })];
        assert_eq!(
            with_names(&app, &mut no_name, &Bson::ObjectId(id)).await.map_err(thrown),
            Err("Cannot read properties of undefined (reading 'replace')".to_owned())
        );

        // The page itself : the active events of the account, and no others.
        for row in [of_table, of_custom, of_system, own] {
            store(Model::WebSocketEvents, row).await;
        }
        store(
            Model::WebSocketEvents,
            event("w10", doc! { "apiCategory": "WEB_SOCKET_EVENT", "name": "not-active", "active": false }),
        )
        .await;
        let mut theirs = event("w11", doc! { "apiCategory": "WEB_SOCKET_EVENT", "name": "of-somebody-else" });
        theirs.insert("user", other);
        store(Model::WebSocketEvents, theirs).await;

        let listed = grid(&app, &ApiRequest::default(), "shop").await.expect("the grid");
        let mut ids: Vec<String> = listed
            .as_array()
            .expect("a list")
            .iter()
            .filter_map(Bson::as_document)
            .map(|event| text(event, "id").to_owned())
            .collect();
        ids.sort();
        assert_eq!(
            ids,
            [
                "Custom APIs:getOrders",
                "Instance APIs:mongo:shop:orders:Get all - gen",
                "System APIs:Encrypt data",
                "WebSocket Events:default/orders"
            ]
        );
        // The grid of the events a filter of the page names : the ones which are not active too.
        let names_of = |find: Bson| {
            let app = std::sync::Arc::clone(&app);
            async move {
                let asked = ApiRequest { body: Bson::Document(doc! { "find": find }), ..ApiRequest::default() };
                let found = grid(&app, &asked, "shop").await.expect("the grid");
                let mut names: Vec<String> = found
                    .as_array()
                    .expect("a list")
                    .iter()
                    .filter_map(Bson::as_document)
                    .map(|event| text(event, "guid").to_owned())
                    .collect();
                names.sort();
                names
            }
        };
        assert_eq!(names_of(Bson::Document(doc! { "user": id.to_hex(), "name": "not-active" })).await, ["w10"]);
        assert_eq!(names_of(Bson::Document(doc! { "guid": { "$in": ["w1", "w3"] } })).await, ["w1", "w3"]);
        // A filter finds events of the account of the page and no others, whatever it says : not every event of the
        // installation, not the ones of another account by its id or by their names.
        let all_of_shop = ["w1", "w10", "w2", "w3", "w4"];
        assert_eq!(names_of(Bson::Document(Document::new())).await, all_of_shop);
        assert_eq!(names_of(Bson::String("anything".to_owned())).await, all_of_shop);
        assert_eq!(names_of(Bson::Document(doc! { "user": { "$ne": id.to_hex() } })).await, [] as [&str; 0]);
        assert_eq!(names_of(Bson::Document(doc! { "user": other.to_hex() })).await, [] as [&str; 0]);
        assert_eq!(names_of(Bson::Document(doc! { "name": "of-somebody-else" })).await, [] as [&str; 0]);
        assert_eq!(
            names_of(Bson::Document(doc! { "$or": [{ "name": "of-somebody-else" }, { "guid": "w4" }] })).await,
            ["w4"]
        );
        // The tree : the events by the names they are shown by, each with its id and its providers.
        let shown = keys_json(&tree(&app, "shop").await.expect("the tree"));
        for part in [
            "Instance APIs",
            "Custom APIs",
            "System APIs",
            "WebSocket Events",
            r#""id":"Custom APIs:getOrders""#,
            r#""authProviders":["staff"]"#,
            r#""id":"WebSocket Events:default/orders""#,
        ] {
            assert!(shown.contains(part), "{part} in {shown}");
        }
        assert!(!shown.contains("not-active") && !shown.contains("of-somebody-else"), "{shown}");
        // The code of each event which says who may connect, as an API to try.
        let apis = can_connect_list(&app, "shop").await.expect("the list");
        let apis: Vec<&Document> = apis.as_array().expect("a list").iter().filter_map(Bson::as_document).collect();
        assert_eq!(apis.len(), 4);
        let own = apis
            .iter()
            .find(|api| text(api, "name") == "WebSocket Events/default/orders")
            .expect("the event of the account");
        assert_eq!(
            (text(own, "requestMethod"), text(own, "code"), text(own, "guid")),
            ("POST", "return { canConnect: true };", "w4")
        );
        assert_eq!(own.get_bool("isHavingBody").ok(), Some(true));
        assert_eq!(text(own, "id"), text(own, "url"));

        // An account which is not there.
        for missing in [
            grid(&app, &ApiRequest::default(), "nobody").await.map_err(thrown),
            tree(&app, "nobody").await.map_err(thrown),
            can_connect_list(&app, "nobody").await.map_err(thrown),
        ] {
            assert_eq!(missing, Err("Cannot read properties of null (reading '_id')".to_owned()));
        }
        crate::testing::drop_database(&app).await;
    }

    fn keys_json(value: &Bson) -> String {
        crate::ws::keys::js_json(value)
    }
}
