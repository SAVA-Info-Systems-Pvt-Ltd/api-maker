//! The rules of the report (`SecurityRules`) : a pure function of a snapshot of the account. No database, no clock
//! other than the time of the snapshot, so the same snapshot always gives the same findings.
//!
//! The findings are documents in the shape the admin panel reads (`ISecurityFinding`), their keys in the order the
//! Node.js backend writes them.

use std::collections::{HashMap, HashSet};

use am_sandbox::Family;
use am_value::js::value::{is_truthy, to_text};
use bson::{Bson, Document, doc};

use super::causes::{self, Shared};
use super::held_secrets::{self, Held};
use super::hook_analyzer::{Analysis, Stored as _};
use super::owner_column::{self, Choice};
use super::{BULK_WRITE_API_IDS, DANGEROUS_SYSTEM_API_IDS, MAX_TOKEN_EXPIRY_SECONDS, api_family, fix_templates};
use crate::instance::row_owner;
use crate::sorting::locale_compare;

const DATABASE_SETTINGS: &str = "__DATABASE_SETTINGS__";
const COLLECTION_SETTINGS: &str = "__COLLECTION_SETTINGS__";
const IS_PUBLIC: &str = "IS_PUBLIC";

/// The identity a provider puts on `g.req.auth`, in the order of `PROVIDER_IDENTITY`.
const PROVIDER_IDENTITY: [(&str, &str); 5] = [
    ("DB_TOKEN_GENERATOR", "authAMDB"),
    ("CUSTOM_TOKEN_GENERATOR", "authCustom"),
    ("AWS", "authAWS"),
    ("GOOGLE", "authGoogle"),
    ("AZURE", "authAzure"),
];

fn identity_of(generator_type: &str) -> Option<&'static str> {
    PROVIDER_IDENTITY.iter().find(|(kind, _)| *kind == generator_type).map(|(_, identity)| *identity)
}

const DOCS_RBAC: &str = "https://docs.apimaker.dev/v4/docs/authorization/handle-role-based-permissions.html";
const DOCS_GROUPS: &str = "https://docs.apimaker.dev/v4/docs/apis-security/api-group-permission.html";
const DOCS_AMDB: &str = "https://docs.apimaker.dev/v4/docs/authorization/AMDB.html";
const DOCS_SECRETS: &str = "https://docs.apimaker.dev/v4/docs/secrets/secrets.html#auth-token-info";
const DOCS_AGGREGATE: &str = "https://docs.apimaker.dev/v4/docs/apis-all/schema-apis/auto-generated-schema-based-aggregate-api.html#from-a-custom-api";
const DOCS_COLLECTION_SETTINGS: &str = "https://docs.apimaker.dev/v4/docs/settings/collectionSettings.html";
const DOCS_CODE_SCAN: &str = "https://docs.apimaker.dev/v4/docs/apis-security/api-security-report.html#the-code-scan";
const DOCS_SYSTEM_API_SETTINGS: &str = "https://docs.apimaker.dev/v4/docs/settings/systemApiSettings.html";
const DOCS_CUSTOM_API_SETTINGS: &str = "https://docs.apimaker.dev/v4/docs/settings/customApiSettings.html";
const DOCS_GOOGLE: &str = "https://docs.apimaker.dev/v4/docs/authorization/Google.html";
const DOCS_AZURE: &str = "https://docs.apimaker.dev/v4/docs/authorization/Azure.html";

const PAGE_GROUPS: &str = "/permissions/group/group-layout";
const PAGE_API_USERS: &str = "/permissions/api-user/layout";
const PAGE_PROVIDERS: &str = "/permissions/auth-providers/layout";
const PAGE_SECRETS: &str = "/accounts/secret-management";
const PAGE_DB_API: &str = "/api-info/db-cell/layout";
const PAGE_CUSTOM_APIS: &str = "/api-info/custom-api";
const PAGE_SYSTEM_APIS: &str = "/api-info/system-api/layout";

// ---------------------------------------------------------------------------------------------------- the snapshot

fn text_at(document: &Document, name: &str) -> String {
    document.get(name).map(to_text).unwrap_or_default()
}

/// A text which may be missing : `undefined` in a template of JavaScript.
fn optional_text(document: &Document, name: &str) -> Option<String> {
    match document.get(name) {
        None | Some(Bson::Null | Bson::Undefined) => None,
        Some(value) => Some(to_text(value)),
    }
}

fn texts_at(document: &Document, name: &str) -> Vec<String> {
    document.get_array(name).map(|items| items.iter().map(to_text).collect()).unwrap_or_default()
}

fn truthy_at(document: &Document, name: &str) -> bool {
    document.get(name).is_some_and(is_truthy)
}

/// `${value}` of JavaScript for a value which may be missing.
fn shown(value: Option<&String>) -> &str {
    value.map_or("undefined", String::as_str)
}

/// The id of a row as the snapshot carries it.
fn id_at(document: &Document) -> String {
    text_at(document, "_id")
}

/// The guid of an item, empty when it has none.
fn guid_at(document: &Document) -> String {
    optional_text(document, "guid").map(|guid| guid.trim().to_owned()).unwrap_or_default()
}

/// What the key of a finding names an item by : its guid, which a pull from git keeps, else the id of its row
/// ([`super::known`]).
fn named_by(guid: &str, id: &str) -> String {
    if guid.is_empty() { id.to_owned() } else { guid.to_owned() }
}

/// An instance of the account (`ISecurityInstanceInfo`).
#[derive(Debug, Clone, Default)]
pub struct Instance {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// `MONGO_DB`, `POSTGRES` ...
    pub kind: String,
    /// Whether its databases could be listed.
    pub reachable: bool,
    /// Its databases.
    pub databases: Vec<String>,
}

/// A collection or table (`ISecurityCollectionInfo`).
#[derive(Debug, Clone, Default)]
pub struct Collection {
    /// The id of its instance, when known.
    pub instance_id: Option<String>,
    /// Its instance.
    pub instance_name: String,
    /// The type of its instance.
    pub instance_type: String,
    /// Its database.
    pub database_name: String,
    /// Its name.
    pub collection_name: String,
    /// Its columns.
    pub columns: Vec<String>,
    /// Its primary key.
    pub primary_key: Option<String>,
    /// Whether it has a schema.
    pub has_schema: bool,
    /// Columns which point at another collection.
    pub relations: Vec<(String, String)>,
    /// The fields of its schema which link it to other collections : its columns which refer to one, and its virtual
    /// fields, whose rows are rows of one. `deep` reads through them, and the writes save through them.
    pub links: Vec<Link>,
    /// Columns the schema hashes.
    pub hashed_columns: Vec<String>,
    /// Columns the schema encrypts.
    pub encrypted_columns: Vec<String>,
    /// Every column as the groups list them, the ones below an object by their path (`address.city`) : where they are
    /// not `columns`.
    pub paths: Vec<String>,
    /// The types of its columns, as the schema or the database names them, where they are known.
    pub types: HashMap<String, String>,
    /// Columns which always have a value : `required` in the schema, `NOT NULL` in the database.
    pub required: Vec<String>,
    /// Columns an index starts with, and the ones whose values are unique.
    pub indexed: Vec<String>,
    #[allow(missing_docs, reason = "see indexed")]
    pub unique: Vec<String>,
    /// Read from the live database.
    pub from_live_catalog: bool,
}

impl Collection {
    /// A collection as the snapshot carries it.
    #[must_use]
    pub fn of(given: &Document) -> Self {
        Self {
            instance_id: optional_text(given, "instanceId"),
            instance_name: text_at(given, "instanceName"),
            instance_type: text_at(given, "instanceType"),
            database_name: text_at(given, "databaseName"),
            collection_name: text_at(given, "collectionName"),
            columns: texts_at(given, "columns"),
            primary_key: optional_text(given, "primaryKey"),
            has_schema: truthy_at(given, "hasSchema"),
            relations: given
                .get_array("relations")
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Bson::as_document)
                        .map(|relation| (text_at(relation, "column"), text_at(relation, "targetCollection")))
                        .collect()
                })
                .unwrap_or_default(),
            links: given
                .get_array("links")
                .map(|items| items.iter().filter_map(Bson::as_document).map(Link::of).collect())
                .unwrap_or_default(),
            hashed_columns: texts_at(given, "hashedColumns"),
            encrypted_columns: texts_at(given, "encryptedColumns"),
            paths: texts_at(given, "columnPaths"),
            types: given
                .get_document("columnTypes")
                .map(|types| {
                    types.iter().map(|(column, kind)| (column.clone(), to_text(kind).to_lowercase())).collect()
                })
                .unwrap_or_default(),
            required: texts_at(given, "requiredColumns"),
            indexed: texts_at(given, "indexedColumns"),
            unique: texts_at(given, "uniqueColumns"),
            from_live_catalog: truthy_at(given, "fromLiveCatalog"),
        }
    }

    /// Whether a link of a collection `from` names this collection : by its name, in the instance and the database
    /// the link names, else the ones of `from`.
    fn is_named_by(&self, link: &Link, from: &Collection) -> bool {
        same_collection(&link.target, &self.collection_name)
            && link.instance.as_deref().unwrap_or(&from.instance_name) == self.instance_name
            && link.database.as_deref().unwrap_or(&from.database_name).eq_ignore_ascii_case(&self.database_name)
    }

    /// Whether this is the very collection `other` names.
    fn is(&self, other: &Collection) -> bool {
        self.instance_name == other.instance_name
            && self.database_name.eq_ignore_ascii_case(&other.database_name)
            && same_collection(&self.collection_name, &other.collection_name)
    }

    /// As the report keeps it.
    #[must_use]
    pub fn to_document(&self) -> Document {
        let mut out = Document::new();
        if let Some(id) = &self.instance_id {
            out.insert("instanceId", id);
        }
        out.insert("instanceName", &self.instance_name);
        out.insert("instanceType", &self.instance_type);
        out.insert("databaseName", &self.database_name);
        out.insert("collectionName", &self.collection_name);
        out.insert("columns", self.columns.clone());
        if let Some(key) = &self.primary_key {
            out.insert("primaryKey", key);
        }
        out.insert("hasSchema", self.has_schema);
        let relations: Vec<Bson> = self
            .relations
            .iter()
            .map(|(column, target)| Bson::Document(doc! { "column": column, "targetCollection": target }))
            .collect();
        out.insert("relations", relations);
        out.insert("links", self.links.iter().map(|link| Bson::Document(link.to_document())).collect::<Vec<_>>());
        out.insert("hashedColumns", self.hashed_columns.clone());
        out.insert("encryptedColumns", self.encrypted_columns.clone());
        for (key, columns) in
            [("requiredColumns", &self.required), ("indexedColumns", &self.indexed), ("uniqueColumns", &self.unique)]
        {
            if !columns.is_empty() {
                out.insert(key, columns.clone());
            }
        }
        out.insert("fromLiveCatalog", self.from_live_catalog);
        out
    }

    fn named_by_grants(instance_name: &str, instance_type: &str, database_name: &str, collection_name: &str) -> Self {
        Self {
            instance_name: instance_name.to_owned(),
            instance_type: instance_type.to_owned(),
            database_name: database_name.to_owned(),
            collection_name: collection_name.to_owned(),
            ..Self::default()
        }
    }
}

/// A field of the schema of a collection which links it to another collection (`ISecurityCollectionLink`) : a column
/// which refers to it (`order_items.order_id` → `orders`), or a virtual field whose rows are rows of it (`orders.items`
/// → `order_items`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Link {
    /// The field.
    pub field: String,
    /// A virtual field : no column of the collection.
    pub is_virtual: bool,
    /// The other collection, and its instance and database when the schema names them.
    pub target: String,
    #[allow(missing_docs, reason = "see target")]
    pub instance: Option<String>,
    #[allow(missing_docs, reason = "see target")]
    pub database: Option<String>,
    /// The column of the other collection a reference holds the value of, when the schema names it.
    pub column: Option<String>,
    /// The columns the rows of a virtual field are linked by, when the schema names them : the one of this collection
    /// (`s_columnVirtualLinker`) and the one of the other which holds its value (`t_columnVirtualLinker`).
    pub source_column: Option<String>,
    #[allow(missing_docs, reason = "see source_column")]
    pub target_column: Option<String>,
}

impl Link {
    /// A link as the snapshot carries it.
    #[must_use]
    pub fn of(given: &Document) -> Self {
        Self {
            field: text_at(given, "field"),
            is_virtual: truthy_at(given, "isVirtual"),
            target: text_at(given, "targetCollection"),
            instance: optional_text(given, "targetInstance"),
            database: optional_text(given, "targetDatabase"),
            column: optional_text(given, "column"),
            source_column: optional_text(given, "sourceColumn"),
            target_column: optional_text(given, "targetColumn"),
        }
    }

    /// As the report keeps it.
    #[must_use]
    pub fn to_document(&self) -> Document {
        let mut out = doc! { "field": &self.field, "isVirtual": self.is_virtual, "targetCollection": &self.target };
        for (key, value) in [
            ("targetInstance", &self.instance),
            ("targetDatabase", &self.database),
            ("column", &self.column),
            ("sourceColumn", &self.source_column),
            ("targetColumn", &self.target_column),
        ] {
            if let Some(value) = value {
                out.insert(key, value);
            }
        }
        out
    }
}

/// A group of API users (`ISecurityGroupInfo`).
#[derive(Debug, Clone, Default)]
pub struct Group {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Whether it is on.
    pub active: bool,
    /// `apisRegex` : the broad flags.
    pub flags: Document,
    /// `queryParams` : the explicit grants.
    pub grants: Document,
    /// `fields` : what its users may do with the columns of a table, by instance, database and table.
    pub fields: Document,
    /// Its API users.
    pub api_user_names: Vec<String>,
}

impl Group {
    fn of(given: &Document) -> Self {
        Self {
            id: id_at(given),
            name: text_at(given, "name"),
            active: truthy_at(given, "active"),
            flags: given.get_document("apisRegex").cloned().unwrap_or_default(),
            grants: given.get_document("queryParams").cloned().unwrap_or_default(),
            fields: given.get_document("fields").cloned().unwrap_or_default(),
            api_user_names: texts_at(given, "apiUserNames"),
        }
    }

    fn flag(&self, name: &str) -> bool {
        truthy_at(&self.flags, name)
    }

    fn granted(&self, name: &str) -> Vec<String> {
        texts_at(&self.grants, name)
    }
}

/// An API user (`ISecurityApiUserInfo`).
#[derive(Debug, Clone, Default)]
pub struct ApiUser {
    pub(super) id: String,
    /// What tells it apart in git. Empty when it has none.
    pub(super) guid: String,
    name: String,
    username: String,
    group_names: Vec<String>,
    active: bool,
}

impl ApiUser {
    fn of(given: &Document) -> Self {
        Self {
            id: id_at(given),
            guid: guid_at(given),
            name: text_at(given, "name"),
            username: text_at(given, "username"),
            group_names: texts_at(given, "groupNames"),
            active: truthy_at(given, "active"),
        }
    }

    /// `u.username || u.name`
    pub(super) fn shown_name(&self) -> &str {
        if self.username.is_empty() { &self.name } else { &self.username }
    }
}

/// An auth provider (`ISecurityProviderInfo`).
#[derive(Debug, Clone, Default)]
pub struct Provider {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// `DB_TOKEN_GENERATOR`, `AWS` ...
    pub generator_type: String,
    /// `false` only when it is switched off : a provider without the flag is on.
    pub active: bool,
    /// The instance of its users table.
    pub instance: Option<String>,
    /// The database of its users table.
    pub database: Option<String>,
    /// Its users table.
    pub collection: Option<String>,
    username_column: Option<String>,
    password_column: Option<String>,
    password_changed_at_column: Option<String>,
    groups_column: Option<String>,
    select: Option<Bson>,
    condition: Option<Bson>,
    expires_in_seconds: Option<f64>,
    source_field_of_unique_id: Option<String>,
    has_groups_data_source: bool,
    /// The applications of Google a token has to be made for (`clientId` : one, or a list).
    client_id: Option<Bson>,
    /// The audience a token of Azure has to be made for.
    audience: Option<Bson>,
    /// The issuer a token of Azure has to come from.
    issuer: Option<Bson>,
    /// The directory of Azure the keys are read for.
    tenant: Option<String>,
    /// What it is, as TypeScript (`dbTokenGeneratorCode`) : the fix which carries a column in its token changes it.
    code: String,
}

impl Provider {
    fn of(given: &Document) -> Self {
        let present = |name: &str| given.get(name).filter(|value| !matches!(value, Bson::Undefined)).cloned();
        Self {
            id: id_at(given),
            name: text_at(given, "name"),
            generator_type: text_at(given, "generatorType"),
            active: !matches!(given.get("active"), Some(Bson::Boolean(false))),
            instance: optional_text(given, "instance"),
            database: optional_text(given, "database"),
            collection: optional_text(given, "collection"),
            username_column: optional_text(given, "usernameColumn"),
            password_column: optional_text(given, "passwordColumn"),
            password_changed_at_column: optional_text(given, "passwordChangedAtColumn"),
            groups_column: optional_text(given, "groupsColumn"),
            select: present("select"),
            condition: present("condition"),
            expires_in_seconds: given.get("expiresInSeconds").and_then(am_value::js::value::as_number),
            source_field_of_unique_id: optional_text(given, "sourceFieldOfUniqueId").filter(|field| !field.is_empty()),
            has_groups_data_source: truthy_at(given, "hasGroupsDataSource"),
            client_id: present("clientId"),
            audience: present("audience"),
            issuer: present("issuer"),
            tenant: optional_text(given, "tenant"),
            code: text_at(given, "code"),
        }
    }

    /// Whether the token of this provider is taken whatever application it was made for : Google checks the
    /// application of its ID tokens against `clientId` only when there is one (`outside_tokens::google`), Azure against
    /// `audience` only when it is a text or a list which says something (`outside_tokens::azure`).
    fn takes_any_audience(&self) -> bool {
        match self.generator_type.as_str() {
            // For Google, a text with nothing in it is checked, and so is an empty list : no token is made for them,
            // every token is refused, nothing is open.
            "GOOGLE" => matches!(self.client_id, None | Some(Bson::Null | Bson::Undefined)),
            "AZURE" => azure_unchecked(self.audience.as_ref()),
            _ => false,
        }
    }

    fn is_db_token_generator(&self) -> bool {
        self.generator_type == "DB_TOKEN_GENERATOR"
    }

    /// The users table of a DB token generator, when it has one.
    fn users_table(&self) -> Option<&str> {
        self.collection.as_deref().filter(|table| !table.is_empty())
    }
}

/// Whether Azure leaves a token's `aud` or `iss` unchecked with this value of `audience` or `issuer` : it checks a
/// text with something in it, or a list with entries (`outside_tokens::azure`, then `jwt::verify_rsa`, which skips an
/// empty list). Anything else, a number say, is not read at all.
fn azure_unchecked(value: Option<&Bson>) -> bool {
    match value {
        Some(Bson::String(text)) => text.is_empty(),
        Some(Bson::Array(entries)) => entries.is_empty(),
        _ => true,
    }
}

/// The providers settings ask for : missing (inherit), `null` (inherit), a path in the secret, or names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Providers {
    /// The settings do not say : `undefined`.
    Unset,
    /// `null` : also inherited.
    Null,
    /// A path in the secret, which the report does not read.
    Path(String),
    /// These providers, none for the API user token only.
    Names(Vec<String>),
}

impl Providers {
    /// The value as the snapshot carries it.
    #[must_use]
    pub fn of(value: Option<&Bson>) -> Self {
        match value {
            None | Some(Bson::Undefined) => Self::Unset,
            Some(Bson::Null) => Self::Null,
            Some(Bson::String(path)) => Self::Path(path.clone()),
            Some(Bson::Array(names)) => Self::Names(names.iter().map(to_text).collect()),
            Some(other) => Self::Path(to_text(other)),
        }
    }

    fn is_set(&self) -> bool {
        !matches!(self, Self::Unset | Self::Null)
    }
}

/// Settings of a database, a collection or an API (`ISecurityApiSettingInfo`).
#[derive(Debug, Clone)]
pub struct ApiSetting {
    id: String,
    name: Option<String>,
    instance_name: String,
    database_name: String,
    collection_name: String,
    api_id: String,
    api_access_type: Option<String>,
    /// `apiAccessType` as the settings hold it, when they hold the key : a request takes the access of the first
    /// settings which say one (`merge_settings`), `null` included.
    access: Option<Bson>,
    auth_providers: Providers,
    /// The code of the settings (`instanceApiSettingCode`), which the fixes of their access change.
    code: String,
    enable_caching: bool,
    accept_only_encrypted_data: bool,
    /// The settings as the snapshot has them : what a table says of its rows (`rowAccess`, `rowOwner`, `personsMayWrite`),
    /// what a database is for.
    pub(super) given: Document,
}

impl ApiSetting {
    /// Who reaches the rows of the table : `shared`, `owner`, or nothing said.
    fn row_access(&self) -> Option<&str> {
        self.given.get_str("rowAccess").ok()
    }

    /// The columns persons may write themselves.
    fn persons_may_write(&self) -> Vec<String> {
        texts_at(&self.given, "personsMayWrite")
    }

    /// The columns the server writes, whatever a person sends for them ([`crate::instance::server_writes`]).
    fn server_writes(&self) -> Vec<String> {
        let declared = crate::instance::server_writes::declared(&self.given).and_then(Result::ok);
        declared.map(|writes| writes.names().map(str::to_owned).collect()).unwrap_or_default()
    }

    fn of(given: &Document) -> Self {
        Self {
            id: id_at(given),
            name: optional_text(given, "name").filter(|name| !name.is_empty()),
            instance_name: text_at(given, "instanceName"),
            database_name: text_at(given, "databaseName"),
            collection_name: text_at(given, "collectionName"),
            api_id: text_at(given, "apiId"),
            api_access_type: optional_text(given, "apiAccessType"),
            access: given.get("apiAccessType").filter(|access| !matches!(access, Bson::Undefined)).cloned(),
            auth_providers: Providers::of(given.get("authProviders")),
            code: text_at(given, "code"),
            enable_caching: truthy_at(given, "enableCaching"),
            accept_only_encrypted_data: truthy_at(given, "acceptOnlyEncryptedData"),
            given: given.clone(),
        }
    }
}

/// Who may call an API of a collection, as a request decides it (`merge_settings`) : the access the settings of the
/// API say, else the ones of the collection, else the ones of the database (the first which say one) ; nothing, or
/// nothing which is a text, is `TOKEN_ACCESS`.
pub(crate) fn access_of(snapshot: &Snapshot, collection: &Collection, api_id: &str) -> String {
    let settings_of = |collection_name: &str, of_api: &str| {
        snapshot.api_settings.iter().find(|setting| {
            setting.instance_name == collection.instance_name
                && setting.database_name == collection.database_name
                && same_collection(&setting.collection_name, collection_name)
                && setting.api_id == of_api
        })
    };
    let levels = [
        settings_of(&collection.collection_name, api_id),
        settings_of(&collection.collection_name, COLLECTION_SETTINGS),
        settings_of(DATABASE_SETTINGS, DATABASE_SETTINGS),
    ];
    for setting in levels.into_iter().flatten() {
        if let Some(access) = &setting.access {
            return match access {
                Bson::String(access) if !access.is_empty() => access.clone(),
                _ => "TOKEN_ACCESS".to_owned(),
            };
        }
    }
    "TOKEN_ACCESS".to_owned()
}

/// The settings of a system API which are in use : who may call it. Without settings a system API answers nobody
/// outside the admin panel (`NO_ACCESS`), but the one which gives tokens, which answers everybody.
#[derive(Debug, Clone)]
pub struct SystemApiSetting {
    id: String,
    api_id: String,
    api_access_type: Option<String>,
    /// The providers whose token it asks for.
    auth_providers: Providers,
    /// The code of the settings (`sysApiSettingCode`).
    code: String,
}

impl SystemApiSetting {
    fn of(given: &Document) -> Self {
        Self {
            id: id_at(given),
            api_id: text_at(given, "apiId"),
            api_access_type: optional_text(given, "apiAccessType"),
            auth_providers: Providers::of(given.get("authProviders")),
            code: text_at(given, "code"),
        }
    }
}

/// A pre-hook of any level, analysed (`ISecurityHookInfo`).
#[derive(Debug, Clone)]
pub struct Hook {
    /// `INSTANCE`, `DATABASE`, `COLLECTION` or `API`.
    pub level: String,
    /// The document which holds it.
    pub doc_id: String,
    /// The name of that document.
    pub doc_name: Option<String>,
    /// Its instance.
    pub instance_name: String,
    /// Its database, below instance level.
    pub database_name: Option<String>,
    /// Its collection, at collection and API level.
    pub collection_name: Option<String>,
    /// Its API, at API level.
    pub api_id: Option<String>,
    /// The id of the hook in its document.
    pub hook_id: String,
    /// Its name.
    pub name: String,
    /// The language it is written in (`codeLanguage`), `None` for TypeScript.
    pub language: Option<String>,
    /// The runtime it runs on (`codeRuntime`), when it names one.
    pub runtime: Option<String>,
    /// Its place in its list : the hooks of a level run in the order of their list.
    pub order: i64,
    /// Whether it runs.
    pub is_active: bool,
    /// The groups it runs for, none for all of them.
    pub group_names: Option<Vec<String>>,
    /// Its code.
    pub code: String,
    /// What its code does.
    pub analysis: Analysis,
}

impl Hook {
    fn of(given: &Document) -> Self {
        Self {
            level: text_at(given, "level"),
            doc_id: text_at(given, "docId"),
            doc_name: optional_text(given, "docName").filter(|name| !name.is_empty()),
            instance_name: text_at(given, "instanceName"),
            database_name: optional_text(given, "databaseName"),
            collection_name: optional_text(given, "collectionName"),
            api_id: optional_text(given, "apiId"),
            hook_id: text_at(given, "hookId"),
            name: text_at(given, "name"),
            language: optional_text(given, "codeLanguage"),
            runtime: optional_text(given, "codeRuntime").filter(|runtime| !runtime.trim().is_empty()),
            order: given.get("order").and_then(am_value::js::value::as_number).map_or(0, |order| {
                #[expect(clippy::cast_possible_truncation, reason = "a place in a list")]
                let order = order as i64;
                order
            }),
            is_active: truthy_at(given, "isActive"),
            group_names: given.get_array("groupNames").ok().map(|names| names.iter().map(to_text).collect()),
            code: text_at(given, "code"),
            analysis: given.get_document("analysis").map(Analysis::of).unwrap_or_default(),
        }
    }

    /// The family of its language : TypeScript when none is named, `None` for a language API Maker does not run.
    fn family(&self) -> Option<Family> {
        Family::of_language(self.language.as_deref())
    }

    /// When it runs among the pre-hooks of a request : the levels from the instance down, then the order of its list.
    fn run_order(&self) -> (usize, i64) {
        let level =
            ["INSTANCE", "DATABASE", "COLLECTION", "API"].iter().position(|level| *level == self.level).unwrap_or(4);
        (level, self.order)
    }

    /// `groupNames` with a name in it.
    fn limited_to_groups(&self) -> Option<&Vec<String>> {
        self.group_names.as_ref().filter(|names| !names.is_empty())
    }

    fn runs_for(&self, group: &str) -> bool {
        self.limited_to_groups().is_none_or(|names| names.iter().any(|name| name == group))
    }

    /// Whether it runs before an API of its collection : a hook of an API runs before that API only (its document is
    /// the one of the API, `INSTANCE_API_HOOKS` read by `apiId`), the hooks of the other levels before every API.
    fn runs_on(&self, api: &str) -> bool {
        self.level != "API" || self.api_id.as_deref() == Some(api)
    }
}

/// A custom API (`ISecurityCustomApiInfo`).
#[derive(Debug, Clone)]
pub struct CustomApi {
    id: String,
    name: String,
    path: Option<String>,
    /// The method it is called with : `POST`.
    method: Option<String>,
    api_access_type: Option<String>,
    /// The providers whose token it asks for.
    auth_providers: Providers,
    uses_sys_db: bool,
    /// The language its code is written in.
    language: String,
    /// Its Basic Info (`functionBasicInfo`), TypeScript : where its access is written.
    basic_info: String,
    /// What its settings say of its callers.
    public_access: Option<public::PublicAccess>,
    /// The settings themselves, as far as the fixes write them (`publicAccess`).
    given: Document,
}

/// A piece of code of the account the rules of the code read (`codeUnits` of the snapshot).
#[derive(Debug, Clone)]
pub struct CodeUnit {
    /// `CUSTOM_API`, `COLLECTION_HOOK`, `SCHEDULER` ...
    pub kind: String,
    /// `CUSTOM_API`, `PRE_HOOK`, `POST_HOOK` or `INTERNAL`.
    pub role: String,
    /// The collection of API Maker which keeps it.
    pub collection: String,
    /// The document which holds it.
    pub doc_id: String,
    /// What tells that document apart in git. Empty when it has none.
    pub guid: String,
    /// Its name, with the one of what holds it.
    pub name: String,
    /// Its language (`codeLanguage`).
    pub language: String,
    /// Whether it answers without a token.
    pub public: bool,
    /// Its code.
    pub code: String,
    /// Where the code is in its document : `field`, `list`, `itemId`, `versioned`, `versionName`.
    pub place: Document,
    /// The page of the admin panel which opens it, and the query which selects it.
    pub page_route: String,
    /// The query of that page.
    pub page_query: Document,
    /// The file of the repository which holds the code, when the scan could name it.
    pub git_path: Option<String>,
}

impl CodeUnit {
    fn is_utility_class(&self) -> bool {
        self.kind == "UTILITY_CLASS"
    }

    /// The name of a utility class after the folders it is in, as code imports it : `utils/Tax` of the file
    /// `src/utility_classes/utils---Tax/Tax.ts`.
    fn module_path(&self) -> String {
        let folder = self
            .git_path
            .as_deref()
            .and_then(|path| path.strip_prefix("src/utility_classes/"))
            .and_then(|path| path.split('/').next());
        folder.map_or_else(|| self.name.clone(), |folder| folder.replace("---", "/"))
    }

    fn of(given: &Document) -> Self {
        Self {
            kind: text_at(given, "kind"),
            role: text_at(given, "role"),
            collection: text_at(given, "collection"),
            doc_id: text_at(given, "docId"),
            guid: guid_at(given),
            name: text_at(given, "name"),
            language: optional_text(given, "codeLanguage").unwrap_or_else(|| "typescript".to_owned()),
            public: truthy_at(given, "public"),
            code: text_at(given, "code"),
            place: given.get_document("place").cloned().unwrap_or_default(),
            page_route: text_at(given, "pageRoute"),
            page_query: given.get_document("pageQuery").cloned().unwrap_or_default(),
            git_path: optional_text(given, "gitPath").filter(|path| !path.is_empty()),
        }
    }
}

/// Everything the rules look at (`ISecuritySnapshot`).
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// When it was read, in milliseconds.
    pub now: i64,
    /// The instances.
    pub instances: Vec<Instance>,
    /// The collections of their schemas, and of the live databases when asked.
    pub collections: Vec<Collection>,
    /// The groups.
    pub groups: Vec<Group>,
    /// The API users.
    pub api_users: Vec<ApiUser>,
    /// The auth providers.
    pub auth_providers: Vec<Provider>,
    /// `common.authProviders` of the default secret.
    pub default_secret_auth_providers: Providers,
    /// The settings of databases, collections and APIs.
    pub api_settings: Vec<ApiSetting>,
    /// The settings of the system APIs which are in use.
    pub system_api_settings: Vec<SystemApiSetting>,
    /// The pre-hooks of every level, analysed.
    pub hooks: Vec<Hook>,
    /// The custom APIs.
    pub custom_apis: Vec<CustomApi>,
    /// The providers whose token each WebSocket event asks for.
    pub web_socket_event_providers: Vec<Providers>,
    /// The folders of the hooks in git, by the ids of the hooks ([`crate::git::hooks`]).
    pub hook_git_folders: HashMap<String, String>,
    /// The folders the hooks of each level have in git (`INSTANCE` …), in small letters : a hook added gets another.
    pub hook_folders_taken: HashMap<String, HashSet<String>>,
    /// Every piece of code of the account which runs.
    pub code_units: Vec<CodeUnit>,
    /// The names of the secrets of the account and of the keys in them, never a value of them.
    pub secret_names: Vec<String>,
    /// The code of the test cases which are in use, with its language : a class only they name reaches no request.
    pub test_codes: Vec<(String, String)>,
    /// The groups the persons of the auth providers have, read from the rows of the persons. `None` when they could not
    /// be read : a group may be the one of a person then.
    pub person_groups: Option<HashSet<String>>,
}

impl Snapshot {
    /// A snapshot as the Node.js backend builds it.
    #[must_use]
    pub fn of(given: &Document) -> Self {
        let each = |name: &str| -> Vec<Document> {
            given
                .get_array(name)
                .map(|items| items.iter().filter_map(Bson::as_document).cloned().collect())
                .unwrap_or_default()
        };
        Self {
            now: given.get_datetime("now").map(|date| date.timestamp_millis()).unwrap_or_default(),
            instances: each("instances")
                .iter()
                .map(|item| Instance {
                    id: id_at(item),
                    name: text_at(item, "name"),
                    kind: text_at(item, "type"),
                    reachable: truthy_at(item, "reachable"),
                    databases: texts_at(item, "databases"),
                })
                .collect(),
            collections: each("collections").iter().map(Collection::of).collect(),
            groups: each("groups").iter().map(Group::of).collect(),
            api_users: each("apiUsers").iter().map(ApiUser::of).collect(),
            auth_providers: each("authProviders").iter().map(Provider::of).collect(),
            default_secret_auth_providers: Providers::of(given.get("defaultSecretAuthProviders")),
            api_settings: each("apiSettings").iter().map(ApiSetting::of).collect(),
            system_api_settings: each("systemApiSettings").iter().map(SystemApiSetting::of).collect(),
            hooks: each("hooks").iter().map(Hook::of).collect(),
            custom_apis: each("customApis")
                .iter()
                .map(|item| CustomApi {
                    id: id_at(item),
                    name: text_at(item, "name"),
                    path: optional_text(item, "path"),
                    method: optional_text(item, "requestMethod").map(|method| method.to_uppercase()),
                    api_access_type: optional_text(item, "apiAccessType"),
                    auth_providers: Providers::of(item.get("authProviders")),
                    uses_sys_db: truthy_at(item, "usesSysDb"),
                    language: optional_text(item, "codeLanguage").unwrap_or_else(|| "typescript".to_owned()),
                    basic_info: text_at(item, "basicInfo"),
                    public_access: public::PublicAccess::of(item),
                    given: item
                        .get("publicAccess")
                        .map(|said| doc! { "publicAccess": said.clone() })
                        .unwrap_or_default(),
                })
                .collect(),
            web_socket_event_providers: each("webSocketEvents")
                .iter()
                .map(|item| Providers::of(item.get("authProviders")))
                .collect(),
            hook_git_folders: given
                .get_document("hookGitFolders")
                .map(|folders| folders.iter().map(|(id, folder)| (id.clone(), to_text(folder))).collect())
                .unwrap_or_default(),
            hook_folders_taken: given
                .get_document("hookFoldersTaken")
                .map(|levels| {
                    levels
                        .iter()
                        .map(|(level, folders)| {
                            let folders = folders.as_array().map(Vec::as_slice).unwrap_or_default();
                            (level.clone(), folders.iter().map(|folder| to_text(folder).to_lowercase()).collect())
                        })
                        .collect()
                })
                .unwrap_or_default(),
            code_units: each("codeUnits").iter().map(CodeUnit::of).collect(),
            secret_names: texts_at(given, "secretNames"),
            test_codes: each("testCases")
                .iter()
                .map(|item| {
                    let language = optional_text(item, "codeLanguage").unwrap_or_else(|| "typescript".to_owned());
                    (language, text_at(item, "code"))
                })
                .collect(),
            person_groups: given
                .get_array("personGroups")
                .ok()
                .map(|names| names.iter().map(to_text).filter(|name| !name.is_empty()).collect()),
        }
    }

    /// The settings of a table.
    fn table_settings(&self, collection: &Collection) -> Option<&ApiSetting> {
        self.api_settings.iter().find(|setting| {
            setting.api_id == COLLECTION_SETTINGS
                && setting.instance_name == collection.instance_name
                && setting.database_name == collection.database_name
                && same_collection(&setting.collection_name, &collection.collection_name)
        })
    }

    /// The settings of a database.
    fn database_settings(&self, instance: &str, database: &str) -> Option<&ApiSetting> {
        self.api_settings.iter().find(|setting| {
            setting.api_id == DATABASE_SETTINGS
                && setting.instance_name == instance
                && setting.database_name == database
        })
    }

    /// Whether nobody has a group : no API user which is active is in it, and no person has it. A group is somebody's when
    /// that is not known.
    fn is_unused(&self, group: &Group) -> bool {
        let of_a_user = self.api_users.iter().any(|user| user.active && user.group_names.contains(&group.name));
        !of_a_user && self.person_groups.as_ref().is_some_and(|names| !names.contains(&group.name))
    }

    fn active_providers(&self) -> Vec<&Provider> {
        self.auth_providers.iter().filter(|provider| provider.active).collect()
    }
}

// ---------------------------------------------------------------------------------------------------- exposure

/// Which groups reach which instance APIs of one collection (`IExposure`).
#[derive(Debug, Clone)]
pub struct Exposure {
    /// The collection.
    pub collection: Collection,
    /// API id → the groups which grant it, in the order they were found.
    pub apis: Vec<(String, Vec<String>)>,
    /// The explicit grants of each group, to be able to revoke them.
    pub explicit_grants: Vec<(String, Vec<String>)>,
}

impl Exposure {
    fn groups(&self) -> Vec<String> {
        let mut groups: Vec<String> = Vec::new();
        for (_, granted_by) in &self.apis {
            for group in granted_by {
                if !groups.contains(group) {
                    groups.push(group.clone());
                }
            }
        }
        groups
    }
}

/// `instance:database:collection`
#[must_use]
pub fn collection_id(instance_name: &str, database_name: &str, collection_name: &str) -> String {
    format!("{instance_name}:{database_name}:{collection_name}")
}

/// `public.orders` → `orders`.
fn base_name(collection: &str) -> String {
    owner_column::base_name(collection)
}

/// `public.orders` and `orders` are the same table for PostgreSQL (`sameCollection`).
#[must_use]
pub fn same_collection(a: &str, b: &str) -> bool {
    !a.is_empty() && !b.is_empty() && (a == b || base_name(a) == base_name(b))
}

fn same_optional_collection(a: Option<&str>, b: &str) -> bool {
    a.is_some_and(|a| same_collection(a, b))
}

/// Which instance APIs of which collections the groups reach (`computeExposures`) : through `allInstances`, or a
/// granted instance with `allDatabases`, or a granted database with `allCollections`, or a granted collection with
/// `allInstanceApis`, or the API itself.
#[must_use]
pub fn exposures(snapshot: &Snapshot) -> Vec<(String, Exposure)> {
    exposures_through(snapshot, &snapshot.groups.iter().collect::<Vec<_>>())
}

/// [`exposures`] through the grants of some of the groups only.
fn exposures_through(snapshot: &Snapshot, groups: &[&Group]) -> Vec<(String, Exposure)> {
    // The kind of an instance by its name : the last instance of a name, as a search from the end finds it.
    let kinds: crate::FastMap<&str, &str> =
        snapshot.instances.iter().map(|known| (known.name.as_str(), known.kind.as_str())).collect();
    let type_of = |instance: &str| kinds.get(instance).map(|kind| (*kind).to_owned()).unwrap_or_default();
    // Every group grants, also one whose `active` is false : a request reads the groups of its API user, and of its
    // person, by their names alone (`access::has_api_access`, `providers::groups_of`), whatever their state.
    let active: Vec<GrantsOfGroup<'_>> = groups.iter().map(|group| GrantsOfGroup::of(group)).collect();

    // Collections named by grants only (no schema, no live catalog) still exist for the caller. A collection met
    // again keeps its place and takes the last description.
    let mut catalog: Ordered<Collection> = Ordered::default();
    for collection in &snapshot.collections {
        let id = collection_id(&collection.instance_name, &collection.database_name, &collection.collection_name);
        catalog.insert(id, collection.clone());
    }
    let ensure = |catalog: &mut Ordered<Collection>, id: &str| {
        if catalog.contains_key(id) {
            return;
        }
        let parts: Vec<&str> = id.split(':').collect();
        if parts.len() < 3 {
            return;
        }
        let entry = Collection::named_by_grants(parts[0], &type_of(parts[0]), parts[1], &parts[2..].join(":"));
        catalog.insert(id.to_owned(), entry);
    };
    for group in &active {
        for id in &group.collection_names {
            ensure(&mut catalog, id);
        }
        for id in &group.api_names {
            let parts: Vec<&str> = id.split(':').collect();
            if parts.len() >= 4 {
                ensure(&mut catalog, &parts[..3].join(":"));
            }
        }
    }

    // The APIs of a table : MongoDB has a few more than the others.
    let apis_of_mongo = super::instance_api_ids_of("MONGO_DB");
    let apis_of_others = super::instance_api_ids_of("");
    let set_of = |apis: &[&'static str]| -> crate::FastSet<&'static str> { apis.iter().copied().collect() };
    let (mongo_set, others_set) = (set_of(&apis_of_mongo), set_of(&apis_of_others));

    let mut out: Ordered<Exposure> = Ordered::default();
    for (id, collection) in catalog {
        let database_id = format!("{}:{}", collection.instance_name, collection.database_name);
        let is_mongo = collection.instance_type == "MONGO_DB";
        let (api_ids_of_instance, api_set) =
            if is_mongo { (&apis_of_mongo, &mongo_set) } else { (&apis_of_others, &others_set) };
        for group in &active {
            let has_instance = group.instances.contains(collection.instance_name.as_str());
            let has_database = group.databases.contains(database_id.as_str());
            let has_collection = group.collections.contains(id.as_str());
            let mut explicit: Vec<String> = Vec::new();
            let granted: Vec<String> = if group.all_instances
                || (has_instance && group.all_databases)
                || (has_instance && has_database && group.all_collections)
                || (has_instance && has_database && has_collection && group.all_instance_apis)
            {
                api_ids_of_instance.iter().map(|api| (*api).to_owned()).collect()
            } else if has_instance && has_database && has_collection {
                let prefix = format!("{id}:");
                explicit = group.api_names.iter().filter(|name| name.starts_with(&prefix)).cloned().collect();
                explicit
                    .iter()
                    .map(|name| name[prefix.len()..].to_owned())
                    .filter(|api| api_set.contains(api.as_str()))
                    .collect()
            } else {
                Vec::new()
            };
            if granted.is_empty() {
                continue;
            }
            let exposure = out.entry(id.clone()).or_insert_with(|| Exposure {
                collection: collection.clone(),
                apis: Vec::new(),
                explicit_grants: Vec::new(),
            });
            // A collection has a few kinds of API, granted by a few groups : short lists.
            for api in granted {
                match exposure.apis.iter_mut().find(|(known, _)| *known == api) {
                    Some((_, groups)) => {
                        if !groups.contains(&group.group.name) {
                            groups.push(group.group.name.clone());
                        }
                    }
                    None => exposure.apis.push((api, vec![group.group.name.clone()])),
                }
            }
            if !explicit.is_empty() {
                match exposure.explicit_grants.iter_mut().find(|(known, _)| *known == group.group.name) {
                    Some(entry) => entry.1 = explicit,
                    None => exposure.explicit_grants.push((group.group.name.clone(), explicit)),
                }
            }
        }
    }
    out.into_iter().collect()
}

/// What freezing a broad flag of a group writes as explicit grants (`NARROW_GROUP`, mode `freeze`) : what the group
/// of this id reaches today through its grants alone, collection by collection, as the lists of the group take it
/// (`instanceNames`, `databaseNames` as `instance:database`, `collectionNames` and `supportedApiNames` as
/// `instance:database:collection[:API]`), in the order they are found, a value as often as it is met. `without` : the APIs
/// which are left out, by their ids.
#[must_use]
pub fn freeze_grants(snapshot: &Snapshot, group_id: &str, without: &[String]) -> Vec<(&'static str, String)> {
    let groups: Vec<&Group> = snapshot.groups.iter().filter(|group| group.id == group_id).collect();
    let mut grants = Vec::new();
    for (_, exposure) in exposures_through(snapshot, &groups) {
        let of = &exposure.collection;
        let collection = collection_id(&of.instance_name, &of.database_name, &of.collection_name);
        grants.push(("instanceNames", of.instance_name.clone()));
        grants.push(("databaseNames", format!("{}:{}", of.instance_name, of.database_name)));
        grants.push(("collectionNames", collection.clone()));
        for (api, _) in exposure.apis.iter().filter(|(api, _)| !without.contains(api)) {
            grants.push(("supportedApiNames", format!("{collection}:{api}")));
        }
    }
    grants
}

/// Whether a grant of an API (`instance:database:collection:API`) is of one of these APIs.
#[must_use]
pub fn grants_one_of(grant: &str, apis: &[String]) -> bool {
    grant.rsplit(':').next().is_some_and(|api| apis.iter().any(|one| one == api))
}

/// The flags of a group which go off with a flag that is frozen : the ones below it, else nothing is narrowed.
#[must_use]
pub fn flags_below(flag: &str) -> &'static [&'static str] {
    match flag {
        "allInstances" => &["allDatabases", "allCollections", "allInstanceApis"],
        "allDatabases" => &["allCollections", "allInstanceApis"],
        "allCollections" => &["allInstanceApis"],
        _ => &[],
    }
}

/// Whether a broad flag can be frozen : what it reaches today can be written as explicit grants ([`BROAD_FLAGS`]).
#[must_use]
pub fn is_freezable(flag: &str) -> bool {
    BROAD_FLAGS.iter().any(|broad| broad.flag == flag && broad.freezable)
}

/// A map which keeps its keys in the order each was first met.
type Ordered<V> = indexmap::IndexMap<String, V, foldhash::fast::RandomState>;

/// What an active group grants, read once : its flags, and its explicit grants as sets to look up and as lists in their
/// order.
struct GrantsOfGroup<'g> {
    group: &'g Group,
    all_instances: bool,
    all_databases: bool,
    all_collections: bool,
    all_instance_apis: bool,
    instances: crate::FastSet<String>,
    databases: crate::FastSet<String>,
    collections: crate::FastSet<String>,
    collection_names: Vec<String>,
    api_names: Vec<String>,
}

impl<'g> GrantsOfGroup<'g> {
    fn of(group: &'g Group) -> Self {
        let collection_names = group.granted("collectionNames");
        Self {
            group,
            all_instances: group.flag("allInstances"),
            all_databases: group.flag("allDatabases"),
            all_collections: group.flag("allCollections"),
            all_instance_apis: group.flag("allInstanceApis"),
            instances: group.granted("instanceNames").into_iter().collect(),
            databases: group.granted("databaseNames").into_iter().collect(),
            collections: collection_names.iter().cloned().collect(),
            collection_names,
            api_names: group.granted("supportedApiNames"),
        }
    }
}

// ---------------------------------------------------------------------------------------------------- the findings

/// One line of evidence.
fn evidence(label: &str, value: impl Into<String>) -> Bson {
    Bson::Document(doc! { "label": label, "value": value.into() })
}

/// The parts of a finding a rule gives (`finding`).
struct Finding<'a> {
    kind: &'a str,
    category: &'a str,
    severity: &'a str,
    title: String,
    description: String,
    target: Document,
    evidence: Vec<Bson>,
    remediation: &'a str,
    actions: Vec<Document>,
    key: Vec<String>,
    docs: Option<&'a str>,
    attack: Option<String>,
    /// Code which fixes it, with the language of the editor which shows it (`typescript`).
    code: Option<(String, &'static str)>,
    reviews: Option<Vec<Document>>,
}

impl Finding<'_> {
    /// The finding, with a remediation made at run time in the place of the one of the rule.
    fn into_document_with_remediation(self, remediation: String) -> Document {
        let mut out = self.into_document();
        out.insert("remediation", remediation);
        out
    }

    fn into_document(self) -> Document {
        let mut out = doc! {
            "key": self.key.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("|"),
            "type": self.kind,
            "category": self.category,
            "severity": self.severity,
            "title": self.title,
            "description": self.description,
            "target": self.target,
            "evidence": self.evidence,
        };
        // The keys of the object literal are all there, `undefined` when there is nothing : MongoDB keeps them
        // as `null`.
        out.insert("attackExample", self.attack.map_or(Bson::Undefined, Bson::String));
        out.insert("remediation", self.remediation);
        let language = self.code.as_ref().map_or(Bson::Undefined, |(_, language)| Bson::String((*language).to_owned()));
        out.insert("suggestedCode", self.code.map_or(Bson::Undefined, |(code, _)| Bson::String(code)));
        out.insert("suggestedCodeLanguage", language);
        out.insert(
            "hooksReviewed",
            self.reviews
                .map_or(Bson::Undefined, |reviews| Bson::Array(reviews.into_iter().map(Bson::Document).collect())),
        );
        out.insert("actions", self.actions);
        out.insert("docsUrl", self.docs.map_or(Bson::Undefined, |docs| Bson::String(docs.to_owned())));
        out.insert("status", "OPEN");
        out
    }
}

/// A finding whose fix is a page of the admin panel (`openPageAction`).
fn open_page(label: &str, page_route: &str) -> Document {
    doc! { "kind": "OPEN_PAGE", "label": label, "description": page_route }
}

/// What the rules say of an account.
#[derive(Debug, Clone, Default)]
pub struct Evaluated {
    /// What they found.
    pub findings: Vec<Document>,
    /// The code which hands what a caller sent to a method of a utility class the scan could not read, each with those
    /// methods : `Custom API "Orders" : Mails.send, Mails.queue`.
    pub not_followed: Vec<String>,
    /// Who sees every row of the tables which are limited to the rows of each person, and what says so.
    pub sees_all_rows: Vec<Document>,
    /// The secrets written in the code, with their findings : never written anywhere, looked for in the rest of the account.
    pub secrets: Vec<held_secrets::Found>,
    /// The databases the report looks at : how many tables each has, how many a group reaches, and what it is for.
    pub databases: Vec<Bson>,
    /// What the databases are for, where their settings say it : `(instance, database, purpose)`.
    pub purposes: Vec<(String, String, String)>,
}

/// The findings of a snapshot (`evaluate`).
#[must_use]
pub fn evaluate(snapshot: &Snapshot) -> Vec<Document> {
    evaluated(snapshot).findings
}

/// The findings of a snapshot, and what the rules could not look at.
#[must_use]
pub fn evaluated(snapshot: &Snapshot) -> Evaluated {
    // What a group nobody has would open is told once, with the group : nobody reaches it today.
    let used: Vec<&Group> = snapshot.groups.iter().filter(|group| !snapshot.is_unused(group)).collect();
    let exposures = exposures_through(snapshot, &used);
    let scanned = scan_code(snapshot);
    let mut findings = group_rules(snapshot);
    let called = called_with_tokens(snapshot, &exposures);
    findings.extend(aggregate::opened_by_groups(snapshot, &called));
    findings.extend(fields::open_in_generated_apis(snapshot, &called));
    findings.extend(api_user_rules(snapshot));
    let (mut of_the_rows, sees_all_rows) = row_gate_rules(snapshot, &exposures);
    writes::name_the_code_which_writes(&mut of_the_rows, &scanned);
    findings.extend(of_the_rows);
    findings.extend(provider_rules(snapshot));
    findings.extend(public_access_rules(snapshot, &public::checks_of(&scanned), &scanned.context));
    let stored = writes::written_by_persons(snapshot, &exposures, &scanned);
    let (of_code, held) = code_rules(snapshot, &scanned, &stored);
    let first_of_code = findings.len();
    findings.extend(of_code);
    let mut shared = Shared::default();
    let secrets = held_secrets::link(&mut findings, first_of_code, held, &mut shared);
    let purposes = purposes_of(snapshot);
    of_the_purposes(snapshot, &exposures, &purposes, &mut findings, &mut shared);
    causes_of_groups(snapshot, &exposures, &findings, &mut shared);
    causes::of_the_findings(&findings, &mut shared);
    shared.write(&mut findings);
    // Every fix of the page, said as the change of the repository it makes.
    fixes::attach(snapshot, &mut findings);
    let now = bson::DateTime::from_millis(snapshot.now);
    for finding in &mut findings {
        finding.insert("firstSeenAt", now);
        finding.insert("lastSeenAt", now);
    }
    let not_followed = scanned
        .units
        .iter()
        .filter(|(_, found)| !found.not_followed.is_empty())
        .map(|(unit, found)| {
            format!("{} \"{}\" : {}", code_kind_label(&unit.kind), unit.name, found.not_followed.join(", "))
        })
        .collect();
    let databases = databases_of(snapshot, &exposures, &purposes);
    Evaluated { findings, not_followed, sees_all_rows, secrets, databases, purposes }
}

/// What the databases are for, as their settings say it (`databasePurpose`).
fn purposes_of(snapshot: &Snapshot) -> Vec<(String, String, String)> {
    let of_databases = snapshot.api_settings.iter().filter(|setting| setting.api_id == DATABASE_SETTINGS);
    of_databases
        .filter_map(|setting| {
            let purpose = setting.given.get_str("databasePurpose").ok()?;
            Some((setting.instance_name.clone(), setting.database_name.clone(), purpose.to_owned()))
        })
        .collect()
}

/// The databases with how many of their tables a group reaches.
fn databases_of(
    snapshot: &Snapshot,
    exposures: &[(String, Exposure)],
    purposes: &[(String, String, String)],
) -> Vec<Bson> {
    let mut found: Vec<(&str, &str, i64, i64)> = Vec::new();
    let reached: HashSet<&str> =
        exposures.iter().filter(|(_, exposure)| !exposure.apis.is_empty()).map(|(id, _)| id.as_str()).collect();
    for table in &snapshot.collections {
        let id = collection_id(&table.instance_name, &table.database_name, &table.collection_name);
        let is_reached = i64::from(reached.contains(id.as_str()));
        match found
            .iter_mut()
            .find(|(instance, database, ..)| *instance == table.instance_name && *database == table.database_name)
        {
            Some((.., tables, open)) => {
                *tables += 1;
                *open += is_reached;
            }
            None => found.push((&table.instance_name, &table.database_name, 1, is_reached)),
        }
    }
    found
        .into_iter()
        .map(|(instance, database, tables, reached)| {
            let mut out =
                doc! { "instanceName": instance, "databaseName": database, "tables": tables, "reached": reached };
            if let Some((.., purpose)) = purposes.iter().find(|(of, name, _)| of == instance && name == database) {
                out.insert("purpose", purpose);
            }
            Bson::Document(out)
        })
        .collect()
}

/// What a database is for says how much its findings weigh : one for tests less, and one nobody needs is one finding, as
/// long as a group still reaches it.
fn of_the_purposes(
    snapshot: &Snapshot,
    exposures: &[(String, Exposure)],
    purposes: &[(String, String, String)],
    findings: &mut Vec<Document>,
    shared: &mut Shared,
) {
    let is_of = |finding: &Document, instance: &str, database: &str| {
        finding.get_document("target").is_ok_and(|target| {
            text_at(target, "instanceName") == instance && text_at(target, "databaseName") == database
        })
    };
    for (instance, database, purpose) in purposes {
        match purpose.as_str() {
            "test" => {
                for finding in findings.iter_mut().filter(|finding| is_of(finding, instance, database)) {
                    let severity = match finding.get_str("severity").unwrap_or_default() {
                        "CRITICAL" => "HIGH",
                        "HIGH" => "MEDIUM",
                        "MEDIUM" => "LOW",
                        _ => continue,
                    };
                    finding.insert("severity", severity);
                    if let Ok(proof) = finding.get_array_mut("evidence") {
                        proof.push(evidence(
                            "Weighs less",
                            format!("\"{database}\" is a database for tests, as its settings say"),
                        ));
                    }
                }
            }
            "unused" => {
                let below: Vec<usize> =
                    (0..findings.len()).filter(|at| is_of(&findings[*at], instance, database)).collect();
                let tables: Vec<&(String, Exposure)> = exposures
                    .iter()
                    .filter(|(_, exposure)| {
                        exposure.collection.instance_name == *instance
                            && exposure.collection.database_name == *database
                            && !exposure.apis.is_empty()
                    })
                    .collect();
                if tables.is_empty() {
                    continue;
                }
                findings.push(unused_database(snapshot, (instance, database), &tables).into_document());
                let cause = findings.len() - 1;
                for finding in below {
                    shared.add(finding, cause);
                }
            }
            _ => {}
        }
    }
}

/// `DATABASE_UNUSED_REACHABLE` : a database its settings call unused, which groups still open.
fn unused_database(
    snapshot: &Snapshot,
    (instance, database): (&str, &str),
    tables: &[&(String, Exposure)],
) -> Finding<'static> {
    let id = format!("{instance}:{database}");
    let mut groups: Vec<&str> = Vec::new();
    for group in tables.iter().flat_map(|(_, exposure)| exposure.apis.iter().flat_map(|(_, groups)| groups)) {
        if !groups.contains(&group.as_str()) {
            groups.push(group);
        }
    }
    let mut actions: Vec<Document> = snapshot
        .groups
        .iter()
        .filter(|group| group.granted("databaseNames").contains(&id))
        .map(|group| {
            doc! {
                "kind": "REVOKE_GRANT",
                "label": format!("Take the database from \"{}\"", group.name),
                "description": "The group reaches no table of the database without it.",
                "isRecommended": true,
                "params": { "groupId": &group.id, "grantField": "databaseNames", "grantValues": [&id] },
            }
        })
        .collect();
    actions.push(open_page("Open the groups", PAGE_GROUPS));
    let names: Vec<&str> =
        tables.iter().take(30).map(|(_, exposure)| exposure.collection.collection_name.as_str()).collect();
    Finding {
        kind: "DATABASE_UNUSED_REACHABLE",
        category: "API_GATE",
        severity: "MEDIUM",
        title: format!("Nobody needs the database \"{database}\", and groups open {} of its tables", tables.len()),
        description: format!(
            "The settings of \"{database}\" say that it is unused (databasePurpose: 'unused'), and the groups below still open its tables : old data nobody looks after is read as easily as the data of today."
        ),
        target: doc! { "instanceName": instance, "databaseName": database, "pageRoute": PAGE_GROUPS },
        evidence: vec![
            evidence("Tables", format!("{}{}", names.join(", "), if tables.len() > names.len() { " …" } else { "" })),
            evidence("Groups", groups.join(", ")),
        ],
        remediation: "Take the database from the groups (queryParams.databaseNames), or say what it is for in its settings.",
        actions,
        key: vec!["DATABASE_UNUSED_REACHABLE".to_owned(), id],
        docs: Some(DOCS_GROUPS),
        attack: None,
        code: None,
        reviews: None,
    }
}

// ---------------------------------------------------------------------------------------------------- API gate

/// A flag of a group which grants whatever there is (`apisRegex.<flag>`), and what is found where it is set.
struct BroadFlag {
    kind: &'static str,
    flag: &'static str,
    severity: &'static str,
    /// What the group does with it : the title, after `Group "<name>" `.
    title: &'static str,
    description: &'static str,
    remediation: &'static str,
    /// Whether what the group reaches today can be written as explicit grants in the place of the flag.
    freezable: bool,
}

/// The flags, in the order of their findings.
const BROAD_FLAGS: [BroadFlag; 8] = [
    BroadFlag {
        kind: "GROUP_ALL_INSTANCES",
        flag: "allInstances",
        severity: "CRITICAL",
        title: "reaches every instance, database, collection and API",
        description: "Every collection of every instance, including the ones added next month, is reachable by every API user of this group with every generated API : reads, bulk updates and deletes alike.",
        remediation: "Allow-list the collections and APIs the application really uses. A group should be the size of one checkbox of your permission screen.",
        freezable: true,
    },
    BroadFlag {
        kind: "GROUP_ALL_DATABASES",
        flag: "allDatabases",
        severity: "HIGH",
        title: "reaches every database of its instances",
        description: "Every database of the granted instances is reachable, including databases created later, with every generated API.",
        remediation: "Grant the databases explicitly and keep allDatabases off.",
        freezable: true,
    },
    BroadFlag {
        kind: "GROUP_ALL_COLLECTIONS",
        flag: "allCollections",
        severity: "HIGH",
        title: "reaches every collection of its databases",
        description: "allCollections does not only grant what exists today, it grants whatever collection is added to these databases later. That is how a salaries table ends up readable by a group nobody has looked at in two years.",
        remediation: "Grant the collections explicitly and keep allCollections off.",
        freezable: true,
    },
    BroadFlag {
        kind: "GROUP_ALL_INSTANCE_APIS",
        flag: "allInstanceApis",
        severity: "MEDIUM",
        title: "reaches every API of its collections",
        description: "Every generated API of the granted collections is reachable, including remove-by-query, update-many, aggregate and the stream APIs. A list screen rarely needs more than get-all.",
        remediation: "Grant the few APIs each screen needs, one group per checkbox of your permission screen.",
        freezable: true,
    },
    BroadFlag {
        kind: "GROUP_ALL_FIELDS",
        flag: "allFields",
        severity: "LOW",
        title: "ignores field level access",
        description: "The fields section of this group is not applied : every column of every reachable collection is returned and writable.",
        remediation: "Turn allFields off when a column of a reachable collection should stay hidden (cost prices, margins, internal notes).",
        freezable: false,
    },
    BroadFlag {
        kind: "GROUP_ALL_SYSTEM_APIS",
        flag: "allSystemApis",
        severity: "CRITICAL",
        title: "reaches every system API",
        description: "This grants \"Execute plain query\" (raw SQL / MongoDB commands with the credentials of the instance), \"Get secret keys\" (every key of the secrets) and the cache APIs of the whole account.",
        remediation: "Never set allSystemApis on an application group. Allow-list individual system APIs if you truly need them.",
        freezable: false,
    },
    BroadFlag {
        kind: "GROUP_ALL_CUSTOM_APIS",
        flag: "allCustomApis",
        severity: "MEDIUM",
        title: "reaches every custom API",
        description: "Every custom API, including the administrative ones written later, is callable by the API users of this group.",
        remediation: "Grant custom APIs by name.",
        freezable: false,
    },
    BroadFlag {
        kind: "GROUP_ALL_WEB_SOCKET_EVENTS",
        flag: "allWebSocketEvents",
        severity: "LOW",
        title: "can subscribe to every WebSocket event",
        description: "Every WebSocket event, including the ones added later, can be subscribed to by this group.",
        remediation: "Grant WebSocket events by name.",
        freezable: false,
    },
];

/// What the rules of the API gate know of one active group.
struct Granting<'a> {
    group: &'a Group,
    /// What its findings are about.
    target: Document,
    /// Whether an active API user is in the group,
    used: bool,
    /// and which ones are, as a line of evidence.
    users: Bson,
}

impl<'a> Granting<'a> {
    /// A group, with the names of the active API users which are in it.
    fn of(group: &'a Group, users: &[&str]) -> Self {
        Self {
            group,
            target: doc! {
                "groupName": &group.name,
                "groupId": &group.id,
                "pageRoute": PAGE_GROUPS,
                "pageQuery": { "group": &group.id },
                "gitPath": git_path(crate::git::kinds::SyncType::Groups, &group.name, ".yaml"),
            },
            used: !users.is_empty(),
            users: evidence(
                "Active API users in this group",
                if users.is_empty() { "none".to_owned() } else { users.join(", ") },
            ),
        }
    }

    /// A finding about the group : the parts every one of them has.
    fn finding(&self, kind: &'static str, category: &'static str, severity: &'static str) -> Finding<'static> {
        Finding {
            kind,
            category,
            severity,
            title: String::new(),
            description: String::new(),
            target: self.target.clone(),
            evidence: Vec::new(),
            remediation: "",
            actions: Vec::new(),
            key: vec![kind.to_owned(), self.group.name.clone()],
            docs: Some(DOCS_GROUPS),
            attack: None,
            code: None,
            reviews: None,
        }
    }
}

/// A rule of the API gate : what it finds of one active group.
type GroupRule = fn(&Granting<'_>) -> Vec<Finding<'static>>;

/// The rules of a group, in the order of their findings.
const GROUP_RULES: [GroupRule; 4] = [broad_flags, dangerous_system_apis, bulk_write_apis, unused];

/// The flags of the group which grant whatever there is, and whatever is added later ([`BROAD_FLAGS`]).
fn broad_flags(granting: &Granting<'_>) -> Vec<Finding<'static>> {
    let group = granting.group;
    let narrow = |label: &str, description: &str, recommended: bool, flag: &str, mode: &str| {
        doc! {
            "kind": "NARROW_GROUP",
            "label": label,
            "description": description,
            "isRecommended": recommended,
            "params": { "groupId": &group.id, "flag": flag, "mode": mode },
        }
    };
    let mut findings = Vec::new();
    for broad in BROAD_FLAGS.iter().filter(|broad| group.flag(broad.flag)) {
        let mut actions = Vec::new();
        if broad.freezable {
            actions.push(narrow(
                "Freeze to an explicit allow-list",
                "Turns the flag off and writes what the group reaches today as explicit grants, so nothing added later is reachable through this group.",
                true,
                broad.flag,
                "freeze",
            ));
        }
        actions.push(narrow(
            "Turn the flag off",
            "Turns the flag off. Only the explicit grants of the group remain.",
            !broad.freezable,
            broad.flag,
            "off",
        ));
        actions.push(open_page("Open the group", PAGE_GROUPS));
        findings.push(Finding {
            title: format!("Group \"{}\" {}", group.name, broad.title),
            description: broad.description.to_owned(),
            evidence: vec![evidence("Flag", format!("apisRegex.{} = true", broad.flag)), granting.users.clone()],
            remediation: broad.remediation,
            actions,
            ..granting.finding(broad.kind, "API_GATE", broad.severity)
        });
    }
    findings
}

/// The system APIs which run any statement, give the secrets or empty the cache, granted one by one
/// (`GROUP_DANGEROUS_SYSTEM_API`). With all the system APIs granted, that is what is found.
fn dangerous_system_apis(granting: &Granting<'_>) -> Vec<Finding<'static>> {
    let group = granting.group;
    let dangerous: Vec<String> = group
        .granted("systemApiNames")
        .into_iter()
        .filter(|id| DANGEROUS_SYSTEM_API_IDS.contains(&id.as_str()))
        .collect();
    if dangerous.is_empty() || group.flag("allSystemApis") {
        return Vec::new();
    }
    vec![Finding {
        title: format!("Group \"{}\" grants sensitive system APIs", group.name),
        description: "\"Execute plain query\" runs any statement with the credentials of the instance, \"Get secret keys\" returns keys of the secrets, the cache APIs read and change what the code of the account keeps in the cache, \"Call external API\" and \"Is valid connection string\" make the server itself reach an address the caller chooses (a service of its network, the metadata of the cloud). An application group should not carry them.".to_owned(),
        evidence: vec![evidence("System APIs", dangerous.join(", ")), granting.users.clone()],
        remediation: "Revoke these system APIs from the group. Call them from custom APIs (g.sys.system) instead, where the code decides what is allowed.",
        actions: vec![
            doc! {
                "kind": "REVOKE_GRANT",
                "label": "Revoke these system APIs",
                "isRecommended": true,
                "params": { "groupId": &group.id, "grantField": "systemApiNames", "grantValues": dangerous },
            },
            open_page("Open the group", PAGE_GROUPS),
        ],
        ..granting.finding("GROUP_DANGEROUS_SYSTEM_API", "API_GATE", "HIGH")
    }]
}

/// The APIs which change or delete every row a filter matches, granted by name (`GROUP_BULK_WRITE_APIS`).
fn bulk_write_apis(granting: &Granting<'_>) -> Vec<Finding<'static>> {
    let group = granting.group;
    let bulk: Vec<String> = group
        .granted("supportedApiNames")
        .into_iter()
        .filter(|id| BULK_WRITE_API_IDS.contains(&id.rsplit(':').next().unwrap_or_default()))
        .collect();
    if bulk.is_empty() {
        return Vec::new();
    }
    vec![Finding {
        title: format!("Group \"{}\" grants bulk update / delete APIs", group.name),
        description: "update-many and remove-by-query change or delete every row a filter matches in one call. With a row scoping hook they only touch the rows of the caller, without one they touch the whole collection.".to_owned(),
        evidence: vec![evidence("APIs", bulk.join(", ")), granting.users.clone()],
        remediation: "Keep these APIs for internal accounts, or make sure the collections they are granted on are row scoped.",
        actions: vec![
            doc! {
                "kind": "REVOKE_GRANT",
                "label": "Revoke the bulk APIs",
                "params": { "groupId": &group.id, "grantField": "supportedApiNames", "grantValues": bulk },
            },
            open_page("Open the group", PAGE_GROUPS),
        ],
        ..granting.finding("GROUP_BULK_WRITE_APIS", "API_GATE", "MEDIUM")
    }]
}

/// The findings about the rows of a table which are there for one reason only : a flag of the one group which reaches the
/// table, or that no API asks for the token of a person.
fn causes_of_groups(snapshot: &Snapshot, exposures: &[(String, Exposure)], findings: &[Document], shared: &mut Shared) {
    const FLAGS: [&str; 4] =
        ["GROUP_ALL_INSTANCES", "GROUP_ALL_DATABASES", "GROUP_ALL_COLLECTIONS", "GROUP_ALL_INSTANCE_APIS"];
    let of = |finding: &Document, name: &str| {
        finding.get_document("target").ok().map(|target| text_at(target, name)).unwrap_or_default()
    };
    let is_a = |finding: &Document, kind: &str| finding.get_str("type").ok() == Some(kind);
    // The findings of the row gate, by the table they are about.
    let mut of_table: HashMap<String, Vec<usize>> = HashMap::new();
    for (at, finding) in findings.iter().enumerate() {
        if finding.get_str("category").ok() == Some("ROW_GATE") && !of(finding, "collectionName").is_empty() {
            let id = collection_id(
                &of(finding, "instanceName"),
                &of(finding, "databaseName"),
                &of(finding, "collectionName"),
            );
            of_table.entry(id).or_default().push(at);
        }
    }
    let mut told: HashSet<String> = HashSet::new();
    for (at, finding) in findings.iter().enumerate() {
        let is_flag = FLAGS.iter().any(|kind| is_a(finding, kind));
        let name = of(finding, "groupName");
        // The widest flag of a group is told first : the tables are its.
        if !is_flag || !told.insert(name.clone()) {
            continue;
        }
        let Some(group) = snapshot.groups.iter().find(|group| group.name == name) else { continue };
        let mut narrowed = group.clone();
        for flag in ["allInstances", "allDatabases", "allCollections", "allInstanceApis"] {
            narrowed.flags.insert(flag, false);
        }
        let still: HashSet<String> = exposures_through(snapshot, &[&narrowed]).into_iter().map(|(id, _)| id).collect();
        for (id, exposure) in exposures {
            if exposure.groups() == [name.as_str()] && !still.contains(id) {
                for finding in of_table.get(id).into_iter().flatten() {
                    shared.add(*finding, at);
                }
            }
        }
    }
    let Some(anywhere) = findings.iter().position(|finding| is_a(finding, "NO_PERSON_TOKEN_ANYWHERE")) else { return };
    for (at, finding) in findings.iter().enumerate() {
        if is_a(finding, "ROW_SCOPE_NO_PERSON_TOKEN") {
            shared.add(at, anywhere);
        }
    }
}

/// A group nobody has, no API user and no person (`GROUP_UNUSED`) : one finding which says what the group would open, in
/// the place of the findings of each table. Whoever gets the group one day gets all of it.
fn unused_group(snapshot: &Snapshot, granting: &Granting<'_>) -> Finding<'static> {
    const NAMED: usize = 50;
    let group = granting.group;
    let tables: Vec<String> = exposures_through(snapshot, &[group]).into_iter().map(|(id, _)| id).collect();
    let system_apis = group.granted("systemApiNames").len();
    let mut opens: Vec<String> = Vec::new();
    if !tables.is_empty() {
        opens.push(format!("{} {}", tables.len(), if tables.len() == 1 { "table" } else { "tables" }));
    }
    if group.flag("allSystemApis") {
        opens.push("every system API".to_owned());
    } else if system_apis > 0 {
        opens.push(format!("{system_apis} system {}", if system_apis == 1 { "API" } else { "APIs" }));
    }
    if group.flag("allCustomApis") {
        opens.push("every custom API".to_owned());
    }
    let opened = opens.join(", ");
    let mut proof = vec![granting.users.clone(), evidence("Persons with this group", "none")];
    if !tables.is_empty() {
        let mut listed = tables.iter().take(NAMED).map(String::as_str).collect::<Vec<_>>().join(", ");
        if tables.len() > NAMED {
            listed.push_str(&format!(" and {} more", tables.len() - NAMED));
        }
        proof.push(evidence("Tables it would open", listed));
    }
    let asleep: Vec<&str> = snapshot
        .api_users
        .iter()
        .filter(|user| !user.active && user.group_names.contains(&group.name))
        .map(ApiUser::shown_name)
        .collect();
    if !asleep.is_empty() {
        proof.push(evidence("API users in it which are switched off", asleep.join(", ")));
    }
    let title = if opened.is_empty() {
        format!("Nobody uses the group \"{}\"", group.name)
    } else {
        format!("Nobody uses the group \"{}\", which would open {opened}", group.name)
    };
    Finding {
        title,
        description: format!(
            "No active API user is in this group, and no person has it. {}What it opens is no finding of its own as long as nobody has it : the report looks at each table again on the day somebody does.",
            if opened.is_empty() {
                ""
            } else {
                "The next API user or person who gets it gets all of it, whatever the reason they were given it for. "
            }
        ),
        evidence: proof,
        remediation: "Delete the group. When it is kept for later, take out of it what the ones who get it will not need.",
        actions: vec![
            doc! {
                "kind": "DELETE_GROUP",
                "label": "Delete the group",
                "description": "Deletes the group. It is refused when an API user or a person got it since the scan.",
                "isRecommended": true,
                "params": { "groupId": &group.id, "groupName": &group.name },
            },
            open_page("Open the group", PAGE_GROUPS),
        ],
        ..granting.finding("GROUP_UNUSED", "HYGIENE", if opens.is_empty() { "INFO" } else { "LOW" })
    }
}

/// No active API user is in the group (`GROUP_UNUSED`), and whether a person has it is not known.
fn unused(granting: &Granting<'_>) -> Vec<Finding<'static>> {
    if granting.used {
        return Vec::new();
    }
    vec![Finding {
        title: format!("Group \"{}\" has no active API user", granting.group.name),
        description: "No API user belongs to this group. It still applies to a person whose groups column names it. A group nobody reviews tends to keep grants nobody remembers.".to_owned(),
        evidence: vec![granting.users.clone()],
        remediation: "Delete the group if it is not referenced by the groups column of your users table, or review its grants.",
        actions: vec![open_page("Open the group", PAGE_GROUPS)],
        ..granting.finding("GROUP_UNUSED", "HYGIENE", "INFO")
    }]
}

/// The line of evidence about a group which is switched off : it grants all the same.
fn state_of(group: &Group) -> Option<Bson> {
    const OFF: &str = "switched off (active is false, the Groups page hides it), yet its grants apply to every API user and person whose groups name it";
    (!group.active).then(|| evidence("State", OFF))
}

/// The rules of the API gate : what each group grants ([`GROUP_RULES`]). A group whose `active` is false grants as
/// much as any other (a request reads the groups by their names alone), and its findings say so : the Groups page
/// hides it.
fn group_rules(snapshot: &Snapshot) -> Vec<Document> {
    let mut active_users: HashMap<&str, Vec<&str>> = HashMap::new();
    for user in snapshot.api_users.iter().filter(|user| user.active) {
        for group in &user.group_names {
            active_users.entry(group.as_str()).or_default().push(user.shown_name());
        }
    }
    let mut findings = Vec::new();
    for group in &snapshot.groups {
        let users = active_users.get(group.name.as_str()).map_or(&[][..], Vec::as_slice);
        let granting = Granting::of(group, users);
        let found = if snapshot.is_unused(group) {
            vec![unused_group(snapshot, &granting)]
        } else {
            GROUP_RULES.iter().flat_map(|rule| rule(&granting)).collect()
        };
        for mut finding in found {
            finding.evidence.extend(state_of(group));
            findings.push(finding.into_document());
        }
    }
    findings
}

fn api_user_rules(snapshot: &Snapshot) -> Vec<Document> {
    let mut findings = Vec::new();
    for user in snapshot.api_users.iter().filter(|user| user.active) {
        let name = user.shown_name();
        let target = doc! { "apiUserName": name, "apiUserId": &user.id, "pageRoute": PAGE_API_USERS, "pageQuery": { "api_user": &user.id } };
        if user.group_names.is_empty() {
            findings.push(
                Finding {
                    kind: "API_USER_NO_GROUPS",
                    category: "HYGIENE",
                    severity: "INFO",
                    title: format!("API user \"{name}\" belongs to no group"),
                    description:
                        "Its token cannot call any API until a group is assigned. Harmless, but worth cleaning up."
                            .to_owned(),
                    target,
                    evidence: Vec::new(),
                    remediation: "Assign a group or delete the API user.",
                    actions: vec![open_page("Open the API user", PAGE_API_USERS)],
                    key: vec!["API_USER_NO_GROUPS".to_owned(), named_by(&user.guid, &user.id)],
                    docs: None,
                    attack: None,
                    code: None,
                    reviews: None,
                }
                .into_document(),
            );
        }
    }
    findings
}

// ---------------------------------------------------------------------------------------------------- row gate

/// How a collection is reached by the person token (`IPersonTokenInfo`).
#[derive(Debug, Clone)]
pub struct PersonToken<'a> {
    /// Whether a person token is mandatory.
    pub required: bool,
    /// The providers whose token is asked for.
    pub providers: Vec<&'a Provider>,
    /// The properties of `g.req.auth` those tokens fill.
    pub identities: Vec<&'static str>,
    /// Where the requirement (or its absence) comes from.
    pub source: &'static str,
    /// API ids which ask for the API user token only.
    pub app_token_only_apis: Vec<String>,
}

enum Resolved<'a> {
    Inherit,
    Unknown,
    Providers(Vec<&'a Provider>),
}

fn resolve<'a>(value: &Providers, active: &[&'a Provider]) -> Resolved<'a> {
    match value {
        Providers::Unset | Providers::Null => Resolved::Inherit,
        Providers::Path(_) => Resolved::Unknown,
        Providers::Names(names) => {
            // `byName` keeps the last provider of a name.
            Resolved::Providers(
                names
                    .iter()
                    .filter_map(|name| active.iter().rev().find(|provider| provider.name == *name).copied())
                    .collect(),
            )
        }
    }
}

/// The person token requirement of a collection (`getPersonTokenInfo`) : collection settings override database
/// settings, which override the default secret. An empty provider list means "only the API user".
#[must_use]
pub fn person_token<'a>(snapshot: &Snapshot, collection: &Collection, active: &[&'a Provider]) -> PersonToken<'a> {
    let settings_of = |collection_name: &str, api_id: &str| {
        snapshot.api_settings.iter().find(|setting| {
            setting.instance_name == collection.instance_name
                && setting.database_name == collection.database_name
                && same_collection(&setting.collection_name, collection_name)
                && setting.api_id == api_id
        })
    };
    let unset = Providers::Unset;
    let collection_settings =
        settings_of(&collection.collection_name, COLLECTION_SETTINGS).map_or(&unset, |setting| &setting.auth_providers);
    let database_settings =
        settings_of(DATABASE_SETTINGS, DATABASE_SETTINGS).map_or(&unset, |setting| &setting.auth_providers);
    let levels = [
        ("collection settings", collection_settings),
        ("database settings", database_settings),
        ("default secret", &snapshot.default_secret_auth_providers),
    ];
    let mut providers = Vec::new();
    let mut source = "nothing";
    let mut unknown = false;
    for (level, value) in levels {
        match resolve(value, active) {
            Resolved::Inherit => continue,
            Resolved::Unknown => unknown = true,
            Resolved::Providers(found) => providers = found,
        }
        source = level;
        break;
    }

    let mut app_token_only_apis = Vec::new();
    for setting in &snapshot.api_settings {
        if setting.instance_name != collection.instance_name
            || setting.database_name != collection.database_name
            || !same_collection(&setting.collection_name, &collection.collection_name)
        {
            continue;
        }
        if setting.api_id == COLLECTION_SETTINGS || setting.api_id == DATABASE_SETTINGS {
            continue;
        }
        if let Resolved::Providers(found) = resolve(&setting.auth_providers, active)
            && found.is_empty()
        {
            app_token_only_apis.push(setting.api_id.clone());
        }
    }

    let mut identities: Vec<&'static str> = Vec::new();
    for provider in &providers {
        if let Some(identity) = identity_of(&provider.generator_type)
            && !identities.contains(&identity)
        {
            identities.push(identity);
        }
    }
    if unknown && identities.is_empty() {
        identities = PROVIDER_IDENTITY.iter().map(|(_, identity)| *identity).collect();
    }
    PersonToken { required: unknown || !providers.is_empty(), providers, identities, source, app_token_only_apis }
}

/// The fields the token of a DB provider carries, which is what `g.req.auth.authAMDB` holds on a request
/// (`tokenFieldsOfProvider`) : `_id` on MongoDB, the username column, the `select` of the provider, the
/// password-changed-at and groups columns. Never the password column.
#[must_use]
pub fn token_fields_of_provider(provider: &Provider, instance_type: &str) -> Vec<String> {
    let mut fields: Vec<String> = Vec::new();
    let mut push = |field: &str| {
        if !field.is_empty()
            && Some(field) != provider.password_column.as_deref()
            && !fields.iter().any(|known| known == field)
        {
            fields.push(field.to_owned());
        }
    };
    if instance_type == "MONGO_DB" {
        push("_id");
    }
    push(provider.username_column.as_deref().unwrap_or_default());
    match &provider.select {
        Some(Bson::String(list)) => {
            for field in list.split(',') {
                push(field.trim());
            }
        }
        Some(Bson::Document(select)) => {
            for (field, value) in select {
                if is_truthy(value) {
                    push(field);
                }
            }
        }
        Some(Bson::Array(items)) => {
            for (at, value) in items.iter().enumerate() {
                if is_truthy(value) {
                    push(&at.to_string());
                }
            }
        }
        _ => {}
    }
    push(provider.password_changed_at_column.as_deref().unwrap_or_default());
    push(provider.groups_column.as_deref().unwrap_or_default());
    fields
}

/// A field of a token a hook can scope rows by (`ISecurityIdentityChoice`).
#[derive(Debug, Clone)]
struct IdentityChoice {
    identity: &'static str,
    provider_name: String,
    identity_field: String,
}

impl IdentityChoice {
    fn to_document(&self) -> Document {
        doc! {
            "identity": self.identity,
            "providerName": &self.provider_name,
            "identityField": &self.identity_field,
            "label": format!("{} -> g.req.auth.{}.{}", self.provider_name, self.identity, self.identity_field),
        }
    }
}

fn identity_choices(collection: &Collection, token: &PersonToken<'_>) -> Vec<IdentityChoice> {
    let mut choices = Vec::new();
    for provider in &token.providers {
        let Some(identity) = identity_of(&provider.generator_type) else { continue };
        if provider.is_db_token_generator() {
            for field in token_fields_of_provider(provider, &collection.instance_type) {
                choices.push(IdentityChoice { identity, provider_name: provider.name.clone(), identity_field: field });
            }
        } else {
            let field = provider
                .source_field_of_unique_id
                .clone()
                .unwrap_or_else(|| (if provider.generator_type == "AZURE" { "oid" } else { "sub" }).to_owned());
            choices.push(IdentityChoice { identity, provider_name: provider.name.clone(), identity_field: field });
        }
    }
    choices
}

fn default_identity_field(collection: &Collection, owner: Option<&Choice>, choices: &[IdentityChoice]) -> String {
    if let Some(owner) = owner
        && let Some(same) = choices.iter().find(|choice| choice.identity_field == owner.name)
    {
        return same.identity_field.clone();
    }
    if let Some(id) = choices.iter().find(|choice| choice.identity_field == "_id" || choice.identity_field == "id") {
        return id.identity_field.clone();
    }
    choices
        .first()
        .map(|choice| choice.identity_field.clone())
        .filter(|field| !field.is_empty())
        .unwrap_or_else(|| (if collection.instance_type == "MONGO_DB" { "_id" } else { "id" }).to_owned())
}

/// The language a new hook of a collection is written in : the one of the hooks which run for its APIs (all of them
/// are one language on one runtime, a hook of another would be refused at its save), else the language most of the
/// code of the account is written in, else TypeScript.
#[derive(Debug, Clone)]
pub struct HookLanguage {
    /// The family of the language.
    pub family: Family,
    /// The runtime of the hooks there, when they name one.
    pub runtime: Option<String>,
    /// Whether hooks already run for the collection : no other language can be chosen.
    pub locked: bool,
}

impl HookLanguage {
    /// The language as code is saved with it (`codeLanguage`).
    #[must_use]
    pub fn code_language(&self) -> &'static str {
        self.family.language().0
    }

    /// The language of the editor which shows the code.
    #[must_use]
    pub fn editor(&self) -> &'static str {
        self.family.language().1
    }
}

/// [`HookLanguage`] of a collection whose APIs run `applicable`.
fn hook_language(snapshot: &Snapshot, applicable: &[&Hook]) -> HookLanguage {
    if let Some(hook) = applicable.iter().find(|hook| hook.family().is_some()) {
        return HookLanguage {
            family: hook.family().unwrap_or(Family::JavaScript),
            runtime: hook.runtime.clone(),
            locked: true,
        };
    }
    // The language most of the code of the account is written in : its habits, the first of the list on a tie.
    let mut counts: Vec<(Family, usize)> = Family::ALL.iter().map(|family| (*family, 0)).collect();
    let languages = snapshot
        .hooks
        .iter()
        .map(|hook| hook.language.as_deref())
        .chain(snapshot.custom_apis.iter().map(|api| Some(api.language.as_str())));
    for language in languages {
        if let Some(family) = Family::of_language(language)
            && let Some(entry) = counts.iter_mut().find(|(known, _)| *known == family)
        {
            entry.1 += 1;
        }
    }
    let family = counts
        .iter()
        .filter(|(_, count)| *count > 0)
        .max_by_key(|(family, count)| (*count, std::cmp::Reverse(*family)))
        .map_or(Family::JavaScript, |(family, _)| *family);
    HookLanguage { family, runtime: None, locked: false }
}

fn suggested_hook(
    collection: &Collection,
    owner_column: &str,
    identity_field: &str,
    token: &PersonToken<'_>,
    now: i64,
    language: &HookLanguage,
) -> String {
    fix_templates::row_scope_hook_code(&fix_templates::RowScopeHook {
        language: Some(language.family),
        level: "COLLECTION".to_owned(),
        owner_column: owner_column.to_owned(),
        identity: token.identities.first().copied().unwrap_or("authAMDB").to_owned(),
        identity_field: identity_field.to_owned(),
        deny_unscopable_apis: true,
        stamp_owner_on_writes: true,
        guard_internal_calls: true,
        scope_label: Some(format!(
            "{} / {} / {}",
            collection.instance_name, collection.database_name, collection.collection_name
        )),
        generated_at: Some(now),
        ..fix_templates::RowScopeHook::default()
    })
}

/// The hook of the report for a collection whose rows hang on rows persons own (`through`), by the column `link` of
/// the collection : `None` when a table of the way is not known whole.
fn suggested_through_hook(
    collection: &Collection,
    through: &Through,
    (link, author): (&str, Option<&str>),
    identity_field: &str,
    token: &PersonToken<'_>,
    now: i64,
    language: &HookLanguage,
) -> Option<String> {
    Some(fix_templates::row_scope_hook_code(&fix_templates::RowScopeHook {
        language: Some(language.family),
        level: "COLLECTION".to_owned(),
        owner_column: link.to_owned(),
        identity: token.identities.first().copied().unwrap_or("authAMDB").to_owned(),
        identity_field: identity_field.to_owned(),
        deny_unscopable_apis: true,
        stamp_owner_on_writes: true,
        guard_internal_calls: true,
        scope_label: Some(format!(
            "{} / {} / {}",
            collection.instance_name, collection.database_name, collection.collection_name
        )),
        generated_at: Some(now),
        through: through.steps()?,
        author_column: author.map(str::to_owned),
        ..fix_templates::RowScopeHook::default()
    }))
}

/// When the owner column is a column of the users table which the token does not carry, the provider has to
/// select that column first (`addTokenFieldAction`).
fn add_token_field_action(
    collection: &Collection,
    token: &PersonToken<'_>,
    owner: Option<&Choice>,
    users_columns: &HashMap<String, Vec<String>>,
) -> Option<Document> {
    let owner = owner?;
    for provider in token.providers.iter().filter(|provider| provider.is_db_token_generator()) {
        let token_fields = token_fields_of_provider(provider, &collection.instance_type);
        if token_fields.contains(&owner.name) {
            return None;
        }
        let users_table_columns =
            provider.collection.as_ref().and_then(|table| users_columns.get(table)).cloned().unwrap_or_default();
        if !users_table_columns.is_empty() && !users_table_columns.contains(&owner.name) {
            continue; // the users table has no such column
        }
        return Some(doc! {
            "kind": "ADD_TOKEN_FIELD",
            "label": format!("Add \"{}\" to the token of {}", owner.name, provider.name),
            "description": format!(
                "The token of \"{}\" carries {} but not \"{}\", so a hook can not compare it with the rows. This puts the column into the \"select\" of the provider ; do it first, then add the hook.",
                provider.name, token_fields.join(", "), owner.name
            ),
            "isRecommended": true,
            "params": { "providerId": &provider.id, "providerName": &provider.name, "tokenField": &owner.name },
        });
    }
    None
}

/// The groups a hook can be limited to, the ones which reach the collection first (`groupChoices`).
#[must_use]
pub fn group_choices(snapshot: &Snapshot, exposure: Option<&Exposure>) -> Vec<Document> {
    let reaching = exposure.map(Exposure::groups).unwrap_or_default();
    let mut choices: Vec<(bool, &Group)> =
        snapshot.groups.iter().map(|group| (reaching.contains(&group.name), group)).collect();
    choices.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| locale_compare(&a.1.name, &b.1.name)));
    choices
        .into_iter()
        .map(|(reaches, group)| doc! { "name": &group.name, "apiUserNames": group.api_user_names.clone(), "reachesCollection": reaches })
        .collect()
}

/// The parts of the action which installs the row scoping hook (`rowScopeAction`).
struct RowScope<'a> {
    identity_field: Option<String>,
    owner: Option<&'a Choice>,
    owner_choices: &'a [Choice],
    recommended: bool,
    identity_choices: Option<&'a [IdentityChoice]>,
    label: Option<&'a str>,
    token_field_missing: bool,
    /// The language of the hook.
    language: &'a HookLanguage,
    /// For a collection whose rows hang on rows persons own : the way to them, when the hook can be written for it
    /// ([`Through::steps`]).
    through: Option<&'a Through>,
    /// With `through` : the column of the collection which says who wrote a row, stamped on every write.
    author: Option<&'a str>,
    /// Whose a row is, said in a sentence, where there is more than one answer.
    whose: Option<String>,
}

/// The languages a hook can be written in, as the page offers them.
fn language_choices() -> Vec<Document> {
    Family::ALL
        .iter()
        .map(|family| doc! { "value": family.language().0, "label": family.label(), "editor": family.language().1 })
        .collect()
}

fn row_scope_action(
    snapshot: &Snapshot,
    collection: &Collection,
    exposure: Option<&Exposure>,
    token: &PersonToken<'_>,
    options: &RowScope<'_>,
) -> Document {
    let identity = token.identities.first().copied().unwrap_or("authAMDB");
    let through = options.through.and_then(|through| Some((through, through.steps()?)));
    // The column the person is looked for by : the one of the way, when the hook goes a way.
    let owner = through.as_ref().map(|(through, _)| &through.owner).or(options.owner);
    let whose = options.whose.as_ref().map(|whose| format!("{whose} ")).unwrap_or_default();
    let missing = if options.token_field_missing {
        format!(
            "The token does not carry \"{}\" yet : add it to the provider first, or pick a field of the token which holds the same value as the owner column. ",
            owner.map_or("undefined", |owner| owner.name.as_str())
        )
    } else {
        String::new()
    };
    let mut params = Document::new();
    params.insert("level", "COLLECTION");
    match &through {
        Some((through, steps)) => {
            params.insert("ownerColumn", through.link.clone().map_or(Bson::Undefined, Bson::String));
            params.insert("through", steps.iter().map(|step| Bson::Document(step.to_document())).collect::<Vec<_>>());
            if let Some(author) = options.author {
                params.insert("authorColumn", author);
            }
        }
        None => {
            params
                .insert("ownerColumn", options.owner.map_or(Bson::Undefined, |owner| Bson::String(owner.name.clone())));
        }
    }
    params.insert("identity", identity);
    params.insert("identityField", options.identity_field.clone().map_or(Bson::Undefined, Bson::String));
    params.insert("hookName", fix_templates::default_row_scope_hook_name(&collection.collection_name));
    params.insert("denyUnscopableApis", true);
    params.insert("stampOwnerOnWrites", true);
    params.insert("guardInternalCalls", true);
    params.insert("codeLanguage", options.language.code_language());
    if let Some(runtime) = &options.language.runtime {
        params.insert("codeRuntime", runtime);
    }
    params.insert("languageLocked", options.language.locked);
    let identities: Vec<Document> = match options.identity_choices {
        Some(choices) => choices.iter().map(IdentityChoice::to_document).collect(),
        None => identity_choices(collection, token).iter().map(IdentityChoice::to_document).collect(),
    };
    let (label, description, owner_choices) = match &through {
        Some((through, steps)) => (
            options
                .label
                .map_or_else(|| format!("Add a pre-hook which scopes through \"{}\"", through.owned()), str::to_owned),
            format!(
                "{whose}{missing}Installs a collection level pre-hook which reads the keys of the rows of the person in {} (g.sys.db, without the hooks of {}), keeps every request to the rows which hang on them ($and), checks the row each write names{} and refuses aggregate / distinct. You can edit the code before it is saved.",
                steps.iter().map(|step| format!("\"{}\"", step.collection)).collect::<Vec<_>>().join(" then "),
                if steps.len() == 1 { "that table" } else { "those tables" },
                options
                    .author
                    .map(|author| format!(
                        ", writes the person into \"{author}\" (nobody writes in the name of somebody else)"
                    ))
                    .unwrap_or_default()
            ),
            through.link_choices().iter().map(Choice::to_document).collect::<Vec<_>>(),
        ),
        None => (
            options.label.unwrap_or("Add a row scoping pre-hook").to_owned(),
            format!(
                "{whose}{missing}Installs a collection level pre-hook which merges the owner into every filter ($and), stamps it on every write and refuses aggregate / distinct. You can edit the code before it is saved."
            ),
            options.owner_choices.iter().map(Choice::to_document).collect::<Vec<_>>(),
        ),
    };
    doc! {
        "kind": "ADD_ROW_SCOPE_HOOK",
        "label": label,
        "description": description,
        "isRecommended": options.recommended && !options.token_field_missing,
        "params": params,
        "choices": {
            "ownerColumns": owner_choices,
            "identities": identities,
            "groups": group_choices(snapshot, exposure),
            "columns": collection.columns.clone(),
            "languages": language_choices(),
        },
    }
}

/// Whether a pre-hook runs for the APIs of a collection (`hookApplies`).
#[must_use]
pub fn hook_applies(hook: &Hook, collection: &Collection, snapshot: &Snapshot) -> bool {
    if hook.instance_name != collection.instance_name {
        return false;
    }
    if hook.level == "INSTANCE" {
        return hook_names_collection(hook, collection, snapshot);
    }
    if hook.database_name.as_deref() != Some(collection.database_name.as_str()) {
        return false;
    }
    if hook.level == "DATABASE" {
        return hook_names_collection(hook, collection, snapshot);
    }
    same_optional_collection(hook.collection_name.as_deref(), &collection.collection_name)
}

/// A hook above collection level which picks collections by name only applies to the ones it names
/// (`hookNamesCollection`).
fn hook_names_collection(hook: &Hook, collection: &Collection, snapshot: &Snapshot) -> bool {
    let literals: Vec<String> = hook.analysis.string_literals.iter().map(|literal| literal.to_lowercase()).collect();
    let mine = base_name(&collection.collection_name);
    if literals.contains(&mine) || literals.contains(&collection.collection_name.to_lowercase()) {
        return true;
    }
    if !hook.analysis.uses_params_collection {
        return true;
    }
    let names_sibling = snapshot.collections.iter().any(|other| {
        other.instance_name == collection.instance_name
            && (hook.level == "INSTANCE" || other.database_name == collection.database_name)
            && !same_collection(&other.collection_name, &collection.collection_name)
            && literals.contains(&base_name(&other.collection_name))
    });
    !names_sibling
}

fn review(hook: &Hook, snapshot: &Snapshot) -> Document {
    let analysis = &hook.analysis;
    let names: Vec<String> = snapshot
        .collections
        .iter()
        .filter(|collection| collection.instance_name == hook.instance_name)
        .map(|collection| base_name(&collection.collection_name))
        .collect();
    let mut out = doc! {
        "level": &hook.level,
        "docId": &hook.doc_id,
        "hookId": &hook.hook_id,
        "name": &hook.name,
        "isActive": hook.is_active,
    };
    out.insert(
        "groupNames",
        hook.group_names
            .clone()
            .map_or(Bson::Undefined, |groups| Bson::Array(groups.into_iter().map(Bson::String).collect())),
    );
    if hook.family().is_some_and(|family| family != Family::JavaScript) {
        out.insert("codeLanguage", hook.language.clone().unwrap_or_default());
    }
    out.insert("identities", analysis.identities.clone());
    out.insert("scopesQueryFind", analysis.scopes_query_find);
    out.insert("scopesBodyFind", analysis.scopes_body_find);
    out.insert("scopesCountBody", analysis.scopes_count_body);
    out.insert("stampsBody", analysis.stamps_body);
    out.insert("deniesUnscopable", analysis.denies_unscopable);
    out.insert("guardsInternalCalls", analysis.guards_internal_calls);
    out.insert("mergeStyle", analysis.merge_style);
    out.insert(
        "collectionsMentioned",
        analysis
            .string_literals
            .iter()
            .filter(|literal| names.contains(&literal.to_lowercase()))
            .cloned()
            .collect::<Vec<_>>(),
    );
    out.insert("apiIdsMentioned", analysis.api_ids_mentioned.clone());
    if !analysis.picked_apis.is_empty() {
        out.insert("pickedApis", analysis.picked_apis.clone());
    }
    out.insert("verdict", analysis.verdict());
    out.insert("parseError", analysis.parse_error.clone().map_or(Bson::Undefined, Bson::String));
    out
}

/// Where the APIs of a collection answer, for the request of an example : `/api/schema/...` for the APIs which follow
/// a schema, `/api/gen/...` for the ones of MongoDB without one. `api` is the API the example calls ; without one, the
/// APIs the groups reach say which of the two there is.
fn api_url(exposure: &Exposure, api: Option<&str>) -> String {
    let reached = |prefix: &str| exposure.apis.iter().any(|(api, _)| api.starts_with(prefix));
    let schema_less = match api {
        Some(api) => api.starts_with("GEN_"),
        None => !reached("SCHEMA_") && reached("GEN_"),
    };
    let collection = &exposure.collection;
    format!(
        "$BASE/api/{}/$ADMIN/{}/{}/{}",
        if schema_less { "gen" } else { "schema" },
        collection.instance_name,
        collection.database_name,
        collection.collection_name
    )
}

fn attack_example(exposure: &Exposure, owner: Option<&Choice>, api_id: Option<&str>) -> String {
    let collection = &exposure.collection;
    let base = api_url(exposure, api_id);
    let headers = "-H \"x-am-authorization: $APP_TOKEN\" -H \"x-am-user-authorization: $PERSON_TOKEN\"";
    if api_id.is_some_and(|api| api.contains("QUERY")) {
        return format!(
            "# every row, through the query API, with the token of any person :\ncurl -X POST \"{base}/query\" {headers} -H \"content-type: application/json\" -d '{{\"find\":{{}}, \"limit\": 1000}}'"
        );
    }
    let mut lines = vec![
        format!("# every row of \"{}\", with the token of any person allowed on it :", collection.collection_name),
        format!("curl \"{base}?limit=1000\" {headers}"),
    ];
    if let Some(owner) = owner {
        lines.push(format!("# or one row of someone else, by walking the ids :\ncurl \"{base}/get-by-id/<id of another {}>\" {headers}", owner.name));
    }
    lines.join("\n")
}

/// The path of a file of an item in the repository of the account : `src/<the folder of its part>/<its folder>/<its
/// folder><end>`, the folder as [`crate::git::kinds::folder_name`] names it.
fn git_path(kind: crate::git::kinds::SyncType, name: &str, end: &str) -> String {
    // `getFolderAndYamlNameOfDBRow` : the name without `@` and `/`.
    let folder = crate::git::kinds::folder_name(&name.replace(['@', '/'], ""));
    format!("src/{}/{folder}/{folder}{end}", kind.folder())
}

/// The file of the settings of a custom API in the repository (written in TypeScript unless the API says otherwise).
fn custom_api_settings_path(name: &str) -> String {
    git_path(crate::git::kinds::SyncType::CustomApis, name, ".config.ts")
}

/// The file of the code of a hook in the repository : `src/<the folder of its part>/<its folder>/<its folder><end>`,
/// a folder per hook ([`crate::git::hooks`]), named as the writer names it (the snapshot has the folders by the ids of
/// the hooks; a snapshot made before has the name of the hook as a folder takes it).
fn hook_git_path(hook: &Hook, snapshot: &Snapshot) -> String {
    let (kind, folder) = hook_git_folder(hook, snapshot);
    crate::git::code_files::hook_code_file(kind, &folder, hook.language.as_deref())
}

/// The part of the repository a hook is in, and its folder there ([`hook_git_path`]).
fn hook_git_folder(hook: &Hook, snapshot: &Snapshot) -> (crate::git::kinds::SyncType, String) {
    use crate::git::kinds;
    let named = || Some(kinds::folder_name(&hook.name)).filter(|name| !name.is_empty());
    let folder = snapshot
        .hook_git_folders
        .get(&hook.hook_id)
        .filter(|folder| !folder.is_empty())
        .cloned()
        .or_else(named)
        .unwrap_or_else(|| "hook".to_owned());
    (hook_kind(&hook.level), folder)
}

/// The part of the repository the hooks of a level are in.
fn hook_kind(level: &str) -> crate::git::kinds::SyncType {
    use crate::git::kinds::SyncType;
    match level {
        "INSTANCE" => SyncType::InstanceHooks,
        "DATABASE" => SyncType::DatabaseHooks,
        "COLLECTION" => SyncType::CollectionHooks,
        _ => SyncType::InstanceApiHooks,
    }
}

fn db_api_page_query(collection: &Collection) -> Document {
    let mut query = Document::new();
    if let Some(id) = &collection.instance_id {
        query.insert("instance", id);
    }
    query.insert("database", format!("{}:{}", collection.instance_name, collection.database_name));
    query.insert(
        "collection",
        collection_id(&collection.instance_name, &collection.database_name, &collection.collection_name),
    );
    query
}

/// The providers a collection can require, the likeliest first (`providersForOwner`) : a DB token generator whose
/// users table the owner column points at on the database of the collection, then the other DB token generators of
/// that database, then the other DB token generators, then the rest ; the order of the account between equals.
#[must_use]
pub fn providers_for_owner<'a>(
    collection: &Collection,
    owner_column: &str,
    providers: &[&'a Provider],
) -> Vec<&'a Provider> {
    let rank = |provider: &Provider| -> u8 {
        let Some(table) = provider.users_table().filter(|_| provider.is_db_token_generator()) else { return 3 };
        let same_database = provider.instance.as_deref() == Some(collection.instance_name.as_str())
            && provider.database.as_deref() == Some(collection.database_name.as_str());
        let points_at = collection
            .relations
            .iter()
            .any(|(column, target)| column == owner_column && same_collection(target, table))
            || owner_column::suggest(&owner_column::Context {
                columns: vec![owner_column.to_owned()],
                users_collections: vec![table.to_owned()],
                ..owner_column::Context::default()
            })
            .iter()
            .any(|choice| choice.score >= 90);
        match (same_database, points_at) {
            (true, true) => 0,
            (true, false) => 1,
            _ => 2,
        }
    };
    let mut ranked: Vec<(u8, &'a Provider)> = providers.iter().map(|provider| (rank(provider), *provider)).collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().map(|(_, provider)| provider).collect()
}

/// The users tables of the DB token generators and their columns.
fn users_columns_of(snapshot: &Snapshot, users_collections: &[String]) -> HashMap<String, Vec<String>> {
    let mut columns = HashMap::new();
    for collection in &snapshot.collections {
        if users_collections.iter().any(|table| same_collection(table, &collection.collection_name)) {
            columns.insert(collection.collection_name.clone(), collection.columns.clone());
        }
    }
    columns
}

/// What the rules of the row gate know of the account, whichever collection they look at.
struct RowGate<'a> {
    snapshot: &'a Snapshot,
    /// The groups by their names : the first group of a name, as a search from the start finds it.
    group_named: crate::FastMap<&'a str, &'a Group>,
    /// The auth providers which are in use.
    active: Vec<&'a Provider>,
    /// The users tables of the DB token generators,
    users_collections: Vec<String>,
    /// their columns,
    users_columns: HashMap<String, Vec<String>>,
    /// and the ones of them which name one person : unique, or the one persons sign in with.
    users_keys: HashMap<String, Vec<String>>,
}

impl<'a> RowGate<'a> {
    fn of(snapshot: &'a Snapshot) -> Self {
        let mut group_named: crate::FastMap<&str, &Group> = crate::FastMap::default();
        for group in &snapshot.groups {
            group_named.entry(group.name.as_str()).or_insert(group);
        }
        let active = snapshot.active_providers();
        let users_collections: Vec<String> = active
            .iter()
            .filter(|provider| provider.is_db_token_generator())
            .filter_map(|provider| provider.users_table().map(str::to_owned))
            .collect();
        let users_columns = users_columns_of(snapshot, &users_collections);
        let mut users_keys: HashMap<String, Vec<String>> = HashMap::new();
        for collection in &snapshot.collections {
            if users_columns.contains_key(&collection.collection_name) {
                users_keys.entry(collection.collection_name.clone()).or_default().extend(collection.unique.clone());
            }
        }
        for provider in active.iter().filter(|provider| provider.is_db_token_generator()) {
            if let (Some(table), Some(column)) = (provider.users_table(), &provider.username_column) {
                users_keys.entry(table.to_owned()).or_default().push(column.clone());
            }
        }
        Self { snapshot, group_named, active, users_collections, users_columns, users_keys }
    }

    /// The users tables the persons of a token come from : the ones of the auth providers which are asked for, else of
    /// every provider of the account.
    fn users_tables_of(&self, token: &PersonToken<'_>) -> Vec<String> {
        let asked = token.providers.iter().filter(|provider| provider.is_db_token_generator());
        let asked: Vec<String> = asked.filter_map(|provider| provider.users_table().map(str::to_owned)).collect();
        if asked.is_empty() { self.users_collections.clone() } else { asked }
    }

    /// The columns of a collection which may say who owns its rows, the likeliest first, for the persons of these users
    /// tables ([`Self::users_tables_of`]) : where customers sign in, a column which refers to the drivers, who sign in
    /// elsewhere, says nothing of whose a row is.
    fn owners(&self, collection: &Collection, users_tables: &[String]) -> Vec<Choice> {
        owner_column::suggest(&owner_column::Context {
            columns: collection.columns.clone(),
            relations: collection.relations.clone(),
            users_collections: users_tables.to_vec(),
            users_columns: self.users_columns.clone(),
            users_keys: self.users_keys.clone(),
            required: collection.required.clone(),
            indexed: collection.indexed.clone(),
        })
    }

    /// The fix of an account which has an auth provider, or has none : the page it is made on, and what opens it.
    fn providers_page(&self) -> (&'static str, &'static str) {
        if self.active.is_empty() {
            ("Open the auth providers", PAGE_PROVIDERS)
        } else {
            ("Open the default secret", PAGE_SECRETS)
        }
    }

    /// `common.authProviders` of the default secret, naming the first auth provider of the account.
    fn secret_snippet(&self) -> Option<String> {
        self.active
            .first()
            .map(|provider| fix_templates::secret_auth_providers_snippet(std::slice::from_ref(&provider.name)))
    }
}

/// The column of a collection which says who owns its rows, when one is likely enough (see [`Reached::owner`]).
fn owner_of(gate: &RowGate<'_>, collection: &Collection, users_tables: &[String]) -> Option<Choice> {
    gate.owners(collection, users_tables).into_iter().next().filter(|choice| choice.score >= owner_column::LIKELY)
}

/// A parent of a collection : a collection its rows hang on, through a column of the collection which refers to it, or
/// through a virtual field of the parent whose rows are rows of the collection.
struct Parent<'s> {
    collection: &'s Collection,
    /// The column of the child which holds the key of the parent row, when it is known : the one the virtual field
    /// names, else the one column of the child which refers to the parent (the one `deep` links the rows by).
    link: Option<String>,
    /// The column of the parent the link holds, when it is known : the one the schema names, else the primary key of
    /// the parent (what `deep` takes).
    key: Option<String>,
    /// The columns of the child which refer to the parent, when none of them is known to be the link.
    link_choices: Vec<String>,
    /// The virtual fields of the parent whose rows are rows of the child.
    virtual_fields: Vec<String>,
}

/// The collections the rows of `child` hang on, in the order of the snapshot.
fn parents_of<'s>(snapshot: &'s Snapshot, child: &Collection) -> Vec<Parent<'s>> {
    let mut parents = Vec::new();
    for parent in snapshot.collections.iter().filter(|parent| !parent.is(child)) {
        let references: Vec<&Link> =
            child.links.iter().filter(|link| !link.is_virtual && parent.is_named_by(link, child)).collect();
        let fields: Vec<&Link> =
            parent.links.iter().filter(|link| link.is_virtual && child.is_named_by(link, parent)).collect();
        if references.is_empty() && fields.is_empty() {
            continue;
        }
        // The virtual field which names the column of the child links by it, and by the column of the parent it names ;
        // else the one column of the child which refers to the parent, by the column it names.
        let (link, key) = match (fields.iter().find(|field| field.target_column.is_some()), references.as_slice()) {
            (Some(field), _) => (field.target_column.clone(), field.source_column.clone()),
            (None, [reference]) => (Some(reference.field.clone()), reference.column.clone()),
            (None, _) => (None, None),
        };
        let key = key.or_else(|| parent.primary_key.clone());
        let link_choices = if link.is_none() && references.len() > 1 {
            references.iter().map(|reference| reference.field.clone()).collect()
        } else {
            Vec::new()
        };
        let virtual_fields = fields.iter().map(|field| field.field.clone()).collect();
        parents.push(Parent { collection: parent, link, key, link_choices, virtual_fields });
    }
    parents
}

/// A collection nobody owns by a column of its own, whose rows belong to persons through other collections
/// (`order_items` hangs on `orders`, which each person owns by `customer_id`).
#[derive(Debug, Clone)]
struct Through {
    /// The collections on the way, from the one the rows hang on to the one persons own.
    parents: Vec<String>,
    /// The same, each with how the one before it on the way links to it.
    hops: Vec<Hop>,
    /// The column of the last one which says who owns its rows.
    owner: Choice,
    /// The column of the collection which holds the key of the row it hangs on, when it is known.
    link: Option<String>,
    /// The way, said : `order_items.order_id → orders`.
    way: String,
    /// The virtual fields of the first parent whose rows are rows of the collection (`orders.items`).
    virtual_fields: Vec<String>,
    /// Whether every row of the collection hangs on a row of the first parent : its link always has a value.
    required: bool,
}

/// A collection on the way from a collection to the rows persons own.
#[derive(Debug, Clone)]
struct Hop {
    instance: String,
    database: String,
    collection: String,
    /// The column of the collection before it on the way (the first : the collection the way starts from) which holds
    /// the key of its rows, when it is known.
    link: Option<String>,
    /// The column of it the link holds, when it is known.
    key: Option<String>,
    /// The columns of the collection before it which refer to it, when none of them is known to be the link.
    link_choices: Vec<String>,
}

impl Through {
    /// The collection persons own.
    fn owned(&self) -> &str {
        self.parents.last().map_or("", String::as_str)
    }

    /// The tables on the way, as the row scoping hook of the report reads them ([`fix_templates::ThroughStep`]) :
    /// the one persons own first, each with the column its rows are found by and its key. `None` when a key, or a link
    /// past the first one, is not known : the hook can not be written then. The link of the first one, the column of
    /// the collection itself, is chosen in the dialog when it is not known.
    fn steps(&self) -> Option<Vec<fix_templates::ThroughStep>> {
        let mut steps = Vec::new();
        for (at, hop) in self.hops.iter().enumerate().rev() {
            let by = match self.hops.get(at + 1) {
                Some(next) => next.link.clone()?,
                None => self.owner.name.clone(),
            };
            steps.push(fix_templates::ThroughStep {
                instance: hop.instance.clone(),
                database: hop.database.clone(),
                collection: hop.collection.clone(),
                by,
                key: hop.key.clone()?,
            });
        }
        (!steps.is_empty()).then_some(steps)
    }

    /// The columns of the collection which may hold the key of the row it hangs on, the likeliest first.
    fn link_choices(&self) -> Vec<Choice> {
        let parent = self.parents.first().map_or("", String::as_str);
        let reason = format!("Holds the key of a row of \"{parent}\", whose \"{}\" is the person.", self.owner.name);
        let linked =
            self.link.iter().map(|link| Choice { name: link.clone(), score: self.owner.score, reason: reason.clone() });
        let referring =
            self.hops.first().map(|hop| hop.link_choices.clone()).unwrap_or_default().into_iter().map(|name| Choice {
                name,
                score: 50,
                reason: format!("Refers to \"{parent}\"."),
            });
        linked.chain(referring).collect()
    }

    /// The owner of the rows, as the rules which take a column of the collection say it.
    fn as_owner(&self) -> Choice {
        Choice {
            name: self.link.clone().unwrap_or_else(|| self.parents.first().cloned().unwrap_or_default()),
            score: self.owner.score,
            reason: format!("Through \"{}\", which persons own by \"{}\".", self.owned(), self.owner.name),
        }
    }
}

/// The collection persons own which the rows of `child` belong to, through at most three collections : the closest
/// first. `users_tables` : where the persons who reach the child come from ([`RowGate::users_tables_of`]).
fn owned_through(gate: &RowGate<'_>, child: &Collection, users_tables: &[String]) -> Option<Through> {
    struct Step<'s> {
        at: &'s Collection,
        said: Vec<String>,
        parents: Vec<String>,
        hops: Vec<Hop>,
        link: Option<String>,
        virtual_fields: Vec<String>,
    }
    let snapshot = gate.snapshot;
    let mut seen: Vec<&Collection> = Vec::new();
    let mut steps: Vec<Step<'_>> = snapshot
        .collections
        .iter()
        .find(|known| known.is(child))
        .map(|at| Step {
            at,
            said: Vec::new(),
            parents: Vec::new(),
            hops: Vec::new(),
            link: None,
            virtual_fields: Vec::new(),
        })
        .into_iter()
        .collect();
    if steps.is_empty() {
        // A collection the grants name and no schema describes links nothing.
        return None;
    }
    for _ in 0..3 {
        let mut next = Vec::new();
        for step in &steps {
            seen.push(step.at);
            for parent in parents_of(snapshot, step.at) {
                // A row which names a person hangs on no row of the users table : the column says who the person is, of
                // whatever kind.
                let is_users_table = gate
                    .users_collections
                    .iter()
                    .any(|table| same_collection(table, &parent.collection.collection_name));
                if is_users_table || seen.iter().any(|known| known.is(parent.collection)) {
                    continue;
                }
                let mut said = step.said.clone();
                said.push(match &parent.link {
                    Some(link) => format!("{}.{link} → {}", step.at.collection_name, parent.collection.collection_name),
                    None => format!("{} → {}", step.at.collection_name, parent.collection.collection_name),
                });
                let mut parents = step.parents.clone();
                parents.push(parent.collection.collection_name.clone());
                let mut hops = step.hops.clone();
                hops.push(Hop {
                    instance: parent.collection.instance_name.clone(),
                    database: parent.collection.database_name.clone(),
                    collection: parent.collection.collection_name.clone(),
                    link: parent.link.clone(),
                    key: parent.key.clone(),
                    link_choices: parent.link_choices.clone(),
                });
                let first = step.parents.is_empty();
                let link = if first { parent.link.clone() } else { step.link.clone() };
                let virtual_fields = if first {
                    let owner = &parent.collection.collection_name;
                    parent.virtual_fields.iter().map(|field| format!("{owner}.{field}")).collect()
                } else {
                    step.virtual_fields.clone()
                };
                if let Some(owner) = owner_of(gate, parent.collection, users_tables) {
                    let known = snapshot.collections.iter().find(|known| known.is(child));
                    let required = link.as_ref().is_some_and(|link| {
                        known.is_some_and(|known| known.required.iter().any(|column| column == link))
                    });
                    let way = said.join(", ");
                    return Some(Through { parents, hops, owner, link, way, virtual_fields, required });
                }
                next.push(Step { at: parent.collection, said, parents, hops, link, virtual_fields });
            }
        }
        if next.is_empty() {
            break;
        }
        steps = next;
    }
    None
}

/// The fields of the other collections which name `collection` : `deep` of their APIs reads its rows through its query
/// API, and their writes save rows of it through its insert and update APIs, as the caller of those.
fn reached_through(snapshot: &Snapshot, collection: &Collection) -> Vec<String> {
    let mut found = Vec::new();
    for other in snapshot.collections.iter().filter(|other| !other.is(collection)) {
        for link in other.links.iter().filter(|link| collection.is_named_by(link, other)) {
            let said = format!("{}.{}", other.collection_name, link.field);
            found.push(if link.is_virtual { format!("{said} (virtual field)") } else { said });
        }
    }
    found
}

/// What the rules of the row gate know of one collection the generated APIs reach.
struct Reached<'a> {
    gate: &'a RowGate<'a>,
    /// The id of the collection ([`collection_id`]) : what the keys of its findings end with.
    id: &'a str,
    exposure: &'a Exposure,
    collection: &'a Collection,
    /// What its findings are about.
    target: Document,
    /// The columns which may say whose a row is, the likeliest first.
    owner_choices: Vec<Choice>,
    /// The auth provider whose users table the collection is.
    users_provider: Option<&'a Provider>,
    /// Whether its APIs ask for the token of a person, and of which providers.
    token: PersonToken<'a>,
    /// What every finding of the collection shows first.
    evidence: Vec<Bson>,
    /// Without an owner column of its own : the collection persons own which its rows belong to, when there is one.
    through: Option<Through>,
    /// With an owner column of its own, on a row which always hangs on a row persons own : the way to that one. The
    /// column may say who wrote the row (a message of a ticket), and the other row whose it is.
    parent: Option<Through>,
}

impl<'a> Reached<'a> {
    fn of(gate: &'a RowGate<'a>, id: &'a str, exposure: &'a Exposure) -> Self {
        let collection = &exposure.collection;
        let name = &collection.collection_name;
        let exposed: Vec<String> = exposure.apis.iter().map(|(api, _)| api.clone()).collect();
        let token = person_token(gate.snapshot, collection, &gate.active);
        let users_tables = gate.users_tables_of(&token);
        let owner_choices = gate.owners(collection, &users_tables);
        let is_users_provider = |provider: &&Provider| {
            provider.is_db_token_generator()
                && provider.instance.as_deref() == Some(collection.instance_name.as_str())
                && provider.database.as_deref() == Some(collection.database_name.as_str())
                && same_optional_collection(provider.collection.as_deref(), name)
        };
        let users_provider = gate.active.iter().copied().find(|provider| is_users_provider(provider));
        let owned_itself = owner_choices.first().is_some_and(|choice| choice.score >= owner_column::LIKELY);
        let through = if users_provider.is_some() { None } else { owned_through(gate, collection, &users_tables) };
        let (through, parent) = if owned_itself {
            let is_sure = |through: &Through| through.required && !through.owner.is_a_shared_value();
            (None, through.filter(|through| is_sure(through) && through.steps().is_some()))
        } else {
            (through, None)
        };
        let mut evidence = vec![
            evidence("Reachable APIs", exposed.join(", ")),
            evidence("Granted through groups", exposure.groups().join(", ")),
            evidence(
                "Person token",
                if token.required {
                    format!(
                        "required ({}, from the {})",
                        token.providers.iter().map(|provider| provider.name.as_str()).collect::<Vec<_>>().join(", "),
                        token.source
                    )
                } else {
                    format!("not required ({})", token.source)
                },
            ),
        ];
        // `deep` and the writes of other collections reach this one through its APIs, as their caller.
        let through_others = reached_through(gate.snapshot, collection);
        if !through_others.is_empty() {
            evidence.push(self::evidence("Reached through deep and saves of", through_others.join(", ")));
        }
        let target = doc! {
            "instanceName": &collection.instance_name,
            "instanceType": &collection.instance_type,
            "databaseName": &collection.database_name,
            "collectionName": name,
            "apiIds": exposed,
            "pageRoute": PAGE_DB_API,
            "pageQuery": db_api_page_query(collection),
        };
        Self { gate, id, exposure, collection, target, owner_choices, users_provider, token, evidence, through, parent }
    }

    /// The columns of the collection the report can not choose between, the likelier first : who asks for a fix says
    /// which one it is.
    fn doubt(&self) -> Vec<&Choice> {
        owner_column::doubt(&self.owner_choices)
    }

    /// The owner column, when the report is sure enough of it to write a fix with it.
    fn sure_owner(&self) -> Option<&Choice> {
        self.owner().filter(|_| self.doubt().is_empty())
    }

    /// The column which says whose a row is, when one is likely enough.
    fn owner(&self) -> Option<&Choice> {
        self.owner_choices.first().filter(|choice| choice.score >= owner_column::LIKELY)
    }

    /// Without an owner column of its own : the way to the rows persons own its rows hang on, when the hook of the
    /// report can be written for it ([`Through::steps`]).
    fn hook_way(&self) -> Option<&Through> {
        if self.owner().is_some() {
            return self.parent.as_ref();
        }
        self.through.as_ref().filter(|through| through.steps().is_some())
    }

    /// The column which says who wrote a row, where another row says whose it is.
    fn author(&self) -> Option<&str> {
        self.parent.as_ref().and(self.owner()).map(|owner| owner.name.as_str())
    }

    /// The column whose value says which person a row is of, where the token is looked at for it : the owner column of
    /// the collection, else the one of the collection persons own, which its rows hang on.
    fn person_column(&self) -> Option<&Choice> {
        self.parent
            .as_ref()
            .map(|parent| &parent.owner)
            .or_else(|| self.owner())
            .or_else(|| self.through.as_ref().map(|through| &through.owner))
    }

    /// The key of a finding of the collection.
    fn key(&self, kind: &str) -> Vec<String> {
        vec![kind.to_owned(), self.id.to_owned()]
    }

    /// What a finding about a hook of the collection is about.
    fn hook_target(&self, hook: &Hook) -> Document {
        let mut out = self.target.clone();
        out.insert("hookLevel", &hook.level);
        out.insert("hookDocId", &hook.doc_id);
        out.insert("hookId", &hook.hook_id);
        out.insert("hookName", &hook.name);
        out.insert("gitPath", hook_git_path(hook, self.gate.snapshot));
        out
    }
}

/// The users table of an auth provider is reachable through the generated APIs : a token of its groups lists every
/// account (`USERS_TABLE_EXPOSED`).
fn users_table_exposed(reached: &Reached<'_>, provider: &Provider) -> Finding<'static> {
    let Reached { gate, exposure, collection, .. } = reached;
    let name = &collection.collection_name;
    let token_fields = token_fields_of_provider(provider, &collection.instance_type);
    let identity_field = match &collection.primary_key {
        Some(key) if token_fields.contains(key) => Some(key.clone()),
        _ if token_fields.iter().any(|field| field == "_id") => Some("_id".to_owned()),
        _ => provider.username_column.clone(),
    };
    let mut actions = Vec::new();
    for (group_name, grants) in &exposure.explicit_grants {
        if let Some(group) = gate.group_named.get(group_name.as_str()) {
            actions.push(doc! {
                "kind": "REVOKE_GRANT",
                "label": format!("Revoke the grants of \"{group_name}\""),
                "params": { "groupId": &group.id, "grantField": "supportedApiNames", "grantValues": grants.clone() },
            });
        }
    }
    let reason = "The row of the person is the one whose key equals the id in the token.".to_owned();
    let owner = Choice { name: identity_field.clone().unwrap_or_default(), score: 100, reason };
    let applicable: Vec<&Hook> =
        gate.snapshot.hooks.iter().filter(|hook| hook_applies(hook, collection, gate.snapshot)).collect();
    let language = hook_language(gate.snapshot, &applicable);
    let mut action = row_scope_action(
        gate.snapshot,
        collection,
        Some(exposure),
        &reached.token,
        &RowScope {
            identity_field: identity_field.clone(),
            owner: Some(&owner),
            owner_choices: std::slice::from_ref(&owner),
            recommended: actions.is_empty(),
            identity_choices: None,
            label: None,
            token_field_missing: false,
            language: &language,
            through: None,
            author: None,
            whose: None,
        },
    );
    if identity_field.is_none() {
        // `{ name: undefined }` : the key is there without a value, here and in the choices.
        let mut owner_choice = owner.to_document();
        owner_choice.insert("name", Bson::Undefined);
        if let Ok(params) = action.get_document_mut("params") {
            params.insert("ownerColumn", Bson::Undefined);
        }
        if let Ok(choices) = action.get_document_mut("choices") {
            choices.insert("ownerColumns", vec![owner_choice]);
        }
    }
    actions.push(access::owner_action(collection, &action, None, action.get_bool("isRecommended").unwrap_or(false)));
    action.insert("isRecommended", false);
    actions.push(action);
    actions.push(open_page("Open the collection", PAGE_DB_API));
    let password = provider.password_column.as_ref().map(|column| format!("\"{column}\" column, ")).unwrap_or_default();
    let groups = provider
        .groups_column
        .as_ref()
        .map(|column| format!(", and a writer can change the \"{column}\" column to grant itself any role"))
        .unwrap_or_default();
    Finding {
        kind: "USERS_TABLE_EXPOSED",
        category: "ROW_GATE",
        severity: "CRITICAL",
        title: format!("The users table \"{name}\" is reachable through the generated APIs"),
        description: format!(
            "\"{name}\" is the users table of the auth provider \"{}\". Anyone holding a token of the groups below can list every account with its {password}emails and roles{groups}.",
            provider.name
        ),
        target: reached.target.clone(),
        evidence: reached.evidence.clone(),
        remediation: "Keep the users table out of the application groups (log in through a custom API which only returns what the client needs), or at the very least scope it to the row of the caller with a pre-hook.",
        actions,
        key: reached.key("USERS_TABLE_EXPOSED"),
        docs: Some(DOCS_RBAC),
        attack: Some(format!(
            "# every account of the users table, with one API user token :\ncurl \"{}?limit=100\" -H \"x-am-authorization: $APP_TOKEN\"",
            api_url(exposure, None)
        )),
        code: None,
        reviews: None,
    }
}

/// Whether an instance API writes rows : the ones which are there (update and replace by id, update many, array
/// operations) or new ones (save, master save).
fn writes_rows(api: &str) -> bool {
    let operation = api.strip_prefix("SCHEMA_").or_else(|| api.strip_prefix("GEN_")).unwrap_or(api);
    matches!(
        operation,
        "PUT_UPDATE_BY_ID"
            | "PUT_REPLACE_BY_ID"
            | "UPDATE_MANY"
            | "ARRAY_OPERATIONS"
            | "POST_BULK_INSERT"
            | "MASTER_SAVE"
    )
}

/// The users table of an auth provider, scoped by its hooks to the row of each person, which the groups may write : a
/// person can change their own account as the API takes it, their groups and their password included
/// (`USERS_TABLE_WRITABLE`). Nothing when the groups only read it : each person reads their own row.
fn users_table_writable(reached: &Reached<'_>, provider: &Provider) -> Option<Finding<'static>> {
    let Reached { gate, exposure, collection, .. } = reached;
    let writes: Vec<String> = exposure.apis.iter().map(|(api, _)| api.clone()).filter(|api| writes_rows(api)).collect();
    if writes.is_empty() {
        return None;
    }
    let name = &collection.collection_name;
    let groups_column = provider.groups_column.as_ref().filter(|column| !column.is_empty());
    let mut columns: Vec<String> = Vec::new();
    if let Some(groups) = groups_column {
        columns.push(format!("\"{groups}\", the groups which decide what the person may call (\"*\" is every one)"));
    }
    if let Some(password) = provider.password_column.as_ref().filter(|column| !column.is_empty()) {
        columns.push(format!("\"{password}\", the password, around the checks of a change of password"));
    }
    let what = if columns.is_empty() { "any column of it".to_owned() } else { columns.join(", and ") };
    let mut actions = Vec::new();
    for (group_name, grants) in &exposure.explicit_grants {
        let values: Vec<String> =
            grants.iter().filter(|grant| writes_rows(grant.rsplit(':').next().unwrap_or_default())).cloned().collect();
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
    proof.push(evidence("APIs which write it", writes.join(", ")));
    let update = writes.iter().find(|api| api.ends_with("PUT_UPDATE_BY_ID"));
    let attack = update.zip(groups_column).map(|(api, groups)| {
        format!(
            "# every group for yourself, on your own row :\ncurl -X PUT \"{}/update-by-id/<your id>\" -H \"x-am-authorization: $APP_TOKEN\" -H \"x-am-user-authorization: $PERSON_TOKEN\" -H \"content-type: application/json\" -d '{{\"{groups}\": \"*\"}}'",
            api_url(exposure, Some(api))
        )
    });
    Some(Finding {
        kind: "USERS_TABLE_WRITABLE",
        category: "ROW_GATE",
        severity: if groups_column.is_some() { "HIGH" } else { "MEDIUM" },
        title: format!("Persons can change their own account in the users table \"{name}\""),
        description: format!(
            "A pre-hook limits every person to their own row of \"{name}\", the users table of the auth provider \"{}\", but the groups below may also write it. A person can change their own row as the API takes it : {what}.",
            provider.name
        ),
        target,
        evidence: proof,
        remediation: "Revoke the APIs which write the users table from the application groups. Change an account through a custom API which decides what may change : never the groups column, never the password without the one before.",
        actions,
        key: reached.key("USERS_TABLE_WRITABLE"),
        docs: Some(DOCS_RBAC),
        attack,
        code: None,
        reviews: None,
    })
}

/// The rows of a collection look owned by persons, and its APIs ask for no person token : nothing can scope them
/// (`ROW_SCOPE_NO_PERSON_TOKEN`).
fn no_person_token(reached: &Reached<'_>, owner: &Choice) -> Finding<'static> {
    let Reached { gate, collection, .. } = reached;
    let name = &collection.collection_name;
    let provider_choices = providers_for_owner(collection, &owner.name, &gate.active);
    let mut actions = Vec::new();
    if let Some(first) = provider_choices.first() {
        let choices: Vec<Document> = provider_choices
            .iter()
            .map(|provider| doc! { "name": &provider.name, "generatorType": &provider.generator_type })
            .collect();
        actions.push(doc! {
            "kind": "REQUIRE_PERSON_TOKEN",
            "label": "Require a person token on this collection",
            "description": "Writes collection settings naming the auth providers, so every API of the collection needs the token of a person next to the API user token. Add the row scoping hook after this.",
            "isRecommended": true,
            "params": { "providerNames": [&first.name] },
            "choices": { "providers": choices },
        });
    }
    let (label, page) = gate.providers_page();
    actions.push(open_page(label, page));
    let mut evidence_of_all = reached.evidence.clone();
    evidence_of_all.push(evidence("Owner column", format!("{} ({}%)", owner.name, owner.score)));
    Finding {
        kind: "ROW_SCOPE_NO_PERSON_TOKEN",
        category: "ROW_GATE",
        severity: if owner.score >= 80 { "HIGH" } else { "MEDIUM" },
        title: format!("\"{name}\" belongs to persons but its APIs need no person token"),
        description: format!(
            "The column \"{}\" says who owns each row ({}), but the APIs of \"{name}\" only ask for the API user token. The application decides who the caller is, so a pre-hook has no person to scope the rows to, and every caller of the application sees every row.",
            owner.name,
            owner.reason.to_lowercase()
        ),
        target: reached.target.clone(),
        evidence: evidence_of_all,
        remediation: if gate.active.is_empty() {
            "Create an auth provider (a DB token generator over your users table, or AWS / Google / Azure), require it in the default secret, then add the row scoping hook."
        } else {
            "Name an auth provider in the default secret (common.authProviders) or in the settings of this collection, then add the row scoping hook."
        },
        actions,
        key: reached.key("ROW_SCOPE_NO_PERSON_TOKEN"),
        docs: Some(DOCS_RBAC),
        attack: None,
        code: gate.secret_snippet().map(|code| (code, "typescript")),
        reviews: None,
    }
}

/// What the pre-hooks of a collection do for the rows of the person behind a request, where its APIs ask for a
/// person token.
struct Scoping<'a> {
    /// What each pre-hook of the collection was found to do.
    reviews: Vec<Document>,
    /// The hooks which read the person of the token and scope the request : the ones which run,
    active: Vec<&'a Hook>,
    /// and the ones which are switched off.
    inactive: Vec<&'a Hook>,
    /// The fields of the token a hook can scope by,
    choices: Vec<IdentityChoice>,
    /// and the one among them a new hook would read.
    identity_field: String,
    /// The evidence of the collection, with its owner column, its pre-hooks and what its tokens carry.
    evidence: Vec<Bson>,
    /// The fix which puts the owner column into the token, where the token does not carry it.
    token_field_action: Option<Document>,
    /// The hook which would scope the rows, with the language of its editor.
    code: Option<(String, &'static str)>,
    /// The language of the hooks of the collection.
    language: HookLanguage,
    /// The pre-hooks which run for the collection, switched on or off.
    applicable: Vec<&'a Hook>,
}

impl<'a> Scoping<'a> {
    fn of(reached: &Reached<'a>) -> Self {
        let Reached { gate, collection, token, .. } = reached;
        let snapshot = gate.snapshot;
        let owner = reached.owner();
        let applicable: Vec<&Hook> =
            snapshot.hooks.iter().filter(|hook| hook_applies(hook, collection, snapshot)).collect();
        let reviews: Vec<Document> = applicable.iter().map(|hook| review(hook, snapshot)).collect();
        let reads_token =
            |hook: &Hook| hook.analysis.identities.iter().any(|identity| token.identities.contains(&identity.as_str()));
        // A hook of an API which no group reaches scopes nothing of what is reached.
        let scopes = |hook: &Hook| {
            hook.analysis.verdict() != "NOT_A_ROW_SCOPE"
                && reached.exposure.apis.iter().any(|(api, _)| hook.runs_on(api))
        };
        let scoping: Vec<&Hook> = applicable.iter().copied().filter(|hook| scopes(hook) && reads_token(hook)).collect();
        let identity_mismatch: Vec<&Hook> =
            applicable.iter().copied().filter(|hook| scopes(hook) && !reads_token(hook)).collect();

        let choices = identity_choices(collection, token);
        let mut evidence_of_all = reached.evidence.clone();
        let doubt = reached.doubt();
        if !doubt.is_empty() {
            evidence_of_all.push(evidence(
                "Columns which may say whose a row is",
                doubt
                    .iter()
                    .map(|choice| format!("{} ({}%, {})", choice.name, choice.score, choice.reason.to_lowercase()))
                    .collect::<Vec<_>>()
                    .join(" ; "),
            ));
        } else if let Some(owner) = owner {
            evidence_of_all.push(evidence(
                "Owner column",
                format!("{} ({}%, {})", owner.name, owner.score, owner.reason.to_lowercase()),
            ));
        }
        if let Some(parent) = &reached.parent {
            evidence_of_all.push(evidence(
                "Its rows always hang on",
                format!("{}, owned by \"{}\" ({}%)", parent.way, parent.owner.name, parent.owner.score),
            ));
        }
        evidence_of_all.push(evidence(
            "Pre-hooks reviewed",
            if applicable.is_empty() {
                "none".to_owned()
            } else {
                applicable
                    .iter()
                    .map(|hook| {
                        format!(
                            "{} [{}{}]",
                            hook.name,
                            hook.level.to_lowercase(),
                            if hook.is_active { "" } else { ", inactive" }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            },
        ));
        if !identity_mismatch.is_empty() {
            evidence_of_all.push(evidence(
                "Hooks reading another identity",
                identity_mismatch
                    .iter()
                    .map(|hook| format!("{} ({})", hook.name, hook.analysis.identities.join(", ")))
                    .collect::<Vec<_>>()
                    .join(", "),
            ));
        }
        for provider in token.providers.iter().filter(|provider| provider.is_db_token_generator()) {
            evidence_of_all.push(evidence(
                &format!("Token of {} carries", provider.name),
                token_fields_of_provider(provider, &collection.instance_type).join(", "),
            ));
        }
        let person = reached.person_column();
        let identity_field = default_identity_field(collection, person, &choices);
        let author = reached.author();
        let language = hook_language(snapshot, &applicable);
        let through_code = || {
            let through = reached.hook_way()?;
            let link = (through.link.as_deref()?, author);
            suggested_through_hook(collection, through, link, &identity_field, token, snapshot.now, &language)
        };
        // Where the report is not sure whose the rows are, it asks before it writes a hook.
        let code = through_code()
            .or_else(|| {
                let owner = reached.sure_owner().filter(|_| reached.hook_way().is_none())?;
                Some(suggested_hook(collection, &owner.name, &identity_field, token, snapshot.now, &language))
            })
            .map(|code| (code, language.editor()));
        Self {
            reviews,
            active: scoping.iter().copied().filter(|hook| hook.is_active).collect(),
            inactive: scoping.iter().copied().filter(|hook| !hook.is_active).collect(),
            choices,
            identity_field,
            evidence: evidence_of_all,
            token_field_action: add_token_field_action(collection, token, person, &gate.users_columns),
            code,
            language,
            applicable,
        }
    }

    /// The action which installs a hook scoping the rows of the collection.
    fn action(&self, reached: &Reached<'_>, recommended: bool, label: Option<&str>) -> Document {
        self.action_through(reached, reached.hook_way(), recommended, label)
    }

    /// The same by the way `through`, or by the owner column of the collection itself.
    fn action_through(
        &self,
        reached: &Reached<'_>,
        through: Option<&Through>,
        recommended: bool,
        label: Option<&str>,
    ) -> Document {
        row_scope_action(
            reached.gate.snapshot,
            reached.collection,
            Some(reached.exposure),
            &reached.token,
            &RowScope {
                identity_field: Some(self.identity_field.clone()),
                owner: reached.sure_owner(),
                owner_choices: &reached.owner_choices,
                recommended,
                identity_choices: Some(&self.choices),
                label,
                token_field_missing: self.token_field_action.is_some(),
                language: &self.language,
                through,
                author: reached.author().filter(|_| through.is_some()),
                whose: reached.parent.as_ref().map(|parent| match through {
                    Some(_) => format!("A row belongs to the owner of its row in \"{}\".", parent.parents[0]),
                    None => "A row belongs to the person who wrote it.".to_owned(),
                }),
            },
        )
    }

    /// The action which rewrites a hook of the collection in place as the row scoping hook of the report, in the
    /// language of the hook (`REPLACE_HOOK_CODE`). Only for a hook of the collection or of one of its APIs : a hook
    /// of the database or of the instance scopes other tables too, a new hook is added for this one instead.
    fn replace_action(&self, reached: &Reached<'_>, hook: &Hook, label: &str, recommended: bool) -> Option<Document> {
        if !matches!(hook.level.as_str(), "COLLECTION" | "API") {
            return None;
        }
        let family = hook.family()?;
        let owner = reached.sure_owner();
        let identity = hook
            .analysis
            .identities
            .iter()
            .find(|identity| reached.token.identities.contains(&identity.as_str()))
            .cloned()
            .or_else(|| reached.token.identities.first().map(|identity| (*identity).to_owned()))
            .unwrap_or_else(|| "authAMDB".to_owned());
        let mut params = doc! {
            "hookLevel": &hook.level,
            "hookDocId": &hook.doc_id,
            "hookId": &hook.hook_id,
            "hookName": &hook.name,
            "level": "COLLECTION",
            "codeLanguage": family.language().0,
        };
        if let Some(runtime) = &hook.runtime {
            params.insert("codeRuntime", runtime);
        }
        // A collection whose rows hang on rows persons own : the hook of the report through the way to them.
        let through = reached.hook_way().and_then(|through| Some((through, through.steps()?)));
        let (what, owner_choices) = match &through {
            Some((through, steps)) => {
                params.insert("ownerColumn", through.link.clone().map_or(Bson::Undefined, Bson::String));
                params
                    .insert("through", steps.iter().map(|step| Bson::Document(step.to_document())).collect::<Vec<_>>());
                if let Some(author) = reached.author() {
                    params.insert("authorColumn", author);
                }
                (
                    format!(
                        "every request kept to the rows which hang on the rows of the person in \"{}\" ($and), the row each write names checked",
                        through.owned()
                    ),
                    through.link_choices().iter().map(Choice::to_document).collect::<Vec<_>>(),
                )
            }
            None => {
                params.insert("ownerColumn", owner.map_or(Bson::Undefined, |owner| Bson::String(owner.name.clone())));
                (
                    "the owner merged into every filter with $and, stamped on every write".to_owned(),
                    reached.owner_choices.iter().map(Choice::to_document).collect::<Vec<_>>(),
                )
            }
        };
        params.insert("identity", identity);
        params.insert("identityField", &self.identity_field);
        params.insert("denyUnscopableApis", true);
        params.insert("stampOwnerOnWrites", true);
        params.insert("guardInternalCalls", true);
        Some(doc! {
            "kind": "REPLACE_HOOK_CODE",
            "label": label,
            "description": format!(
                "Rewrites the code of the hook \"{}\" as the row scoping hook of the report, in {} : {what}, aggregate and distinct refused. The hook keeps its name, its groups and its place ; you see the change before it is saved.",
                hook.name,
                family.label()
            ),
            "isRecommended": recommended && self.token_field_action.is_none(),
            "params": params,
            "choices": {
                "ownerColumns": owner_choices,
                "identities": self.choices.iter().map(IdentityChoice::to_document).collect::<Vec<_>>(),
                "columns": reached.collection.columns.clone(),
            },
        })
    }
}

/// The action which puts the guard of the internal calls at the top of `main` of a hook (`ADD_INTERNAL_GUARD`).
fn internal_guard_action(hook: &Hook) -> Option<Document> {
    let family = hook.family()?;
    Some(doc! {
        "kind": "ADD_INTERNAL_GUARD",
        "label": "Let the internal calls through",
        "description": format!(
            "Adds \"{}\" at the top of the hook, in {} : custom APIs, schedulers and events which call g.sys.db with this hook run unscoped, the callers of the APIs stay scoped. Nothing else of the code changes.",
            fix_templates::internal_guard(family).join(" "),
            family.label()
        ),
        "isRecommended": true,
        "params": { "hookLevel": &hook.level, "hookDocId": &hook.doc_id, "hookId": &hook.hook_id, "hookName": &hook.name, "codeLanguage": family.language().0 },
    })
}

/// No active pre-hook limits a collection to the rows of the person behind the request : there is none
/// (`ROW_SCOPE_MISSING`), or the one there is is switched off (`ROW_SCOPE_HOOK_INACTIVE`).
fn not_scoped(reached: &Reached<'_>, scoping: Scoping<'_>) -> Finding<'static> {
    let collection = reached.collection;
    let name = &collection.collection_name;
    let owner = reached.owner();
    let inactive = !scoping.inactive.is_empty();
    let mut actions = Vec::new();
    actions.extend(scoping.token_field_action.clone());
    for hook in &scoping.inactive {
        actions.push(doc! {
            "kind": "ACTIVATE_HOOK",
            "label": format!("Activate the hook \"{}\"", hook.name),
            "description": "This hook reads the person and scopes the request, but it is switched off.",
            "isRecommended": true,
            "params": { "hookLevel": &hook.level, "hookDocId": &hook.doc_id, "hookId": &hook.hook_id },
        });
    }
    match &reached.parent {
        // Two answers to whose a row is : both are offered, the way through the row it always hangs on first.
        Some(parent) => {
            let through = format!("Scope by the owner of \"{}\"", parent.parents[0]);
            actions.push(scoping.action_through(reached, Some(parent), !inactive, Some(through.as_str())));
            let own = reached.sure_owner().map(|owner| format!("Scope by \"{}\"", owner.name));
            actions.push(scoping.action_through(reached, None, false, own.as_deref()));
        }
        None => actions.push(scoping.action(reached, !inactive, None)),
    }
    let mut actions = access::offer_settings(reached, actions, true);
    actions.push(open_page("Open the collection", PAGE_DB_API));
    let kind = if inactive { "ROW_SCOPE_HOOK_INACTIVE" } else { "ROW_SCOPE_MISSING" };
    let severity = match owner {
        _ if inactive => "HIGH",
        Some(owner) if owner.score >= 80 => "CRITICAL",
        Some(_) => "HIGH",
        None => "MEDIUM",
    };
    let title = if inactive {
        format!("The row scoping hook of \"{name}\" is switched off")
    } else {
        format!("\"{name}\" is not scoped to the rows of the caller")
    };
    let mut description = match owner {
        Some(owner) => format!(
            "The column \"{}\" says who owns each row, but no active pre-hook puts the id of the person behind the request into the filter. Every person allowed on \"{name}\" can read, change or delete the rows of every other person by sending their own filter or id from Postman.",
            owner.name
        ),
        None => format!(
            "No active pre-hook limits \"{name}\" to the rows of the person behind the request. If its rows belong to persons (orders, invoices, messages ...), every person allowed on it can read every row. If it is reference data (countries, products ...), skip this finding with that reason."
        ),
    };
    let doubt: Vec<String> = reached.doubt().iter().map(|choice| format!("\"{}\"", choice.name)).collect();
    if !doubt.is_empty() {
        description = format!(
            "The columns {} may each say who owns a row, and the report can not tell which one does : say it in the fix, a hook which scopes by the wrong one hides the rows of a person from them. No active pre-hook puts the id of the person behind the request into the filter : every person allowed on \"{name}\" can read, change or delete the rows of every other person by sending their own filter or id from Postman.",
            doubt.join(" and ")
        );
    } else if let (Some(parent), Some(owner)) = (&reached.parent, owner) {
        description.push_str(&format!(
            " Whose a row is has two answers here : each row always hangs on a row of \"{0}\" ({1}), whose \"{2}\" is a person, and \"{3}\" may only say who wrote it. When persons of both sides write into one \"{0}\" (a customer and the support), a hook by \"{3}\" hides the answers of the others : scope by the owner of \"{0}\".",
            parent.parents[0], parent.way, parent.owner.name, owner.name
        ));
    }
    // A hook which reads the person and writes a filter which lets the rows of others through : said as it is.
    let mut proof = scoping.evidence;
    let widening: Vec<&Hook> = scoping
        .applicable
        .iter()
        .copied()
        .filter(|hook| hook.is_active && !hook.analysis.identities.is_empty() && hook.analysis.lets_others_through())
        .collect();
    if let Some(hook) = widening.first() {
        description = if hook.analysis.merge_style == "OR" {
            format!(
                "The hook \"{}\" reads the person, but puts it as one choice of an $or beside the filter the caller sends (or under $nor) : a caller who sends find={{}} matches the other choice and reads every row of \"{name}\". An $or which names the person in every choice, inside an $and with the filter of the caller, keeps to the person.",
                hook.name
            )
        } else {
            format!(
                "The hook \"{}\" reads the person, but writes it under $ne, $nin, $not, $gt or a like operator : the filter keeps the rows of everybody else, not the ones of the person.",
                hook.name
            )
        };
        proof.push(evidence(
            "Filter which lets others through",
            widening
                .iter()
                .map(|hook| format!("{} ({})", hook.name, hook.analysis.merge_style))
                .collect::<Vec<_>>()
                .join(", "),
        ));
    } else {
        // A hook which writes the filter without the person in it : a filter of its own, or one made by code the report
        // does not read.
        let blind: Vec<&Hook> = scoping
            .applicable
            .iter()
            .copied()
            .filter(|hook| {
                let analysis = &hook.analysis;
                hook.is_active
                    && analysis.merge_style != "NONE"
                    && !(analysis.scopes_query_find || analysis.scopes_body_find || analysis.scopes_count_body)
            })
            .collect();
        if let Some(hook) = blind.first() {
            description = format!(
                "The hook \"{}\" writes the filter of \"{name}\", but the report finds no person in what it writes : a filter of its own (a fixed value, a status), or one made by code the report does not read (a function of a utility class). Every person allowed on \"{name}\" reads the rows of the others, unless that code filters by the person behind the request : then skip this finding with that reason, or better, write the owner filter in the hook itself.",
                hook.name
            );
            proof.push(evidence(
                "Writes the filter without the person",
                blind.iter().map(|hook| hook.name.as_str()).collect::<Vec<_>>().join(", "),
            ));
        }
    }
    Finding {
        kind,
        category: "ROW_GATE",
        severity,
        title,
        description,
        target: reached.target.clone(),
        evidence: proof,
        remediation: "Add a pre-hook at collection level which merges the owner of the rows into every filter ($and, never a spread) and stamps the owner on every write. query.find is ANDed onto the primary key, so one filter covers get-all and the *-by-id APIs alike.",
        actions,
        key: reached.key(kind),
        docs: Some(DOCS_RBAC),
        attack: Some(attack_example(reached.exposure, owner, None)),
        code: scoping.code,
        reviews: Some(scoping.reviews),
    }
}

/// A collection whose rows belong to persons through another one, which no active pre-hook scopes
/// (`ROW_SCOPE_THROUGH_PARENT`) : `order_items`, whose rows hang on the `orders` each person owns. Nothing of its own
/// says whose a row is : the hook of the report reads the keys of the rows of the person on the way
/// (`g.sys.db.query`), keeps every request to the rows which hang on them and checks the row each write names, when
/// every table of the way is known whole ([`Through::steps`]). The rows of the virtual fields of the parent are read by
/// `deep`, and saved by the writes of the parent, through the APIs of this collection as the caller : granting them to
/// persons for that opens them to direct calls.
fn not_scoped_through(reached: &Reached<'_>, scoping: Scoping<'_>, through: &Through) -> Finding<'static> {
    let Reached { gate, exposure, collection, .. } = reached;
    let name = &collection.collection_name;
    let owned = through.owned();
    let parent = through.parents.first().map_or(owned, String::as_str);
    let writes = exposure.apis.iter().any(|(api, _)| writes_rows(api));
    let severity = if through.owner.score >= 80 && writes { "CRITICAL" } else { "HIGH" };
    let mut description = format!(
        "Each row of \"{name}\" hangs on a row of \"{owned}\" ({}), and the column \"{}\" of \"{owned}\" says which person owns that row. No active pre-hook keeps \"{name}\" to the rows of the person behind the request : every person allowed on it {} the rows of every other person, by sending their own filter or id from Postman.",
        through.way,
        through.owner.name,
        if writes { "reads and changes" } else { "reads" }
    );
    if let [field] = through.virtual_fields.as_slice() {
        description.push_str(&format!(
            " The rows of the virtual field \"{field}\" go through these very APIs, as the caller : `deep` reads them with the query API of \"{name}\", and the writes of \"{parent}\" (save, update, replace, master save) save them with its get by id, insert and update APIs. Granting those to persons for that grants them to direct calls too."
        ));
    } else if !through.virtual_fields.is_empty() {
        description.push_str(&format!(
            " The rows of the virtual fields {} go through these very APIs, as the caller : `deep` reads them with the query API of \"{name}\", and the writes of \"{parent}\" (save, update, replace, master save) save them with its get by id, insert and update APIs. Granting those to persons for that grants them to direct calls too.",
            through.virtual_fields.iter().map(|field| format!("\"{field}\"")).collect::<Vec<_>>().join(", ")
        ));
    }
    let mut actions = Vec::new();
    if reached.hook_way().is_some() {
        actions.extend(scoping.token_field_action.clone());
        actions.push(scoping.action(reached, true, None));
        actions = access::offer_settings(reached, actions, false);
    }
    let mut proof = scoping.evidence;
    proof.push(evidence(
        "Rows belong to persons through",
        format!("{}, owned by \"{}\" ({}%)", through.way, through.owner.name, through.owner.score),
    ));
    if !through.virtual_fields.is_empty() {
        proof.push(evidence("Virtual fields with these rows", through.virtual_fields.join(", ")));
    }
    actions.push(open_page("Open the collection", PAGE_DB_API));
    for (group_name, grants) in &exposure.explicit_grants {
        if let Some(group) = gate.group_named.get(group_name.as_str()) {
            actions.push(doc! {
                "kind": "REVOKE_GRANT",
                "label": format!("Revoke the grants of \"{group_name}\""),
                "description": format!(
                    "Persons of \"{group_name}\" can no longer call the APIs of \"{name}\" : nor `deep` into it, nor save the rows of the virtual fields of \"{parent}\" through it."
                ),
                "params": { "groupId": &group.id, "grantField": "supportedApiNames", "grantValues": grants.clone() },
            });
        }
    }
    Finding {
        kind: "ROW_SCOPE_THROUGH_PARENT",
        category: "ROW_GATE",
        severity,
        title: format!("\"{name}\" is not scoped, and its rows belong to persons through \"{owned}\""),
        description,
        target: reached.target.clone(),
        evidence: proof,
        remediation: "Keep each person to the rows which hang on their own rows of the parent : a collection level pre-hook which reads the keys of the person's rows of the parent (g.sys.db, filtered by its owner column), merges { <the column which holds them>: { $in: <those keys> } } into every filter with $and, and refuses a write whose value is not one of them. The report writes it for you, in the language of your hooks. Or give the collection an owner column of its own, stamped on every write, and scope it like the parent. Revoking its APIs from the groups of persons closes it as well, but `deep` into it and the writes of the virtual fields of the parent need them : those stop working for persons then.",
        actions,
        key: reached.key("ROW_SCOPE_THROUGH_PARENT"),
        docs: Some(DOCS_RBAC),
        attack: Some(attack_example(exposure, None, None)),
        code: scoping.code,
        reviews: Some(scoping.reviews),
    }
}

/// What the active scoping hooks of a collection leave open, each list in the order the APIs and their groups were
/// found, each name once.
#[derive(Debug, Default, PartialEq)]
struct LeftOpen {
    /// The groups no scoping hook runs for.
    ungated: Vec<String>,
    /// The APIs whose filter no hook of their group touches.
    uncovered: Vec<String>,
    /// The APIs which have no place for a filter, and which no hook of their group refuses.
    bypass: Vec<String>,
    /// The APIs which write rows whose owner no hook of their group stamps.
    unstamped: Vec<String>,
}

impl LeftOpen {
    /// What `scoping` leaves open of an exposure : for each API and each group which reaches it, the families the
    /// hooks which run for that group, before that API, cover (`coverage`).
    fn of(exposure: &Exposure, scoping: &[&Hook]) -> Self {
        let mut open = Self::default();
        let add = |list: &mut Vec<String>, value: &str| {
            if !list.iter().any(|known| known == value) {
                list.push(value.to_owned());
            }
        };
        for (api, groups) in &exposure.apis {
            let family = api_family(api);
            for group in groups {
                if !scoping.iter().any(|hook| hook.runs_for(group)) {
                    add(&mut open.ungated, group);
                    continue;
                }
                // A hook which picks the APIs it scopes by their id covers the ones it picks.
                let covered = |family: &str| {
                    scoping
                        .iter()
                        .filter(|hook| hook.runs_for(group) && hook.runs_on(api))
                        .any(|hook| hook.analysis.covered_families().contains(&family) && hook.analysis.reaches(api))
                };
                match family {
                    Some("UNSCOPABLE") => {
                        if !covered("UNSCOPABLE") {
                            add(&mut open.bypass, api);
                        }
                    }
                    Some("STAMP_OWNER") => {
                        if !covered("STAMP_OWNER") {
                            add(&mut open.unstamped, api);
                        }
                    }
                    Some(family) if !covered(family) => add(&mut open.uncovered, api),
                    Some(_) | None => {}
                }
            }
        }
        open
    }
}

/// A collection whose rows an active hook scopes : what the rules of what is left open look at.
struct Scoped<'a> {
    reached: &'a Reached<'a>,
    scoping: &'a Scoping<'a>,
    /// The first of its active scoping hooks : the one the findings about all of them point at.
    first: &'a Hook,
    open: LeftOpen,
}

impl Scoped<'_> {
    /// Whether more than one hook scopes : "the hooks … run" where one "runs".
    fn many(&self) -> bool {
        self.scoping.active.len() > 1
    }

    fn hook_names(&self) -> String {
        self.scoping.active.iter().map(|hook| hook.name.as_str()).collect::<Vec<_>>().join(", ")
    }

    /// The evidence of the collection, and one line more.
    fn evidence_with(&self, label: &str, value: String) -> Vec<Bson> {
        let mut out = self.scoping.evidence.clone();
        out.push(evidence(label, value));
        out
    }

    /// The name of the owner column, in a sentence.
    fn owner_name(&self) -> &str {
        self.reached.owner().map_or("owner", |owner| owner.name.as_str())
    }
}

/// A rule about a collection whose rows an active hook scopes : what it finds.
type ScopedRule = fn(&Scoped<'_>) -> Vec<Finding<'static>>;

/// The rules of what a scoping hook leaves open, in the order of their findings.
const SCOPED_RULES: [ScopedRule; 6] =
    [group_gated, partial, bypass_apis, owner_not_stamped, each_hook, undone_by_a_later_hook];

/// A hook which runs after the last row scoping hook throws the filter away : the rows of everybody again
/// (`ROW_SCOPE_UNDONE_BY_LATER_HOOK`). Pre-hooks run from the instance down, each list in its order.
fn undone_by_a_later_hook(scoped: &Scoped<'_>) -> Vec<Finding<'static>> {
    let reached = scoped.reached;
    let Some(last) = scoped.scoping.active.iter().map(|hook| hook.run_order()).max() else { return Vec::new() };
    let groups = reached.exposure.groups();
    let mut findings = Vec::new();
    for hook in &scoped.scoping.applicable {
        let scopes = scoped.scoping.active.iter().any(|scoping| std::ptr::eq(*scoping, *hook));
        let runs = hook.is_active && groups.iter().any(|group| hook.runs_for(group));
        if scopes || !runs || hook.run_order() <= last {
            continue;
        }
        let Some(family) = hook.family() else { continue };
        if !super::code::hooks::replaces_filter(&hook.code, family) {
            continue;
        }
        let name = &reached.collection.collection_name;
        findings.push(Finding {
            kind: "ROW_SCOPE_UNDONE_BY_LATER_HOOK",
            category: "ROW_GATE",
            severity: "HIGH",
            title: format!("The hook \"{}\" throws away the row scoping of \"{name}\"", hook.name),
            description: format!(
                "\"{}\" runs after the row scoping hook{} {} and gives the filter a new value which does not keep the one it had : the owner filter is gone, and every caller reads the rows of every person.",
                hook.name,
                if scoped.many() { "s" } else { "" },
                scoped.hook_names()
            ),
            target: reached.hook_target(hook),
            evidence: scoped.evidence_with("Runs after the scoping", format!("{} [{} level]", hook.name, hook.level.to_lowercase())),
            remediation: "Keep the filter the request has in the later hook : $and with it (find = { $and: [find, { status: 'open' }] }), never a new object in its place ; or move the row scoping to the last place.",
            actions: vec![open_page("Open the collection", PAGE_DB_API)],
            key: vec!["ROW_SCOPE_UNDONE_BY_LATER_HOOK".to_owned(), reached.id.to_owned(), hook.hook_id.clone()],
            docs: Some(DOCS_RBAC),
            attack: Some(attack_example(reached.exposure, reached.owner(), None)),
            code: None,
            reviews: Some(scoped.scoping.reviews.clone()),
        });
    }
    findings
}

/// The scoping hooks run for some groups only, and other groups reach the collection too (`ROW_SCOPE_GROUP_GATED`).
fn group_gated(scoped: &Scoped<'_>) -> Vec<Finding<'static>> {
    let ungated = &scoped.open.ungated;
    if ungated.is_empty() {
        return Vec::new();
    }
    let name = &scoped.reached.collection.collection_name;
    let many = scoped.many();
    vec![Finding {
        kind: "ROW_SCOPE_GROUP_GATED",
        category: "ROW_GATE",
        severity: "HIGH",
        title: format!(
            "The row scoping of \"{name}\" does not run for {} {}",
            if ungated.len() == 1 { "group" } else { "groups" },
            ungated.iter().map(|group| format!("\"{group}\"")).collect::<Vec<_>>().join(", ")
        ),
        description: format!(
            "The hook{} {} only run{} for the groups named in {} groupNames. The groups above also reach \"{name}\" and are not named, so their callers see every row. That is right for a supervisor group, wrong for an application group.",
            if many { "s" } else { "" },
            scoped.hook_names(),
            if many { "" } else { "s" },
            if many { "their" } else { "its" }
        ),
        target: scoped.reached.hook_target(scoped.first),
        evidence: scoped.evidence_with("Groups not covered", ungated.join(", ")),
        remediation: "Add these groups to the groupNames of the hook, or clear groupNames so the hook runs for everybody, or leave it and skip this finding if these groups are supervisors who must see everything.",
        actions: {
            let hook = scoped.first;
            let mut named = hook.group_names.clone().unwrap_or_default();
            for group in ungated {
                if !named.contains(group) {
                    named.push(group.clone());
                }
            }
            let params = |groups: Vec<String>| doc! { "hookLevel": &hook.level, "hookDocId": &hook.doc_id, "hookId": &hook.hook_id, "hookName": &hook.name, "groupNames": groups };
            vec![
                doc! {
                    "kind": "SET_HOOK_GROUPS",
                    "label": format!("Run \"{}\" for these groups too", hook.name),
                    "description": format!("Adds {} to the groupNames of the hook : their callers are scoped too.", ungated.iter().map(|group| format!("\"{group}\"")).collect::<Vec<_>>().join(", ")),
                    "isRecommended": true,
                    "params": params(named),
                },
                doc! {
                    "kind": "SET_HOOK_GROUPS",
                    "label": format!("Run \"{}\" for every group", hook.name),
                    "description": "Clears the groupNames of the hook : every caller of the collection is scoped.",
                    "params": params(Vec::new()),
                },
                open_page("Open the collection", PAGE_DB_API),
            ]
        },
        key: scoped.reached.key("ROW_SCOPE_GROUP_GATED"),
        docs: Some(DOCS_RBAC),
        attack: None,
        code: None,
        reviews: Some(scoped.scoping.reviews.clone()),
    }]
}

/// The scoping hooks touch the filter of some APIs and not of others (`ROW_SCOPE_PARTIAL`).
fn partial(scoped: &Scoped<'_>) -> Vec<Finding<'static>> {
    let Scoped { reached, scoping, .. } = scoped;
    let uncovered = &scoped.open.uncovered;
    if uncovered.is_empty() {
        return Vec::new();
    }
    let name = &reached.collection.collection_name;
    let many = scoped.many();
    let mut families: Vec<&str> = Vec::new();
    for api in uncovered {
        if let Some(family) = api_family(api)
            && !families.contains(&family)
        {
            families.push(family);
        }
    }
    let picking = scoping.active.iter().any(|hook| !hook.analysis.picked_apis.is_empty());
    let what = if picking {
        format!(
            "write{} the filter of the person only for the APIs {} {} by their id : the APIs below run with the filter their caller sends",
            if many { "" } else { "s" },
            if many { "they" } else { "it" },
            if many { "pick" } else { "picks" }
        )
    } else if families.contains(&"BODY_FIND") {
        format!(
            "write{} g.req.query.find but not g.req.body.find, so the query driven APIs (query, update-many, remove-by-query, distinct-query, array-operations) still run with the filter the caller sends",
            if many { "" } else { "s" }
        )
    } else {
        format!("{} not touch the filter of the APIs below", if many { "do" } else { "does" })
    };
    let mut target = reached.hook_target(scoped.first);
    target.insert("apiIds", uncovered.clone());
    target.insert("apiFamilies", families);
    let mut actions = Vec::new();
    actions.extend(scoping.token_field_action.clone());
    let rewrite = scoping.replace_action(reached, scoped.first, "Rewrite the hook to cover every API", true);
    let rewrites = rewrite.is_some();
    actions.extend(rewrite);
    let hook = scoping.action(reached, !rewrites, Some("Replace with a hook covering every API"));
    actions.push(hook.clone());
    actions.push(access::owner_action(
        reached.collection,
        &hook,
        Some("Say it in the settings instead, for every API".to_owned()),
        false,
    ));
    actions.push(open_page("Open the collection", PAGE_DB_API));
    vec![Finding {
        kind: "ROW_SCOPE_PARTIAL",
        category: "ROW_GATE",
        severity: "HIGH",
        title: format!(
            "\"{name}\" is scoped for some APIs but not for {} reachable {}",
            uncovered.len(),
            if uncovered.len() == 1 { "API" } else { "APIs" }
        ),
        description: format!(
            "The hook{} {} {what}. A caller who is scoped on get-all simply switches to one of these APIs in Postman.",
            if many { "s" } else { "" },
            scoped.hook_names()
        ),
        target,
        evidence: scoped.evidence_with("Unscoped APIs", uncovered.join(", ")),
        remediation: "Extend the hook so every family of APIs gets the owner filter (query.find, body.find, the body of count) or revoke the unscoped APIs from the groups.",
        actions,
        key: reached.key("ROW_SCOPE_PARTIAL"),
        docs: Some(DOCS_RBAC),
        attack: Some(attack_example(reached.exposure, reached.owner(), uncovered.first().map(String::as_str))),
        code: scoping.code.clone(),
        reviews: Some(scoping.reviews.clone()),
    }]
}

/// Aggregate and distinct have no place for the filter of the owner, and no hook refuses them
/// (`ROW_SCOPE_BYPASS_APIS`).
fn bypass_apis(scoped: &Scoped<'_>) -> Vec<Finding<'static>> {
    let Scoped { reached, scoping, .. } = scoped;
    let bypass = &scoped.open.bypass;
    if bypass.is_empty() {
        return Vec::new();
    }
    let collection = reached.collection;
    let name = &collection.collection_name;
    let mut actions = Vec::new();
    for (group_name, explicit) in &reached.exposure.explicit_grants {
        let values: Vec<String> = explicit
            .iter()
            .filter(|grant| bypass.iter().any(|api| api == grant.rsplit(':').next().unwrap_or_default()))
            .cloned()
            .collect();
        if let Some(group) = reached.gate.group_named.get(group_name.as_str())
            && !values.is_empty()
        {
            actions.push(doc! {
                "kind": "REVOKE_GRANT",
                "label": format!("Revoke them from \"{group_name}\""),
                "isRecommended": true,
                "params": { "groupId": &group.id, "grantField": "supportedApiNames", "grantValues": values },
            });
        }
    }
    let revokes = !actions.is_empty();
    actions.extend(scoping.replace_action(
        reached,
        scoped.first,
        "Rewrite the hook to refuse aggregate and distinct",
        !revokes,
    ));
    actions.push(open_page("Open the collection", PAGE_DB_API));
    let mut target = reached.hook_target(scoped.first);
    target.insert("apiIds", bypass.clone());
    vec![Finding {
        kind: "ROW_SCOPE_BYPASS_APIS",
        category: "ROW_GATE",
        severity: "HIGH",
        title: format!("Aggregate / distinct on \"{name}\" bypass the row scoping"),
        description: "Aggregate takes a pipeline and distinct a raw field : there is no generic place for the owner filter, and the hook does not refuse them. A scoped caller reads the whole collection through them.".to_owned(),
        target,
        evidence: scoped.evidence_with("Bypassing APIs", bypass.join(", ")),
        remediation: "Refuse these APIs in the hook for row scoped callers (fail closed) or do not grant them to application groups.",
        actions,
        key: reached.key("ROW_SCOPE_BYPASS_APIS"),
        docs: Some(DOCS_RBAC),
        attack: Some(format!(
            "# the whole collection, through aggregate, with a scoped person token :\ncurl -X POST \"{}/aggregate\" -H \"x-am-authorization: $APP_TOKEN\" -H \"x-am-user-authorization: $PERSON_TOKEN\" -d '[{{\"$match\":{{}}}}]'",
            api_url(reached.exposure, bypass.iter().find(|api| api.ends_with("_AGGREGATE")).or(bypass.first()).map(String::as_str))
        )),
        code: None,
        reviews: Some(scoping.reviews.clone()),
    }]
}

/// Reads are scoped, and the writes keep the owner the caller sent (`ROW_SCOPE_OWNER_NOT_STAMPED`).
fn owner_not_stamped(scoped: &Scoped<'_>) -> Vec<Finding<'static>> {
    let reached = scoped.reached;
    let unstamped = &scoped.open.unstamped;
    if unstamped.is_empty() {
        return Vec::new();
    }
    let name = &reached.collection.collection_name;
    let mut target = reached.hook_target(scoped.first);
    target.insert("apiIds", unstamped.clone());
    vec![Finding {
        kind: "ROW_SCOPE_OWNER_NOT_STAMPED",
        category: "ROW_GATE",
        severity: "MEDIUM",
        title: format!("Writes to \"{name}\" trust the owner sent by the caller"),
        description: format!(
            "Reads are scoped, but save / master-save keep the \"{}\" value of the request body. A caller can create rows owned by someone else, or hand its rows over.",
            scoped.owner_name()
        ),
        target,
        evidence: scoped.evidence_with("APIs", unstamped.join(", ")),
        remediation: "Stamp the owner on every row of the body in the pre-hook (never trust it from the request).",
        actions: scoped
            .scoping
            .replace_action(reached, scoped.first, "Rewrite the hook to stamp the owner", true)
            .into_iter()
            .chain([open_page("Open the collection", PAGE_DB_API)])
            .collect(),
        key: reached.key("ROW_SCOPE_OWNER_NOT_STAMPED"),
        docs: Some(DOCS_RBAC),
        attack: None,
        code: None,
        reviews: Some(scoped.scoping.reviews.clone()),
    }]
}

/// What each active scoping hook does which is worth a word, hook by hook.
fn each_hook(scoped: &Scoped<'_>) -> Vec<Finding<'static>> {
    let mut findings = Vec::new();
    for hook in &scoped.scoping.active {
        findings.extend(weak_merge(scoped, hook));
        findings.extend(no_internal_guard(scoped, hook));
    }
    findings
}

/// A hook puts the filter of the owner beside the one of the caller with a spread, or in its place
/// (`ROW_SCOPE_WEAK_MERGE`).
fn weak_merge(scoped: &Scoped<'_>, hook: &Hook) -> Option<Finding<'static>> {
    let reached = scoped.reached;
    let spread = match hook.analysis.merge_style {
        "SPREAD" => true,
        "REPLACE" => false,
        _ => return None,
    };
    Some(Finding {
        kind: "ROW_SCOPE_WEAK_MERGE",
        category: "ROW_GATE",
        severity: "MEDIUM",
        title: format!(
            "The hook \"{}\" merges the owner filter with a {}",
            hook.name,
            if spread { "spread" } else { "plain assignment" }
        ),
        description: if spread {
            "{ ...find, owner: me } looks like an AND and is not : if the caller sends find={owner:{$ne:null}} both keys survive and which one wins comes down to operator precedence. Wrap both sides in $and instead.".to_owned()
        } else {
            "Replacing the filter drops what the caller asked for (harmless) but usually goes with an owner filter which can be overwritten by a later hook or by the caller's own keys. Combine both sides with $and.".to_owned()
        },
        target: reached.hook_target(hook),
        evidence: scoped.scoping.evidence.clone(),
        remediation: "Use { $and: [callerFilter, { owner: me }] } so both conditions always apply.",
        actions: scoped
            .scoping
            .replace_action(reached, hook, "Rewrite the hook with $and", true)
            .into_iter()
            .chain([open_page("Open the collection", PAGE_DB_API)])
            .collect(),
        key: vec!["ROW_SCOPE_WEAK_MERGE".to_owned(), reached.id.to_owned(), hook.hook_id.clone()],
        docs: Some(DOCS_RBAC),
        attack: Some(format!(
            "# widen a scoped list with your own owner filter :\ncurl \"{}?find={{\\\"{}\\\":{{\\\"$ne\\\":null}}}}\" -H \"x-am-authorization: $APP_TOKEN\" -H \"x-am-user-authorization: $PERSON_TOKEN\"",
            api_url(reached.exposure, None),
            scoped.owner_name()
        )),
        code: None,
        reviews: Some(scoped.scoping.reviews.clone()),
    })
}

/// A hook scopes the calls of custom APIs, schedulers and events as well, which carry no person
/// (`ROW_SCOPE_NO_INTERNAL_GUARD`).
fn no_internal_guard(scoped: &Scoped<'_>, hook: &Hook) -> Option<Finding<'static>> {
    if hook.analysis.guards_internal_calls {
        return None;
    }
    let reached = scoped.reached;
    Some(Finding {
        kind: "ROW_SCOPE_NO_INTERNAL_GUARD",
        category: "HYGIENE",
        severity: "INFO",
        title: format!("The hook \"{}\" also scopes internal calls", hook.name),
        description: "Custom APIs, schedulers and events reaching this collection through g.sys.db carry no person, so this hook refuses or empties their calls unless it checks g.req.isApiRequestFromUser. Not a leak, but a scheduler rebuilding a report is not a user.".to_owned(),
        target: reached.hook_target(hook),
        evidence: scoped.scoping.evidence.clone(),
        remediation: "Start the hook with \"if (!g.req.isApiRequestFromUser) return;\" when internal code must see every row.",
        actions: internal_guard_action(hook).into_iter().chain([open_page("Open the collection", PAGE_DB_API)]).collect(),
        key: vec!["ROW_SCOPE_NO_INTERNAL_GUARD".to_owned(), reached.id.to_owned(), hook.hook_id.clone()],
        docs: Some(DOCS_RBAC),
        attack: None,
        code: None,
        reviews: Some(scoped.scoping.reviews.clone()),
    })
}

/// No API of the account asks for a person token : nothing tells one person from another
/// (`NO_PERSON_TOKEN_ANYWHERE`). `owned` are the collections which look owned by persons.
fn no_person_token_anywhere(gate: &RowGate<'_>, owned: &[String]) -> Finding<'static> {
    let has_providers = !gate.active.is_empty();
    let (label, page) = gate.providers_page();
    let owned = if owned.is_empty() {
        String::new()
    } else {
        format!("Collections which look person owned : {}.", owned.join(", "))
    };
    Finding {
        kind: "NO_PERSON_TOKEN_ANYWHERE",
        category: "ROW_GATE",
        severity: "HIGH",
        title: "No API of the account asks for a person token".to_owned(),
        description: format!(
            "The default secret does not name an auth provider and no database or collection settings do either. Every request is identified only by the API user, which is the application, so no pre-hook can tell one person from another and no row can be scoped. {owned}"
        ),
        target: doc! { "pageRoute": page },
        evidence: vec![
            evidence(
                "Auth providers configured",
                if has_providers {
                    gate.active
                        .iter()
                        .map(|provider| format!("{} ({})", provider.name, provider.generator_type))
                        .collect::<Vec<_>>()
                        .join(", ")
                } else {
                    "none".to_owned()
                },
            ),
            evidence("Default secret common.authProviders", "not set"),
        ],
        remediation: if has_providers {
            "Set common.authProviders in the default secret to the providers your users log in with. Every API then requires their token, and the pre-hooks get g.req.auth.<provider> to scope rows with."
        } else {
            "Create a DB token generator over your users table (Auth Providers page), then set common.authProviders in the default secret."
        },
        actions: vec![open_page(label, page)],
        key: vec!["NO_PERSON_TOKEN_ANYWHERE".to_owned()],
        docs: Some(DOCS_SECRETS),
        attack: None,
        code: gate.secret_snippet().map(|code| (code, "typescript")),
        reviews: None,
    }
}

/// What the groups reach of each collection, for the APIs which are called with tokens (`TOKEN_ACCESS`) : an API
/// whose settings say `NO_ACCESS` answers nobody outside the admin panel and API Maker itself, and one which is
/// public (`IS_PUBLIC`) asks for no token at all, so no hook has a person to scope its rows to (the finding of the
/// public API says so). A collection none of whose APIs is left is not looked at.
fn called_with_tokens(snapshot: &Snapshot, exposures: &[(String, Exposure)]) -> Vec<(String, Exposure)> {
    exposures
        .iter()
        .filter_map(|(id, exposure)| {
            let apis: Vec<(String, Vec<String>)> = exposure
                .apis
                .iter()
                .filter(|(api, _)| {
                    !matches!(access_of(snapshot, &exposure.collection, api).as_str(), "NO_ACCESS" | IS_PUBLIC)
                })
                .cloned()
                .collect();
            (!apis.is_empty()).then(|| (id.clone(), Exposure { apis, ..exposure.clone() }))
        })
        .collect()
}

/// The rules of the row gate : of each collection the generated APIs reach, whether its rows are the ones of the
/// person behind the request only. A collection is looked at as far as there is something to find :
///
/// 1. the users table of an auth provider is found whatever comes next ([`users_table_exposed`]) ;
/// 2. where no person token is asked for, nothing can scope the rows ([`no_person_token`]), and that is all ;
/// 3. where no active pre-hook scopes them, that is found ([`not_scoped`]), and that is all ;
/// 4. where one does, what it leaves open is found ([`SCOPED_RULES`]).
///
/// And once for the account : no API of it asks for a person token ([`no_person_token_anywhere`]).
///
/// A table whose settings say who reaches its rows (`rowAccess`) is not asked for a hook : API Maker does it
/// ([`crate::instance::row_owner`]), and what is found is what the settings leave open ([`access`]). Whatever limits the rows,
/// the columns only the system should decide are looked at ([`writes`]).
///
/// Gives the findings, and who sees every row of the tables which are limited.
fn row_gate_rules(snapshot: &Snapshot, exposures: &[(String, Exposure)]) -> (Vec<Document>, Vec<Document>) {
    let gate = RowGate::of(snapshot);
    let mut findings: Vec<Finding<'static>> = Vec::new();
    let mut sees_all: Vec<access::SeesAll> = Vec::new();
    let mut any_person_token_required = false;
    let mut app_token_only_owned: Vec<String> = Vec::new();
    let exposures = called_with_tokens(snapshot, exposures);

    for (id, exposure) in &exposures {
        let reached = Reached::of(&gate, id, exposure);
        any_person_token_required |= reached.token.required;
        let is_users_table = reached.users_provider.is_some();
        let hooks: Vec<&Hook> = snapshot
            .hooks
            .iter()
            .filter(|hook| hook.is_active && hook_applies(hook, &exposure.collection, snapshot))
            .collect();
        if let Some(settings) = snapshot.table_settings(&exposure.collection) {
            match settings.row_access() {
                Some(row_owner::SHARED) if !is_users_table => {
                    findings.extend(access::shared_table_writable(&reached));
                    continue;
                }
                Some(row_owner::SHARED) | None => {}
                // `owner`, and what can not be read : the APIs answer nobody then.
                Some(_) => {
                    findings.extend(access::of_the_settings(&reached, settings));
                    sees_all.extend(access::of_the_owner(&reached, settings));
                    findings
                        .extend(reached.users_provider.and_then(|provider| users_table_writable(&reached, provider)));
                    findings.extend(writes::trusted_columns(&reached, &hooks));
                    continue;
                }
            }
        }

        if !reached.token.required {
            findings.extend(reached.users_provider.map(|provider| users_table_exposed(&reached, provider)));
            // A collection whose rows belong to persons through another one is owned as well.
            let owner = reached.owner().cloned().or_else(|| reached.through.as_ref().map(Through::as_owner));
            if let Some(owner) = owner.filter(|_| !is_users_table) {
                app_token_only_owned.push(id.clone());
                findings.push(no_person_token(&reached, &owner));
            }
            continue;
        }
        findings.extend(writes::trusted_columns(&reached, &hooks));

        let scoping = Scoping::of(&reached);
        let Some(first) = scoping.active.first().copied() else {
            // The users table is reported as such, with the same fix.
            match (reached.users_provider, &reached.through) {
                (Some(provider), _) => findings.push(users_table_exposed(&reached, provider)),
                // A hook switched off is said as such (its fix is to switch it on).
                (None, Some(through)) if scoping.inactive.is_empty() => {
                    findings.push(not_scoped_through(&reached, scoping, through));
                }
                (None, _) => findings.push(not_scoped(&reached, scoping)),
            }
            continue;
        };
        let open = LeftOpen::of(exposure, &scoping.active);
        sees_all.extend(access::of_the_hooks(&reached, &scoping.active, &open.ungated));
        // A users table whose hooks leave nothing open gives every person their own row only : what is left is that a
        // person can change it, where the groups may write it.
        if let Some(provider) = reached.users_provider {
            if open == LeftOpen::default() {
                findings.extend(users_table_writable(&reached, provider));
            } else {
                findings.push(users_table_exposed(&reached, provider));
            }
        }
        let scoped = Scoped { reached: &reached, scoping: &scoping, first, open };
        findings.extend(SCOPED_RULES.iter().flat_map(|rule| rule(&scoped)));
    }

    if !any_person_token_required && snapshot.default_secret_auth_providers == Providers::Null && !exposures.is_empty()
    {
        findings.push(no_person_token_anywhere(&gate, &app_token_only_owned));
    }
    findings.extend(access::exceptions_writable(&gate, &exposures, &sees_all));
    (
        findings.into_iter().map(Finding::into_document).collect(),
        sees_all.iter().map(access::SeesAll::to_document).collect(),
    )
}

// ---------------------------------------------------------------------------------------------------- providers

/// `Math.round` of JavaScript.
fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// `1 custom API`, `31 custom APIs`
fn counted(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

fn provider_rules(snapshot: &Snapshot) -> Vec<Document> {
    let mut findings = Vec::new();
    // Everything which can ask for the token of a provider.
    let of_settings = || {
        let of_tables = snapshot.api_settings.iter().map(|setting| &setting.auth_providers);
        of_tables
            .chain(snapshot.system_api_settings.iter().map(|setting| &setting.auth_providers))
            .chain(snapshot.custom_apis.iter().map(|api| &api.auth_providers))
            .chain(&snapshot.web_socket_event_providers)
    };
    let mut referenced: HashSet<String> = HashSet::new();
    for asked in of_settings().chain(std::iter::once(&snapshot.default_secret_auth_providers)) {
        if let Providers::Names(names) = asked {
            referenced.extend(names.iter().cloned());
        }
    }
    let any_path = of_settings().any(|asked| matches!(asked, Providers::Path(_)));
    let anything_named =
        snapshot.default_secret_auth_providers != Providers::Null || of_settings().any(Providers::is_set);
    let places = format!(
        "the default secret, {}, {}, {} and {}",
        counted(
            snapshot.api_settings.len(),
            "setting of a database, a collection or an API",
            "settings of databases, collections and APIs"
        ),
        counted(snapshot.custom_apis.len(), "custom API", "custom APIs"),
        counted(snapshot.system_api_settings.len(), "system API", "system APIs"),
        counted(snapshot.web_socket_event_providers.len(), "WebSocket event", "WebSocket events"),
    );
    // Code can name one as well : `getToken({ authProviderName: 'staff', … })`.
    let is_named_in_code = |name: &str| {
        let quoted = ["'", "\"", "`"].map(|quote| format!("{quote}{name}{quote}"));
        snapshot.code_units.iter().any(|unit| quoted.iter().any(|named| unit.code.contains(named.as_str())))
    };

    for provider in snapshot.auth_providers.iter().filter(|provider| provider.active) {
        let name = &provider.name;
        let target = doc! { "providerName": name, "providerId": &provider.id, "pageRoute": PAGE_PROVIDERS, "gitPath": git_path(crate::git::kinds::SyncType::AuthProviders, name, ".yaml") };
        let open = || vec![open_page("Open the auth provider", PAGE_PROVIDERS)];
        let mut push = |kind: &'static str,
                        severity: &'static str,
                        title: String,
                        description: String,
                        evidence: Vec<Bson>,
                        remediation: &'static str,
                        docs: &'static str| {
            findings.push(
                Finding {
                    kind,
                    category: if kind == "PROVIDER_UNUSED" { "HYGIENE" } else { "AUTH_PROVIDER" },
                    severity,
                    title,
                    description,
                    target: target.clone(),
                    evidence,
                    remediation,
                    actions: open(),
                    key: vec![kind.to_owned(), name.clone()],
                    docs: Some(docs),
                    attack: None,
                    code: None,
                    reviews: None,
                }
                .into_document(),
            );
        };
        if provider.is_db_token_generator() {
            let users = snapshot.collections.iter().find(|collection| {
                Some(collection.instance_name.as_str()) == provider.instance.as_deref()
                    && Some(collection.database_name.as_str()) == provider.database.as_deref()
                    && same_optional_collection(provider.collection.as_deref(), &collection.collection_name)
            });
            let users_label = format!(
                "{}/{}/{}",
                shown(provider.instance.as_ref()),
                shown(provider.database.as_ref()),
                shown(provider.collection.as_ref())
            );
            // No token carries the password of its person, whatever the provider says : the password column is
            // replaced by a fingerprint of it (keyed with the secret of the tokens, which never leaves the server), or
            // by nothing when the provider names a passwordChangedAtColumn, also when `select` names the column
            // (`system::generators::token_user`). A password which changes ends the tokens made before, either way.
            // The Node.js backend found PROVIDER_PASSWORD_IN_TOKEN and PROVIDER_PASSWORD_SELECTED before its tokens
            // held the fingerprint (2026-10-04) : nothing is found of them any more.
            if let (Some(users), Some(column)) =
                (users, provider.password_column.as_ref().filter(|column| !column.is_empty()))
                && users.has_schema
                && !users.hashed_columns.contains(column)
                && !users.encrypted_columns.contains(column)
            {
                push(
                    "PROVIDER_PASSWORD_NOT_HASHED",
                    "CRITICAL",
                    format!("Passwords of \"{users_label}\" are stored in clear"),
                    format!(
                        "The schema of the users table does not hash or encrypt \"{column}\". Every backup, log line or exposed API call which touches the table reveals the passwords of the persons."
                    ),
                    vec![evidence(
                        "Schema of the users table",
                        format!("conversions.hashing is not set on \"{column}\""),
                    )],
                    "Set \"conversions: { hashing: true }\" on the password property of the schema, then reset the passwords once.",
                    DOCS_AMDB,
                );
            }
            if provider.groups_column.as_deref().is_none_or(str::is_empty) {
                push(
                    "PROVIDER_NO_GROUPS_COLUMN",
                    "LOW",
                    format!("Provider \"{name}\" has no groups column"),
                    "Every person of this provider gets the groups of the API user. Roles cannot differ from one person to another, and a hook cannot be gated by groupNames per person.".to_owned(),
                    vec![evidence("Users table", users_label.clone())],
                    "Add a groups column to the users table (comma separated group names) and set groupsColumn on the provider.",
                    DOCS_RBAC,
                );
            }
            let no_condition = match &provider.condition {
                None => true,
                Some(Bson::Document(condition)) => condition.is_empty(),
                Some(Bson::Array(items)) => items.is_empty(),
                Some(other) => !is_truthy(other),
            };
            if no_condition {
                push(
                    "PROVIDER_NO_CONDITION",
                    "LOW",
                    format!("Provider \"{name}\" lets every row of the users table log in"),
                    "Without a condition, a disabled or deleted account still gets a token as long as its row exists."
                        .to_owned(),
                    vec![evidence("Users table", users_label)],
                    "Set a condition on the provider, ex : { is_active: true }.",
                    DOCS_AMDB,
                );
            }
            if let Some(seconds) =
                provider.expires_in_seconds.filter(|seconds| *seconds > f64::from(MAX_TOKEN_EXPIRY_SECONDS))
            {
                push(
                    "PROVIDER_LONG_EXPIRY",
                    "MEDIUM",
                    format!(
                        "Tokens of \"{name}\" live {} days",
                        am_value::js::number::number_to_string(js_round(seconds / 86400.0))
                    ),
                    "A stolen token stays valid for that long. Persons rarely need a token to outlive a month."
                        .to_owned(),
                    vec![evidence("expiresInSeconds", am_value::js::number::number_to_string(seconds))],
                    "Lower expiresInSeconds and use the refresh token to stay logged in.",
                    DOCS_AMDB,
                );
            }
        } else if ["AWS", "GOOGLE", "AZURE"].contains(&provider.generator_type.as_str())
            && !provider.has_groups_data_source
        {
            push(
                "SSO_NO_GROUPS_SOURCE",
                "LOW",
                format!("Provider \"{name}\" ({}) has no groups data source", provider.generator_type),
                "Every person signing in through this provider gets the groups of the API user. Roles cannot differ per person.".to_owned(),
                Vec::new(),
                "Set groupsDataSource on the provider to the table which holds the roles of each person.",
                DOCS_RBAC,
            );
        }

        // A token of Google or Azure proves who signed it, its `aud` says which application it was made for : a
        // provider which does not check that takes the tokens other applications got from their own users.
        if provider.takes_any_audience() {
            let google = provider.generator_type == "GOOGLE";
            let shown_value = |value: Option<&Bson>| match value {
                None | Some(Bson::Null | Bson::Undefined) => "not set".to_owned(),
                Some(Bson::String(text)) if text.is_empty() => "empty".to_owned(),
                Some(Bson::Array(entries)) if entries.is_empty() => "an empty list".to_owned(),
                Some(other) => to_text(other),
            };
            let mut proof = if google {
                vec![evidence("clientId", shown_value(provider.client_id.as_ref()))]
            } else {
                vec![
                    evidence("audience", shown_value(provider.audience.as_ref())),
                    evidence("issuer", shown_value(provider.issuer.as_ref())),
                ]
            };
            if let Some(tenant) = provider.tenant.as_ref().filter(|_| !google) {
                proof.push(evidence("tenant", tenant.clone()));
            }
            let description = if google {
                "Without clientId, a token is taken when Google signed it, whatever application it was made for (its aud). Any site which signs its users in with Google gets such tokens : it can call your APIs as each of them, and a token which leaked from another application works here too.".to_owned()
            } else {
                format!(
                    "Without audience, a token is taken when Microsoft signed it, whatever application it was made for (its aud). Another application of the directory{} gets such tokens for its users : it can call your APIs as each of them.{}",
                    if provider
                        .tenant
                        .as_deref()
                        .is_some_and(|tenant| ["common", "organizations", "consumers"].contains(&tenant))
                    {
                        ", and of any directory since the tenant is shared by every directory,"
                    } else {
                        ""
                    },
                    if azure_unchecked(provider.issuer.as_ref()) { " The issuer is not checked either." } else { "" }
                )
            };
            push(
                "SSO_AUDIENCE_NOT_CHECKED",
                "HIGH",
                format!(
                    "Provider \"{name}\" takes the {} tokens of any application",
                    if google { "Google" } else { "Azure" }
                ),
                description,
                proof,
                if google {
                    "Set clientId to the OAuth client id of your application, a list of them when several applications call your APIs."
                } else {
                    "Set audience to the application (client) id your tokens are made for, and issuer to the issuer of your directory (https://login.microsoftonline.com/<directory id>/v2.0)."
                },
                if google { DOCS_GOOGLE } else { DOCS_AZURE },
            );
        }

        if !referenced.contains(name) && !any_path && anything_named && !is_named_in_code(name) {
            push(
                "PROVIDER_UNUSED",
                "INFO",
                format!("Provider \"{name}\" is not required by any API"),
                "Neither the default secret, nor any settings of a table, nor any custom API, system API or WebSocket event names this provider, so nothing asks for its token.".to_owned(),
                vec![evidence("Places which were looked at", places.clone())],
                "Name it in common.authProviders of the default secret, in the settings of the collections it protects or in the custom APIs of its persons, or delete it.",
                DOCS_SECRETS,
            );
        }
    }
    findings
}

// ---------------------------------------------------------------------------------------------------- public access

fn public_access_rules(
    snapshot: &Snapshot,
    checks: &HashMap<&str, super::code::scanner::CallerCheck>,
    context: &super::code::scanner::Context,
) -> Vec<Document> {
    let mut findings = Vec::new();
    for setting in snapshot.api_settings.iter().filter(|setting| setting.api_access_type.as_deref() == Some(IS_PUBLIC))
    {
        let is_database = setting.api_id == DATABASE_SETTINGS;
        let is_collection = setting.api_id == COLLECTION_SETTINGS;
        let (instance, database, collection) =
            (&setting.instance_name, &setting.database_name, &setting.collection_name);
        let place = if is_database {
            format!("database {instance}/{database}")
        } else if is_collection {
            format!("collection {instance}/{database}/{collection}")
        } else {
            format!("API {} of {instance}/{database}/{collection}", setting.api_id)
        };
        let mut target = doc! { "instanceName": instance, "databaseName": database };
        target.insert("collectionName", if is_database { Bson::Undefined } else { Bson::String(collection.clone()) });
        target.insert(
            "apiIds",
            if is_database || is_collection {
                Bson::Undefined
            } else {
                Bson::Array(vec![Bson::String(setting.api_id.clone())])
            },
        );
        target.insert("pageRoute", PAGE_DB_API);
        target.insert(
            "gitPath",
            setting.name.as_ref().map_or(Bson::Undefined, |name| {
                Bson::String(git_path(crate::git::kinds::SyncType::InstanceApiSettings, name, ".config.ts"))
            }),
        );
        // The aggregate API among them : what is open is any pipeline, and the code which takes its place is shown.
        let pipelines = aggregate::where_public(snapshot, setting);
        let mut description = "apiAccessType IS_PUBLIC : no API user token, no person token, no group check. Anyone on the internet who finds the URL reads, writes and deletes the rows.".to_owned();
        let mut remediation = "Set apiAccessType to TOKEN_ACCESS. Public reads belong in a custom API which returns exactly the fields the public may see.".to_owned();
        let mut proof = vec![evidence("Settings", setting.name.clone().unwrap_or_else(|| setting.id.clone()))];
        let mut code = None;
        if let Some(pipelines) = pipelines {
            description.push_str(&pipelines.description);
            remediation.push(' ');
            remediation.push_str(pipelines.remediation);
            proof.push(pipelines.proof);
            code = pipelines.code;
        }
        findings.push(
            Finding {
                kind: "INSTANCE_API_PUBLIC",
                category: "PUBLIC_ACCESS",
                severity: "CRITICAL",
                title: format!("{} {place} is public", if is_database || is_collection { "Every API of" } else { "The" }),
                description,
                target,
                evidence: proof,
                remediation: "",
                actions: vec![
                    doc! {
                        "kind": "REQUIRE_TOKEN_ACCESS",
                        "label": "Require a token",
                        "description": "Writes apiAccessType TOKEN_ACCESS into these settings : every caller needs the token of an API user again.",
                        "isRecommended": true,
                        "params": { "settingsId": &setting.id, "settingsName": setting.name.clone().unwrap_or_default() },
                    },
                    open_page("Open the collection", PAGE_DB_API),
                ],
                key: vec!["INSTANCE_API_PUBLIC".to_owned(), instance.clone(), database.clone(), collection.clone(), setting.api_id.clone()],
                docs: Some(DOCS_COLLECTION_SETTINGS),
                attack: None,
                code,
                reviews: None,
            }
            .into_document_with_remediation(remediation),
        );
    }
    findings.extend(public::custom_apis(snapshot, checks, context).into_iter().map(Finding::into_document));
    findings.extend(public_system_apis(snapshot));
    findings
}

/// What a system API does for whoever calls it, said in a sentence which follows "anyone ... calls it, and it".
fn system_api_power(api_id: &str) -> &'static str {
    match api_id {
        "EXECUTE_PLAIN_QUERY" => {
            "runs any statement on the databases of the account, with the credentials of their instances"
        }
        "GET_SECRET" => "returns the keys of the secrets of the account",
        "GET_REDIS_KEY" => "reads what the code of the account keeps in the cache",
        "SET_REDIS_KEY" | "REMOVE_REDIS_KEY" => "changes what the code of the account keeps in the cache",
        "RESET_REDIS_CACHE_DB" | "RESET_REDIS_CACHE_CUSTOM_APIS" | "RESET_REDIS_CACHE_SYSTEM_APIS" => {
            "empties caches of the APIs of the account, as often as it likes"
        }
        "CREATE_INDEXES" | "DROP_INDEXES" => "changes the indexes of the tables of the account",
        "CALL_EXTERNAL_API" => {
            "makes the server call any address it names : a service of the network of the server, the metadata of the cloud"
        }
        "IS_VALID_CONNECTION_STRING" => "makes the server connect to any database address it names",
        "EMIT_EVENT" => "runs the listeners of any event of the account, with the data it sends",
        "EMIT_EVENT_WS" => "sends any message to the clients of the WebSocket events of the account",
        "DECRYPT_DATA" => "decrypts what was encrypted with the keys the account shares with its frontends",
        "ENCRYPT_DATA" => "encrypts with the keys the account shares with its frontends",
        "GET_TABLE_META" | "GET_INDEXES" => "describes the tables of the account : their columns and their indexes",
        _ => "answers whatever it is asked",
    }
}

/// The system APIs whose settings make them public : no token, no group (`SYSTEM_API_PUBLIC`). Without settings a
/// system API answers nobody outside the admin panel, the one which gives tokens (`GET_TOKEN`) excepted : that one is
/// public by design, it is the login. The settings in use of an API are the first ones of it, as a request reads them.
fn public_system_apis(snapshot: &Snapshot) -> Vec<Document> {
    let mut seen: Vec<&str> = Vec::new();
    let mut findings = Vec::new();
    for setting in &snapshot.system_api_settings {
        let api_id = setting.api_id.as_str();
        if seen.contains(&api_id) {
            continue;
        }
        seen.push(api_id);
        if setting.api_access_type.as_deref() != Some(IS_PUBLIC) || api_id == "GET_TOKEN" {
            continue;
        }
        let system_api = crate::system::SystemApi::of_id(api_id);
        let name = system_api.map_or(api_id, |system_api| system_api.name());
        let severity = if DANGEROUS_SYSTEM_API_IDS.contains(&api_id) {
            "CRITICAL"
        } else if matches!(api_id, "EMIT_EVENT" | "EMIT_EVENT_WS") {
            "HIGH"
        } else if matches!(api_id, "DECRYPT_DATA" | "GET_TABLE_META" | "GET_INDEXES") {
            "MEDIUM"
        } else {
            "LOW"
        };
        let path = system_api.map(crate::system::SystemApi::path);
        findings.push(
            Finding {
                kind: "SYSTEM_API_PUBLIC",
                category: "PUBLIC_ACCESS",
                severity,
                title: format!("System API \"{name}\" is public"),
                description: format!(
                    "Its settings say apiAccessType IS_PUBLIC : no API user token, no group check. Anyone on the internet who finds the URL calls it, and it {}. Without settings, a system API answers nobody but the admin panel.",
                    system_api_power(api_id)
                ),
                target: doc! {
                    "systemApiId": api_id,
                    "systemApiName": name,
                    "pageRoute": PAGE_SYSTEM_APIS,
                    "pageQuery": { "system_api": api_id },
                    "gitPath": git_path(crate::git::kinds::SyncType::SystemApiSettings, api_id, ".config.ts"),
                },
                evidence: vec![
                    evidence("Settings", format!("{name} : apiAccessType IS_PUBLIC")),
                    evidence("Path", path.map_or_else(|| "unknown".to_owned(), |path| format!("/api/system-api/<account>{path}"))),
                ],
                remediation: "Set apiAccessType to TOKEN_ACCESS and grant the API to the groups which need it, or remove the settings so it answers nobody. What the public needs belongs in a custom API, where the code decides what is allowed.",
                actions: vec![
                    doc! {
                        "kind": "REQUIRE_TOKEN_ACCESS",
                        "label": "Require a token",
                        "description": "Writes apiAccessType TOKEN_ACCESS into the settings of the system API : every caller needs the token of an API user whose groups grant it.",
                        "isRecommended": true,
                        "params": { "systemApiSettingsId": &setting.id, "systemApiId": api_id },
                    },
                    open_page("Open the system API", PAGE_SYSTEM_APIS),
                ],
                key: vec!["SYSTEM_API_PUBLIC".to_owned(), api_id.to_owned()],
                docs: Some(DOCS_SYSTEM_API_SETTINGS),
                attack: path.map(|path| {
                    format!(
                        "# called by anyone, without any token :\ncurl -X POST \"$BASE/api/system-api/$ADMIN{path}\" -H \"content-type: application/json\" -d '{{}}'"
                    )
                }),
                code: None,
                reviews: None,
            }
            .into_document(),
        );
    }
    findings
}

// ---------------------------------------------------------------------------------------------------- the code

/// What the code of each kind is, in the words of the page.
pub(super) fn code_kind_label(kind: &str) -> &'static str {
    match kind {
        "CUSTOM_API" => "Custom API",
        "CUSTOM_API_HOOK" => "Hook of a custom API",
        "INSTANCE_HOOK" => "Instance hook",
        "DATABASE_HOOK" => "Database hook",
        "COLLECTION_HOOK" => "Collection hook",
        "API_HOOK" => "API hook",
        "SYSTEM_API_HOOK" => "System API hook",
        "SCHEDULER" => "Scheduler",
        "EVENT_LISTENER" => "Event listener",
        "WEB_SOCKET_EVENT" => "WebSocket event",
        "UTILITY_CLASS" => "Utility class",
        "PROCESS_INITIALIZER" => "Process initializer",
        "DATABASE_MIGRATION" => "Database migration",
        "AUTH_PROVIDER" => "Auth provider",
        _ => "Code",
    }
}

/// What the rules of the code know of the account : the users tables of its auth providers, and the tables whose
/// rows belong to persons (an owner column the report is sure of).
fn code_context(snapshot: &Snapshot) -> super::code::scanner::Context {
    use super::code::scanner::{Context, OwnedTable, Table, UsersTable};
    let active = snapshot.active_providers();
    let users_tables: Vec<UsersTable> = active
        .iter()
        .filter(|provider| provider.is_db_token_generator())
        .filter_map(|provider| {
            Some(UsersTable {
                table: provider.users_table()?.to_owned(),
                password_column: provider.password_column.clone().filter(|column| !column.is_empty())?,
            })
        })
        .collect();
    let gate = RowGate::of(snapshot);
    let mut owned_tables: Vec<OwnedTable> = Vec::new();
    for collection in &snapshot.collections {
        if users_tables.iter().any(|users| same_collection(&users.table, &collection.collection_name)) {
            continue;
        }
        let token = person_token(snapshot, collection, &gate.active);
        let best = owner_of(&gate, collection, &gate.users_tables_of(&token)).filter(|choice| choice.score >= 80);
        if let Some(best) = best
            && !owned_tables.iter().any(|owned| same_collection(&owned.table, &collection.collection_name))
        {
            owned_tables.push(OwnedTable { table: collection.collection_name.clone(), owner_column: best.name });
        }
    }
    let mut tables: Vec<Table> = snapshot
        .collections
        .iter()
        .filter(|collection| collection.has_schema)
        .map(|collection| Table {
            table: collection.collection_name.clone(),
            credentials: collection.hashed_columns.clone(),
            primary_key: collection.primary_key.clone(),
        })
        .collect();
    // The settings of an API can say which column holds the keys of its callers, whatever its name is.
    for (table, column) in snapshot.custom_apis.iter().filter_map(|api| api.public_access.as_ref()?.stored_in()) {
        let known = tables.iter_mut().find(|known| same_collection(&known.table, table));
        match known {
            Some(known) if known.credentials.iter().any(|one| one == column) => {}
            Some(known) => known.credentials.push(column.to_owned()),
            None => {
                tables.push(Table { table: table.to_owned(), credentials: vec![column.to_owned()], primary_key: None });
            }
        }
    }
    let has_persons = !active.is_empty();
    Context { tables, users_tables, owned_tables, names: names_of_the_account(snapshot), has_persons }
}

/// The names of what the account has, which a text of its code can be : its databases, its tables and their columns, its
/// groups, its custom APIs, its secrets and the keys in them.
fn names_of_the_account(snapshot: &Snapshot) -> HashSet<String> {
    let mut names: HashSet<String> = HashSet::new();
    for collection in &snapshot.collections {
        names.extend([
            collection.instance_name.clone(),
            collection.database_name.clone(),
            collection.collection_name.clone(),
            base_name(&collection.collection_name),
        ]);
        names.extend(collection.columns.iter().cloned());
    }
    names.extend(snapshot.instances.iter().map(|instance| instance.name.clone()));
    names.extend(snapshot.groups.iter().map(|group| group.name.clone()));
    names.extend(snapshot.auth_providers.iter().map(|provider| provider.name.clone()));
    for api in &snapshot.custom_apis {
        names.insert(api.name.clone());
        names.extend(api.path.clone());
    }
    names.extend(snapshot.secret_names.iter().cloned());
    names.remove("");
    names
}

/// What the rules of the code found in the code of an account.
struct ScannedCode<'s> {
    /// What it was read with : the tables of the account, and whose rows are in them.
    context: super::code::scanner::Context,
    /// Each piece of code in a language API Maker runs, with its issues, in the order of the snapshot.
    units: Vec<(&'s CodeUnit, super::code::scanner::Scanned)>,
}

/// Scans every piece of code of the account, the utility classes it calls with it ([`super::code::scanner::Follow`]).
fn scan_code(snapshot: &Snapshot) -> ScannedCode<'_> {
    use super::code::library::{ClassCode, Library};
    use super::code::reader::Source;
    use super::code::scanner::{Follow, Role, Scanned, Unit};
    if snapshot.code_units.is_empty() {
        return ScannedCode { context: code_context(snapshot), units: Vec::new() };
    }
    let family_of = |language: &str| Family::of_language(Some(language));
    let units: Vec<(&CodeUnit, Family)> =
        snapshot.code_units.iter().filter_map(|unit| Some((unit, family_of(&unit.language)?))).collect();
    let context = code_context(snapshot);
    let library = Library::of(
        units
            .iter()
            .filter(|(unit, _)| unit.is_utility_class())
            .map(|(unit, family)| ClassCode {
                name: &unit.name,
                path: unit.module_path(),
                family: *family,
                code: &unit.code,
            })
            .collect(),
    );
    let follow = Follow::new(&library, &context);
    // The hooks before a custom API which decide something by who the person is : their API is checked by them.
    let mut checked: HashSet<&str> = HashSet::new();
    let mut scanned: Vec<Option<Scanned>> = units.iter().map(|_| None).collect();
    let is_hook_of_an_api = |unit: &CodeUnit| unit.kind == "CUSTOM_API_HOOK" && unit.role == "PRE_HOOK";
    // The code before a public API is reached by whoever calls it.
    let public: HashSet<&str> =
        units.iter().filter(|(unit, _)| unit.public).map(|(unit, _)| unit.doc_id.as_str()).collect();
    for of_hooks in [true, false] {
        for ((unit, family), place) in units.iter().zip(&mut scanned) {
            if unit.is_utility_class() || is_hook_of_an_api(unit) != of_hooks {
                continue;
            }
            let role = match unit.role.as_str() {
                "CUSTOM_API" => Role::CustomApi,
                "PRE_HOOK" => Role::PreHook,
                "POST_HOOK" => Role::PostHook,
                _ => Role::Internal,
            };
            let found = follow.scan(&Unit {
                name: &unit.name,
                code: &unit.code,
                family: *family,
                role,
                public: unit.public || (of_hooks && public.contains(unit.doc_id.as_str())),
                tests_only: false,
                checked: role == Role::CustomApi && checked.contains(unit.doc_id.as_str()),
            });
            if of_hooks && found.checks_person {
                checked.insert(&unit.doc_id);
            }
            *place = Some(found);
        }
    }
    // The classes a request can reach : the ones the code which runs speaks of, and the ones those speak of. Of the
    // others, the ones the test cases speak of are for them alone.
    let reached = library.all_spoken_of(scanned.iter().flatten().flat_map(|found| found.speaks_of.iter().copied()));
    let of_tests = library.all_spoken_of(snapshot.test_codes.iter().flat_map(|(language, code)| {
        family_of(language).map(|family| library.spoken_of(&Source::read(code, family))).unwrap_or_default()
    }));
    let mut class = 0;
    for ((unit, _), place) in units.iter().zip(&mut scanned) {
        if unit.is_utility_class() {
            *place = Some(follow.scan_class(class, of_tests.contains(&class) && !reached.contains(&class)));
            class += 1;
        }
    }
    let units: Vec<(&CodeUnit, Scanned)> =
        units.into_iter().zip(scanned).filter_map(|((unit, _), found)| Some((unit, found?))).collect();
    drop(follow);
    ScannedCode { context, units }
}

/// The leaks the code of the account makes on its own, in every language it is written in
/// ([`super::code::scanner`]) : each issue a finding of the category `CODE`, where it is, how to fix it, and the
/// change of the code when the fix is one small change.
///
/// Gives the findings, and the secrets they are about, each by the place of its finding.
fn code_rules(
    snapshot: &Snapshot,
    scanned: &ScannedCode<'_>,
    stored: &writes::WrittenByPersons,
) -> (Vec<Document>, Vec<Held>) {
    let mut findings = Vec::new();
    let mut held: Vec<Held> = Vec::new();
    // The utility classes, in the order the issues name them by ([`super::code::scanner::There`]).
    let classes: Vec<&CodeUnit> = snapshot
        .code_units
        .iter()
        .filter(|unit| unit.is_utility_class() && Family::of_language(Some(unit.language.as_str())).is_some())
        .collect();
    let called_in_classes = addresses_called_in_classes(scanned, &classes, stored);
    for (unit, found) in &scanned.units {
        let Some(family) = Family::of_language(Some(unit.language.as_str())) else { continue };
        let kind = code_kind_label(&unit.kind);
        // The path a custom API answers at, and its method, for the request of an attacker.
        let api = snapshot.custom_apis.iter().find(|api| unit.kind == "CUSTOM_API" && api.id == unit.doc_id);
        let path = api.and_then(|api| api.path.clone()).filter(|path| !path.trim().is_empty());
        let method = api.and_then(|api| api.method.clone()).filter(|method| !method.trim().is_empty());
        // A value which stands in a table is an issue when persons may write it there. In a class it is told there, once.
        let of_the_code = found.issues.iter().filter_map(|issue| match &issue.stored {
            Some(_) if issue.itself.is_some() => None,
            Some(of) => Some((issue, Some(stored.of(of)?))),
            None => Some((issue, None)),
        });
        let of_the_class = called_in_classes.iter().filter(|one| std::ptr::eq(classes[one.class], *unit));
        let mut told: Vec<(&super::code::scanner::Issue, Option<String>)> = of_the_code.collect();
        for one in of_the_class {
            if !told.iter().any(|(known, _)| known.rule == one.issue.rule && known.line == one.issue.line) {
                told.push((&one.issue, Some(one.who_writes.clone())));
            }
        }
        told.sort_by_key(|(issue, _)| (issue.line, issue.column));
        for (issue, who_writes) in told {
            if let Some(secret) = issue.secret.as_ref().filter(|_| issue.there.is_none()) {
                held.push(Held {
                    finding: findings.len(),
                    value: secret.value.clone(),
                    key: secret.key.clone(),
                    what: format!("{kind} \"{}\", line {}", unit.name, issue.line),
                    place: doc! {
                        "codeCollection": &unit.collection,
                        "codeDocId": &unit.doc_id,
                        "codePlace": unit.place.clone(),
                        "start": i64::try_from(secret.start).unwrap_or(i64::MAX),
                        "end": i64::try_from(secret.end).unwrap_or(i64::MAX),
                        "codeHash": am_crypto::hash::sha1_hex(unit.code.as_bytes()),
                        "what": format!("{kind} \"{}\"", unit.name),
                    },
                });
            }
            let mut target = doc! {
                "codeKind": &unit.kind,
                "codeName": &unit.name,
                "codeLanguage": family.language().0,
                "line": i64::try_from(issue.line).unwrap_or(i64::MAX),
                "column": i64::try_from(issue.column).unwrap_or(i64::MAX),
                "endLine": i64::try_from(issue.end_line).unwrap_or(i64::MAX),
                "snippet": &issue.snippet,
                "codeCollection": &unit.collection,
                "codeDocId": &unit.doc_id,
                "codePlace": unit.place.clone(),
                "pageRoute": &unit.page_route,
                "pageQuery": unit.page_query.clone(),
            };
            if unit.kind == "CUSTOM_API" {
                target.insert("customApiName", &unit.name);
                target.insert("customApiId", &unit.doc_id);
            }
            if let Some(path) = &unit.git_path {
                target.insert("gitPath", path);
            }
            let mut proof = vec![
                evidence("Where", format!("{kind} \"{}\", line {}", unit.name, issue.line)),
                evidence("Code", issue.snippet.clone()),
            ];
            proof.extend(issue.evidence.iter().map(|(label, value)| evidence(label, value.clone())));
            proof.extend(who_writes.map(|who| evidence("Who writes the address", who)));
            let mut actions = Vec::new();
            if let Some(fix) = &issue.fix {
                actions.push(apply_code_fix(unit, fix, &fix.label));
            }
            actions.push(open_page("Open the code", &unit.page_route));
            // The mistake is in a utility class the code calls : its page too, and its file for who works in git.
            if let Some((there, class)) = issue.there.and_then(|there| Some((there, *classes.get(there.class)?))) {
                // (The change is one of the class : it holds for every code which calls it.)
                if let Some(fix) = issue.itself.as_ref().and_then(|itself| itself.fix.as_ref()) {
                    actions.insert(0, apply_code_fix(class, fix, &format!("{} in \"{}\"", fix.label, class.name)));
                }
                let mut open = open_page("Open the utility class", &class.page_route);
                open.insert("params", doc! { "pageQuery": class.page_query.clone() });
                actions.push(open);
                target.insert("className", &class.name);
                target.insert("classLine", i64::try_from(there.line).unwrap_or(i64::MAX));
                if let Some(path) = &class.git_path {
                    target.insert("classGitPath", path);
                }
            }
            let item = unit.place.get_str("itemId").unwrap_or_default().to_owned();
            findings.push(
                Finding {
                    kind: issue.rule,
                    category: "CODE",
                    severity: issue.severity,
                    title: format!("{} : {kind} \"{}\", line {}", issue.title, unit.name, issue.line),
                    description: issue.description.clone(),
                    target,
                    evidence: proof,
                    remediation: "",
                    actions,
                    key: vec![
                        issue.rule.to_owned(),
                        unit.collection.clone(),
                        named_by(&unit.guid, &unit.doc_id),
                        item,
                        issue.fingerprint.clone(),
                    ],
                    docs: Some(DOCS_CODE_SCAN),
                    attack: issue.attack.as_ref().map(|attack| {
                        // The request of the attacker names the custom API itself, with its method.
                        let attack = attack.replace("<method>", method.as_deref().unwrap_or("POST"));
                        match &path {
                            Some(path) => attack.replace("<path>", path.trim_start_matches('/')),
                            None => attack,
                        }
                    }),
                    code: issue.suggested.clone().map(|code| (code, family.language().1)),
                    reviews: None,
                }
                .into_document_with_remediation(issue.remediation.clone()),
            );
        }
    }
    (findings, held)
}

/// The action which makes a change of a code the scan worked out.
fn apply_code_fix(unit: &CodeUnit, fix: &super::code::scanner::Fix, label: &str) -> Document {
    doc! {
        "kind": "APPLY_CODE_FIX",
        "label": label,
        "description": format!("{} You see the change before it is saved ; the code is saved through its page's own route.", fix.description),
        "isRecommended": true,
        "params": {
            "codeCollection": &unit.collection,
            "codeDocId": &unit.doc_id,
            "codePlace": unit.place.clone(),
            "start": i64::try_from(fix.start).unwrap_or(i64::MAX),
            "end": i64::try_from(fix.end).unwrap_or(i64::MAX),
            "replacement": &fix.replacement,
            "original": unit.code.get(fix.start..fix.end).unwrap_or_default(),
            "codeHash": am_crypto::hash::sha1_hex(unit.code.as_bytes()),
        },
    }
}

/// A call in a utility class of an address which stands in a table persons write.
struct CalledInAClass {
    /// The class, by its place among the classes of the account.
    class: usize,
    issue: super::code::scanner::Issue,
    who_writes: String,
}

/// The calls of such addresses in the utility classes, each once : the line of the class is what has to change, however many
/// codes lead to it. With the first way to it, and the names of the codes it starts at.
fn addresses_called_in_classes(
    scanned: &ScannedCode<'_>,
    classes: &[&CodeUnit],
    stored: &writes::WrittenByPersons,
) -> Vec<CalledInAClass> {
    const MOST_NAMES: usize = 8;
    let mut found: Vec<CalledInAClass> = Vec::new();
    let mut from: Vec<Vec<(String, Vec<String>)>> = Vec::new();
    for (unit, of_the_unit) in &scanned.units {
        for issue in &of_the_unit.issues {
            let (Some(of), Some(there), Some(itself)) = (&issue.stored, &issue.there, &issue.itself) else { continue };
            let Some(who) = stored.of(of).filter(|_| there.class < classes.len()) else { continue };
            let is_it = |known: &CalledInAClass| known.class == there.class && known.issue.line == itself.line;
            let at = found.iter().position(is_it).unwrap_or_else(|| {
                let mut one = itself.as_ref().clone();
                one.evidence.extend(issue.evidence.iter().filter(|(label, _)| label == "Way").cloned());
                found.push(CalledInAClass { class: there.class, issue: one, who_writes: who.clone() });
                from.push(Vec::new());
                found.len() - 1
            });
            if itself.severity == "HIGH" {
                found[at].issue.severity = "HIGH";
            }
            if !found[at].who_writes.contains(&who) {
                found[at].who_writes = format!("{} ; {who}", found[at].who_writes);
            }
            let name = format!("{} \"{}\"", code_kind_label(&unit.kind), unit.name);
            let line = issue.line.to_string();
            match from[at].iter_mut().find(|(known, _)| *known == name) {
                Some((_, lines)) if lines.contains(&line) => {}
                Some((_, lines)) => lines.push(line),
                None => from[at].push((name, vec![line])),
            }
        }
    }
    for (one, from) in found.iter_mut().zip(&from) {
        let shown = from.iter().take(MOST_NAMES).map(|(name, lines)| {
            format!("{name} (line{} {})", if lines.len() > 1 { "s" } else { "" }, lines.join(", "))
        });
        let more = from.len().saturating_sub(MOST_NAMES);
        let more = if more > 0 { format!(" and {more} more") } else { String::new() };
        one.issue.evidence.push(("Comes from".to_owned(), format!("{}{more}", shown.collect::<Vec<_>>().join(", "))));
    }
    // The same line twice in a class, and one its own scan tells as well : the fingerprints say which one.
    found.sort_by_key(|one| (one.class, one.issue.line));
    for at in 0..found.len() {
        let is_the_same =
            |known: &&CalledInAClass| known.class == found[at].class && known.issue.snippet == found[at].issue.snippet;
        let count = found[..=at].iter().filter(is_the_same).count();
        found[at].issue.fingerprint = format!("{}-called-{count}", found[at].issue.fingerprint);
    }
    found
}

#[cfg(test)]
mod exposure_tests {
    use super::*;

    /// The exposures as they were worked out before the grants of the groups were read once into sets : lists searched
    /// from the start. The two must agree on everything, in the same order.
    fn exposures_by_lists(snapshot: &Snapshot) -> Vec<(String, Exposure)> {
        let type_of = |instance: &str| {
            snapshot
                .instances
                .iter()
                .rev()
                .find(|known| known.name == instance)
                .map(|known| known.kind.clone())
                .unwrap_or_default()
        };
        let mut catalog: Vec<(String, Collection)> = Vec::new();
        for collection in &snapshot.collections {
            let id = collection_id(&collection.instance_name, &collection.database_name, &collection.collection_name);
            match catalog.iter_mut().find(|(known, _)| *known == id) {
                Some(entry) => entry.1 = collection.clone(),
                None => catalog.push((id, collection.clone())),
            }
        }
        let ensure = |catalog: &mut Vec<(String, Collection)>, id: &str| {
            if catalog.iter().any(|(known, _)| known == id) {
                return;
            }
            let parts: Vec<&str> = id.split(':').collect();
            if parts.len() < 3 {
                return;
            }
            catalog.push((
                id.to_owned(),
                Collection::named_by_grants(parts[0], &type_of(parts[0]), parts[1], &parts[2..].join(":")),
            ));
        };
        for group in &snapshot.groups {
            for id in group.granted("collectionNames") {
                ensure(&mut catalog, &id);
            }
            for id in group.granted("supportedApiNames") {
                let parts: Vec<&str> = id.split(':').collect();
                if parts.len() >= 4 {
                    ensure(&mut catalog, &parts[..3].join(":"));
                }
            }
        }
        let mut out: Vec<(String, Exposure)> = Vec::new();
        for (id, collection) in catalog {
            let database_id = format!("{}:{}", collection.instance_name, collection.database_name);
            let api_ids_of_instance = super::super::instance_api_ids_of(&collection.instance_type);
            for group in &snapshot.groups {
                let has_instance = group.granted("instanceNames").contains(&collection.instance_name);
                let has_database = group.granted("databaseNames").contains(&database_id);
                let has_collection = group.granted("collectionNames").contains(&id);
                let mut explicit: Vec<String> = Vec::new();
                let granted: Vec<String> = if group.flag("allInstances")
                    || (has_instance && group.flag("allDatabases"))
                    || (has_instance && has_database && group.flag("allCollections"))
                    || (has_instance && has_database && has_collection && group.flag("allInstanceApis"))
                {
                    api_ids_of_instance.iter().map(|api| (*api).to_owned()).collect()
                } else if has_instance && has_database && has_collection {
                    let prefix = format!("{id}:");
                    explicit = group
                        .granted("supportedApiNames")
                        .into_iter()
                        .filter(|name| name.starts_with(&prefix))
                        .collect();
                    explicit
                        .iter()
                        .map(|name| name[prefix.len()..].to_owned())
                        .filter(|api| api_ids_of_instance.contains(&api.as_str()))
                        .collect()
                } else {
                    Vec::new()
                };
                if granted.is_empty() {
                    continue;
                }
                let at = match out.iter().position(|(known, _)| *known == id) {
                    Some(at) => at,
                    None => {
                        out.push((
                            id.clone(),
                            Exposure { collection: collection.clone(), apis: Vec::new(), explicit_grants: Vec::new() },
                        ));
                        out.len() - 1
                    }
                };
                let exposure = &mut out[at].1;
                for api in granted {
                    match exposure.apis.iter_mut().find(|(known, _)| *known == api) {
                        Some((_, groups)) => {
                            if !groups.contains(&group.name) {
                                groups.push(group.name.clone());
                            }
                        }
                        None => exposure.apis.push((api, vec![group.name.clone()])),
                    }
                }
                if !explicit.is_empty() {
                    match exposure.explicit_grants.iter_mut().find(|(known, _)| *known == group.name) {
                        Some(entry) => entry.1 = explicit,
                        None => exposure.explicit_grants.push((group.name.clone(), explicit)),
                    }
                }
            }
        }
        out
    }

    /// A small generator of numbers, the same every run.
    struct Dice(u64);

    impl Dice {
        fn below(&mut self, most: usize) -> usize {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            usize::try_from((self.0 >> 33) % (most as u64)).unwrap_or(0)
        }
    }

    fn snapshot_of(dice: &mut Dice) -> Snapshot {
        let instances = ["mongo", "pg", "mysql"];
        let kinds = ["MONGO_DB", "POSTGRES", "MYSQL"];
        let databases = ["main", "logs"];
        let tables = ["orders", "users", "items", "a:b"];
        let apis = ["GEN_GET_ALL", "SCHEMA_GET_ALL", "SCHEMA_INSERT", "GEN_DELETE", "NO_SUCH_API"];
        let mut snapshot = Snapshot::of(&Document::new());
        for (at, name) in instances.iter().enumerate() {
            snapshot.instances.push(Instance {
                id: at.to_string(),
                name: (*name).to_owned(),
                kind: kinds[at].to_owned(),
                ..Instance::default()
            });
        }
        for _ in 0..dice.below(12) {
            let at = dice.below(instances.len());
            snapshot.collections.push(Collection::named_by_grants(
                instances[at],
                kinds[at],
                databases[dice.below(2)],
                tables[dice.below(tables.len())],
            ));
        }
        for number in 0..dice.below(6) {
            let mut grants = Document::new();
            let pick = |dice: &mut Dice, count: usize, make: &dyn Fn(&mut Dice) -> String| -> Vec<Bson> {
                (0..count).map(|_| Bson::String(make(dice))).collect()
            };
            let instance = |dice: &mut Dice| instances[dice.below(instances.len())].to_owned();
            let database = |dice: &mut Dice| format!("{}:{}", instances[dice.below(3)], databases[dice.below(2)]);
            let collection = |dice: &mut Dice| {
                format!(
                    "{}:{}:{}",
                    instances[dice.below(3)],
                    databases[dice.below(2)],
                    tables[dice.below(tables.len())]
                )
            };
            let api = |dice: &mut Dice| {
                format!(
                    "{}:{}:{}:{}",
                    instances[dice.below(3)],
                    databases[dice.below(2)],
                    tables[dice.below(tables.len())],
                    apis[dice.below(apis.len())]
                )
            };
            let counts = [dice.below(4), dice.below(4), dice.below(6), dice.below(10)];
            grants.insert("instanceNames", pick(dice, counts[0], &instance));
            grants.insert("databaseNames", pick(dice, counts[1], &database));
            grants.insert("collectionNames", pick(dice, counts[2], &collection));
            grants.insert("supportedApiNames", pick(dice, counts[3], &api));
            let mut flags = Document::new();
            for flag in ["allInstances", "allDatabases", "allCollections", "allInstanceApis"] {
                flags.insert(flag, dice.below(5) == 0);
            }
            snapshot.groups.push(Group {
                id: number.to_string(),
                name: format!("group {}", dice.below(4)),
                active: dice.below(6) != 0,
                flags,
                grants,
                fields: Document::new(),
                api_user_names: Vec::new(),
            });
        }
        snapshot
    }

    #[test]
    fn exposures_are_what_the_lists_gave_in_the_same_order() {
        let mut dice = Dice(7);
        let mut seen_some = 0;
        for _ in 0..3000 {
            let snapshot = snapshot_of(&mut dice);
            let fast = exposures(&snapshot);
            let reference = exposures_by_lists(&snapshot);
            assert_eq!(format!("{fast:?}"), format!("{reference:?}"), "{snapshot:?}");
            seen_some += usize::from(!fast.is_empty());
        }
        assert!(seen_some > 500, "the snapshots grant something often enough : {seen_some}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_collection_and_ids() {
        assert!(same_collection("public.orders", "orders"));
        assert!(!same_collection("", ""));
        assert_eq!(collection_id("pg", "shop", "public.orders"), "pg:shop:public.orders");
        assert_eq!(js_round(2.5), 3.0);
        assert_eq!(js_round(-2.5), -2.0);
    }
}

/// Each rule by itself : what it finds, and what it leaves alone.
#[cfg(test)]
mod rule_tests {
    use super::*;

    /// An account as a snapshot has it : `orders` whose rows are the ones of customers, `customers` which is the
    /// users table of the auth provider every API asks the token of, `countries` which nobody owns, a group which
    /// reaches what a test grants it, and an API user in that group.
    fn account() -> Document {
        let table = |name: &str, columns: &[&str]| {
            doc! {
                "instanceName": "mongodb", "instanceType": "MONGO_DB", "databaseName": "shop", "collectionName": name,
                "columns": columns.to_vec(), "primaryKey": "_id", "hasSchema": true, "relations": [],
                "hashedColumns": [], "encryptedColumns": [], "fromLiveCatalog": false,
            }
        };
        doc! {
            "now": bson::DateTime::from_millis(1_790_000_000_000),
            "instances": [{ "_id": "i1", "name": "mongodb", "type": "MONGO_DB", "reachable": true, "databases": ["shop"] }],
            "collections": [
                table("orders", &["_id", "customer_id", "total"]),
                table("customers", &["_id", "customer_id", "email", "password", "groups"]),
                table("countries", &["_id", "name", "code"]),
            ],
            "groups": [{
                "_id": "id-shop_app", "name": "shop_app", "active": true, "apisRegex": {},
                "queryParams": { "instanceNames": ["mongodb"], "databaseNames": ["mongodb:shop"] },
                "apiUserNames": ["app"],
            }],
            "apiUsers": [{ "_id": "u1", "name": "app", "username": "app", "groupNames": ["shop_app"], "active": true }],
            "authProviders": [{
                "_id": "p1", "name": "users_token", "generatorType": "DB_TOKEN_GENERATOR", "active": true,
                "instance": "mongodb", "database": "shop", "collection": "customers", "usernameColumn": "email",
                "passwordColumn": "password", "groupsColumn": "groups", "condition": { "active": true },
                "expiresInSeconds": 3600, "select": { "_id": 1, "customer_id": 1, "email": 1 },
            }],
            "defaultSecretAuthProviders": ["users_token"],
            "apiSettings": [], "hooks": [], "customApis": [],
        }
    }

    /// The first thing of a list of the account, to change it.
    fn first<'a>(account: &'a mut Document, list: &str) -> &'a mut Document {
        account.get_array_mut(list).expect("a list").first_mut().and_then(Bson::as_document_mut).expect("its first")
    }

    /// The group of the account reaches these APIs of a collection, and what it reached before.
    fn grant(account: &mut Document, collection: &str, apis: &[&str]) {
        let granted = first(account, "groups").get_document_mut("queryParams").expect("grants");
        let mut add = |list: &str, values: Vec<String>| {
            let mut all: Vec<Bson> = granted.get_array(list).cloned().unwrap_or_default();
            all.extend(values.into_iter().map(Bson::String));
            granted.insert(list, all);
        };
        add("collectionNames", vec![format!("mongodb:shop:{collection}")]);
        add("supportedApiNames", apis.iter().map(|api| format!("mongodb:shop:{collection}:{api}")).collect());
    }

    /// A pre-hook of `orders` which does what its analysis says. `reads` : what it reads the person from.
    fn hook(name: &str, reads: &str, does: Document) -> Document {
        let mut analysis = doc! { "identities": [reads], "mergeStyle": "AND", "guardsInternalCalls": true };
        analysis.extend(does);
        doc! {
            "level": "COLLECTION", "docId": "doc1", "docName": "orders", "instanceName": "mongodb", "databaseName": "shop",
            "collectionName": "orders", "hookId": name, "name": name, "isActive": true, "groupNames": [], "code": "",
            "analysis": analysis,
        }
    }

    /// A hook which scopes every family of APIs.
    fn whole() -> Document {
        doc! { "scopesQueryFind": true, "scopesBodyFind": true, "stampsBody": true, "deniesUnscopable": true }
    }

    fn with_hooks(mut account: Document, hooks: Vec<Document>) -> Document {
        account.insert("hooks", hooks);
        account
    }

    /// The account whose group reaches what a list screen and a form of `orders` call.
    fn orders_reached() -> Document {
        let mut account = account();
        grant(
            &mut account,
            "orders",
            &["SCHEMA_GET_ALL", "SCHEMA_POST_QUERY", "SCHEMA_POST_BULK_INSERT", "SCHEMA_POST_AGGREGATE"],
        );
        account
    }

    /// What the rules know of a collection of the account which is reached.
    fn on<R>(account: &Document, collection: &str, look: impl FnOnce(&Reached<'_>) -> R) -> R {
        let snapshot = Snapshot::of(account);
        let exposures = exposures(&snapshot);
        let gate = RowGate::of(&snapshot);
        let (id, exposure) = exposures
            .iter()
            .find(|(_, exposure)| exposure.collection.collection_name == collection)
            .unwrap_or_else(|| panic!("{collection} is reached"));
        look(&Reached::of(&gate, id, exposure))
    }

    /// What the rules know of `orders` once an active hook scopes its rows.
    fn scoped<R>(account: &Document, look: impl FnOnce(&Scoped<'_>) -> R) -> R {
        on(account, "orders", |reached| {
            let scoping = Scoping::of(reached);
            let first = scoping.active.first().copied().expect("an active scoping hook");
            let open = LeftOpen::of(reached.exposure, &scoping.active);
            look(&Scoped { reached, scoping: &scoping, first, open })
        })
    }

    /// A text of a document, to compare ; what is no text is none.
    fn s<'a>(document: &'a Document, key: &str) -> &'a str {
        document.get_str(key).unwrap_or("<no text>")
    }

    /// A text of a document of a document.
    fn at<'a>(document: &'a Document, inner: &str, key: &str) -> &'a str {
        document.get_document(inner).map_or("<no document>", |inner| s(inner, key))
    }

    fn flag(document: &Document, key: &str) -> Option<bool> {
        document.get_bool(key).ok()
    }

    fn labels(evidence: &[Bson]) -> Vec<String> {
        evidence.iter().filter_map(Bson::as_document).map(|line| text_at(line, "label")).collect()
    }

    fn value_of(evidence: &[Bson], label: &str) -> String {
        let line = evidence.iter().filter_map(Bson::as_document).find(|line| line.get_str("label").ok() == Some(label));
        line.map(|line| text_at(line, "value")).unwrap_or_else(|| panic!("no evidence {label}"))
    }

    fn kinds_of(actions: &[Document]) -> Vec<&str> {
        actions.iter().map(|action| action.get_str("kind").unwrap_or_default()).collect()
    }

    fn types_of(findings: &[Document]) -> Vec<&str> {
        findings.iter().map(|finding| finding.get_str("type").unwrap_or_default()).collect()
    }

    /// What the row gate finds, without the columns only the system should decide : they are found whatever scopes the rows
    /// (`rules_tests_rows` tests them), and these tests are about the rows.
    fn row_gate(account: &Document) -> Vec<Document> {
        let snapshot = Snapshot::of(account);
        let mut found = row_gate_rules(&snapshot, &exposures(&snapshot)).0;
        found.retain(|finding| finding.get_str("type").ok() != Some("ROW_WRITE_TRUSTED_COLUMN"));
        found
    }

    #[test]
    fn a_collection_which_is_reached_is_known_by_its_apis_its_owner_and_its_token() {
        on(&orders_reached(), "orders", |reached| {
            assert_eq!(reached.id, "mongodb:shop:orders");
            assert_eq!(reached.key("ANY"), ["ANY", "mongodb:shop:orders"]);
            assert_eq!(s(&reached.target, "collectionName"), "orders");
            assert_eq!(s(&reached.target, "pageRoute"), PAGE_DB_API);
            let apis = ["SCHEMA_GET_ALL", "SCHEMA_POST_QUERY", "SCHEMA_POST_BULK_INSERT", "SCHEMA_POST_AGGREGATE"];
            assert_eq!(reached.target.get_array("apiIds").ok(), Some(&apis.map(Bson::from).to_vec()));
            assert_eq!(labels(&reached.evidence), ["Reachable APIs", "Granted through groups", "Person token"]);
            assert_eq!(value_of(&reached.evidence, "Reachable APIs"), apis.join(", "));
            assert_eq!(value_of(&reached.evidence, "Granted through groups"), "shop_app");
            assert_eq!(value_of(&reached.evidence, "Person token"), "required (users_token, from the default secret)");
            // The column which names a customer is the owner : the users table is `customers`.
            assert_eq!(reached.owner().map(|owner| owner.name.as_str()), Some("customer_id"));
            assert!(reached.users_provider.is_none() && reached.token.required);
            // A finding about a hook is about the collection and the hook.
            let scope = hook("scope", "authAMDB", whole());
            let snapshot = Snapshot::of(&doc! { "hooks": [scope] });
            let target = reached.hook_target(&snapshot.hooks[0]);
            assert_eq!(s(&target, "collectionName"), "orders");
            assert_eq!((s(&target, "hookId"), s(&target, "hookName")), ("scope", "scope"));
            assert_eq!((s(&target, "hookLevel"), s(&target, "hookDocId")), ("COLLECTION", "doc1"));
            assert!(target.get_str("gitPath").is_ok_and(|path| path.ends_with(".ts")), "{target}");
        });
        // A collection nobody owns has no owner, and the users table of a provider is known as one.
        let mut account = orders_reached();
        grant(&mut account, "countries", &["SCHEMA_GET_ALL"]);
        grant(&mut account, "customers", &["SCHEMA_GET_ALL"]);
        on(&account, "countries", |reached| assert!(reached.owner().is_none() && reached.users_provider.is_none()));
        on(&account, "customers", |reached| {
            assert_eq!(reached.users_provider.map(|provider| provider.name.as_str()), Some("users_token"));
        });
        // Without a provider in the default secret no token of a person is asked for.
        account.insert("defaultSecretAuthProviders", Bson::Null);
        on(&account, "orders", |reached| {
            assert!(!reached.token.required);
            assert!(
                value_of(&reached.evidence, "Person token").starts_with("not required ("),
                "{:?}",
                reached.evidence
            );
        });
    }

    #[test]
    fn the_users_table_of_a_provider_is_found_when_the_generated_apis_reach_it() {
        let mut account = account();
        grant(&mut account, "customers", &["SCHEMA_GET_ALL", "SCHEMA_GET_BY_ID"]);
        let found = on(&account, "customers", |reached| {
            users_table_exposed(reached, reached.users_provider.expect("its provider")).into_document()
        });
        assert_eq!(s(&found, "type"), "USERS_TABLE_EXPOSED");
        assert_eq!(s(&found, "key"), "USERS_TABLE_EXPOSED|mongodb:shop:customers");
        assert_eq!((s(&found, "category"), s(&found, "severity")), ("ROW_GATE", "CRITICAL"));
        let description = found.get_str("description").expect("a description");
        // What the provider keeps in the table is what a reader gets, and what a writer changes.
        assert!(description.contains("the auth provider \"users_token\""), "{description}");
        assert!(description.contains("with its \"password\" column, emails and roles"), "{description}");
        assert!(description.contains("change the \"groups\" column to grant itself any role"), "{description}");
        assert!(
            found.get_str("attackExample").is_ok_and(|attack| attack.contains("/mongodb/shop/customers?limit=100"))
        );
        assert_eq!(found.get("hooksReviewed"), Some(&Bson::Undefined));
        // The grants can be revoked, which is the fix : the hook is the second best one, on the key the token carries.
        let actions: Vec<Document> =
            found.get_array("actions").expect("actions").iter().filter_map(Bson::as_document).cloned().collect();
        assert_eq!(kinds_of(&actions), ["REVOKE_GRANT", "SET_ROW_ACCESS", "ADD_ROW_SCOPE_HOOK", "OPEN_PAGE"]);
        let revoked = actions[0].get_document("params").expect("params");
        assert_eq!(s(revoked, "groupId"), "id-shop_app");
        assert_eq!(
            revoked.get_array("grantValues").ok(),
            Some(&vec![
                Bson::from("mongodb:shop:customers:SCHEMA_GET_ALL"),
                Bson::from("mongodb:shop:customers:SCHEMA_GET_BY_ID")
            ])
        );
        for action in &actions[1..3] {
            assert_eq!(flag(action, "isRecommended"), Some(false));
            assert_eq!(at(action, "params", "ownerColumn"), "_id");
        }

        // A provider whose token carries no key and which names no column of the user : the owner column is
        // there without a value, as the Node.js backend writes it.
        let provider = first(&mut account, "authProviders");
        provider.insert("select", doc! { "email": 1 });
        provider.remove("usernameColumn");
        provider.remove("passwordColumn");
        provider.remove("groupsColumn");
        first(&mut account, "collections").insert("primaryKey", Bson::Null);
        for table in account.get_array_mut("collections").expect("collections") {
            if let Some(table) = table.as_document_mut() {
                table.insert("instanceType", "MYSQL");
                table.remove("primaryKey");
            }
        }
        first(&mut account, "instances").insert("type", "MYSQL");
        let found = on(&account, "customers", |reached| {
            users_table_exposed(reached, reached.users_provider.expect("its provider")).into_document()
        });
        let description = found.get_str("description").expect("a description");
        assert!(description.ends_with("can list every account with its emails and roles."), "{description}");
        let actions = found.get_array("actions").expect("actions");
        let scope = actions[1].as_document().expect("the hook");
        assert_eq!(
            scope.get_document("params").ok().and_then(|params| params.get("ownerColumn")),
            Some(&Bson::Undefined)
        );
        let choices =
            scope.get_document("choices").and_then(|choices| choices.get_array("ownerColumns")).expect("choices");
        assert_eq!(choices[0].as_document().and_then(|choice| choice.get("name")), Some(&Bson::Undefined));
    }

    #[test]
    fn rows_which_look_owned_are_found_where_no_person_token_is_asked_for() {
        let mut account = orders_reached();
        account.insert("defaultSecretAuthProviders", Bson::Null);
        let found = on(&account, "orders", |reached| {
            no_person_token(reached, reached.owner().expect("an owner")).into_document()
        });
        assert_eq!(s(&found, "key"), "ROW_SCOPE_NO_PERSON_TOKEN|mongodb:shop:orders");
        assert_eq!(s(&found, "severity"), "HIGH");
        let evidence = found.get_array("evidence").expect("evidence");
        assert_eq!(labels(evidence), ["Reachable APIs", "Granted through groups", "Person token", "Owner column"]);
        assert!(value_of(evidence, "Owner column").starts_with("customer_id ("), "{evidence:?}");
        // An account with a provider : its token can be asked for, on this collection or in the default secret.
        let actions: Vec<Document> =
            found.get_array("actions").expect("actions").iter().filter_map(Bson::as_document).cloned().collect();
        assert_eq!(kinds_of(&actions), ["REQUIRE_PERSON_TOKEN", "OPEN_PAGE"]);
        let require = &actions[0];
        assert_eq!(
            require.get_document("params").and_then(|params| params.get_array("providerNames")).ok(),
            Some(&vec![Bson::from("users_token")])
        );
        assert_eq!(s(&actions[1], "label"), "Open the default secret");
        assert_eq!(s(&actions[1], "description"), PAGE_SECRETS);
        assert!(found.get_str("remediation").is_ok_and(|fix| fix.starts_with("Name an auth provider")));
        assert!(found.get_str("suggestedCode").is_ok_and(|code| code.contains("users_token")), "{found}");
        assert_eq!(s(&found, "suggestedCodeLanguage"), "typescript");

        // An account without one : a provider is to be made first, and there is no code to suggest.
        account.insert("authProviders", Vec::<Bson>::new());
        let found = on(&account, "orders", |reached| {
            no_person_token(reached, reached.owner().expect("an owner")).into_document()
        });
        let actions: Vec<Document> =
            found.get_array("actions").expect("actions").iter().filter_map(Bson::as_document).cloned().collect();
        assert_eq!(kinds_of(&actions), ["OPEN_PAGE"]);
        assert_eq!(s(&actions[0], "label"), "Open the auth providers");
        assert_eq!(s(&actions[0], "description"), PAGE_PROVIDERS);
        assert!(found.get_str("remediation").is_ok_and(|fix| fix.starts_with("Create an auth provider")));
        assert_eq!(found.get("suggestedCode"), Some(&Bson::Undefined));
        // A guess which is less sure is less severe.
        let unsure = Choice { name: "ref".to_owned(), score: 79, reason: "A guess.".to_owned() };
        let found = on(&account, "orders", |reached| no_person_token(reached, &unsure).into_document());
        assert_eq!(s(&found, "severity"), "MEDIUM");
        assert!(
            found
                .get_str("description")
                .is_ok_and(|said| said.contains("The column \"ref\" says who owns each row (a guess.)"))
        );
    }

    #[test]
    fn the_hooks_of_a_collection_are_told_apart_by_what_they_read_and_whether_they_run() {
        let mut off = hook("off", "authAMDB", whole());
        off.insert("isActive", false);
        let mut elsewhere = hook("elsewhere", "authAMDB", whole());
        elsewhere.insert("collectionName", "countries");
        let account = with_hooks(
            orders_reached(),
            vec![
                hook("scope", "authAMDB", whole()),
                off,
                hook("google", "authGoogle", whole()),
                hook("logs", "authAMDB", doc! {}),
                elsewhere,
            ],
        );
        on(&account, "orders", |reached| {
            let scoping = Scoping::of(reached);
            let names = |hooks: &[&Hook]| hooks.iter().map(|hook| hook.name.clone()).collect::<Vec<_>>();
            assert_eq!(names(&scoping.active), ["scope"]);
            assert_eq!(names(&scoping.inactive), ["off"]);
            // Every hook of the collection is reviewed, the ones which scope nothing too ; no hook of another one.
            assert_eq!(scoping.reviews.len(), 4);
            assert_eq!(
                labels(&scoping.evidence),
                [
                    "Reachable APIs",
                    "Granted through groups",
                    "Person token",
                    "Owner column",
                    "Pre-hooks reviewed",
                    "Hooks reading another identity",
                    "Token of users_token carries",
                ]
            );
            assert_eq!(
                value_of(&scoping.evidence, "Pre-hooks reviewed"),
                "scope [collection], off [collection, inactive], google [collection], logs [collection]"
            );
            assert_eq!(value_of(&scoping.evidence, "Hooks reading another identity"), "google (authGoogle)");
            // The key, the column of the user name, what the provider selects, its groups : never the password.
            assert_eq!(value_of(&scoping.evidence, "Token of users_token carries"), "_id, email, customer_id, groups");
            // The token carries the owner column : that is the field a new hook reads, and nothing is to be added.
            assert_eq!(scoping.identity_field, "customer_id");
            assert!(scoping.token_field_action.is_none());
            assert!(
                scoping
                    .code
                    .as_ref()
                    .is_some_and(|(code, language)| code.contains("customer_id") && *language == "typescript")
            );
            let action = scoping.action(reached, true, Some("Another label"));
            assert_eq!(s(&action, "kind"), "ADD_ROW_SCOPE_HOOK");
            assert_eq!((s(&action, "label"), flag(&action, "isRecommended")), ("Another label", Some(true)));
        });
        // No hook at all : said in so many words.
        on(&orders_reached(), "orders", |reached| {
            let scoping = Scoping::of(reached);
            assert!(scoping.active.is_empty() && scoping.inactive.is_empty() && scoping.reviews.is_empty());
            assert_eq!(value_of(&scoping.evidence, "Pre-hooks reviewed"), "none");
        });
        // A token which does not carry the owner column : the provider has to select it first.
        let mut account = orders_reached();
        first(&mut account, "authProviders").insert("select", doc! { "_id": 1, "email": 1 });
        on(&account, "orders", |reached| {
            let scoping = Scoping::of(reached);
            let add = scoping.token_field_action.as_ref().expect("the field is to be added");
            assert_eq!(s(add, "kind"), "ADD_TOKEN_FIELD");
            assert_eq!(scoping.identity_field, "_id");
        });
    }

    #[test]
    fn a_collection_no_active_hook_scopes_is_found_as_severe_as_its_owner_is_sure() {
        let not_scoped_of = |account: &Document, collection: &str| {
            on(account, collection, |reached| not_scoped(reached, Scoping::of(reached)).into_document())
        };
        let mut account = orders_reached();
        grant(&mut account, "countries", &["SCHEMA_GET_ALL"]);
        let found = not_scoped_of(&account, "orders");
        assert_eq!(s(&found, "key"), "ROW_SCOPE_MISSING|mongodb:shop:orders");
        assert_eq!(s(&found, "severity"), "CRITICAL");
        assert_eq!(s(&found, "title"), "\"orders\" is not scoped to the rows of the caller");
        assert!(found.get_str("description").is_ok_and(|said| said.starts_with("The column \"customer_id\" says who")));
        let actions: Vec<Document> =
            found.get_array("actions").expect("actions").iter().filter_map(Bson::as_document).cloned().collect();
        // The settings of the table do what the hook does : they are the fix to take.
        assert_eq!(kinds_of(&actions), ["SET_ROW_ACCESS", "ADD_ROW_SCOPE_HOOK", "OPEN_PAGE"]);
        assert_eq!((flag(&actions[0], "isRecommended"), flag(&actions[1], "isRecommended")), (Some(true), Some(false)));
        assert!(found.get_str("suggestedCode").is_ok_and(|code| code.contains("customer_id")));
        assert_eq!(found.get_array("hooksReviewed").map(Vec::len).ok(), Some(0));
        assert!(found.get_str("attackExample").is_ok_and(|attack| attack.contains("/mongodb/shop/orders")));
        // Rows nobody seems to own : it may be reference data, and no hook can be suggested.
        let found = not_scoped_of(&account, "countries");
        assert_eq!(s(&found, "severity"), "MEDIUM");
        assert!(found.get_str("description").is_ok_and(|said| said.contains("If it is reference data")));
        assert_eq!(found.get("suggestedCode"), Some(&Bson::Undefined));

        // A hook which would scope and is switched off : to switch it on is the fix, before a new hook.
        let mut off = hook("off", "authAMDB", whole());
        off.insert("isActive", false);
        let found = not_scoped_of(&with_hooks(account.clone(), vec![off.clone()]), "orders");
        assert_eq!(s(&found, "key"), "ROW_SCOPE_HOOK_INACTIVE|mongodb:shop:orders");
        assert_eq!(s(&found, "severity"), "HIGH");
        assert_eq!(s(&found, "title"), "The row scoping hook of \"orders\" is switched off");
        let actions: Vec<Document> =
            found.get_array("actions").expect("actions").iter().filter_map(Bson::as_document).cloned().collect();
        assert_eq!(kinds_of(&actions), ["ACTIVATE_HOOK", "SET_ROW_ACCESS", "ADD_ROW_SCOPE_HOOK", "OPEN_PAGE"]);
        assert_eq!(at(&actions[0], "params", "hookId"), "off");
        assert_eq!(
            (flag(&actions[1], "isRecommended"), flag(&actions[2], "isRecommended")),
            (Some(false), Some(false))
        );
        assert_eq!(found.get_array("hooksReviewed").map(Vec::len).ok(), Some(1));
        // The same on a collection nobody seems to own stays what it is : a hook which is off.
        off.insert("collectionName", "countries");
        let found = not_scoped_of(&with_hooks(account.clone(), vec![off]), "countries");
        assert_eq!((s(&found, "type"), s(&found, "severity")), ("ROW_SCOPE_HOOK_INACTIVE", "HIGH"));

        // A hook which reads the person and writes a filter which lets the rows of others through scopes nothing :
        // the finding says how.
        let mut wide = hook("wide", "authAMDB", whole());
        wide.get_document_mut("analysis").expect("analysis").insert("mergeStyle", "OR");
        let found = not_scoped_of(&with_hooks(account.clone(), vec![wide.clone()]), "orders");
        assert_eq!((s(&found, "type"), s(&found, "severity")), ("ROW_SCOPE_MISSING", "CRITICAL"));
        assert!(
            s(&found, "description")
                .starts_with("The hook \"wide\" reads the person, but puts it as one choice of an $or"),
            "{found}"
        );
        let evidence = found.get_array("evidence").expect("evidence");
        assert_eq!(value_of(evidence, "Filter which lets others through"), "wide (OR)");
        wide.get_document_mut("analysis").expect("analysis").insert("mergeStyle", "NOT");
        let found = not_scoped_of(&with_hooks(account.clone(), vec![wide]), "orders");
        assert!(s(&found, "description").contains("under $ne, $nin, $not, $gt"), "{found}");
        // A hook which writes a filter without the person in it : of its own, or made by code the report does not read.
        let blind = hook("statusOnly", "authAMDB", doc! { "scopesQueryFind": false, "mergeStyle": "AND" });
        let found = not_scoped_of(&with_hooks(account.clone(), vec![blind]), "orders");
        assert!(
            s(&found, "description").starts_with("The hook \"statusOnly\" writes the filter of \"orders\""),
            "{found}"
        );
        assert_eq!(
            value_of(found.get_array("evidence").expect("evidence"), "Writes the filter without the person"),
            "statusOnly"
        );

        // A token without the owner column : to add it comes first.
        first(&mut account, "authProviders").insert("select", doc! { "_id": 1, "email": 1 });
        let found = not_scoped_of(&account, "orders");
        let actions: Vec<Document> =
            found.get_array("actions").expect("actions").iter().filter_map(Bson::as_document).cloned().collect();
        assert_eq!(kinds_of(&actions), ["ADD_TOKEN_FIELD", "SET_ROW_ACCESS", "ADD_ROW_SCOPE_HOOK", "OPEN_PAGE"]);
    }

    #[test]
    fn what_the_scoping_hooks_leave_open_is_listed_once_in_the_order_it_was_found() {
        let open_of = |hooks: Vec<Document>| {
            let mut account = orders_reached();
            // A second group reaches the list and the aggregate too, and one API more.
            let mut other = first(&mut account, "groups").clone();
            other.insert("_id", "id-back_office");
            other.insert("name", "back_office");
            other.insert(
                "queryParams",
                doc! {
                    "instanceNames": ["mongodb"], "databaseNames": ["mongodb:shop"],
                    "collectionNames": ["mongodb:shop:orders"],
                    "supportedApiNames": [
                        "mongodb:shop:orders:SCHEMA_POST_AGGREGATE", "mongodb:shop:orders:SCHEMA_GET_ALL",
                        "mongodb:shop:orders:SCHEMA_POST_COUNT",
                    ],
                },
            );
            account.get_array_mut("groups").expect("groups").push(Bson::Document(other));
            scoped(&with_hooks(account, hooks), |scoped| {
                (
                    scoped.open.ungated.clone(),
                    scoped.open.uncovered.clone(),
                    scoped.open.bypass.clone(),
                    scoped.open.unstamped.clone(),
                )
            })
        };
        let none: Vec<String> = Vec::new();
        // A hook which does everything for everybody leaves nothing.
        assert_eq!(
            open_of(vec![hook("scope", "authAMDB", whole())]),
            (none.clone(), none.clone(), none.clone(), none.clone())
        );
        // One which only writes the filter of the URL : the APIs of the other families, each once whoever reaches it.
        let (ungated, uncovered, bypass, unstamped) =
            open_of(vec![hook("scope", "authAMDB", doc! { "scopesQueryFind": true })]);
        assert_eq!(ungated, none);
        assert_eq!(uncovered, ["SCHEMA_POST_QUERY", "SCHEMA_POST_COUNT"]);
        assert_eq!(bypass, ["SCHEMA_POST_AGGREGATE"]);
        assert_eq!(unstamped, ["SCHEMA_POST_BULK_INSERT"]);
        // One which runs for one group only : the other group is not scoped at all, and nothing of it is counted
        // as an API which is left open.
        let mut gated = hook("scope", "authAMDB", doc! { "scopesQueryFind": true, "scopesBodyFind": true });
        gated.insert("groupNames", vec!["shop_app"]);
        let (ungated, uncovered, bypass, unstamped) = open_of(vec![gated.clone()]);
        assert_eq!(ungated, ["back_office"]);
        assert_eq!(
            (uncovered, bypass, unstamped),
            (none.clone(), vec!["SCHEMA_POST_AGGREGATE".to_owned()], vec!["SCHEMA_POST_BULK_INSERT".to_owned()])
        );
        // Two hooks cover together what each covers for the groups it runs for.
        let mut rest = hook("rest", "authAMDB", doc! { "stampsBody": true, "deniesUnscopable": true });
        rest.insert("groupNames", vec!["shop_app", "back_office"]);
        let (ungated, uncovered, bypass, unstamped) = open_of(vec![gated, rest]);
        assert_eq!(ungated, none);
        // What the second group reaches is covered by the second hook alone : not its filters.
        assert_eq!(uncovered, ["SCHEMA_GET_ALL", "SCHEMA_POST_COUNT"]);
        assert_eq!((bypass, unstamped), (none.clone(), none));
    }

    #[test]
    fn each_rule_of_a_scoped_collection_finds_its_own_and_nothing_where_nothing_is_open() {
        // Nothing open : no rule finds anything.
        let account = with_hooks(orders_reached(), vec![hook("scope", "authAMDB", whole())]);
        scoped(&account, |scoped| {
            for rule in SCOPED_RULES {
                assert!(rule(scoped).is_empty());
            }
        });
        assert!(row_gate(&account).is_empty());

        // A hook which only writes the filter of the URL, with a spread, for one group, and for the calls of
        // API Maker's own code too.
        let mut weak = hook(
            "weak",
            "authAMDB",
            doc! { "scopesQueryFind": true, "mergeStyle": "SPREAD", "guardsInternalCalls": false },
        );
        weak.insert("groupNames", vec!["shop_app"]);
        let mut account = orders_reached();
        let mut other = first(&mut account, "groups").clone();
        other.insert("_id", "id-back_office");
        other.insert("name", "back_office");
        account.get_array_mut("groups").expect("groups").push(Bson::Document(other));
        let account = with_hooks(account, vec![weak]);
        scoped(&account, |scoped| {
            let one = |rule: ScopedRule| {
                let mut found = rule(scoped);
                assert_eq!(found.len(), 1);
                found.remove(0).into_document()
            };
            let gated = one(group_gated);
            assert_eq!(s(&gated, "key"), "ROW_SCOPE_GROUP_GATED|mongodb:shop:orders");
            assert_eq!(s(&gated, "title"), "The row scoping of \"orders\" does not run for group \"back_office\"");
            assert!(
                gated.get_str("description").is_ok_and(
                    |said| said.starts_with("The hook weak only runs for the groups named in its groupNames.")
                )
            );
            assert_eq!(at(&gated, "target", "hookId"), "weak");
            assert_eq!(value_of(gated.get_array("evidence").expect("evidence"), "Groups not covered"), "back_office");

            let some = one(partial);
            assert_eq!(s(&some, "key"), "ROW_SCOPE_PARTIAL|mongodb:shop:orders");
            assert_eq!(s(&some, "title"), "\"orders\" is scoped for some APIs but not for 1 reachable API");
            assert!(some.get_str("description").is_ok_and(|said| said.starts_with("The hook weak writes g.req.query.find but not g.req.body.find")));
            let target = some.get_document("target").expect("a target");
            assert_eq!(target.get_array("apiIds").ok(), Some(&vec![Bson::from("SCHEMA_POST_QUERY")]));
            assert_eq!(target.get_array("apiFamilies").ok(), Some(&vec![Bson::from("BODY_FIND")]));
            let actions = some.get_array("actions").expect("actions");
            // The hook is rewritten in place, in its language ; a new hook beside it is the other way.
            let action = |at: usize| actions[at].as_document().expect("an action");
            assert_eq!(
                (s(action(0), "kind"), s(action(0), "label"), flag(action(0), "isRecommended")),
                ("REPLACE_HOOK_CODE", "Rewrite the hook to cover every API", Some(true))
            );
            assert_eq!(at(action(0), "params", "hookId"), "weak");
            assert_eq!(at(action(0), "params", "codeLanguage"), "typescript");
            assert_eq!(
                (s(action(1), "kind"), s(action(1), "label"), flag(action(1), "isRecommended")),
                ("ADD_ROW_SCOPE_HOOK", "Replace with a hook covering every API", Some(false))
            );
            assert!(some.get_str("attackExample").is_ok() && some.get_str("suggestedCode").is_ok());

            let around = one(bypass_apis);
            assert_eq!(s(&around, "key"), "ROW_SCOPE_BYPASS_APIS|mongodb:shop:orders");
            assert_eq!(
                around.get_document("target").and_then(|target| target.get_array("apiIds")).ok(),
                Some(&vec![Bson::from("SCHEMA_POST_AGGREGATE")])
            );
            // The grant of each group which names such an API can be revoked.
            let actions: Vec<Document> =
                around.get_array("actions").expect("actions").iter().filter_map(Bson::as_document).cloned().collect();
            // ... and the hook rewritten to refuse them, in its language, where revoking is not the way chosen.
            assert_eq!(kinds_of(&actions), ["REVOKE_GRANT", "REVOKE_GRANT", "REPLACE_HOOK_CODE", "OPEN_PAGE"]);
            assert_eq!(flag(&actions[2], "isRecommended"), Some(false));
            assert_eq!(s(&actions[0], "label"), "Revoke them from \"shop_app\"");
            assert_eq!(
                actions[0].get_document("params").and_then(|params| params.get_array("grantValues")).ok(),
                Some(&vec![Bson::from("mongodb:shop:orders:SCHEMA_POST_AGGREGATE")])
            );

            let stamp = one(owner_not_stamped);
            assert_eq!(s(&stamp, "key"), "ROW_SCOPE_OWNER_NOT_STAMPED|mongodb:shop:orders");
            assert_eq!(s(&stamp, "severity"), "MEDIUM");
            assert!(stamp.get_str("description").is_ok_and(|said| said.contains("keep the \"customer_id\" value")));
            assert_eq!(value_of(stamp.get_array("evidence").expect("evidence"), "APIs"), "SCHEMA_POST_BULK_INSERT");

            // The hook itself : how it merges, and that it scopes the calls of code as well.
            let of_hook: Vec<Document> = each_hook(scoped).into_iter().map(Finding::into_document).collect();
            assert_eq!(types_of(&of_hook), ["ROW_SCOPE_WEAK_MERGE", "ROW_SCOPE_NO_INTERNAL_GUARD"]);
            assert_eq!(s(&of_hook[0], "key"), "ROW_SCOPE_WEAK_MERGE|mongodb:shop:orders|weak");
            assert_eq!(s(&of_hook[0], "title"), "The hook \"weak\" merges the owner filter with a spread");
            assert!(
                of_hook[0]
                    .get_str("attackExample")
                    .is_ok_and(|attack| attack.contains("orders?find={\\\"customer_id\\\":{\\\"$ne\\\":null}}")),
                "{}",
                of_hook[0]
            );
            assert_eq!(s(&of_hook[1], "key"), "ROW_SCOPE_NO_INTERNAL_GUARD|mongodb:shop:orders|weak");
            assert_eq!((s(&of_hook[1], "category"), s(&of_hook[1], "severity")), ("HYGIENE", "INFO"));
        });
        // The rules of the row gate give the same, in the order of the rules.
        assert_eq!(
            types_of(&row_gate(&account)),
            [
                "ROW_SCOPE_GROUP_GATED",
                "ROW_SCOPE_PARTIAL",
                "ROW_SCOPE_BYPASS_APIS",
                "ROW_SCOPE_OWNER_NOT_STAMPED",
                "ROW_SCOPE_WEAK_MERGE",
                "ROW_SCOPE_NO_INTERNAL_GUARD",
            ]
        );
    }

    #[test]
    fn several_hooks_are_spoken_of_as_several_and_each_is_looked_at() {
        let mut replaces = hook("replaces", "authAMDB", doc! { "scopesQueryFind": true, "mergeStyle": "REPLACE" });
        replaces.insert("groupNames", vec!["nobody"]);
        let mut guarded = hook("guarded", "authAMDB", doc! { "scopesQueryFind": true });
        guarded.insert("groupNames", vec!["nobody"]);
        let account = with_hooks(orders_reached(), vec![replaces, guarded]);
        scoped(&account, |scoped| {
            assert!(scoped.many());
            assert_eq!(scoped.hook_names(), "replaces, guarded");
            assert_eq!(scoped.first.name, "replaces");
            let gated = group_gated(scoped).remove(0).into_document();
            assert!(
                gated.get_str("description").is_ok_and(|said| said
                    .starts_with("The hooks replaces, guarded only run for the groups named in their groupNames.")),
                "{gated}"
            );
            // No group is scoped : no API of them is counted, whatever the hooks leave out.
            assert!(
                partial(scoped).is_empty() && bypass_apis(scoped).is_empty() && owner_not_stamped(scoped).is_empty()
            );
            let of_hooks: Vec<Document> = each_hook(scoped).into_iter().map(Finding::into_document).collect();
            assert_eq!(types_of(&of_hooks), ["ROW_SCOPE_WEAK_MERGE"]);
            assert_eq!(
                s(&of_hooks[0], "title"),
                "The hook \"replaces\" merges the owner filter with a plain assignment"
            );
            assert_eq!(at(&of_hooks[0], "target", "hookId"), "replaces");
        });
        // Hooks which leave APIs of a family out, for the group they run for.
        let account = with_hooks(
            orders_reached(),
            vec![
                hook("a", "authAMDB", doc! { "scopesBodyFind": true }),
                hook("b", "authAMDB", doc! { "scopesBodyFind": true, "stampsBody": true, "deniesUnscopable": true }),
            ],
        );
        scoped(&account, |scoped| {
            let some = partial(scoped).remove(0).into_document();
            assert!(
                s(&some, "description").starts_with("The hooks a, b do not touch the filter of the APIs below."),
                "{some}"
            );
            assert_eq!(
                some.get_document("target").and_then(|target| target.get_array("apiFamilies")).ok(),
                Some(&vec![Bson::from("QUERY_FIND")])
            );
        });
    }

    #[test]
    fn an_account_which_asks_for_no_person_token_anywhere_is_told_once() {
        let mut account = orders_reached();
        account.insert("defaultSecretAuthProviders", Bson::Null);
        let found = row_gate(&account);
        assert_eq!(types_of(&found), ["ROW_SCOPE_NO_PERSON_TOKEN", "NO_PERSON_TOKEN_ANYWHERE"]);
        let anywhere = &found[1];
        assert_eq!(s(anywhere, "key"), "NO_PERSON_TOKEN_ANYWHERE");
        assert!(
            anywhere
                .get_str("description")
                .is_ok_and(|said| said.ends_with("Collections which look person owned : mongodb:shop:orders."))
        );
        assert_eq!(anywhere.get_document("target").ok(), Some(&doc! { "pageRoute": PAGE_SECRETS }));
        let evidence = anywhere.get_array("evidence").expect("evidence");
        assert_eq!(value_of(evidence, "Auth providers configured"), "users_token (DB_TOKEN_GENERATOR)");
        assert_eq!(value_of(evidence, "Default secret common.authProviders"), "not set");
        assert!(anywhere.get_str("suggestedCode").is_ok());

        // By itself : with what looks owned, or without ; with providers, or without.
        let snapshot = Snapshot::of(&doc! {});
        let gate = RowGate::of(&snapshot);
        let found = no_person_token_anywhere(&gate, &[]).into_document();
        assert!(found.get_str("description").is_ok_and(|said| said.ends_with("no row can be scoped. ")));
        assert_eq!(found.get_document("target").ok(), Some(&doc! { "pageRoute": PAGE_PROVIDERS }));
        assert_eq!(value_of(found.get_array("evidence").expect("evidence"), "Auth providers configured"), "none");
        assert!(found.get_str("remediation").is_ok_and(|fix| fix.starts_with("Create a DB token generator")));
        assert_eq!(found.get("suggestedCode"), Some(&Bson::Undefined));
        let found = no_person_token_anywhere(&gate, &["a".to_owned(), "b".to_owned()]).into_document();
        assert!(
            found
                .get_str("description")
                .is_ok_and(|said| said.ends_with("Collections which look person owned : a, b."))
        );

        // Not told : where a collection asks for a token, where the secret names a path, where nothing is reached.
        account.insert("defaultSecretAuthProviders", vec!["users_token"]);
        assert!(!types_of(&row_gate(&account)).contains(&"NO_PERSON_TOKEN_ANYWHERE"));
        let mut nothing = self::account();
        nothing.insert("defaultSecretAuthProviders", Bson::Null);
        assert!(row_gate(&nothing).is_empty());
    }

    #[test]
    fn a_collection_is_looked_at_as_far_as_there_is_something_to_find() {
        // The users table without a hook : found as the users table, and not once more as rows which are not scoped.
        let mut account = account();
        grant(&mut account, "customers", &["SCHEMA_GET_ALL"]);
        assert_eq!(types_of(&row_gate(&account)), ["USERS_TABLE_EXPOSED"]);
        // With a hook which leaves something open : both are found, the users table first.
        let mut partly = hook("partly", "authAMDB", doc! { "scopesBodyFind": true });
        partly.insert("collectionName", "customers");
        let found = row_gate(&with_hooks(account.clone(), vec![partly]));
        assert_eq!(types_of(&found), ["USERS_TABLE_EXPOSED", "ROW_SCOPE_PARTIAL"]);
        // Without a person token : the users table is found, and it is no collection "which looks owned".
        account.insert("defaultSecretAuthProviders", Bson::Null);
        let found = row_gate(&account);
        assert_eq!(types_of(&found), ["USERS_TABLE_EXPOSED", "NO_PERSON_TOKEN_ANYWHERE"]);
        assert!(found[1].get_str("description").is_ok_and(|said| said.ends_with("no row can be scoped. ")));
        // Each collection by itself, in the order they are reached.
        let mut account = orders_reached();
        grant(&mut account, "countries", &["SCHEMA_GET_ALL"]);
        let found = row_gate(&account);
        assert_eq!(types_of(&found), ["ROW_SCOPE_MISSING", "ROW_SCOPE_MISSING"]);
        assert_eq!(s(&found[0], "key"), "ROW_SCOPE_MISSING|mongodb:shop:orders");
        assert_eq!(s(&found[1], "key"), "ROW_SCOPE_MISSING|mongodb:shop:countries");
    }

    /// The group of the account, with what a test sets on it.
    fn group_with(apis_regex: Document, granted: Document, used: bool) -> Vec<Document> {
        let mut account = account();
        let group = first(&mut account, "groups");
        group.insert("apisRegex", apis_regex);
        group.insert("queryParams", granted);
        if !used {
            account.insert("apiUsers", Vec::<Bson>::new());
        }
        group_rules(&Snapshot::of(&account))
    }

    #[test]
    fn the_flags_of_a_group_are_found_one_by_one_in_their_order() {
        // The table itself : each flag and each kind once.
        let mut kinds: Vec<&str> = BROAD_FLAGS.iter().map(|broad| broad.kind).collect();
        let mut flags: Vec<&str> = BROAD_FLAGS.iter().map(|broad| broad.flag).collect();
        kinds.sort_unstable();
        kinds.dedup();
        flags.sort_unstable();
        flags.dedup();
        assert_eq!((kinds.len(), flags.len()), (BROAD_FLAGS.len(), BROAD_FLAGS.len()));
        assert!(BROAD_FLAGS.iter().all(|broad| broad.kind.starts_with("GROUP_ALL_")));

        assert!(group_with(doc! {}, doc! {}, true).is_empty());
        assert!(group_with(doc! { "allInstances": false, "allFields": 0 }, doc! {}, true).is_empty());
        // Every flag set : every finding, in the order of the table.
        let all: Document = BROAD_FLAGS.iter().map(|broad| (broad.flag.to_owned(), Bson::Boolean(true))).collect();
        let found = group_with(all, doc! {}, true);
        assert_eq!(types_of(&found), BROAD_FLAGS.map(|broad| broad.kind));
        for (finding, broad) in found.iter().zip(&BROAD_FLAGS) {
            assert_eq!(finding.get_str("key").ok(), Some(format!("{}|shop_app", broad.kind).as_str()));
            assert_eq!((s(finding, "category"), s(finding, "severity")), ("API_GATE", broad.severity));
            assert_eq!(finding.get_str("title").ok(), Some(format!("Group \"shop_app\" {}", broad.title).as_str()));
            assert_eq!(s(finding, "description"), broad.description);
            assert_eq!(s(finding, "remediation"), broad.remediation);
            assert_eq!(s(finding, "docsUrl"), DOCS_GROUPS);
            let evidence = finding.get_array("evidence").expect("evidence");
            assert_eq!(value_of(evidence, "Flag"), format!("apisRegex.{} = true", broad.flag));
            assert_eq!(value_of(evidence, "Active API users in this group"), "app");
            let target = finding.get_document("target").expect("a target");
            assert_eq!((s(target, "groupName"), s(target, "groupId")), ("shop_app", "id-shop_app"));
            // What a flag grants today can be frozen where it is a list of things there are ; else it is turned off.
            let actions: Vec<Document> =
                finding.get_array("actions").expect("actions").iter().filter_map(Bson::as_document).cloned().collect();
            let modes: Vec<(&str, bool)> = actions
                .iter()
                .filter(|action| s(action, "kind") == "NARROW_GROUP")
                .map(|action| {
                    let params = action.get_document("params").expect("params");
                    assert_eq!((s(params, "groupId"), s(params, "flag")), ("id-shop_app", broad.flag));
                    (params.get_str("mode").unwrap_or_default(), action.get_bool("isRecommended").unwrap_or_default())
                })
                .collect();
            if broad.freezable {
                assert_eq!(modes, [("freeze", true), ("off", false)], "{}", broad.kind);
            } else {
                assert_eq!(modes, [("off", true)], "{}", broad.kind);
            }
            assert_eq!(actions.last().and_then(|action| action.get_str("kind").ok()), Some("OPEN_PAGE"));
        }
        let freezable: Vec<&str> = BROAD_FLAGS.iter().filter(|broad| broad.freezable).map(|broad| broad.flag).collect();
        assert_eq!(freezable, ["allInstances", "allDatabases", "allCollections", "allInstanceApis"]);
    }

    #[test]
    fn what_a_group_grants_by_name_is_found_where_it_is_dangerous() {
        // System APIs which run statements or give secrets.
        let granted = doc! { "systemApiNames": ["GET_SECRET", "GET_TABLE_META", "EXECUTE_PLAIN_QUERY"] };
        let found = group_with(doc! {}, granted.clone(), true);
        assert_eq!(types_of(&found), ["GROUP_DANGEROUS_SYSTEM_API"]);
        assert_eq!(s(&found[0], "key"), "GROUP_DANGEROUS_SYSTEM_API|shop_app");
        assert_eq!(s(&found[0], "severity"), "HIGH");
        assert_eq!(
            value_of(found[0].get_array("evidence").expect("evidence"), "System APIs"),
            "GET_SECRET, EXECUTE_PLAIN_QUERY"
        );
        let revoke = found[0].get_array("actions").expect("actions")[0].as_document().expect("an action");
        assert_eq!((s(revoke, "kind"), flag(revoke, "isRecommended")), ("REVOKE_GRANT", Some(true)));
        let params = revoke.get_document("params").expect("params");
        assert_eq!(s(params, "grantField"), "systemApiNames");
        assert_eq!(
            params.get_array("grantValues").ok(),
            Some(&vec![Bson::from("GET_SECRET"), Bson::from("EXECUTE_PLAIN_QUERY")])
        );
        // With every system API granted, that is what is found, once.
        assert_eq!(types_of(&group_with(doc! { "allSystemApis": true }, granted, true)), ["GROUP_ALL_SYSTEM_APIS"]);
        assert!(group_with(doc! {}, doc! { "systemApiNames": ["GET_TABLE_META"] }, true).is_empty());

        // The APIs which write or delete whatever a filter matches, of either kind of API.
        let granted = doc! { "supportedApiNames": [
            "mongodb:shop:orders:SCHEMA_GET_ALL", "mongodb:shop:orders:SCHEMA_UPDATE_MANY", "mongodb:shop:orders:GEN_POST_QUERY_DELETE",
        ] };
        let found = group_with(doc! {}, granted, true);
        assert_eq!(types_of(&found), ["GROUP_BULK_WRITE_APIS"]);
        assert_eq!(s(&found[0], "severity"), "MEDIUM");
        let bulk = "mongodb:shop:orders:SCHEMA_UPDATE_MANY, mongodb:shop:orders:GEN_POST_QUERY_DELETE";
        assert_eq!(value_of(found[0].get_array("evidence").expect("evidence"), "APIs"), bulk);
        let revoke = found[0].get_array("actions").expect("actions")[0].as_document().expect("an action");
        // Not recommended : such a grant may be meant.
        assert_eq!(revoke.get("isRecommended"), None);
        assert_eq!(at(revoke, "params", "grantField"), "supportedApiNames");
    }

    #[test]
    fn a_group_nobody_is_in_is_found_and_groups_which_are_off_still_grant() {
        let found = group_with(doc! { "allFields": true }, doc! {}, false);
        assert_eq!(types_of(&found), ["GROUP_ALL_FIELDS", "GROUP_UNUSED"]);
        assert_eq!((s(&found[1], "category"), s(&found[1], "severity")), ("HYGIENE", "INFO"));
        assert_eq!(
            value_of(found[1].get_array("evidence").expect("evidence"), "Active API users in this group"),
            "none"
        );
        assert_eq!(
            value_of(found[0].get_array("evidence").expect("evidence"), "Active API users in this group"),
            "none"
        );
        // An API user which is off is in no group.
        let mut account = account();
        first(&mut account, "apiUsers").insert("active", false);
        assert_eq!(types_of(&group_rules(&Snapshot::of(&account))), ["GROUP_UNUSED"]);
        // Several users are named in the order of the account.
        let mut account = self::account();
        let mut second = first(&mut account, "apiUsers").clone();
        second.insert("username", "second");
        account.get_array_mut("apiUsers").expect("users").push(Bson::Document(second));
        first(&mut account, "groups").insert("apisRegex", doc! { "allCustomApis": true });
        let found = group_rules(&Snapshot::of(&account));
        assert_eq!(types_of(&found), ["GROUP_ALL_CUSTOM_APIS"]);
        assert_eq!(
            value_of(found[0].get_array("evidence").expect("evidence"), "Active API users in this group"),
            "app, second"
        );
        assert!(labels(found[0].get_array("evidence").expect("evidence")).iter().all(|label| label != "State"));
        // A group which is switched off still grants : a request reads the groups of its API user by their names
        // alone. What it grants is found, and that it is off (the Groups page hides it) is said.
        first(&mut account, "groups").insert("active", false);
        let found = group_rules(&Snapshot::of(&account));
        assert_eq!(types_of(&found), ["GROUP_ALL_CUSTOM_APIS"]);
        assert!(value_of(found[0].get_array("evidence").expect("evidence"), "State").starts_with("switched off"));
        // And what it reaches is reached.
        let mut off = orders_reached();
        first(&mut off, "groups").insert("active", false);
        let snapshot = Snapshot::of(&off);
        let reached = exposures(&snapshot);
        assert!(reached.iter().any(|(id, _)| id == "mongodb:shop:orders"), "the orders of a group which is off");
        // The rules of a group, each by itself.
        let snapshot = Snapshot::of(&self::account());
        let granting = Granting::of(&snapshot.groups[0], &[]);
        assert!(!granting.used);
        assert!(broad_flags(&granting).is_empty() && dangerous_system_apis(&granting).is_empty());
        assert!(bulk_write_apis(&granting).is_empty());
        assert_eq!(unused(&granting).len(), 1);
        assert!(unused(&Granting::of(&snapshot.groups[0], &["app"])).is_empty());
        assert_eq!(GROUP_RULES.len(), 4);
    }

    /// The system APIs which make the server reach an address for the caller, and the read of the cache, are
    /// sensitive grants too.
    #[test]
    fn the_calls_the_server_makes_for_a_caller_are_sensitive_grants() {
        let found =
            group_with(doc! {}, doc! { "systemApiNames": ["CALL_EXTERNAL_API", "GET_REDIS_KEY", "HASH_DATA"] }, true);
        assert_eq!(types_of(&found), ["GROUP_DANGEROUS_SYSTEM_API"]);
        assert_eq!(
            value_of(found[0].get_array("evidence").expect("evidence"), "System APIs"),
            "CALL_EXTERNAL_API, GET_REDIS_KEY"
        );
        assert!(s(&found[0], "description").contains("\"Call external API\""));
    }

    /// The users table, once its hook gives each person their own row only : nothing is left to read of the others,
    /// what is left is that a person can change their own row where the groups write it (their groups first).
    #[test]
    fn a_users_table_scoped_to_the_row_of_each_person_is_found_where_the_groups_write_it() {
        let mut own = hook("own row", "authAMDB", whole());
        own.insert("collectionName", "customers");
        let mut account = account();
        grant(&mut account, "customers", &["SCHEMA_GET_BY_ID", "SCHEMA_PUT_UPDATE_BY_ID"]);
        let found = row_gate(&with_hooks(account.clone(), vec![own.clone()]));
        assert_eq!(types_of(&found), ["USERS_TABLE_WRITABLE"]);
        let writable = &found[0];
        assert_eq!(s(writable, "key"), "USERS_TABLE_WRITABLE|mongodb:shop:customers");
        assert_eq!((s(writable, "category"), s(writable, "severity")), ("ROW_GATE", "HIGH"));
        assert_eq!(
            writable.get_document("target").and_then(|target| target.get_array("apiIds")).ok(),
            Some(&vec![Bson::from("SCHEMA_PUT_UPDATE_BY_ID")])
        );
        let description = s(writable, "description");
        assert!(description.contains("\"groups\", the groups which decide what the person may call"), "{description}");
        assert!(description.contains("\"password\", the password"), "{description}");
        let attack = s(writable, "attackExample");
        assert!(attack.contains("$BASE/api/schema/$ADMIN/mongodb/shop/customers/update-by-id/<your id>"), "{attack}");
        assert!(attack.contains("{\"groups\": \"*\"}"), "{attack}");
        let actions: Vec<Document> =
            writable.get_array("actions").expect("actions").iter().filter_map(Bson::as_document).cloned().collect();
        assert_eq!(kinds_of(&actions), ["REVOKE_GRANT", "OPEN_PAGE"]);
        assert_eq!(
            actions[0].get_document("params").and_then(|params| params.get_array("grantValues")).ok(),
            Some(&vec![Bson::from("mongodb:shop:customers:SCHEMA_PUT_UPDATE_BY_ID")])
        );
        assert_eq!(
            value_of(writable.get_array("evidence").expect("evidence"), "APIs which write it"),
            "SCHEMA_PUT_UPDATE_BY_ID"
        );
        // Reads only : each person reads their own row, there is nothing to find.
        let mut reads = self::account();
        grant(&mut reads, "customers", &["SCHEMA_GET_BY_ID"]);
        assert!(row_gate(&with_hooks(reads, vec![own.clone()])).is_empty());
        // Without a groups column a person changes less of their own row.
        first(&mut account, "authProviders").remove("groupsColumn");
        let found = row_gate(&with_hooks(account, vec![own]));
        assert_eq!(s(&found[0], "severity"), "MEDIUM");
        assert_eq!(found[0].get("attackExample"), Some(&Bson::Undefined));
    }

    /// The settings of a system API which make it public : anyone calls it, without a token. The one which gives the
    /// tokens is public by design, and the settings in use of an API are its first ones.
    #[test]
    fn a_system_api_whose_settings_make_it_public_is_found() {
        let setting = |id: &str, api: &str, access: &str| doc! { "_id": id, "apiId": api, "apiAccessType": access };
        let snapshot = Snapshot::of(&doc! { "systemApiSettings": [
            setting("s1", "EXECUTE_PLAIN_QUERY", "IS_PUBLIC"),
            setting("s0", "EXECUTE_PLAIN_QUERY", "TOKEN_ACCESS"),
            setting("s2", "HASH_DATA", "IS_PUBLIC"),
            setting("s3", "GET_TOKEN", "IS_PUBLIC"),
            setting("s4", "EMIT_EVENT_WS", "IS_PUBLIC"),
            setting("s5", "DECRYPT_DATA", "TOKEN_ACCESS"),
            setting("s6", "CALL_EXTERNAL_API", "IS_PUBLIC"),
            setting("s7", "GET_TABLE_META", "IS_PUBLIC"),
        ] });
        let found = public_access_rules(&snapshot, &HashMap::new(), &Default::default());
        let seen: Vec<(&str, &str)> = found.iter().map(|finding| (s(finding, "key"), s(finding, "severity"))).collect();
        assert_eq!(
            seen,
            [
                ("SYSTEM_API_PUBLIC|EXECUTE_PLAIN_QUERY", "CRITICAL"),
                ("SYSTEM_API_PUBLIC|HASH_DATA", "LOW"),
                ("SYSTEM_API_PUBLIC|EMIT_EVENT_WS", "HIGH"),
                ("SYSTEM_API_PUBLIC|CALL_EXTERNAL_API", "CRITICAL"),
                ("SYSTEM_API_PUBLIC|GET_TABLE_META", "MEDIUM"),
            ]
        );
        let query = &found[0];
        assert_eq!((s(query, "type"), s(query, "category")), ("SYSTEM_API_PUBLIC", "PUBLIC_ACCESS"));
        assert_eq!(s(query, "title"), "System API \"Execute plain query\" is public");
        assert!(s(query, "description").contains("runs any statement on the databases of the account"));
        assert_eq!(at(query, "target", "systemApiId"), "EXECUTE_PLAIN_QUERY");
        assert_eq!(at(query, "target", "pageRoute"), PAGE_SYSTEM_APIS);
        assert!(at(query, "target", "gitPath").starts_with("src/system_api_settings/"), "{query}");
        assert!(s(query, "attackExample").contains("$BASE/api/system-api/$ADMIN/execute-plain-query"));
        let action = query.get_array("actions").expect("actions")[0].as_document().expect("an action").clone();
        assert_eq!((s(&action, "kind"), flag(&action, "isRecommended")), ("REQUIRE_TOKEN_ACCESS", Some(true)));
        assert_eq!(at(&action, "params", "systemApiSettingsId"), "s1");
        // The first settings of an API are the ones in use : these ask for a token.
        let snapshot = Snapshot::of(&doc! { "systemApiSettings": [
            setting("s0", "EXECUTE_PLAIN_QUERY", "TOKEN_ACCESS"),
            setting("s1", "EXECUTE_PLAIN_QUERY", "IS_PUBLIC"),
        ] });
        assert!(public_access_rules(&snapshot, &HashMap::new(), &Default::default()).is_empty());
    }

    /// A provider of Google or Azure which does not check which application a token was made for takes the tokens
    /// other applications got from their own users.
    #[test]
    fn a_provider_which_takes_the_tokens_of_any_application_is_found() {
        let provider = |name: &str, kind: &str, more: Document| {
            let mut provider =
                doc! { "_id": name, "name": name, "generatorType": kind, "active": true, "hasGroupsDataSource": true };
            provider.extend(more);
            provider
        };
        let snapshot = Snapshot::of(&doc! {
            "authProviders": [
                provider("google", "GOOGLE", doc! {}),
                provider("google_app", "GOOGLE", doc! { "clientId": "app.apps.googleusercontent.com" }),
                // A text with nothing in it is checked : no token is made for it, every token is refused. An empty
                // list too, for Google.
                provider("google_none", "GOOGLE", doc! { "clientId": "" }),
                provider("google_no_list", "GOOGLE", doc! { "clientId": [] }),
                provider("azure", "AZURE", doc! { "audience": "", "issuer": "", "tenant": "common" }),
                provider("azure_app", "AZURE", doc! { "audience": "api://app", "tenant": "t1" }),
                provider("azure_list", "AZURE", doc! { "audience": ["a", "b"], "issuer": "https://i", "tenant": "t1" }),
                provider("azure_tenant", "AZURE", doc! { "issuer": "https://i", "tenant": "t1" }),
                // Azure skips an empty list, and does not read a number.
                provider("azure_no_list", "AZURE", doc! { "audience": [], "issuer": [], "tenant": "t1" }),
                provider("azure_number", "AZURE", doc! { "audience": 5, "issuer": ["https://i"], "tenant": "t1" }),
                provider("off", "GOOGLE", doc! { "active": false }),
            ],
            "defaultSecretAuthProviders": [
                "google", "google_app", "google_none", "google_no_list", "azure", "azure_app", "azure_list",
                "azure_tenant", "azure_no_list", "azure_number",
            ],
        });
        let found: Vec<Document> = provider_rules(&snapshot)
            .into_iter()
            .filter(|finding| s(finding, "type") == "SSO_AUDIENCE_NOT_CHECKED")
            .collect();
        let keys: Vec<&str> = found.iter().map(|finding| s(finding, "key")).collect();
        assert_eq!(
            keys,
            [
                "SSO_AUDIENCE_NOT_CHECKED|google",
                "SSO_AUDIENCE_NOT_CHECKED|azure",
                "SSO_AUDIENCE_NOT_CHECKED|azure_tenant",
                "SSO_AUDIENCE_NOT_CHECKED|azure_no_list",
                "SSO_AUDIENCE_NOT_CHECKED|azure_number",
            ]
        );
        let google = &found[0];
        assert_eq!((s(google, "category"), s(google, "severity")), ("AUTH_PROVIDER", "HIGH"));
        assert_eq!(s(google, "title"), "Provider \"google\" takes the Google tokens of any application");
        assert_eq!(value_of(google.get_array("evidence").expect("evidence"), "clientId"), "not set");
        assert_eq!(s(google, "docsUrl"), DOCS_GOOGLE);
        let azure = &found[1];
        let description = s(azure, "description");
        assert!(description.contains("and of any directory since the tenant is shared"), "{description}");
        assert!(description.ends_with("The issuer is not checked either."), "{description}");
        let evidence = azure.get_array("evidence").expect("evidence");
        assert_eq!(
            (value_of(evidence, "audience"), value_of(evidence, "issuer"), value_of(evidence, "tenant")),
            ("empty".to_owned(), "empty".to_owned(), "common".to_owned())
        );
        // The issuer is checked, the audience is not.
        let description = s(&found[2], "description");
        assert!(!description.contains("any directory") && !description.contains("issuer"), "{description}");
        // Empty lists check nothing.
        let evidence = found[3].get_array("evidence").expect("evidence");
        assert_eq!(
            (value_of(evidence, "audience"), value_of(evidence, "issuer")),
            ("an empty list".to_owned(), "an empty list".to_owned())
        );
        assert!(s(&found[3], "description").ends_with("The issuer is not checked either."));
        assert!(!s(&found[4], "description").contains("issuer"), "{}", s(&found[4], "description"));
    }

    /// A provider is in use when anything asks for its token : a custom API, a system API, a WebSocket event, or the code. Who
    /// deleted one of these on the word of the report would lock its persons out.
    #[test]
    fn a_provider_something_asks_for_is_in_use() {
        let told = |more: Document| {
            let mut given = doc! {
                "authProviders": [{ "_id": "p1", "name": "staff", "active": true, "generatorType": "GOOGLE", "clientId": "app" }],
                "defaultSecretAuthProviders": ["people"],
                "apiSettings": [{ "_id": "s1", "instanceName": "sql", "databaseName": "shop", "collectionName": "orders", "authProviders": ["people"] }],
                "customApis": [{ "_id": "c1", "name": "Report", "authProviders": ["people"] }, { "_id": "c2", "name": "Ping" }],
            };
            given.extend(more);
            let found = provider_rules(&Snapshot::of(&given));
            found.into_iter().find(|finding| s(finding, "type") == "PROVIDER_UNUSED")
        };
        let finding = told(doc! {}).expect("nobody asks for it");
        assert_eq!(s(&finding, "title"), "Provider \"staff\" is not required by any API");
        assert_eq!(
            value_of(finding.get_array("evidence").expect("evidence"), "Places which were looked at"),
            "the default secret, 1 setting of a database, a collection or an API, 2 custom APIs, 0 system APIs and 0 WebSocket events"
        );
        for asks in [
            doc! { "defaultSecretAuthProviders": ["people", "staff"] },
            doc! { "apiSettings": [{ "_id": "s1", "authProviders": ["staff"] }] },
            doc! { "customApis": [{ "_id": "c1", "name": "Report", "authProviders": ["people", "staff"] }] },
            doc! { "systemApiSettings": [{ "_id": "y1", "apiId": "RUN_CODE", "authProviders": ["staff"] }] },
            doc! { "webSocketEvents": [{ "name": "order_changed", "authProviders": ["staff"] }] },
            // The code makes its tokens.
            doc! { "codeUnits": [{ "kind": "CUSTOM_API", "code": "g.sys.system.getToken({ authProviderName: 'staff', user })" }] },
            // A path in the secret : not read, so nothing is said.
            doc! { "customApis": [{ "_id": "c1", "name": "Report", "authProviders": "tables.staff" }] },
        ] {
            assert!(told(asks.clone()).is_none(), "{asks}");
        }
    }

    /// What the groups reach of a collection is looked at for the APIs which are called with tokens : the access of
    /// an API is the one its settings say, else its collection's, else its database's (the first which say one).
    #[test]
    fn apis_which_ask_for_no_token_are_left_to_their_own_findings() {
        let settings = |collection: &str, api: &str, access: Option<Bson>| {
            let mut settings = doc! {
                "_id": format!("{collection}{api}"), "name": api, "instanceName": "mongodb", "databaseName": "shop",
                "collectionName": collection, "apiId": api,
            };
            if let Some(access) = access {
                settings.insert("apiAccessType", access);
            }
            settings
        };
        let closed = settings("orders", "__COLLECTION_SETTINGS__", Some(Bson::from("NO_ACCESS")));
        let mut account = orders_reached();
        // Closed : nobody outside the admin panel calls it, there are no rows of persons to scope.
        account.insert("apiSettings", vec![closed.clone()]);
        assert!(row_gate(&account).is_empty());
        // Public : its finding of the public access says it all, no person token is asked for there.
        account
            .insert("apiSettings", vec![settings("orders", "__COLLECTION_SETTINGS__", Some(Bson::from("IS_PUBLIC")))]);
        assert!(row_gate(&account).is_empty());
        assert_eq!(
            types_of(&public_access_rules(&Snapshot::of(&account), &HashMap::new(), &Default::default())),
            ["INSTANCE_API_PUBLIC"]
        );
        // The settings of one API open it again : it is looked at, alone.
        account.insert(
            "apiSettings",
            vec![closed.clone(), settings("orders", "SCHEMA_GET_ALL", Some(Bson::from("TOKEN_ACCESS")))],
        );
        let found = row_gate(&account);
        assert_eq!(types_of(&found), ["ROW_SCOPE_MISSING"]);
        assert_eq!(
            found[0].get_document("target").and_then(|target| target.get_array("apiIds")).ok(),
            Some(&vec![Bson::from("SCHEMA_GET_ALL")])
        );
        // `null` is an access the settings of the API say : nothing, which is TOKEN_ACCESS. No key says nothing :
        // the collection decides.
        account.insert("apiSettings", vec![closed.clone(), settings("orders", "SCHEMA_GET_ALL", Some(Bson::Null))]);
        assert_eq!(types_of(&row_gate(&account)), ["ROW_SCOPE_MISSING"]);
        account.insert("apiSettings", vec![closed, settings("orders", "SCHEMA_GET_ALL", None)]);
        assert!(row_gate(&account).is_empty());
        // The database closes, the collection opens.
        account.insert(
            "apiSettings",
            vec![
                settings(DATABASE_SETTINGS, DATABASE_SETTINGS, Some(Bson::from("NO_ACCESS"))),
                settings("orders", COLLECTION_SETTINGS, Some(Bson::from("TOKEN_ACCESS"))),
            ],
        );
        assert_eq!(types_of(&row_gate(&account)), ["ROW_SCOPE_MISSING"]);
        // And an account no token reaches anything of is no account which asks for no person token.
        account
            .insert("apiSettings", vec![settings(DATABASE_SETTINGS, DATABASE_SETTINGS, Some(Bson::from("NO_ACCESS")))]);
        account.insert("defaultSecretAuthProviders", Bson::Null);
        assert!(row_gate(&account).is_empty());
    }

    /// A hook of an API runs before that API only : it scopes none of the other APIs of its collection.
    #[test]
    fn a_hook_of_one_api_scopes_that_api_only() {
        let mut account = orders_reached();
        grant(&mut account, "orders", &["SCHEMA_GET_BY_ID"]);
        let mut of_api = hook("get all only", "authAMDB", whole());
        of_api.insert("level", "API");
        of_api.insert("apiId", "SCHEMA_GET_ALL");
        let found = row_gate(&with_hooks(account.clone(), vec![of_api.clone()]));
        assert_eq!(types_of(&found), ["ROW_SCOPE_PARTIAL", "ROW_SCOPE_BYPASS_APIS", "ROW_SCOPE_OWNER_NOT_STAMPED"]);
        assert_eq!(
            found[0].get_document("target").and_then(|target| target.get_array("apiIds")).ok(),
            Some(&vec![Bson::from("SCHEMA_POST_QUERY"), Bson::from("SCHEMA_GET_BY_ID")])
        );
        // The same hook on the collection scopes every API.
        let mut of_collection = of_api.clone();
        of_collection.insert("level", "COLLECTION");
        assert!(row_gate(&with_hooks(account.clone(), vec![of_collection])).is_empty());
        // A hook of an API no group reaches scopes nothing which is reached.
        of_api.insert("apiId", "SCHEMA_PUT_UPDATE_BY_ID");
        assert_eq!(types_of(&row_gate(&with_hooks(account, vec![of_api]))), ["ROW_SCOPE_MISSING"]);
    }

    /// A hook of the collection which picks the APIs it scopes by their id scopes those only : get-by-id, which it
    /// does not pick, runs with the filter its caller sends.
    #[test]
    fn a_hook_which_picks_its_apis_scopes_those_only() {
        let mut account = orders_reached();
        grant(&mut account, "orders", &["SCHEMA_GET_BY_ID"]);
        let mut does = whole();
        let mut picked: Vec<String> = ["SCHEMA_GET_ALL", "SCHEMA_POST_QUERY"].map(str::to_owned).to_vec();
        picked.extend(super::super::STAMP_OWNER_APIS.map(str::to_owned));
        does.insert("pickedApis", picked);
        let found = row_gate(&with_hooks(account.clone(), vec![hook("get all and query", "authAMDB", does)]));
        assert_eq!(types_of(&found), ["ROW_SCOPE_PARTIAL"]);
        let target = found[0].get_document("target").expect("a target");
        assert_eq!(target.get_array("apiIds").ok(), Some(&vec![Bson::from("SCHEMA_GET_BY_ID")]));
        let description = s(&found[0], "description");
        assert!(description.contains("only for the APIs it picks by their id"), "{description}");
        let hooks = found[0].get_array("hooksReviewed").expect("reviews");
        let review = hooks[0].as_document().expect("a review");
        assert_eq!(review.get_str("verdict").ok(), Some("PARTIAL"));
        assert!(review.get_array("pickedApis").is_ok_and(|picked| picked.contains(&Bson::from("SCHEMA_GET_ALL"))));
        // A hook which picks every API it scopes picks nothing.
        assert!(row_gate(&with_hooks(account, vec![hook("every API", "authAMDB", whole())])).is_empty());
    }

    /// The request of an example names the APIs the collection has : the ones without a schema for a collection of
    /// MongoDB which has none.
    #[test]
    fn an_example_calls_the_apis_the_collection_has() {
        let mut account = account();
        grant(&mut account, "orders", &["GEN_GET_ALL", "GEN_POST_QUERY"]);
        let found = row_gate(&account);
        assert_eq!(types_of(&found), ["ROW_SCOPE_MISSING"]);
        let attack = s(&found[0], "attackExample");
        assert!(attack.contains("curl \"$BASE/api/gen/$ADMIN/mongodb/shop/orders?limit=1000\""), "{attack}");
        let snapshot = Snapshot::of(&account);
        let exposures = exposures(&snapshot);
        let orders = &exposures.iter().find(|(id, _)| id == "mongodb:shop:orders").expect("orders").1;
        assert_eq!(api_url(orders, Some("SCHEMA_POST_QUERY")), "$BASE/api/schema/$ADMIN/mongodb/shop/orders");
        assert_eq!(api_url(orders, None), "$BASE/api/gen/$ADMIN/mongodb/shop/orders");
    }

    /// A collection of the account, to change it.
    fn table_named<'a>(account: &'a mut Document, name: &str) -> &'a mut Document {
        account
            .get_array_mut("collections")
            .expect("collections")
            .iter_mut()
            .filter_map(Bson::as_document_mut)
            .find(|table| table.get_str("collectionName").ok() == Some(name))
            .unwrap_or_else(|| panic!("no collection {name}"))
    }

    /// Adds a collection nobody owns by a column of its own : `columns`, and the columns which refer to other ones.
    fn add_table(account: &mut Document, name: &str, columns: &[&str], references: &[(&str, &str)]) {
        let relations: Vec<Document> =
            references.iter().map(|(column, target)| doc! { "column": *column, "targetCollection": *target }).collect();
        let links: Vec<Document> = references
            .iter()
            .map(|(column, target)| doc! { "field": *column, "isVirtual": false, "targetCollection": *target })
            .collect();
        account.get_array_mut("collections").expect("collections").push(Bson::Document(doc! {
            "instanceName": "mongodb", "instanceType": "MONGO_DB", "databaseName": "shop", "collectionName": name,
            "columns": columns.to_vec(), "primaryKey": "_id", "hasSchema": true, "relations": relations, "links": links,
            "hashedColumns": [], "encryptedColumns": [], "fromLiveCatalog": false,
        }));
    }

    /// Gives a collection a virtual field whose rows are rows of `target`, linked by `linked_by` when it names one.
    fn add_virtual_field(account: &mut Document, table: &str, field: &str, target: &str, linked_by: Option<&str>) {
        let mut link = doc! { "field": field, "isVirtual": true, "targetCollection": target };
        if let Some(column) = linked_by {
            link.insert("targetColumn", column);
        }
        let table = table_named(account, table);
        let mut links = table.get_array("links").cloned().unwrap_or_default();
        links.push(Bson::Document(link));
        table.insert("links", links);
    }

    /// The finding of a kind about a collection.
    fn finding_of<'f>(found: &'f [Document], kind: &str, collection: &str) -> &'f Document {
        let key = format!("{kind}|mongodb:shop:{collection}");
        found
            .iter()
            .find(|finding| s(finding, "key") == key)
            .unwrap_or_else(|| panic!("no {key} in {:?}", types_of(found)))
    }

    fn evidence_of(finding: &Document) -> Vec<Bson> {
        finding.get_array("evidence").cloned().unwrap_or_default()
    }

    fn actions_of(finding: &Document) -> Vec<Document> {
        finding.get_array("actions").expect("actions").iter().filter_map(Bson::as_document).cloned().collect()
    }

    /// The account with the items of the orders, which a person reaches to read and write : each item hangs on an order
    /// (`order_items.order_id`), and `orders` has the virtual field `items` whose rows they are. Nothing of an item
    /// says whose it is : the order does, by `customer_id`.
    fn items_reached(apis: &[&str]) -> Document {
        let mut account = orders_reached();
        add_table(&mut account, "order_items", &["_id", "order_id", "qty"], &[("order_id", "orders")]);
        add_virtual_field(&mut account, "orders", "items", "order_items", None);
        grant(&mut account, "order_items", apis);
        account
    }

    const ITEM_APIS: [&str; 4] =
        ["SCHEMA_POST_QUERY", "SCHEMA_GET_BY_ID", "SCHEMA_POST_BULK_INSERT", "SCHEMA_PUT_UPDATE_BY_ID"];

    #[test]
    fn the_rows_of_a_virtual_field_are_owned_through_the_row_they_hang_on() {
        let found = row_gate(&items_reached(&ITEM_APIS));
        // The items are reported for what they are, not as rows nobody may own.
        let items = finding_of(&found, "ROW_SCOPE_THROUGH_PARENT", "order_items");
        assert!(!found.iter().any(|finding| s(finding, "key") == "ROW_SCOPE_MISSING|mongodb:shop:order_items"));
        assert_eq!((s(items, "category"), s(items, "severity")), ("ROW_GATE", "CRITICAL"));
        assert_eq!(
            s(items, "title"),
            "\"order_items\" is not scoped, and its rows belong to persons through \"orders\""
        );
        let description = s(items, "description");
        for said in [
            "Each row of \"order_items\" hangs on a row of \"orders\" (order_items.order_id → orders)",
            "the column \"customer_id\" of \"orders\" says which person owns that row",
            "every person allowed on it reads and changes the rows of every other person",
            "The rows of the virtual field \"orders.items\" go through these very APIs, as the caller",
            "`deep` reads them with the query API of \"order_items\"",
            "the writes of \"orders\" (save, update, replace, master save) save them with its get by id, insert and update APIs",
        ] {
            assert!(description.contains(said), "{said} : {description}");
        }
        let evidence = evidence_of(items);
        assert_eq!(
            value_of(&evidence, "Rows belong to persons through"),
            "order_items.order_id → orders, owned by \"customer_id\" (90%)"
        );
        assert_eq!(value_of(&evidence, "Virtual fields with these rows"), "orders.items");
        // `deep` and the writes of `orders` reach the items through their APIs.
        assert_eq!(value_of(&evidence, "Reached through deep and saves of"), "orders.items (virtual field)");
        assert_eq!(value_of(&evidence, "Pre-hooks reviewed"), "none");
        // The hook of the report, through the orders : it reads the keys of the orders of the person, keeps every request
        // to the items on them, and checks the order each write names. Or the collection is opened, or its grants
        // revoked, and what that costs is said.
        let actions = actions_of(items);
        assert_eq!(kinds_of(&actions), ["SET_ROW_ACCESS", "ADD_ROW_SCOPE_HOOK", "OPEN_PAGE", "REVOKE_GRANT"]);
        assert_eq!(actions[0].get_bool("isRecommended").ok(), Some(true));
        let add = &actions[1];
        assert_eq!(s(add, "label"), "Add a pre-hook which scopes through \"orders\"");
        assert_eq!(add.get_bool("isRecommended").ok(), Some(false));
        assert!(s(add, "description").contains("reads the keys of the rows of the person in \"orders\""), "{add}");
        let params = add.get_document("params").expect("params");
        assert_eq!(params.get_str("ownerColumn").ok(), Some("order_id"));
        assert_eq!(
            params.get_array("through").ok(),
            Some(&vec![Bson::Document(doc! {
                "instance": "mongodb", "database": "shop", "collection": "orders", "by": "customer_id", "key": "_id",
            })])
        );
        // The field of the token which holds what the owner column of the orders holds.
        assert_eq!(params.get_str("identityField").ok(), Some("customer_id"));
        assert_eq!(params.get_str("level").ok(), Some("COLLECTION"));
        let choices =
            add.get_document("choices").and_then(|choices| choices.get_array("ownerColumns")).expect("choices");
        assert_eq!(
            choices,
            &vec![Bson::Document(doc! {
                "name": "order_id",
                "score": 90_i64,
                "reason": "Holds the key of a row of \"orders\", whose \"customer_id\" is the person.",
            })]
        );
        // The hook the action writes is the one the finding shows, read as one which scopes every family.
        let code = s(items, "suggestedCode");
        assert!(code.contains("const LINK_COLUMN = 'order_id';"), "{code}");
        let written = fix_templates::row_scope_code_of_action(
            params,
            ("mongodb", "shop", "order_items"),
            "COLLECTION",
            Family::JavaScript,
            Some(Snapshot::of(&items_reached(&ITEM_APIS)).now),
        )
        .expect("the hook");
        assert_eq!(written.trim(), code.trim());
        let analysis = crate::security::hook_analyzer::analyze_in_now(&written, Some("typescript"));
        assert_eq!(analysis.verdict(), "SCOPES", "{written}");
        let revoke = &actions[3];
        assert_eq!(at(revoke, "params", "groupId"), "id-shop_app");
        let granted: Vec<String> = ITEM_APIS.iter().map(|api| format!("mongodb:shop:order_items:{api}")).collect();
        assert_eq!(
            revoke.get_document("params").and_then(|params| params.get_array("grantValues")).ok(),
            Some(&granted.into_iter().map(Bson::String).collect::<Vec<_>>())
        );
        assert!(s(revoke, "description").contains("nor save the rows of the virtual fields of \"orders\""));
        assert!(items.get_str("remediation").is_ok_and(|text| text.contains("$in")), "{items}");
        assert!(s(items, "attackExample").contains("/mongodb/shop/order_items?limit=1000"));

        // The orders are reached by the items too : `deep` of an item reads its order, a save of an item with its order
        // saves it.
        let orders = finding_of(&found, "ROW_SCOPE_MISSING", "orders");
        assert_eq!(value_of(&evidence_of(orders), "Reached through deep and saves of"), "order_items.order_id");

        // Read only : high.
        let found = row_gate(&items_reached(&["SCHEMA_POST_QUERY"]));
        let items = finding_of(&found, "ROW_SCOPE_THROUGH_PARENT", "order_items");
        assert_eq!(s(items, "severity"), "HIGH");
        assert!(s(items, "description").contains("every person allowed on it reads the rows of every other person"));
    }

    #[test]
    fn the_way_to_the_rows_a_person_owns_is_found_through_references_virtual_fields_and_other_tables() {
        let way_of = |account: &Document, collection: &str| {
            let found = row_gate(account);
            value_of(
                &evidence_of(finding_of(&found, "ROW_SCOPE_THROUGH_PARENT", collection)),
                "Rows belong to persons through",
            )
        };
        // A column which refers to the orders, without a virtual field : the same, nothing said of virtual fields.
        let mut account = orders_reached();
        add_table(&mut account, "order_items", &["_id", "order_id", "qty"], &[("order_id", "orders")]);
        grant(&mut account, "order_items", &ITEM_APIS);
        let found = row_gate(&account);
        let items = finding_of(&found, "ROW_SCOPE_THROUGH_PARENT", "order_items");
        assert!(!s(items, "description").contains("virtual field"), "{items}");
        assert!(!labels(&evidence_of(items)).contains(&"Virtual fields with these rows".to_owned()));
        assert_eq!(way_of(&account, "order_items"), "order_items.order_id → orders, owned by \"customer_id\" (90%)");

        // A virtual field alone : the column it names, or no column known.
        let mut account = orders_reached();
        add_table(&mut account, "order_items", &["_id", "order_ref", "qty"], &[]);
        add_virtual_field(&mut account, "orders", "items", "order_items", Some("order_ref"));
        grant(&mut account, "order_items", &ITEM_APIS);
        assert_eq!(way_of(&account, "order_items"), "order_items.order_ref → orders, owned by \"customer_id\" (90%)");
        let mut account = orders_reached();
        add_table(&mut account, "order_items", &["_id", "qty"], &[]);
        add_virtual_field(&mut account, "orders", "items", "order_items", None);
        grant(&mut account, "order_items", &ITEM_APIS);
        assert_eq!(way_of(&account, "order_items"), "order_items → orders, owned by \"customer_id\" (90%)");

        // Two tables away : the notes of an item belong to the person who owns the order of the item.
        let mut account = items_reached(&ITEM_APIS);
        add_table(&mut account, "item_notes", &["_id", "item_id", "text"], &[("item_id", "order_items")]);
        grant(&mut account, "item_notes", &["SCHEMA_POST_QUERY"]);
        let found = row_gate(&account);
        let notes = finding_of(&found, "ROW_SCOPE_THROUGH_PARENT", "item_notes");
        assert_eq!(
            s(notes, "title"),
            "\"item_notes\" is not scoped, and its rows belong to persons through \"orders\""
        );
        assert_eq!(
            way_of(&account, "item_notes"),
            "item_notes.item_id → order_items, order_items.order_id → orders, owned by \"customer_id\" (90%)"
        );

        // The hook of the report through the way : the tables the person's keys are read from, the one they own first.
        let add_of = |account: &Document, collection: &str| {
            let found = row_gate(account);
            actions_of(finding_of(&found, "ROW_SCOPE_THROUGH_PARENT", collection))
                .into_iter()
                .find(|action| s(action, "kind") == "ADD_ROW_SCOPE_HOOK")
        };
        let way_of_hook = |add: &Document| -> Vec<(String, String, String)> {
            add.get_document("params")
                .and_then(|params| params.get_array("through"))
                .map(|steps| {
                    steps
                        .iter()
                        .filter_map(Bson::as_document)
                        .map(|step| {
                            (s(step, "collection").to_owned(), s(step, "by").to_owned(), s(step, "key").to_owned())
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let link_of = |add: &Document| {
            add.get_document("params").ok().and_then(|params| params.get_str("ownerColumn").ok().map(str::to_owned))
        };
        let add = add_of(&account, "item_notes").expect("the hook of the notes");
        assert_eq!(link_of(&add).as_deref(), Some("item_id"));
        assert_eq!(
            way_of_hook(&add),
            [
                ("orders".to_owned(), "customer_id".to_owned(), "_id".to_owned()),
                ("order_items".to_owned(), "order_id".to_owned(), "_id".to_owned()),
            ]
        );
        let notes = finding_of(&found, "ROW_SCOPE_THROUGH_PARENT", "item_notes");
        assert!(s(notes, "suggestedCode").contains("const LINK_COLUMN = 'item_id';"), "{notes}");
        // A virtual field which names the column of the items.
        let mut account = orders_reached();
        add_table(&mut account, "order_items", &["_id", "order_ref", "qty"], &[]);
        add_virtual_field(&mut account, "orders", "items", "order_items", Some("order_ref"));
        grant(&mut account, "order_items", &ITEM_APIS);
        assert_eq!(add_of(&account, "order_items").as_ref().and_then(link_of).as_deref(), Some("order_ref"));
        // Two columns of the items refer to the orders : the dialog asks which one, both offered.
        let mut account = orders_reached();
        add_table(
            &mut account,
            "order_items",
            &["_id", "order_id", "return_of", "qty"],
            &[("order_id", "orders"), ("return_of", "orders")],
        );
        grant(&mut account, "order_items", &ITEM_APIS);
        let add = add_of(&account, "order_items").expect("the hook, the column to choose");
        assert_eq!(link_of(&add), None);
        assert_eq!(
            add.get_document("params").ok().and_then(|params| params.get("ownerColumn")),
            Some(&Bson::Undefined)
        );
        let offered: Vec<String> = add
            .get_document("choices")
            .and_then(|choices| choices.get_array("ownerColumns"))
            .map(|choices| {
                choices.iter().filter_map(Bson::as_document).map(|choice| s(choice, "name").to_owned()).collect()
            })
            .unwrap_or_default();
        assert_eq!(offered, ["order_id", "return_of"]);
        let found = row_gate(&account);
        assert_eq!(
            finding_of(&found, "ROW_SCOPE_THROUGH_PARENT", "order_items").get("suggestedCode"),
            Some(&Bson::Undefined)
        );
        // The key of the orders is not known : no hook is offered, the rest stays.
        let mut account = items_reached(&ITEM_APIS);
        table_named(&mut account, "orders").remove("primaryKey");
        assert!(add_of(&account, "order_items").is_none());
        let found = row_gate(&account);
        assert_eq!(
            kinds_of(&actions_of(finding_of(&found, "ROW_SCOPE_THROUGH_PARENT", "order_items"))),
            ["OPEN_PAGE", "REVOKE_GRANT"]
        );
        // Nor when the column of a table past the first is not known : the notes of items which refer to the orders
        // twice.
        let mut account = orders_reached();
        add_table(
            &mut account,
            "order_items",
            &["_id", "order_id", "return_of"],
            &[("order_id", "orders"), ("return_of", "orders")],
        );
        add_table(&mut account, "item_notes", &["_id", "item_id", "text"], &[("item_id", "order_items")]);
        grant(&mut account, "item_notes", &["SCHEMA_POST_QUERY"]);
        assert!(add_of(&account, "item_notes").is_none());

        // A table which refers to one nobody owns is reference data, or owned some other way : the report says it as
        // it said it before.
        let mut account = orders_reached();
        add_table(&mut account, "cities", &["_id", "name", "country_id"], &[("country_id", "countries")]);
        grant(&mut account, "cities", &["SCHEMA_GET_ALL"]);
        let found = row_gate(&account);
        assert_eq!(s(finding_of(&found, "ROW_SCOPE_MISSING", "cities"), "severity"), "MEDIUM");
        assert!(!found.iter().any(|finding| s(finding, "type") == "ROW_SCOPE_THROUGH_PARENT"));

        // A virtual field is no column : one which names the users table makes no owner of its table.
        let mut account = orders_reached();
        add_table(&mut account, "teams", &["_id", "name"], &[]);
        add_virtual_field(&mut account, "teams", "members", "customers", None);
        grant(&mut account, "teams", &["SCHEMA_GET_ALL"]);
        on(&account, "teams", |reached| assert!(reached.owner().is_none() && reached.through.is_none()));
        // A table whose own column names the person is owned by it, whatever it hangs on.
        let mut account = items_reached(&ITEM_APIS);
        table_named(&mut account, "order_items").insert("columns", vec!["_id", "order_id", "customer_id"]);
        on(&account, "order_items", |reached| {
            assert_eq!(reached.owner().map(|owner| owner.name.as_str()), Some("customer_id"));
            assert!(reached.through.is_none());
        });
    }

    #[test]
    fn rows_owned_through_a_parent_follow_the_other_rules_of_the_row_gate() {
        // Scoped by a hook : nothing of the kind.
        let scope = |active: bool| {
            let mut scope = hook("items_scope", "authAMDB", whole());
            scope.insert("docName", "order_items");
            scope.insert("collectionName", "order_items");
            scope.insert("isActive", active);
            scope
        };
        let found = row_gate(&with_hooks(items_reached(&ITEM_APIS), vec![scope(true)]));
        assert!(
            !found.iter().any(|finding| s(finding, "key").ends_with("|mongodb:shop:order_items")
                && ["ROW_SCOPE_THROUGH_PARENT", "ROW_SCOPE_MISSING"].contains(&s(finding, "type"))),
            "{:?}",
            types_of(&found)
        );
        // Switched off : said as such.
        let found = row_gate(&with_hooks(items_reached(&ITEM_APIS), vec![scope(false)]));
        let inactive = finding_of(&found, "ROW_SCOPE_HOOK_INACTIVE", "order_items");
        assert!(kinds_of(&actions_of(inactive)).contains(&"ACTIVATE_HOOK"));
        assert!(!found.iter().any(|finding| s(finding, "type") == "ROW_SCOPE_THROUGH_PARENT"));

        // No token of a person : the items belong to persons all the same.
        let mut account = items_reached(&ITEM_APIS);
        account.insert("defaultSecretAuthProviders", Bson::Null);
        let found = row_gate(&account);
        let items = finding_of(&found, "ROW_SCOPE_NO_PERSON_TOKEN", "order_items");
        assert_eq!(s(items, "severity"), "HIGH");
        assert_eq!(value_of(&evidence_of(items), "Owner column"), "order_id (90%)");
        assert!(
            s(items, "description").contains("(through \"orders\", which persons own by \"customer_id\".)"),
            "{items}"
        );
        // Nothing asks for the token of a person anywhere : the items are among the tables owned.
        let anywhere = found
            .iter()
            .find(|finding| s(finding, "type") == "NO_PERSON_TOKEN_ANYWHERE")
            .expect("no token of a person anywhere");
        assert!(anywhere.to_string().contains("order_items"), "{anywhere}");
    }
}

#[cfg(test)]
#[path = "rules_tests_code.rs"]
mod code_tests;

#[cfg(test)]
#[path = "rules_tests_rows.rs"]
mod row_tests;

#[path = "rules_access.rs"]
mod access;
#[path = "rules_aggregate.rs"]
mod aggregate;
#[path = "rules_fields.rs"]
mod fields;
#[path = "rules_fixes.rs"]
mod fixes;
#[path = "rules_public.rs"]
mod public;
#[path = "rules_writes.rs"]
mod writes;
