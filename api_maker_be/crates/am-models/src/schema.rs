//! The schemas of API Maker's own collections, as the Node.js backend defines them for mongoose.
//!
//! `am-core/assets/models.json` holds them, where a new path of a model is added : for every path its kind and the options mongoose casts, fills and validates by.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use am_memory::kept::Kept;

use bson::Bson;
use serde_json::Value as Json;

/// The key mongoose counts the versions of a document under.
pub const VERSION_KEY: &str = "__v";
/// When a document was made.
pub const CREATED_AT: &str = "createdAt";
/// When a document was last changed.
pub const UPDATED_AT: &str = "updatedAt";

/// What the values of a path are.
#[derive(Debug, Clone)]
pub enum Kind {
    /// Text.
    String,
    /// A number.
    Number,
    /// True or false.
    Boolean,
    /// A moment.
    Date,
    /// An id.
    ObjectId,
    /// Anything.
    Mixed,
    /// A list of values of one kind.
    Array(Box<Path>),
    /// A list of sub documents.
    Documents(Arc<Schema>),
}

impl Kind {
    /// The name mongoose gives the kind in a cast error.
    #[must_use]
    pub fn in_errors(&self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Number => "Number",
            Self::Boolean => "Boolean",
            Self::Date => "date",
            Self::ObjectId => "ObjectId",
            Self::Mixed => "Mixed",
            Self::Array(_) => "Array",
            Self::Documents(_) => "embedded",
        }
    }

    /// The name of the schema type (`schema.instance`).
    #[must_use]
    pub fn instance(&self) -> &'static str {
        match self {
            Self::String => "String",
            Self::Number => "Number",
            Self::Boolean => "Boolean",
            Self::Date => "Date",
            Self::ObjectId => "ObjectId",
            Self::Mixed => "Mixed",
            Self::Array(_) | Self::Documents(_) => "Array",
        }
    }
}

/// What a path holds when nothing is given for it.
#[derive(Debug, Clone, PartialEq)]
pub enum Default {
    /// Nothing.
    None,
    /// A value of the schema.
    Value(Bson),
    /// The moment the models were loaded (`default: new Date()` in a schema).
    Started,
    /// A new id (`_id`).
    NewId,
    /// An empty list.
    EmptyArray,
    /// An empty object, made by a function : filled in after the given values are set.
    EmptyObject,
}

/// One path of a schema.
#[derive(Debug, Clone)]
pub struct Path {
    /// The path, with dots for nested objects (`settings.sandbox.count`).
    pub name: String,
    /// The path in its parts.
    pub parts: Vec<String>,
    /// What its values are.
    pub kind: Kind,
    /// The message of the error when the path has no value, for a path which needs one.
    pub required: Option<String>,
    /// Whether the white space around a text is taken away.
    pub trim: bool,
    /// What the path holds when nothing is given.
    pub default: Default,
    /// Whether the value can not be changed once the document is stored.
    pub immutable: bool,
}

impl Path {
    /// Whether the default is filled in before the given values are set (after them otherwise).
    #[must_use]
    pub fn default_runs_first(&self) -> bool {
        match self.default {
            Default::None => false,
            Default::EmptyObject => false,
            // The empty list of sub documents is made by a function mongoose runs after the setters.
            Default::EmptyArray => !matches!(self.kind, Kind::Documents(_)),
            Default::Value(_) | Default::Started | Default::NewId => true,
        }
    }
}

/// The keys of a schema in the order they were defined, level by level.
#[derive(Debug, Clone, Default)]
pub struct Tree {
    children: Vec<(String, Tree)>,
}

impl Tree {
    fn add(&mut self, parts: &[String]) {
        let Some((first, rest)) = parts.split_first() else { return };
        let position = match self.children.iter().position(|(key, _)| key == first) {
            Some(position) => position,
            None => {
                self.children.push((first.clone(), Self::default()));
                self.children.len() - 1
            }
        };
        self.children[position].1.add(rest);
    }

    /// The level of a nested path (`""` for the top).
    #[must_use]
    pub fn at(&self, path: &str) -> Option<&Self> {
        if path.is_empty() {
            return Some(self);
        }
        let mut at = self;
        for part in path.split('.') {
            at = &at.children.iter().find(|(key, _)| key == part)?.1;
        }
        Some(at)
    }

    /// The keys of this level, in order.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.children.iter().map(|(key, _)| key.as_str())
    }
}

/// What a name is in a schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathType {
    /// A path with values.
    Real,
    /// An object which holds paths.
    Nested,
    /// A computed property (`id`).
    Virtual,
    /// Nothing the schema knows.
    Unknown,
}

/// A schema : of a model, or of the sub documents of a path.
#[derive(Debug, Clone)]
pub struct Schema {
    /// The paths in the order they were defined.
    pub paths: Vec<Path>,
    by_name: HashMap<String, usize>,
    nested: HashSet<String>,
    /// The keys, level by level.
    pub tree: Tree,
    /// Whether mongoose keeps `createdAt` and `updatedAt`.
    pub timestamps: bool,
    /// Whether empty objects are left out of what is stored.
    pub minimize: bool,
    /// Whether the JSON of a document runs the getters (`toJSON: { getters: true }`) : every document and sub
    /// document then tells its id a second time, as `id`.
    pub json_getters: bool,
}

impl Schema {
    /// The path of a name.
    #[must_use]
    pub fn path(&self, name: &str) -> Option<&Path> {
        self.by_name.get(name).map(|&index| &self.paths[index])
    }

    /// What a name is.
    #[must_use]
    pub fn path_type(&self, name: &str) -> PathType {
        if self.by_name.contains_key(name) {
            PathType::Real
        } else if self.nested.contains(name) {
            PathType::Nested
        } else if name == "id" {
            PathType::Virtual
        } else {
            PathType::Unknown
        }
    }

    /// Whether a name is an object which holds paths.
    #[must_use]
    pub fn is_nested(&self, name: &str) -> bool {
        self.nested.contains(name)
    }

    /// The paths which need a value, last one first : the order mongoose asks for them.
    pub fn required_paths(&self) -> impl Iterator<Item = &Path> {
        self.paths.iter().rev().filter(|path| path.required.is_some())
    }

    fn from_json(json: &Json) -> Self {
        let mut paths = Vec::new();
        let mut tree = Tree::default();
        let mut nested = HashSet::new();
        if let Some(entries) = json["paths"].as_object() {
            for (name, described) in entries {
                let path = path_from_json(name, described);
                tree.add(&path.parts);
                for length in 1..path.parts.len() {
                    nested.insert(path.parts[..length].join("."));
                }
                paths.push(path);
            }
        }
        let by_name = paths.iter().enumerate().map(|(index, path)| (path.name.clone(), index)).collect();
        Self {
            paths,
            by_name,
            nested,
            tree,
            timestamps: json["options"]["timestamps"].as_bool().unwrap_or(false),
            minimize: json["options"]["minimize"].as_bool().unwrap_or(true),
            json_getters: json["options"]["toJSON"]["getters"].as_bool().unwrap_or(false),
        }
    }
}

fn path_from_json(name: &str, described: &Json) -> Path {
    let options = &described["options"];
    let kind = match described["type"].as_str().unwrap_or_default() {
        "String" => Kind::String,
        "Number" => Kind::Number,
        "Boolean" => Kind::Boolean,
        "Date" => Kind::Date,
        "ObjectId" => Kind::ObjectId,
        "Array" => match described.get("schema") {
            Some(schema) => Kind::Documents(Arc::new(Schema::from_json(schema))),
            None => Kind::Array(Box::new(match described.get("of") {
                Some(of) => path_from_json(name, of),
                None => path_from_json(name, &serde_json::json!({ "type": "Mixed" })),
            })),
        },
        _ => Kind::Mixed,
    };
    let required = match &options["required"] {
        Json::Bool(true) => Some(format!("Path `{name}` is required.")),
        Json::Array(parts) if parts.first().and_then(Json::as_bool) == Some(true) => Some(
            parts
                .get(1)
                .and_then(Json::as_str)
                .map_or_else(|| format!("Path `{name}` is required."), |message| message.replace("{PATH}", name)),
        ),
        _ => None,
    };
    let default = match options.get("default") {
        _ if options["auto"].as_bool() == Some(true) => Default::NewId,
        Some(Json::Object(marked)) if marked.contains_key("$$undefined") => Default::None,
        Some(Json::Object(marked)) if marked.contains_key("$$date") => Default::Started,
        Some(Json::Object(marked)) if marked.contains_key("$$function") => Default::EmptyObject,
        Some(Json::Null) | None => match kind {
            Kind::Array(_) | Kind::Documents(_) => Default::EmptyArray,
            _ => Default::None,
        },
        Some(value) => match am_value::json::parse(&value.to_string()) {
            Ok(value) => Default::Value(value),
            Err(_) => Default::None,
        },
    };
    Path {
        name: name.to_owned(),
        parts: name.split('.').map(str::to_owned).collect(),
        kind,
        required,
        trim: options["trim"].as_bool().unwrap_or(false),
        default,
        immutable: options["immutable"].as_bool().unwrap_or(false),
    }
}

/// Which database of API Maker a collection is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Database {
    /// The database of the settings.
    Main,
    /// The database of the logs.
    Logs,
}

/// One of API Maker's own collections.
#[derive(Debug, Clone)]
pub struct Model {
    /// The name of the model, which is the name of its collection.
    pub name: String,
    /// The database it is in.
    pub database: Database,
    /// What its documents are.
    pub schema: Arc<Schema>,
}

/// Every model, by name : kept while the admin panel and the start ask for them ([`am_memory::kept`]).
static MODELS: Kept<HashMap<String, Arc<Model>>> = Kept::new(|| {
    let mut models = HashMap::new();
    let Ok(mut dump) = serde_json::from_str::<Json>(&am_packed::packed!("am-core/assets/models.json").text()) else {
        return models;
    };
    rust_only(&mut dump);
    if let Some(entries) = dump["models"].as_object() {
        for (name, described) in entries {
            let database = if described["database"].as_str() == Some("logs") { Database::Logs } else { Database::Main };
            let model = Model { name: name.clone(), database, schema: Arc::new(Schema::from_json(described)) };
            models.insert(name.clone(), Arc::new(model));
        }
    }
    models
});

/// The fields which hold the code of a sub document : a sub document with one of them has a language.
const CODE_FIELDS: [&str; 2] = ["apiCodeStr", "hookCode"];

/// What says how a piece of code runs : the language it is written in, and the runtime which runs it.
const LANGUAGE_FIELDS: [&str; 2] = ["codeLanguage", "codeRuntime"];

/// The models whose items hold code of their own which runs, and name its language and runtime for the item.
const CODE_MODELS: [&str; 8] = [
    "am_custom_apis",
    "am_schedulers",
    "am_web_socket_events",
    "am_process_initializers",
    "am_database_migrations",
    "am_test_cases",
    "am_auth_providers",
    "am_utility_classes",
];

/// The models whose items are settings only : code which describes something, TypeScript for every item, which the
/// server runs itself when it is saved. They name no language and no runtime.
#[cfg(test)]
const SETTINGS_MODELS: [&str; 4] = ["am_instance_api_settings", "am_system_api_settings", "am_schemas", "am_secrets"];

/// Paths the models of `models.json` do not know : mongoose would leave them out of what is saved.
///
/// - `settings.sandbox.environments` of the users : the runtime, version, packages and Dockerfile of each family of
///   languages.
/// - `settings.sandbox.sandboxCount`, `settings.sandbox.removeSandboxInactiveSinceMinutes` and
///   `settings.sandbox.servers` of the users : how many sandboxes of a language every server has (0 : from the cores
///   of each server) and how long an idle one stays there (0 : never), and what each server has of its own.
/// - `settings.sandbox.resources` of the users : what a sandbox of every runtime may take of its server (memory,
///   processors, how many runners).
/// - `settings.sandbox.edgeFunctions` of the users : what the Edge Functions of the Supabase project of the account run in
///   (a sandbox, or processes of the server), what they may take of it and what they may do.
/// - `settings.nativeLanguages` of the users : the versions of each language the account installs for its native code
///   (`runOnNativeProcess`), and the one it runs on.
/// - `mustChangePassword` of the users : the person still has the first password it was given (the default users a
///   file of the settings names) : the panel lets it do nothing but choose its own
///   (`am-core` `sites::users`).
/// - `rowAccess`, `rowOwner`, `personsMayWrite`, `serverWrites` and `databasePurpose` of the settings of the APIs of tables :
///   whose the rows of a table are, which columns persons may write themselves and which ones the server writes, what a
///   database is for ; `publicAccess` of the custom APIs : how one without a token checks who calls it.
/// - `calculated.jsonColumns` of the schemas : the columns which hold free data (`EType.json`), by their names.
/// - `utilityClassFolderPath` of the test cases : the folder of the utility class one is for, which tells two classes of one
///   name apart.
/// - `codeLanguage` and `codeRuntime` of everything which holds code of an account which runs : the language the code
///   is written in and the runtime which runs it. Custom APIs, schedulers, web socket events, process initializers,
///   migration scripts, test cases, auth providers and utility classes name them for the item; the listeners of
///   events, hooks, and the versions kept of them, each for itself. Settings name none : the settings of APIs, schemas,
///   secrets, and the Basic Info of a custom API and of a token generator are
///   TypeScript for all, and run by the server itself, on no runtime of the account.
/// - `times` of the mocks of the test cases : how many calls a mock answers.
/// - `runOn` of the schedulers : where each run happens, on one server (`ONE_SERVER`, what a scheduler which says
///   nothing does), on every server (`EVERY_SERVER`), or in every runner of every server (`EVERY_RUNNER`).
/// - `rowLevelSecurity` of the instances : each request of their APIs runs as the role of the claims of its token, with
///   the claims, as PostgREST runs a request (PostgreSQL).
/// - `secretName` of the auth providers : where a provider of the users of a project moved from Supabase finds the JWT
///   secret of the project, on a server which does not run the project.
fn rust_only(dump: &mut Json) {
    let text = serde_json::json!({ "type": "String", "options": { "type": { "$$type": "String" }, "trim": true } });
    let anything = serde_json::json!({ "type": "Mixed", "options": {} });
    let number = serde_json::json!({ "type": "Number", "options": { "type": { "$$type": "Number" } } });
    let models = &mut dump["models"];
    if let Some(paths) = models["am_users"]["paths"].as_object_mut() {
        insert_before_id(paths, "settings.sandbox.environments", anything.clone());
        insert_before_id(paths, "settings.sandbox.sandboxCount", number.clone());
        insert_before_id(paths, "settings.sandbox.removeSandboxInactiveSinceMinutes", number.clone());
        insert_before_id(paths, "settings.sandbox.servers", anything.clone());
        insert_before_id(paths, "settings.sandbox.resources", anything.clone());
        insert_before_id(paths, "settings.sandbox.edgeFunctions", anything.clone());
        insert_before_id(paths, "settings.nativeLanguages", anything.clone());
        insert_before_id(paths, "productTour", anything.clone());
        let flag = serde_json::json!({ "type": "Boolean", "options": { "type": { "$$type": "Boolean" } } });
        insert_before_id(paths, "mustChangePassword", flag);
    }
    // The row level security of PostgreSQL for the APIs of an instance : each request runs as the role of the claims of
    // its token (`am-core` `engine::postgres::Caller`).
    if let Some(paths) = models["am_instances"]["paths"].as_object_mut() {
        insert_before_id(paths, "rowLevelSecurity", anything.clone());
    }
    // The secret of a provider of the users of a project moved from Supabase, where no project runs on the server :
    // the name of the value holding its JWT secret (`am-core` `instance::outside_tokens`).
    if let Some(paths) = models["am_auth_providers"]["paths"].as_object_mut() {
        insert_before_id(paths, "secretName", text.clone());
    }
    if let Some(paths) = models["am_instance_api_settings"]["paths"].as_object_mut() {
        for name in ["rowAccess", "rowOwner", "personsMayWrite", "serverWrites", "databasePurpose"] {
            insert_before_id(paths, name, anything.clone());
        }
    }
    if let Some(paths) = models["am_custom_apis"]["paths"].as_object_mut() {
        insert_before_id(paths, "publicAccess", anything.clone());
    }
    if let Some(paths) = models["am_schemas"]["paths"].as_object_mut() {
        insert_before_id(paths, "calculated.jsonColumns", anything);
    }
    if let Some(paths) = models["am_test_cases"]["paths"].as_object_mut() {
        insert_before_id(paths, "utilityClassFolderPath", text.clone());
    }
    if let Some(paths) = models["am_schedulers"]["paths"].as_object_mut() {
        insert_before_id(paths, "runOn", text.clone());
    }
    for name in CODE_MODELS {
        if let Some(paths) = models[name]["paths"].as_object_mut() {
            for field in LANGUAGE_FIELDS {
                if !paths.contains_key(field) {
                    insert_before_id(paths, field, text.clone());
                }
            }
        }
    }
    if let Some(mocks) = models["am_test_cases"]["paths"]["mocks"]["schema"]["paths"].as_object_mut() {
        insert_before_id(mocks, "times", number);
    }
    for name in [
        "am_custom_apis",
        "am_schedulers",
        "am_events",
        "am_web_socket_events",
        "am_instance_api_hooks",
        "am_instance_hooks",
        "am_database_hooks",
        "am_collection_hooks",
        "am_system_api_hooks",
    ] {
        if let Some(paths) = models[name]["paths"].as_object_mut() {
            with_languages(paths, &text);
        }
    }
}

/// Every list of sub documents which hold code gets `codeLanguage` and `codeRuntime`, at every depth.
fn with_languages(paths: &mut serde_json::Map<String, Json>, text: &Json) {
    for described in paths.values_mut() {
        let Some(sub) =
            described.get_mut("schema").and_then(|schema| schema.get_mut("paths")).and_then(Json::as_object_mut)
        else {
            continue;
        };
        if CODE_FIELDS.iter().any(|field| sub.contains_key(*field)) {
            for field in LANGUAGE_FIELDS {
                if !sub.contains_key(field) {
                    insert_before_id(sub, field, text.clone());
                }
            }
        }
        with_languages(sub, text);
    }
}

/// A path among the others, before the ones mongoose adds (`_id`, the times, the version) : the keys of a saved
/// document stay in their order.
fn insert_before_id(paths: &mut serde_json::Map<String, Json>, name: &str, described: Json) {
    let mut ordered = serde_json::Map::new();
    let mut placed = false;
    for (key, value) in std::mem::take(paths) {
        if !placed && matches!(key.as_str(), "_id" | "createdAt" | "updatedAt" | "__v") {
            ordered.insert(name.to_owned(), described.clone());
            placed = true;
        }
        ordered.insert(key, value);
    }
    if !placed {
        ordered.insert(name.to_owned(), described);
    }
    *paths = ordered;
}

/// The model of a collection (`am_instances`).
#[must_use]
pub fn model(name: &str) -> Option<Arc<Model>> {
    MODELS.value().get(name).cloned()
}

/// The names of all models.
#[must_use]
pub fn names() -> Vec<String> {
    MODELS.value().keys().cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_models_of_the_dump_are_there() {
        let hooks = model("am_instance_api_hooks").expect("the model");
        let names: Vec<&str> = hooks.schema.paths.iter().map(|path| path.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "guid",
                "name",
                "instanceName",
                "databaseName",
                "collectionName",
                "apiId",
                "preHooks",
                "postHooks",
                "user",
                "active",
                "_id",
                "createdAt",
                "updatedAt",
                "__v"
            ]
        );
        assert!(hooks.schema.timestamps);
        let pre = hooks.schema.path("preHooks").expect("the path");
        let Kind::Documents(sub) = &pre.kind else { panic!("sub documents") };
        assert_eq!(sub.path("groupNames").expect("the path").default, Default::None, "default: undefined");
        assert_eq!(sub.path("isActive").expect("the path").default, Default::Value(Bson::Boolean(true)));
        assert_eq!(hooks.schema.path("_id").expect("the path").default, Default::NewId);
        let required: Vec<&str> = hooks.schema.required_paths().map(|path| path.name.as_str()).collect();
        assert_eq!(required, ["user", "apiId", "collectionName", "databaseName", "instanceName", "guid"]);
    }

    #[test]
    fn the_paths_models_json_does_not_know_are_kept() {
        let users = model("am_users").expect("the model");
        assert!(matches!(users.schema.path("settings.sandbox.environments").expect("the path").kind, Kind::Mixed));
        assert_eq!(users.schema.path_type("settings.sandbox.environments"), PathType::Real);
        // How many sandboxes and how long an idle one stays, for every server and for each server.
        for (path, number) in [
            ("settings.sandbox.sandboxCount", true),
            ("settings.sandbox.removeSandboxInactiveSinceMinutes", true),
            ("settings.sandbox.servers", false),
            // What a sandbox may take of its server.
            ("settings.sandbox.resources", false),
            // What the Edge Functions of a Supabase project run in, and what they may do.
            ("settings.sandbox.edgeFunctions", false),
        ] {
            let kind = &users.schema.path(path).unwrap_or_else(|| panic!("{path}")).kind;
            assert!(if number { matches!(kind, Kind::Number) } else { matches!(kind, Kind::Mixed) }, "{path}");
            assert_eq!(users.schema.path_type(path), PathType::Real, "{path}");
        }
        // Where a scheduler runs : a text, before what mongoose adds.
        let schedulers = model("am_schedulers").expect("the model");
        assert!(matches!(schedulers.schema.path("runOn").expect("the path").kind, Kind::String));
        let names: Vec<&str> = schedulers.schema.paths.iter().map(|path| path.name.as_str()).collect();
        let (run_on, id) =
            (names.iter().position(|name| *name == "runOn"), names.iter().position(|name| *name == "_id"));
        assert!(run_on < id, "{names:?}");
        for name in CODE_MODELS {
            let model = model(name).unwrap_or_else(|| panic!("the model {name}"));
            for field in LANGUAGE_FIELDS {
                assert!(
                    matches!(model.schema.path(field).unwrap_or_else(|| panic!("{name}.{field}")).kind, Kind::String),
                    "{name}.{field}"
                );
            }
            // Before what mongoose adds.
            let names: Vec<&str> = model.schema.paths.iter().map(|path| path.name.as_str()).collect();
            let at = |wanted: &str| names.iter().position(|name| *name == wanted);
            assert!(at("codeLanguage") < at("_id") && at("codeRuntime") < at("_id"), "{name} : {names:?}");
        }
        // Settings name neither : they are TypeScript for every item and run on no runtime of the account, so a
        // language a save names for them is no path of their model, and is left out of what is saved.
        for name in SETTINGS_MODELS {
            let model = model(name).unwrap_or_else(|| panic!("the model {name}"));
            for field in LANGUAGE_FIELDS {
                assert!(model.schema.path(field).is_none(), "{name}.{field}");
            }
        }
        let sub = |model_name: &str, path: &str| {
            let model = model(model_name).expect("the model");
            let Kind::Documents(sub) = &model.schema.path(path).expect("the path").kind else {
                panic!("sub documents")
            };
            Arc::clone(sub)
        };
        for (model_name, path) in [
            ("am_events", "eventListeners"),
            ("am_instance_hooks", "preHooks"),
            ("am_collection_hooks", "postHooks"),
            ("am_custom_apis", "versions"),
        ] {
            assert!(sub(model_name, path).path("codeLanguage").is_some(), "{model_name}.{path}");
            assert!(sub(model_name, path).path("codeRuntime").is_some(), "{model_name}.{path}");
        }
        // The versions of a listener of an event too.
        let listeners = sub("am_events", "eventListeners");
        let Kind::Documents(versions) = &listeners.path("versions").expect("the path").kind else {
            panic!("sub documents")
        };
        assert!(versions.path("codeLanguage").is_some());
        // Nothing else changed : the hooks of the APIs of instances keep their paths.
        assert!(model("am_instance_api_hooks").expect("the model").schema.path("codeLanguage").is_none());
    }

    #[test]
    fn nested_paths_make_a_tree() {
        let users = model("am_users").expect("the model");
        assert_eq!(users.schema.path_type("settings"), PathType::Nested);
        assert_eq!(users.schema.path_type("settings.sandbox"), PathType::Nested);
        assert_eq!(users.schema.path_type("settings.dockerFile"), PathType::Real);
        assert_eq!(users.schema.path_type("nothing"), PathType::Unknown);
        let keys: Vec<&str> = users.schema.tree.at("settings.sandbox").expect("the level").keys().collect();
        assert_eq!(keys[0], "automaticSandboxRestartInSeconds");
    }
}
