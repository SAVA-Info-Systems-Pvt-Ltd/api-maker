//! Names which are part of the API : headers, the ids of the APIs, status codes.

/// Names of request and response headers (`EHeader`), in lower case as HTTP hands them over.
pub mod header {
    #![allow(missing_docs, reason = "the names say what they are")]
    pub const CONTENT_TYPE: &str = "content-type";
    pub const ACCEPT_ENCODING: &str = "accept-encoding";
    pub const NO_COMPRESSION: &str = "x-no-compression";
    pub const AUTHORIZATION: &str = "authorization";
    pub const AUTHORIZATION_AM: &str = "x-am-authorization";
    pub const AUTHORIZATION_AM_USER: &str = "x-am-user-authorization";
    pub const AUTHORIZATION_AWS: &str = "x-aws-authorization";
    pub const AUTHORIZATION_GOOGLE: &str = "x-google-authorization";
    pub const AUTHORIZATION_AZURE: &str = "x-azure-authorization";
    pub const AUTHORIZATION_CUSTOM: &str = "x-custom-authorization";
    /// The token of a user of a project moved from Supabase (its JWT), or one of the project's API keys.
    pub const AUTHORIZATION_SUPABASE: &str = "x-supabase-authorization";
    /// The API key of a project moved from Supabase, as supabase-js sends it.
    pub const SUPABASE_API_KEY: &str = "apikey";
    pub const RUN_IN_SANDBOX: &str = "x-am-run-in-sandbox";
    pub const ORIGIN: &str = "origin";
    pub const META: &str = "x-am-meta";
    pub const CONTENT_TYPE_RESPONSE: &str = "x-am-content-type-response";
    pub const CACHE_CONTROL: &str = "x-am-cache-control";
    pub const CODE_HASH: &str = "x-am-code-hash";
    pub const SANDBOX_TIMEOUT: &str = "x-am-sandbox-timeout";
    pub const GET_ENCRYPTED_DATA: &str = "x-am-get-encrypted-data";
    pub const ENCRYPTED_PAYLOAD: &str = "x-am-encrypted-payload";
    pub const RESPONSE_CASE: &str = "x-am-response-case";
    pub const RESPONSE_OBJECT_TYPE: &str = "x-am-response-object-type";
    pub const DATA_SOURCE: &str = "x-am-data-source";
    pub const TEST_HOOK: &str = "x-am-test-hook";
    pub const TEST_EVENT: &str = "x-am-test-event";
    pub const INTER_COMM: &str = "x-am-inter-comm";
    pub const SEND_ONLY_OBJECTS: &str = "x-am-send-only-objects-in-stream";
    pub const REQUEST_ID: &str = "x-am-request-id";
    pub const CODE_EXEC_ID: &str = "x-am-code-exec-id";
    pub const WS_CLIENT_ID: &str = "x-am-ws-client-id";
    pub const WAIT_BACKGROUND_TASKS: &str = "x-am-wait-background-tasks";
}

/// HTTP status codes the APIs answer with (`EStatusCode`).
pub mod status {
    #![allow(missing_docs, reason = "the names say what they are")]
    pub const OK: i32 = 200;
    pub const CREATED: i32 = 201;
    pub const NO_CONTENT: i32 = 204;
    pub const BAD_REQUEST: i32 = 400;
    pub const UNAUTHORIZED: i32 = 401;
    pub const FORBIDDEN: i32 = 403;
    pub const NOT_FOUND: i32 = 404;
    pub const CONFLICT: i32 = 409;
    pub const PAYLOAD_TOO_LARGE: i32 = 413;
    pub const UNPROCESSABLE_ENTITY: i32 = 422;
    pub const TOO_MANY_REQUESTS: i32 = 429;
    pub const INTERNAL_SERVER_ERROR: i32 = 500;
    pub const SERVICE_UNAVAILABLE: i32 = 503;

    /// The codes an answer can carry. Any other code of an error becomes 500.
    #[must_use]
    pub fn is_valid(code: i32) -> bool {
        matches!(code, OK | CREATED | BAD_REQUEST | UNAUTHORIZED | FORBIDDEN | NOT_FOUND | INTERNAL_SERVER_ERROR)
    }
}

/// Texts with a meaning (`CS`).
pub mod text {
    #![allow(missing_docs, reason = "the names say what they are")]
    pub const COLLECTION_SETTINGS: &str = "__COLLECTION_SETTINGS__";
    pub const DATABASE_SETTINGS: &str = "__DATABASE_SETTINGS__";
    pub const TEST_HOOK_PATH: &str = "/test--hook";
    pub const MONGO_ID: &str = "_id";
    /// What a write says its answer holds : the rows it wrote, or how many it wrote (`removeByQuery`, `updateMany`,
    /// `saveSingleOrMultiple`, `masterSave`).
    pub const RETURN_DATA: &str = "returnData";
}

/// The paths the APIs live under (`EApiPaths`).
pub mod path {
    #![allow(missing_docs, reason = "the names say what they are")]
    pub const API: &str = "/api";
    pub const GEN: &str = "/api/gen";
    pub const SCHEMA: &str = "/api/schema";
    pub const CUSTOM_API: &str = "/api/custom-api";
    pub const SYSTEM_API: &str = "/api/system-api";
    pub const SITES: &str = "/api/sites";
}

/// Who may call an API (`EAPIAccessType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessType {
    /// Only from the admin panel, or from code running inside API Maker.
    NoAccess,
    /// Anyone.
    Public,
    /// With a token of an API user, or of a user of an authentication provider.
    Token,
}

impl AccessType {
    /// The name stored in settings.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::NoAccess => "NO_ACCESS",
            Self::Public => "IS_PUBLIC",
            Self::Token => "TOKEN_ACCESS",
        }
    }

    /// The access type with this stored name.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "NO_ACCESS" => Self::NoAccess,
            "IS_PUBLIC" => Self::Public,
            "TOKEN_ACCESS" => Self::Token,
            _ => return None,
        })
    }
}

/// The kinds of APIs (`EAPICategory`). Only the ones a request can be of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiCategory {
    /// APIs of the tables and collections of an instance.
    Instances,
    /// APIs written by the account.
    CustomApis,
    /// APIs of API Maker itself.
    SystemApis,
    /// The schedulers of the accounts : no API, their code runs on a clock.
    Schedulers,
    /// What a client of web socket events was told : no API, the delivery of a message.
    WebSocketEvent,
}

impl ApiCategory {
    /// The name used in documents and in messages.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Instances => "INSTANCES",
            Self::CustomApis => "CUSTOM_APIS",
            Self::SystemApis => "SYSTEM_APIS",
            Self::Schedulers => "SCHEDULERS",
            Self::WebSocketEvent => "WEB_SOCKET_EVENT",
        }
    }
}

/// The most rows one read of MongoDB returns, when the request asks for no fewer (`db.mongo.max_rows_return` of
/// api_maker_be, which was a setting).
pub const MAX_ROWS_RETURN: u64 = 100_000_000_000_000;

/// How many rows deep populate asks one query for, at most : the ids of a reference, or the rows of the request the
/// rows of a virtual field are read for. Every query is a round trip to the database : a request whose rows refer to
/// many others asks for them in one, where it took a query per thousand rows. A table of an SQL database takes fewer
/// values in one statement, and is asked for as many as it takes (`deep::ids_at_once`). It is also how many documents
/// MongoDB is asked to send in one answer, when it gives a whole list (it never sends more than 16 MB at once).
pub const DEEP_ROWS_AT_ONCE: usize = 1_000_000;

/// The ids of the APIs API Maker knows, with the names the admin panel and the messages show them by
/// (`EAPIIdToName`).
pub const API_NAMES: [(&str, &str); 56] = [
    ("SCHEMA_GET_ALL", "Get all - schema"),
    ("SCHEMA_GET_ALL_STREAM", "Get all by stream - schema"),
    ("SCHEMA_GET_BY_ID", "Get by id - schema"),
    ("SCHEMA_POST_BULK_INSERT", "Save single-multiple - schema"),
    ("SCHEMA_MASTER_SAVE", "Master save-update single-multiple - schema"),
    ("SCHEMA_ARRAY_OPERATIONS", "Array operations - schema"),
    ("SCHEMA_UPDATE_MANY", "Update many - schema"),
    ("SCHEMA_PUT_UPDATE_BY_ID", "Update by id - schema"),
    ("SCHEMA_PUT_REPLACE_BY_ID", "Replace by id - schema"),
    ("SCHEMA_DEL_DELETE_BY_ID", "Remove by id - schema"),
    ("SCHEMA_POST_QUERY", "Query for get data - schema"),
    ("SCHEMA_POST_QUERY_STREAM", "Query for get data by stream - schema"),
    ("SCHEMA_POST_QUERY_DELETE", "Remove by query - schema"),
    ("SCHEMA_POST_AGGREGATE", "Aggregate - schema"),
    ("SCHEMA_POST_COUNT", "Count - schema"),
    ("SCHEMA_GET_DISTINCT", "Distinct - schema"),
    ("SCHEMA_POST_DISTINCT_QUERY", "Distinct with query - schema"),
    ("GEN_GET_ALL", "Get all - gen"),
    ("GEN_GET_ALL_STREAM", "Get all by stream - gen"),
    ("GEN_GET_BY_ID", "Get by id - gen"),
    ("GEN_POST_BULK_INSERT", "Save single-multiple - gen"),
    ("GEN_MASTER_SAVE", "Master save-update single-multiple - gen"),
    ("GEN_ARRAY_OPERATIONS", "Array operations - gen"),
    ("GEN_UPDATE_MANY", "Update many - gen"),
    ("GEN_PUT_UPDATE_BY_ID", "Update by id - gen"),
    ("GEN_PUT_REPLACE_BY_ID", "Replace by id - gen"),
    ("GEN_DEL_DELETE_BY_ID", "Remove by id - gen"),
    ("GEN_POST_QUERY", "Query for get data - gen"),
    ("GEN_POST_QUERY_STREAM", "Query for get data by stream - gen"),
    ("GEN_POST_QUERY_DELETE", "Remove by query - gen"),
    ("GEN_POST_AGGREGATE", "Aggregate - gen"),
    ("GEN_POST_COUNT", "Count - gen"),
    ("GEN_GET_DISTINCT", "Distinct - gen"),
    ("GEN_POST_DISTINCT_QUERY", "Distinct with query - gen"),
    ("EXECUTE_PLAIN_QUERY", "Execute plain query"),
    ("ENCRYPT_DATA", "Encrypt data"),
    ("DECRYPT_DATA", "Decrypt data"),
    ("HASH_DATA", "Hash data"),
    ("GET_TOKEN", "Get token"),
    ("CALL_EXTERNAL_API", "Call external API"),
    ("GET_SECRET", "Get secret key-keys"),
    ("GET_REDIS_KEY", "Get redis key-keys"),
    ("SET_REDIS_KEY", "Set redis key-keys"),
    ("REMOVE_REDIS_KEY", "Remove redis key-keys"),
    ("RESET_REDIS_CACHE_DB", "Reset database cache"),
    ("RESET_REDIS_CACHE_CUSTOM_APIS", "Reset custom apis cache"),
    ("RESET_REDIS_CACHE_SYSTEM_APIS", "Reset system apis cache"),
    ("GET_TABLE_META", "Get table meta data"),
    ("CREATE_INDEXES", "Create indexes"),
    ("DROP_INDEXES", "Drop indexes"),
    ("GET_INDEXES", "Get indexes"),
    ("EMIT_EVENT", "Emit event"),
    ("EMIT_EVENT_WS", "Emit event WS"),
    ("IS_VALID_DATA_FOR_TABLE", "Is valid data for table"),
    ("IS_VALID_DATA_FOR_CUSTOM_API", "Is valid data for custom API"),
    ("IS_VALID_CONNECTION_STRING", "Is valid connection string"),
];

/// The name of the API of an id (`EAPIIdToName[id]`) : `Get all - schema` for `SCHEMA_GET_ALL`.
#[must_use]
pub fn api_name_of_id(id: &str) -> Option<&'static str> {
    API_NAMES.iter().find(|(known, _)| *known == id).map(|(_, name)| *name)
}

/// What an API of a table or collection does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InstanceApiKind {
    #[allow(missing_docs, reason = "the names say what they are")]
    GetAll,
    #[allow(missing_docs, reason = "the names say what they are")]
    GetAllStream,
    #[allow(missing_docs, reason = "the names say what they are")]
    GetById,
    #[allow(missing_docs, reason = "the names say what they are")]
    BulkInsert,
    #[allow(missing_docs, reason = "the names say what they are")]
    MasterSave,
    #[allow(missing_docs, reason = "the names say what they are")]
    ArrayOperations,
    #[allow(missing_docs, reason = "the names say what they are")]
    UpdateMany,
    #[allow(missing_docs, reason = "the names say what they are")]
    UpdateById,
    #[allow(missing_docs, reason = "the names say what they are")]
    ReplaceById,
    #[allow(missing_docs, reason = "the names say what they are")]
    DeleteById,
    #[allow(missing_docs, reason = "the names say what they are")]
    Query,
    #[allow(missing_docs, reason = "the names say what they are")]
    QueryStream,
    #[allow(missing_docs, reason = "the names say what they are")]
    QueryDelete,
    #[allow(missing_docs, reason = "the names say what they are")]
    Aggregate,
    #[allow(missing_docs, reason = "the names say what they are")]
    Count,
    #[allow(missing_docs, reason = "the names say what they are")]
    Distinct,
    #[allow(missing_docs, reason = "the names say what they are")]
    DistinctQuery,
}

/// An API of a table or collection : what it does, and whether it goes by the schema of the table (`/api/schema`)
/// or takes the data as it is (`/api/gen`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InstanceApi {
    /// What it does.
    pub kind: InstanceApiKind,
    /// `/api/schema` : true, `/api/gen` : false.
    pub schema: bool,
}

impl InstanceApi {
    /// The id of the API (`EAPIId`) : `SCHEMA_GET_BY_ID`, `GEN_POST_QUERY`.
    #[must_use]
    pub fn id(self) -> &'static str {
        use InstanceApiKind as K;
        match (self.schema, self.kind) {
            (true, K::GetAll) => "SCHEMA_GET_ALL",
            (true, K::GetAllStream) => "SCHEMA_GET_ALL_STREAM",
            (true, K::GetById) => "SCHEMA_GET_BY_ID",
            (true, K::BulkInsert) => "SCHEMA_POST_BULK_INSERT",
            (true, K::MasterSave) => "SCHEMA_MASTER_SAVE",
            (true, K::ArrayOperations) => "SCHEMA_ARRAY_OPERATIONS",
            (true, K::UpdateMany) => "SCHEMA_UPDATE_MANY",
            (true, K::UpdateById) => "SCHEMA_PUT_UPDATE_BY_ID",
            (true, K::ReplaceById) => "SCHEMA_PUT_REPLACE_BY_ID",
            (true, K::DeleteById) => "SCHEMA_DEL_DELETE_BY_ID",
            (true, K::Query) => "SCHEMA_POST_QUERY",
            (true, K::QueryStream) => "SCHEMA_POST_QUERY_STREAM",
            (true, K::QueryDelete) => "SCHEMA_POST_QUERY_DELETE",
            (true, K::Aggregate) => "SCHEMA_POST_AGGREGATE",
            (true, K::Count) => "SCHEMA_POST_COUNT",
            (true, K::Distinct) => "SCHEMA_GET_DISTINCT",
            (true, K::DistinctQuery) => "SCHEMA_POST_DISTINCT_QUERY",
            (false, K::GetAll) => "GEN_GET_ALL",
            (false, K::GetAllStream) => "GEN_GET_ALL_STREAM",
            (false, K::GetById) => "GEN_GET_BY_ID",
            (false, K::BulkInsert) => "GEN_POST_BULK_INSERT",
            (false, K::MasterSave) => "GEN_MASTER_SAVE",
            (false, K::ArrayOperations) => "GEN_ARRAY_OPERATIONS",
            (false, K::UpdateMany) => "GEN_UPDATE_MANY",
            (false, K::UpdateById) => "GEN_PUT_UPDATE_BY_ID",
            (false, K::ReplaceById) => "GEN_PUT_REPLACE_BY_ID",
            (false, K::DeleteById) => "GEN_DEL_DELETE_BY_ID",
            (false, K::Query) => "GEN_POST_QUERY",
            (false, K::QueryStream) => "GEN_POST_QUERY_STREAM",
            (false, K::QueryDelete) => "GEN_POST_QUERY_DELETE",
            (false, K::Aggregate) => "GEN_POST_AGGREGATE",
            (false, K::Count) => "GEN_POST_COUNT",
            (false, K::Distinct) => "GEN_GET_DISTINCT",
            (false, K::DistinctQuery) => "GEN_POST_DISTINCT_QUERY",
        }
    }

    /// The API an id names ([`InstanceApi::id`]).
    #[must_use]
    pub fn of_id(id: &str) -> Option<Self> {
        use InstanceApiKind as K;
        const KINDS: [InstanceApiKind; 17] = [
            K::GetAll,
            K::GetAllStream,
            K::GetById,
            K::BulkInsert,
            K::MasterSave,
            K::ArrayOperations,
            K::UpdateMany,
            K::UpdateById,
            K::ReplaceById,
            K::DeleteById,
            K::Query,
            K::QueryStream,
            K::QueryDelete,
            K::Aggregate,
            K::Count,
            K::Distinct,
            K::DistinctQuery,
        ];
        [true, false]
            .into_iter()
            .flat_map(|schema| KINDS.into_iter().map(move |kind| Self { kind, schema }))
            .find(|api| api.id() == id)
    }

    /// The name of the API as the admin panel and the messages show it (`EAPIIdToName`).
    #[must_use]
    pub fn name(self) -> String {
        use InstanceApiKind as K;
        let what = match self.kind {
            K::GetAll => "Get all",
            K::GetAllStream => "Get all by stream",
            K::GetById => "Get by id",
            K::BulkInsert => "Save single-multiple",
            K::MasterSave => "Master save-update single-multiple",
            K::ArrayOperations => "Array operations",
            K::UpdateMany => "Update many",
            K::UpdateById => "Update by id",
            K::ReplaceById => "Replace by id",
            K::DeleteById => "Remove by id",
            K::Query => "Query for get data",
            K::QueryStream => "Query for get data by stream",
            K::QueryDelete => "Remove by query",
            K::Aggregate => "Aggregate",
            K::Count => "Count",
            K::Distinct => "Distinct",
            K::DistinctQuery => "Distinct with query",
        };
        format!("{what} - {}", if self.schema { "schema" } else { "gen" })
    }

    /// Whether the API changes data (`EAPICategoryRedis.MODIFY_DATA`) : cached answers of the table are dropped then.
    #[must_use]
    pub fn modifies_data(self) -> bool {
        use InstanceApiKind as K;
        matches!(
            self.kind,
            K::BulkInsert
                | K::MasterSave
                | K::ArrayOperations
                | K::UpdateMany
                | K::UpdateById
                | K::ReplaceById
                | K::DeleteById
                | K::QueryDelete
        )
    }

    /// `SCHEMA`, or `GEN` (`ESchemaType`).
    #[must_use]
    pub fn schema_type(self) -> &'static str {
        if self.schema { "SCHEMA" } else { "GEN" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_names_of_instance_apis() {
        let api = InstanceApi { kind: InstanceApiKind::GetById, schema: true };
        assert_eq!(api.id(), "SCHEMA_GET_BY_ID");
        assert_eq!(api.name(), "Get by id - schema");
        assert!(!api.modifies_data());
        let api = InstanceApi { kind: InstanceApiKind::QueryDelete, schema: false };
        assert_eq!(api.id(), "GEN_POST_QUERY_DELETE");
        assert_eq!(api.name(), "Remove by query - gen");
        assert!(api.modifies_data());
    }

    #[test]
    fn stored_names_read_back() {
        for kind in [AccessType::NoAccess, AccessType::Public, AccessType::Token] {
            assert_eq!(AccessType::parse(kind.name()), Some(kind));
        }
        assert_eq!(AccessType::parse("other"), None);
        assert!(status::is_valid(404));
        assert!(!status::is_valid(405));
    }
}
