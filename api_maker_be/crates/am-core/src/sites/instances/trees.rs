//! The trees of the side bars of the admin panel (`CustomApiMUtils.get*Tree`, `InstancesMUtils.getAllSchemasTree`) :
//! the custom APIs by their paths, the utility classes by their folders, the events and the schemas by their names,
//! each item a node of folders (`GetTreeFromStringArray`).

use std::collections::HashMap;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::api_lists::{account_of_path, default_secret, keys_of};
use super::js_error;
use crate::app::{App, collection};
use crate::error::Thrown;
use crate::sites::api_docs::has_written_docs;
use crate::sites::generic::cast_filter;
use crate::sites::models::Model;

/// `GetTreeFromStringArray.main` : a node per part of the path of every item, in the order the items come. A
/// node is `{ text, _id, value, items }`, its `_id` its path; a folder takes the value of the first item which
/// made it, as the Node.js backend gives it.
pub(super) fn tree(splitter: &str, items: &[(String, Bson)]) -> Bson {
    struct Node {
        text: String,
        id: String,
        value: Bson,
        items: Option<Vec<usize>>,
    }
    let mut nodes: Vec<Node> = Vec::new();
    let mut roots: Vec<usize> = Vec::new();
    let mut by_path: HashMap<String, usize> = HashMap::new();
    for (path, value) in items {
        let parts: Vec<&str> = path.split(splitter).filter(|part| !part.is_empty()).collect();
        for (depth, part) in parts.iter().enumerate() {
            let current = parts[..=depth].join(splitter);
            if by_path.contains_key(&current) {
                continue;
            }
            let node = Node { text: (*part).to_owned(), id: current.clone(), value: value.clone(), items: None };
            nodes.push(node);
            let index = nodes.len() - 1;
            match by_path.get(&parts[..depth].join(splitter)).copied() {
                Some(parent) => nodes[parent].items.get_or_insert_with(Vec::new).push(index),
                None => roots.push(index),
            }
            by_path.insert(current, index);
        }
    }
    fn written(nodes: &[Node], index: usize) -> Bson {
        let node = &nodes[index];
        let mut out = doc! { "text": &node.text, "_id": &node.id, "value": node.value.clone() };
        if let Some(items) = &node.items {
            out.insert("items", items.iter().map(|child| written(nodes, *child)).collect::<Vec<Bson>>());
        }
        Bson::Document(out)
    }
    Bson::Array(roots.iter().map(|root| written(&nodes, *root)).collect())
}

/// `_.orderBy(items, o => key(o).toLowerCase())` : the order of the keys in small letters, by their units of
/// UTF-16 as JavaScript compares texts; items with the same key keep their order.
pub(super) fn ordered<T>(items: &mut [(String, T)]) {
    items.sort_by(|left, right| left.0.to_lowercase().encode_utf16().cmp(right.0.to_lowercase().encode_utf16()));
}

/// The account of a path; the Node.js backend reads its id right away.
async fn account(app: &App, api_path: &str) -> Result<std::sync::Arc<Document>, Thrown> {
    account_of_path(app, api_path)
        .await?
        .ok_or_else(|| js_error("TypeError", "Cannot read properties of null (reading '_id')"))
}

/// The items of a model of an account, active, with a projection (`MR.findCacheOriginal`).
async fn items_of(app: &App, model: Model, user: &Document, select: Document) -> Result<Vec<Document>, Thrown> {
    let id = user.get("_id").cloned().unwrap_or(Bson::Null);
    let filter = cast_filter(model, &doc! { "user": id, "active": true })?;
    let found = app.find_projected(model.spec().collection, filter, select).await?;
    Ok(found.iter().map(|item| Document::clone(item)).collect())
}

/// The value of a field, `undefined` when it is not there.
fn field(item: &Document, name: &str) -> Bson {
    item.get(name).cloned().unwrap_or(Bson::Undefined)
}

/// `POST /functions/:apiPath/get-custom-apis-tree` : the custom APIs by their paths and methods, each with how it
/// is reached and what its versions hold.
pub(super) async fn custom_apis(app: &App, api_path: &str) -> Result<Bson, Thrown> {
    let user = account(app, api_path).await?;
    let mut select = Document::new();
    for name in [
        "name",
        "guid",
        "user",
        "path",
        "requestMethod",
        "apiAccessType",
        "authProviders",
        "runOnNativeProcess",
        "enableCaching",
        "separateSandboxSettings",
        "reqBodySchema",
        "reqQueryParametersSchema",
        "customApiTimeoutInSeconds",
        "acceptOnlyEncryptedData",
        "fileUpload",
        "apiDocs",
        "createdAt",
        "updatedAt",
        "versions.name",
        "versions.version",
        "versions.isActive",
        "versions.preHooks.name",
        "versions.postHooks.name",
        // The language and the runtime of the code : the tree shows them, with their logos.
        "codeLanguage",
        "codeRuntime",
    ] {
        select.insert(name, 1);
    }
    let apis = items_of(app, Model::CustomApis, &user, select).await?;
    let secret = default_secret(app, user.get("_id").unwrap_or(&Bson::Null)).await?;
    let keys = keys_of(app, secret.as_ref())?;
    let mut items: Vec<(String, (String, Bson))> = Vec::with_capacity(apis.len());
    for api in &apis {
        let id = field(api, "_id");
        let generators = crate::sites::api_docs::generators_of(app, Some(api), secret.as_ref()).await?;
        let asked =
            crate::sites::api_docs::Asked { secret: secret.as_ref(), keys: keys.as_ref(), generators: &generators };
        let mut headers = crate::sites::api_docs::headers(
            app,
            &asked,
            &to_text(&id),
            crate::sites::api_docs::category::CUSTOM_APIS,
            &[],
            Some(api),
        );
        if let Some(seconds) = api.get("customApiTimeoutInSeconds").filter(|seconds| is_truthy(seconds)) {
            let millis = am_value::js::value::to_number(seconds) * 1000.0;
            for header in &mut headers {
                if let Bson::Document(header) = header
                    && header.get_str("name").ok() == Some(crate::consts::header::SANDBOX_TIMEOUT)
                {
                    header.insert("value", am_value::json5::number_value(millis));
                }
            }
        }
        // `setAuthBooleanInObjFromHeaders`
        let mut flags = doc! { "apiAccessType": field(api, "apiAccessType"), "headers": headers };
        crate::sites::api_docs::set_auth_flags(&mut flags);
        let flag = |name: &str| flags.get(name).cloned().unwrap_or(Bson::Undefined);
        let versions: Vec<&Document> = api
            .get_array("versions")
            .map(|versions| versions.iter().filter_map(Bson::as_document).collect())
            .unwrap_or_default();
        let active = versions.iter().find(|version| version.get("isActive").is_some_and(is_truthy));
        let count_of = |kind: &str| -> i32 {
            active
                .and_then(|version| version.get_array(kind).ok())
                .map_or(0, |hooks| i32::try_from(hooks.len()).unwrap_or(i32::MAX))
        };
        let active_name =
            active.map_or(Bson::Undefined, |version| match version.get("name").filter(|name| is_truthy(name)) {
                Some(name) => name.clone(),
                None => field(version, "version"),
            });
        let whole = Bson::Document(api.clone());
        let at = |path: &str| am_value::js::value::get_path(&whole, path).cloned();
        let mut value = doc! {
            "_id": id.clone(), "name": field(api, "name"), "guid": field(api, "guid"), "user": field(api, "user"),
            "label": field(api, "name"), "path": field(api, "path"), "requestMethod": field(api, "requestMethod"),
            "authProviders": field(api, "authProviders"),
        };
        value.extend(doc! {
            "hasAmAuth": flag("hasAmAuth"), "isPublic": flag("isPublic"), "hasAmDBAuth": flag("hasAmDBAuth"),
            "hasAwsAuth": flag("hasAwsAuth"), "hasAzureAuth": flag("hasAzureAuth"), "hasGoogleAuth": flag("hasGoogleAuth"),
            "noAccess": flag("noAccess"), "apiAccessType": field(api, "apiAccessType"),
            "runOnNativeProcess": field(api, "runOnNativeProcess"), "enableCaching": field(api, "enableCaching"),
            "hasReqBodySchema": api.get("reqBodySchema").is_some_and(is_truthy),
            "hasReqQueryParametersSchema": api.get("reqQueryParametersSchema").is_some_and(is_truthy),
            "hasSeparateSandboxSettings": at("separateSandboxSettings.enableSeparateSandboxForThis").unwrap_or(Bson::Undefined),
            "customApiTimeoutInSeconds": field(api, "customApiTimeoutInSeconds"),
        });
        value.extend(doc! {
            "acceptOnlyEncryptedData": field(api, "acceptOnlyEncryptedData"), "createdAt": field(api, "createdAt"),
            "updatedAt": field(api, "updatedAt"), "versionCount": i32::try_from(versions.len()).unwrap_or(i32::MAX),
            "activeVersionName": active_name, "preHookCount": count_of("preHooks"), "postHookCount": count_of("postHooks"),
            "hasFileUpload": at("fileUpload.enable").is_some_and(|enable| is_truthy(&enable)),
            "hasApiDocs": has_written_docs(api),
            "codeLanguage": field(api, "codeLanguage"), "codeRuntime": field(api, "codeRuntime"),
        });
        let path = match api.get("path") {
            Some(Bson::String(path)) => path.clone(),
            _ => return Err(js_error("TypeError", "Cannot read properties of undefined (reading 'toLowerCase')")),
        };
        let path_and_method =
            format!("{path}:{}", api.get("requestMethod").map_or_else(|| "undefined".to_owned(), to_text));
        items.push((path, (path_and_method, Bson::Document(value))));
    }
    ordered(&mut items);
    let items: Vec<(String, Bson)> = items.into_iter().map(|(_, item)| item).collect();
    Ok(tree("/", &items))
}

/// `POST /functions/:apiPath/get-utility-class-kendo-tree` : the utility classes by their folders.
pub(super) async fn utility_classes(app: &App, api_path: &str) -> Result<Bson, Thrown> {
    let user = account(app, api_path).await?;
    let classes = items_of(app, Model::UtilityClasses, &user, doc! { "name": 1, "folderPath": 1, "guid": 1 }).await?;
    let mut items: Vec<(String, (String, Bson))> = classes
        .iter()
        .map(|class| {
            let text = |name: &str| class.get(name).map_or_else(|| "undefined".to_owned(), to_text);
            let path = format!("{}/{}", text("folderPath"), text("name"));
            let value = doc! {
                "_id": field(class, "_id"), "name": field(class, "name"), "label": field(class, "name"), "utilPath": &path,
                "guid": field(class, "guid"),
            };
            (path.clone(), (path, Bson::Document(value)))
        })
        .collect();
    ordered(&mut items);
    let items: Vec<(String, Bson)> = items.into_iter().map(|(_, item)| item).collect();
    Ok(tree("/", &items))
}

/// `POST /functions/:apiPath/get-event-kendo-tree` : the events by their names, each named by its last part.
pub(super) async fn events(app: &App, api_path: &str) -> Result<Bson, Thrown> {
    let user = account(app, api_path).await?;
    let events = items_of(app, Model::AmEvents, &user, doc! { "name": 1 }).await?;
    let mut items = Vec::with_capacity(events.len());
    for event in &events {
        let Some(Bson::String(name)) = event.get("name") else {
            return Err(js_error("TypeError", "Cannot read properties of undefined (reading 'replace')"));
        };
        let label = name.replacen(&format!("{}/", dirname(name)), "", 1);
        let value = doc! { "_id": field(event, "_id"), "name": name.as_str(), "text": label };
        items.push((name.clone(), (name.clone(), Bson::Document(value))));
    }
    ordered(&mut items);
    let items: Vec<(String, Bson)> = items.into_iter().map(|(_, item)| item).collect();
    Ok(tree("/", &items))
}

/// `path.dirname` of POSIX, as Node.js writes it : the path up to the slash before its last part (`a//b` gives
/// `a/`), `.` for a name without a folder, `/` for the root.
pub(super) fn dirname(path: &str) -> String {
    let bytes = path.as_bytes();
    if bytes.is_empty() {
        return ".".to_owned();
    }
    let has_root = bytes[0] == b'/';
    let mut end = None;
    let mut matched_slash = true;
    for at in (1..bytes.len()).rev() {
        if bytes[at] == b'/' {
            if !matched_slash {
                end = Some(at);
                break;
            }
        } else {
            matched_slash = false;
        }
    }
    match end {
        None if has_root => "/".to_owned(),
        None => ".".to_owned(),
        Some(1) if has_root => "//".to_owned(),
        Some(end) => path[..end].to_owned(),
    }
}

/// `POST /instances/:apiPath/get-all-schemas-tree` : the schemas of the active instances of an account, by
/// instance, database and table.
pub(super) async fn schemas(app: &App, api_path: &str) -> Result<Bson, Thrown> {
    let user = app
        .account_of_path(api_path)
        .await?
        .ok_or_else(|| Thrown::exception(format!("Invalid user path '{api_path}' provided.")))?;
    let id = user.get("_id").cloned().unwrap_or(Bson::Null);
    let instances = app
        .find(collection::INSTANCES, cast_filter(Model::Instances, &doc! { "user": id.clone(), "active": true })?)
        .await?;
    let names: Vec<Bson> = instances.iter().map(|instance| field(instance, "name")).collect();
    let filter = cast_filter(Model::Schemas, &doc! { "instanceName": { "$in": names }, "user": id, "active": true })?;
    let projection = doc! { "_id": 1, "instanceName": 1, "databaseName": 1, "collectionName": 1 };
    let schemas = crate::sites::generic::documents(app, Model::Schemas)
        .await
        .find(filter)
        .projection(projection)
        .await
        .map_err(crate::engine::mongo::exception)?;
    let schemas: Vec<Document> =
        futures_util::TryStreamExt::try_collect(schemas).await.map_err(crate::engine::mongo::exception)?;
    let items: Vec<(String, Bson)> = schemas
        .iter()
        .map(|schema| {
            let text = |name: &str| schema.get(name).map_or_else(|| "undefined".to_owned(), to_text);
            let path = format!("{}:{}:{}", text("instanceName"), text("databaseName"), text("collectionName"));
            (path, Bson::Document(doc! { "_id": field(schema, "_id") }))
        })
        .collect();
    Ok(tree(":", &items))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tree_is_made_as_the_node_backend_makes_it() {
        let value = |name: &str| Bson::String(name.to_owned());
        let items = [
            ("/a/b:GET".to_owned(), value("first")),
            ("/a/c:POST".to_owned(), value("second")),
            ("/d:GET".to_owned(), value("third")),
        ];
        let made = am_value::json::to_string(&tree("/", &items));
        assert_eq!(
            made,
            r#"[{"text":"a","_id":"a","value":"first","items":[{"text":"b:GET","_id":"a/b:GET","value":"first"},{"text":"c:POST","_id":"a/c:POST","value":"second"}]},{"text":"d:GET","_id":"d:GET","value":"third"}]"#
        );
    }

    #[test]
    fn folders_are_named_as_posix_names_them() {
        assert_eq!(dirname("a/b/c"), "a/b");
        assert_eq!(dirname("c"), ".");
        assert_eq!(dirname("/a"), "/");
        assert_eq!(dirname("a//b"), "a/");
        assert_eq!(dirname("//a"), "//");
        assert_eq!(dirname("a/b/"), "a");
        assert_eq!(dirname("/"), "/");
    }

    #[test]
    fn items_are_ordered_as_lodash_orders_them() {
        let mut items = vec![("b".to_owned(), 1), ("A".to_owned(), 2), ("a".to_owned(), 3), ("_".to_owned(), 4)];
        ordered(&mut items);
        assert_eq!(items.iter().map(|(_, value)| *value).collect::<Vec<_>>(), [4, 2, 3, 1]);
    }
}
