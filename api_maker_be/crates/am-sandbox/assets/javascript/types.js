/**
 * The global object `g` : what your code gets in custom APIs, hooks, events, schedulers, migrations, process
 * initializers, WebSocket events and test cases.
 * ```ts
 * import * as T from 'types';
 * import * as db from 'db-interfaces';
 *
 * async function main(g: T.IAMGlobal) {
 *     const rows = await g.sys.db.getAll({ instance: 'mongodb', database: 'shop', collection: 'products' });
 *     g.logger.log(rows.length, ' products');
 *     return rows;
 * }
 * module.exports = main;
 * ```
 */ "use strict";
function _export(target, all) {
    for(var name in all)Object.defineProperty(target, name, {
        enumerable: true,
        get: Object.getOwnPropertyDescriptor(all, name).get
    });
}
_export(exports, {
    get EAPIAccessType () {
        return EAPIAccessType;
    },
    get EAPICategoryEnum () {
        return EAPICategoryEnum;
    },
    get EAPICategoryRedis () {
        return EAPICategoryRedis;
    },
    get EAPIIdEnum () {
        return EAPIIdEnum;
    },
    get EApiCallType () {
        return EApiCallType;
    },
    get EApiPaths () {
        return EApiPaths;
    },
    get EApiRequestBodyType () {
        return EApiRequestBodyType;
    },
    get EArrayOperation () {
        return EArrayOperation;
    },
    get EAuthTokenType () {
        return EAuthTokenType;
    },
    get ECacheControl () {
        return ECacheControl;
    },
    get EContentType () {
        return EContentType;
    },
    get ECustomAPIDataValidationType () {
        return ECustomAPIDataValidationType;
    },
    get EDataSource () {
        return EDataSource;
    },
    get EDataValidationType () {
        return EDataValidationType;
    },
    get EDeployAPIMakerEventType () {
        return EDeployAPIMakerEventType;
    },
    get EDeployAPIMakerStage () {
        return EDeployAPIMakerStage;
    },
    get EEncryptionAlgorithm () {
        return EEncryptionAlgorithm;
    },
    get EErrorType () {
        return EErrorType;
    },
    get EFilesVariables () {
        return EFilesVariables;
    },
    get EGetEncryptedData () {
        return EGetEncryptedData;
    },
    get EGitPullEventType () {
        return EGitPullEventType;
    },
    get EGitPullStage () {
        return EGitPullStage;
    },
    get EGitSyncMode () {
        return EGitSyncMode;
    },
    get EHashingAlgorithms () {
        return EHashingAlgorithms;
    },
    get EHeader () {
        return EHeader;
    },
    get EInstanceType () {
        return EInstanceType;
    },
    get ELocalClientSubEventType () {
        return ELocalClientSubEventType;
    },
    get ERequestMethod () {
        return ERequestMethod;
    },
    get EResponseCase () {
        return EResponseCase;
    },
    get EResponseObjectType () {
        return EResponseObjectType;
    },
    get ESchedulerRunOn () {
        return ESchedulerRunOn;
    },
    get ESendingToSchema () {
        return ESendingToSchema;
    },
    get EStatusCode () {
        return EStatusCode;
    },
    get ESupportedAPIParamType () {
        return ESupportedAPIParamType;
    },
    get EType () {
        return EType;
    },
    get EValueGeneratorType () {
        return EValueGeneratorType;
    },
    get EWSConditionType () {
        return EWSConditionType;
    },
    get EWSEventType () {
        return EWSEventType;
    },
    get EWSObjectType () {
        return EWSObjectType;
    }
});
var ESchedulerRunOn = /*#__PURE__*/ function(ESchedulerRunOn) {
    /** Each run happens once, on one server of the installation : the schedulers are spread over the servers. */ ESchedulerRunOn["ONE_SERVER"] = "ONE_SERVER";
    /** Each run happens on every server, once on each. */ ESchedulerRunOn["EVERY_SERVER"] = "EVERY_SERVER";
    /** Each run happens on every server, once in each runner of the sandbox of its language (as many as the server has processor cores). */ ESchedulerRunOn["EVERY_RUNNER"] = "EVERY_RUNNER";
    return ESchedulerRunOn;
}({});
var EAPICategoryEnum = /*#__PURE__*/ function(EAPICategoryEnum) {
    /** Database instance APIs for CRUD operations. */ EAPICategoryEnum["INSTANCES"] = "INSTANCES";
    /** User-defined custom APIs. */ EAPICategoryEnum["CUSTOM_APIS"] = "CUSTOM_APIS";
    /** Built-in system APIs for platform operations. */ EAPICategoryEnum["SYSTEM_APIS"] = "SYSTEM_APIS";
    /** Event handlers and listeners. */ EAPICategoryEnum["EVENTS"] = "EVENTS";
    /** Scheduled tasks and cron jobs. */ EAPICategoryEnum["SCHEDULERS"] = "SCHEDULERS";
    /** Database migration scripts. */ EAPICategoryEnum["MIGRATION_SCRIPT"] = "MIGRATION_SCRIPT";
    /** WebSocket connection authorization handlers. */ EAPICategoryEnum["WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE"] = "WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE";
    /** Process initialization scripts. */ EAPICategoryEnum["PROCESS_INITIALIZER"] = "PROCESS_INITIALIZER";
    /** Reusable utility classes and functions. */ EAPICategoryEnum["UTILITY_CLASS"] = "UTILITY_CLASS";
    return EAPICategoryEnum;
}({});
var EAPIIdEnum = /*#__PURE__*/ function(EAPIIdEnum) {
    // Schema APIs
    EAPIIdEnum["SCHEMA_GET_ALL"] = "SCHEMA_GET_ALL";
    EAPIIdEnum["SCHEMA_GET_ALL_STREAM"] = "SCHEMA_GET_ALL_STREAM";
    EAPIIdEnum["SCHEMA_GET_BY_ID"] = "SCHEMA_GET_BY_ID";
    EAPIIdEnum["SCHEMA_POST_BULK_INSERT"] = "SCHEMA_POST_BULK_INSERT";
    EAPIIdEnum["SCHEMA_MASTER_SAVE"] = "SCHEMA_MASTER_SAVE";
    EAPIIdEnum["SCHEMA_ARRAY_OPERATIONS"] = "SCHEMA_ARRAY_OPERATIONS";
    EAPIIdEnum["SCHEMA_UPDATE_MANY"] = "SCHEMA_UPDATE_MANY";
    EAPIIdEnum["SCHEMA_PUT_UPDATE_BY_ID"] = "SCHEMA_PUT_UPDATE_BY_ID";
    EAPIIdEnum["SCHEMA_PUT_REPLACE_BY_ID"] = "SCHEMA_PUT_REPLACE_BY_ID";
    EAPIIdEnum["SCHEMA_DEL_DELETE_BY_ID"] = "SCHEMA_DEL_DELETE_BY_ID";
    EAPIIdEnum["SCHEMA_POST_QUERY"] = "SCHEMA_POST_QUERY";
    EAPIIdEnum["SCHEMA_POST_QUERY_STREAM"] = "SCHEMA_POST_QUERY_STREAM";
    EAPIIdEnum["SCHEMA_POST_QUERY_DELETE"] = "SCHEMA_POST_QUERY_DELETE";
    EAPIIdEnum["SCHEMA_POST_AGGREGATE"] = "SCHEMA_POST_AGGREGATE";
    EAPIIdEnum["SCHEMA_POST_COUNT"] = "SCHEMA_POST_COUNT";
    EAPIIdEnum["SCHEMA_GET_DISTINCT"] = "SCHEMA_GET_DISTINCT";
    EAPIIdEnum["SCHEMA_POST_DISTINCT_QUERY"] = "SCHEMA_POST_DISTINCT_QUERY";
    // GEN APIs
    EAPIIdEnum["GEN_GET_ALL"] = "GEN_GET_ALL";
    EAPIIdEnum["GEN_GET_ALL_STREAM"] = "GEN_GET_ALL_STREAM";
    EAPIIdEnum["GEN_GET_BY_ID"] = "GEN_GET_BY_ID";
    EAPIIdEnum["GEN_POST_BULK_INSERT"] = "GEN_POST_BULK_INSERT";
    EAPIIdEnum["GEN_MASTER_SAVE"] = "GEN_MASTER_SAVE";
    EAPIIdEnum["GEN_ARRAY_OPERATIONS"] = "GEN_ARRAY_OPERATIONS";
    EAPIIdEnum["GEN_UPDATE_MANY"] = "GEN_UPDATE_MANY";
    EAPIIdEnum["GEN_PUT_UPDATE_BY_ID"] = "GEN_PUT_UPDATE_BY_ID";
    EAPIIdEnum["GEN_PUT_REPLACE_BY_ID"] = "GEN_PUT_REPLACE_BY_ID";
    EAPIIdEnum["GEN_DEL_DELETE_BY_ID"] = "GEN_DEL_DELETE_BY_ID";
    EAPIIdEnum["GEN_POST_QUERY"] = "GEN_POST_QUERY";
    EAPIIdEnum["GEN_POST_QUERY_STREAM"] = "GEN_POST_QUERY_STREAM";
    EAPIIdEnum["GEN_POST_QUERY_DELETE"] = "GEN_POST_QUERY_DELETE";
    EAPIIdEnum["GEN_POST_AGGREGATE"] = "GEN_POST_AGGREGATE";
    EAPIIdEnum["GEN_POST_COUNT"] = "GEN_POST_COUNT";
    EAPIIdEnum["GEN_GET_DISTINCT"] = "GEN_GET_DISTINCT";
    EAPIIdEnum["GEN_POST_DISTINCT_QUERY"] = "GEN_POST_DISTINCT_QUERY";
    // System APIs
    EAPIIdEnum["EXECUTE_PLAIN_QUERY"] = "EXECUTE_PLAIN_QUERY";
    EAPIIdEnum["ENCRYPT_DATA"] = "ENCRYPT_DATA";
    EAPIIdEnum["DECRYPT_DATA"] = "DECRYPT_DATA";
    EAPIIdEnum["HASH_DATA"] = "HASH_DATA";
    EAPIIdEnum["GET_TOKEN"] = "GET_TOKEN";
    EAPIIdEnum["CALL_EXTERNAL_API"] = "CALL_EXTERNAL_API";
    EAPIIdEnum["GET_SECRET"] = "GET_SECRET";
    EAPIIdEnum["GET_REDIS_KEY"] = "GET_REDIS_KEY";
    EAPIIdEnum["SET_REDIS_KEY"] = "SET_REDIS_KEY";
    EAPIIdEnum["REMOVE_REDIS_KEY"] = "REMOVE_REDIS_KEY";
    EAPIIdEnum["CUSTOM_USER_CACHING"] = "CUSTOM_USER_CACHING";
    EAPIIdEnum["RESET_REDIS_CACHE_DB"] = "RESET_REDIS_CACHE_DB";
    EAPIIdEnum["RESET_REDIS_CACHE_CUSTOM_APIS"] = "RESET_REDIS_CACHE_CUSTOM_APIS";
    EAPIIdEnum["RESET_REDIS_CACHE_SYSTEM_APIS"] = "RESET_REDIS_CACHE_SYSTEM_APIS";
    EAPIIdEnum["GET_TABLE_META"] = "GET_TABLE_META";
    EAPIIdEnum["EMIT_EVENT"] = "EMIT_EVENT";
    EAPIIdEnum["EMIT_EVENT_WS"] = "EMIT_EVENT_WS";
    EAPIIdEnum["IS_VALID_DATA_FOR_TABLE"] = "IS_VALID_DATA_FOR_TABLE";
    EAPIIdEnum["IS_VALID_DATA_FOR_CUSTOM_API"] = "IS_VALID_DATA_FOR_CUSTOM_API";
    EAPIIdEnum["IS_VALID_CONNECTION_STRING"] = "IS_VALID_CONNECTION_STRING";
    return EAPIIdEnum;
}({});
var EContentType = /*#__PURE__*/ function(EContentType) {
    /** JSON content type. */ EContentType["JSON"] = "application/json";
    /** XML content type. */ EContentType["XML"] = "text/xml";
    /** XML content type, as some clients name it. */ EContentType["APPLICATION_XML"] = "application/xml";
    /** YAML content type. */ EContentType["YAML"] = "text/yaml";
    /** Plain text content type. */ EContentType["TEXT"] = "text/plain";
    /** HTML content type. */ EContentType["HTML"] = "text/html";
    /** Binary/octet stream content type for file downloads. */ EContentType["OCTET_STREAM"] = "application/octet-stream";
    return EContentType;
}({});
var ERequestMethod = /*#__PURE__*/ function(ERequestMethod) {
    /** HTTP GET method for retrieving resources. */ ERequestMethod["GET"] = "GET";
    /** HTTP POST method for creating resources. */ ERequestMethod["POST"] = "POST";
    /** HTTP PUT method for updating resources. */ ERequestMethod["PUT"] = "PUT";
    /** HTTP PATCH method for changing a part of a resource : custom APIs only. */ ERequestMethod["PATCH"] = "PATCH";
    /** HTTP DELETE method for removing resources. */ ERequestMethod["DELETE"] = "DELETE";
    return ERequestMethod;
}({});
var EHeader = /*#__PURE__*/ function(EHeader) {
    /** The kind of the body of the request. */ EHeader["CONTENT_TYPE"] = "content-type";
    /** How the answer may be compressed : 'br', 'gzip', 'deflate', or 'identity' for an answer as it is. */ EHeader["ACCEPT_ENCODING"] = "accept-encoding";
    /** With this header the answer is not compressed. */ EHeader["NO_COMPRESSION_STD"] = "x-no-compression";
    /** The token of an API user : every API which is not public needs it. */ EHeader["AUTHORIZATION_AM"] = "x-am-authorization";
    /** The token of a user of one of your tables, made by a token generator (`T.EAuthTokenType.AM_DB`). */ EHeader["AUTHORIZATION_AM_USER"] = "x-am-user-authorization";
    /** The token of a user of AWS Cognito (`T.EAuthTokenType.AWS`). */ EHeader["AUTHORIZATION_AWS"] = "x-aws-authorization";
    /** The token of a user of Google (`T.EAuthTokenType.GOOGLE`). */ EHeader["AUTHORIZATION_GOOGLE"] = "x-google-authorization";
    /** The token of a user of Azure Active Directory (`T.EAuthTokenType.AZURE`). */ EHeader["AUTHORIZATION_AZURE"] = "x-azure-authorization";
    /** The token of a token generator with your own code (`T.EAuthTokenType.CUSTOM_TOKEN_GENERATOR`). */ EHeader["AUTHORIZATION_CUSTOM"] = "x-custom-authorization";
    /** The token of a user of a project moved from Supabase, or one of its API keys (`T.EAuthTokenType.SUPABASE`). */ EHeader["AUTHORIZATION_SUPABASE"] = "x-supabase-authorization";
    /** The API key of a project moved from Supabase, as supabase-js sends it (`T.EAuthTokenType.SUPABASE`). */ EHeader["SUPABASE_API_KEY"] = "apikey";
    /** A number : the code of the request runs in one of that many of the oldest sandboxes of the account. */ EHeader["RUN_IN_SANDBOX"] = "x-am-run-in-sandbox";
    /** Where the request comes from, as the browser sends it. */ EHeader["ORIGIN"] = "origin";
    /** The token of a person of the admin panel, for the APIs of the panel. */ EHeader["AUTHORIZATION"] = "authorization";
    /** 'true' : the answer comes with `meta` (who ran which code, how long it took) : in the admin panel only (its page of API testing), never for code or another caller. */ EHeader["META"] = "x-am-meta";
    /** The kind of answer wanted : a value of `T.EContentType`. */ EHeader["CONTENT_TYPE_RESPONSE"] = "x-am-content-type-response";
    /** What to do with a kept answer : a value of `T.ECacheControl`. */ EHeader["CACHE_CONTROL"] = "x-am-cache-control";
    /** The hash of code the admin panel tries out before it is saved. */ EHeader["CODE_HASH"] = "x-am-code-hash";
    /** How long the code of the request may run, in milliseconds. */ EHeader["SANDBOX_TIMEOUT"] = "x-am-sandbox-timeout";
    /** Whether the answer comes encrypted : a value of `T.EGetEncryptedData`. */ EHeader["GET_ENCRYPTED_DATA"] = "x-am-get-encrypted-data";
    /** 'true' : the body of the request is encrypted for the way. */ EHeader["ENCRYPTED_PAYLOAD"] = "x-am-encrypted-payload";
    /** The case of the keys of the answer : a value of `T.EResponseCase`. */ EHeader["RESPONSE_CASE"] = "x-am-response-case";
    /** The shape of the objects of the answer : a value of `T.EResponseObjectType`. */ EHeader["RESPONSE_OBJECT_TYPE"] = "x-am-response-object-type";
    /** A header of the answer : where it came from, a value of `T.EDataSource`. */ EHeader["DATA_SOURCE"] = "x-am-data-source";
    // The headers below are the ones of the admin panel and of the server itself.
    /** 'true' while a hook is tried out : only that hook runs. */ EHeader["TEST_HOOK"] = "x-am-test-hook";
    /** Sent while the code of an event is tried out. */ EHeader["TEST_EVENT"] = "x-am-test-event";
    /** 'true' : a stream sends its rows one object after the other, without the envelope of the answer. */ EHeader["SEND_ONLY_OBJECTS"] = "x-am-send-only-objects-in-stream";
    /** The id of the request : also a header of the answer, and the same for the calls the code of the request makes. */ EHeader["AM_REQUEST_ID"] = "x-am-request-id";
    /** The id of a run of code : the same for a custom API, a scheduler or an event and for every call made inside it. */ EHeader["AM_CODE_EXEC_ID"] = "x-am-code-exec-id";
    /** The id of the web socket client which made the change : it is not told about its own change. */ EHeader["AM_WS_Client_ID"] = "x-am-ws-client-id";
    /** Waits for the work earlier calls started after their answer (events, web socket events, logs) before this request runs. Used by test cases. */ EHeader["WAIT_BACKGROUND_TASKS"] = "x-am-wait-background-tasks";
    return EHeader;
}({});
var ECacheControl = /*#__PURE__*/ function(ECacheControl) {
    /** The kept answer is dropped, and the API answers anew. */ ECacheControl["reset_cache"] = "reset_cache";
    /** A kept answer is used when there is one. The default. */ ECacheControl["no_action"] = "no_action";
    return ECacheControl;
}({});
var EDataSource = /*#__PURE__*/ function(EDataSource) {
    /** The API answered. */ EDataSource["api"] = "api";
    /** An answer which was kept. */ EDataSource["cache"] = "cache";
    return EDataSource;
}({});
var EGetEncryptedData = /*#__PURE__*/ function(EGetEncryptedData) {
    /** The answer as it is. The default. */ EGetEncryptedData["no_encryption"] = "no_encryption";
    /** Only the encrypted answer. */ EGetEncryptedData["get_only_encryption"] = "get_only_encryption";
    /** The answer, and the answer encrypted. */ EGetEncryptedData["get_data_and_encryption"] = "get_data_and_encryption";
    return EGetEncryptedData;
}({});
var EResponseCase = /*#__PURE__*/ function(EResponseCase) {
    /** The keys as they are. The default. */ EResponseCase["noChange"] = "noChange";
    EResponseCase["camelCase"] = "camelCase";
    EResponseCase["capitalCase"] = "capitalCase";
    EResponseCase["constantCase"] = "constantCase";
    EResponseCase["dotCase"] = "dotCase";
    EResponseCase["headerCase"] = "headerCase";
    EResponseCase["noCase"] = "noCase";
    EResponseCase["paramCase"] = "paramCase";
    EResponseCase["pascalCase"] = "pascalCase";
    EResponseCase["pathCase"] = "pathCase";
    EResponseCase["sentenceCase"] = "sentenceCase";
    EResponseCase["snakeCase"] = "snakeCase";
    return EResponseCase;
}({});
var EResponseObjectType = /*#__PURE__*/ function(EResponseObjectType) {
    /** The objects as they are. The default. */ EResponseObjectType["no_action"] = "no_action";
    /** Nested objects become one level : `{ a: { b: 1 } }` is `{ 'a.b': 1 }`. */ EResponseObjectType["make_flat"] = "make_flat";
    return EResponseObjectType;
}({});
var EAPICategoryRedis = /*#__PURE__*/ function(EAPICategoryRedis) {
    EAPICategoryRedis["GET_DATA"] = "GET_DATA";
    EAPICategoryRedis["MODIFY_DATA"] = "MODIFY_DATA";
    return EAPICategoryRedis;
}({});
var EApiRequestBodyType = /*#__PURE__*/ function(EApiRequestBodyType) {
    EApiRequestBodyType["FORM_DATA"] = "FORM_DATA";
    EApiRequestBodyType["JSON"] = "JSON";
    EApiRequestBodyType["TEXT"] = "TEXT";
    return EApiRequestBodyType;
}({});
var ESupportedAPIParamType = /*#__PURE__*/ function(ESupportedAPIParamType) {
    // What is typed in.
    ESupportedAPIParamType["text"] = "text";
    ESupportedAPIParamType["number"] = "number";
    // The tokens.
    ESupportedAPIParamType["am_authorization"] = "am_authorization";
    ESupportedAPIParamType["user_authorization"] = "user_authorization";
    ESupportedAPIParamType["aws_authorization"] = "aws_authorization";
    ESupportedAPIParamType["google_authorization"] = "google_authorization";
    ESupportedAPIParamType["azure_authorization"] = "azure_authorization";
    ESupportedAPIParamType["custom_authorization"] = "custom_authorization";
    ESupportedAPIParamType["boolean"] = "boolean";
    ESupportedAPIParamType["dropdown"] = "dropdown";
    ESupportedAPIParamType["file"] = "file";
    ESupportedAPIParamType["files"] = "files";
    return ESupportedAPIParamType;
}({});
var EType = /*#__PURE__*/ function(EType) {
    /** String/text data type. */ EType["string"] = "string";
    /** Numeric data type. */ EType["number"] = "number";
    /** Boolean data type (true/false). */ EType["boolean"] = "boolean";
    /** Date/DateTime data type. */ EType["date"] = "date";
    /** MongoDB ObjectId data type. */ EType["objectId"] = "objectId";
    /**
     * Free data : an object or a list, whatever is in it. The schema says nothing of what is inside, and nothing of it is
     * checked or converted. A document in MongoDB, JSONB in PostgreSQL, JSON in MySQL and MariaDB : every API answers the
     * object or the list, on every database.
     */ EType["json"] = "json";
    // File upload types (used in a request body)
    /** Single file upload. */ EType["file"] = "file";
    /** Multiple file uploads. */ EType["files"] = "files";
    return EType;
}({});
var EErrorType = /*#__PURE__*/ function(EErrorType) {
    /** Required field validation error. */ EErrorType["required"] = "required";
    /** Minimum value validation error (for numbers/dates). */ EErrorType["min"] = "min";
    /** Maximum value validation error (for numbers/dates). */ EErrorType["max"] = "max";
    /** Minimum length validation error (for strings/arrays). */ EErrorType["minLength"] = "minLength";
    /** Maximum length validation error (for strings/arrays). */ EErrorType["maxLength"] = "maxLength";
    /** Unique constraint violation for a single field. */ EErrorType["unique"] = "unique";
    /** Unique constraint violation for combination of multiple fields. */ EErrorType["uniqueCombination"] = "uniqueCombination";
    /** Value doesn't match expected format or allowed values. */ EErrorType["invalidValue"] = "invalidValue";
    /** Referenced schema property/key not found. */ EErrorType["schemaKeyNotFound"] = "schemaKeyNotFound";
    /** Referenced schema definition not found. */ EErrorType["schemaNotFound"] = "schemaNotFound";
    /** Email format validation error. */ EErrorType["emailNotValid"] = "emailNotValid";
    /** Enumeration value validation error. */ EErrorType["enumValidation"] = "enumValidation";
    /** Virtual field incorrectly used in query find clause. */ EErrorType["virtualFieldUsedInFind"] = "virtualFieldUsedInFind";
    return EErrorType;
}({});
var EValueGeneratorType = /*#__PURE__*/ function(EValueGeneratorType) {
    EValueGeneratorType["GUID_UUID"] = "GUID_UUID";
    EValueGeneratorType["ObjectID"] = "ObjectID";
    EValueGeneratorType["ULID"] = "ULID";
    EValueGeneratorType["ShortUUID"] = "ShortUUID";
    return EValueGeneratorType;
}({});
var ESendingToSchema = /*#__PURE__*/ function(ESendingToSchema) {
    /** Apply operation when sending data to the database. */ ESendingToSchema["DB"] = "DB";
    /** Apply operation when sending data to the user. */ ESendingToSchema["USER"] = "USER";
    return ESendingToSchema;
}({});
var EApiPaths = /*#__PURE__*/ function(EApiPaths) {
    EApiPaths["API"] = "/api";
    EApiPaths["GEN"] = "/gen";
    EApiPaths["SCHEMA"] = "/schema";
    EApiPaths["CUSTOM_API"] = "/custom-api";
    EApiPaths["SYSTEM_API"] = "/system-api";
    EApiPaths["SITES"] = "/sites";
    // test--hook is hard coded in eval utils so please change that also if changing.
    EApiPaths["TEST_HOOK"] = "/test--hook";
    EApiPaths["ENCRYPT_DATA"] = "/encrypt-data";
    EApiPaths["DECRYPT_DATA"] = "/decrypt-data";
    EApiPaths["HASH_DATA"] = "/hash-data";
    EApiPaths["GET_TOKEN"] = "/token";
    EApiPaths["CALL_EXTERNAL_API"] = "/call-external-api";
    EApiPaths["EXECUTE_PLAIN_QUERY"] = "/execute-plain-query";
    EApiPaths["GET_SECRET_BY_NAME"] = "/get-secret-by-name";
    EApiPaths["GET_REDIS_KEY"] = "/get-redis-key";
    EApiPaths["SET_REDIS_KEY"] = "/set-redis-key";
    EApiPaths["REMOVE_REDIS_KEY"] = "/remove-redis-key";
    EApiPaths["RESET_REDIS_CACHE_DB"] = "/reset-redis-cache-db";
    EApiPaths["RESET_REDIS_CACHE_CUSTOM_APIS"] = "/reset-redis-cache-custom-apis";
    EApiPaths["RESET_REDIS_CACHE_SYSTEM_APIS"] = "/reset-redis-cache-system-apis";
    EApiPaths["GET_TABLE_META"] = "/get-table-meta";
    EApiPaths["CREATE_INDEXES"] = "/create-indexes";
    EApiPaths["DROP_INDEXES"] = "/drop-indexes";
    EApiPaths["GET_INDEXES"] = "/get-indexes";
    EApiPaths["EMIT_EVENT"] = "/emit-event";
    EApiPaths["EMIT_EVENT_WS"] = "/emit-event-ws";
    // validations
    EApiPaths["IS_VALID_DATA_FOR_TABLE"] = "/is-valid-data-for-table";
    EApiPaths["IS_VALID_DATA_FOR_CUSTOM_API"] = "/is-valid-data-for-custom-api";
    EApiPaths["IS_VALID_CONNECTION_STRING"] = "/is-valid-connection-string";
    return EApiPaths;
}({});
var EDataValidationType = /*#__PURE__*/ function(EDataValidationType) {
    /**
     * Super key (composite unique key) validation.
     * Ensures the combination of specified fields is unique across all records.
     * Note: All fields in the combination should be marked as required.
     */ EDataValidationType["SUPER_KEY"] = "SUPER_KEY";
    return EDataValidationType;
}({});
var EStatusCode = /*#__PURE__*/ function(EStatusCode) {
    /** Request succeeded. */ EStatusCode[EStatusCode["OK"] = 200] = "OK";
    /**
     * No content to return.
     * Note: Avoid using this as it prevents returning data payloads.
     */ EStatusCode[EStatusCode["NO_CONTENT"] = 204] = "NO_CONTENT";
    /** Resource created successfully. */ EStatusCode[EStatusCode["CREATED"] = 201] = "CREATED";
    /** Malformed request or invalid parameters. */ EStatusCode[EStatusCode["BAD_REQUEST"] = 400] = "BAD_REQUEST";
    /** Authentication required or invalid credentials. */ EStatusCode[EStatusCode["UNAUTHORIZED"] = 401] = "UNAUTHORIZED";
    /** Client authenticated but lacks access permissions, or CORS error. */ EStatusCode[EStatusCode["FORBIDDEN"] = 403] = "FORBIDDEN";
    /**
     * Resource not found.
     * Note: 405 (Method Not Allowed) errors are converted to 404.
     */ EStatusCode[EStatusCode["RESOURCE_NOT_FOUND"] = 404] = "RESOURCE_NOT_FOUND";
    /** Server encountered an unexpected error. */ EStatusCode[EStatusCode["INTERNAL_SERVER_ERROR"] = 500] = "INTERNAL_SERVER_ERROR";
    return EStatusCode;
}({});
var EApiCallType = /*#__PURE__*/ function(EApiCallType) {
    /** Execute all API calls concurrently. */ EApiCallType["parallel"] = "parallel";
    /** Execute API calls one after another in sequence. */ EApiCallType["sequential"] = "sequential";
    return EApiCallType;
}({});
var EAuthTokenType = /*#__PURE__*/ function(EAuthTokenType) {
    /** Native user authentication. */ EAuthTokenType["AM"] = "AM";
    /** Database-backed user authentication. */ EAuthTokenType["AM_DB"] = "AM_DB";
    /** Write your own logic to generate token and validate token */ EAuthTokenType["CUSTOM_TOKEN_GENERATOR"] = "CUSTOM_TOKEN_GENERATOR";
    /** Google OAuth authentication. */ EAuthTokenType["GOOGLE"] = "GOOGLE";
    /** AWS Cognito authentication. */ EAuthTokenType["AWS"] = "AWS";
    /** Azure Active Directory authentication. */ EAuthTokenType["AZURE"] = "AZURE";
    /** The users of a project moved from Supabase : its JWTs and API keys (`g.req.auth.authSupabase`). */ EAuthTokenType["SUPABASE"] = "SUPABASE";
    return EAuthTokenType;
}({});
var EArrayOperation = /*#__PURE__*/ function(EArrayOperation) {
    /** Add elements to the end of an array. */ EArrayOperation["push"] = "push";
    /** Add elements to array only if they don't already exist (prevents duplicates). */ EArrayOperation["addToSet"] = "addToSet";
    /** Remove all array elements matching a query. */ EArrayOperation["pull"] = "pull";
    /** Remove all specified values from array. */ EArrayOperation["pullAll"] = "pullAll";
    /** Remove first or last element from array. */ EArrayOperation["pop"] = "pop";
    /** Update specific array elements matching filter criteria. */ EArrayOperation["set"] = "set";
    return EArrayOperation;
}({});
var EAPIAccessType = /*#__PURE__*/ function(EAPIAccessType) {
    /**
     * API is not accessible from outside.
     * Can only be invoked from custom API code and internal global "g" object.
     */ EAPIAccessType["NO_ACCESS"] = "NO_ACCESS";
    /**
     * API is publicly accessible without authentication.
     * No token required to access this endpoint.
     */ EAPIAccessType["IS_PUBLIC"] = "IS_PUBLIC";
    /**
     * API requires authentication token.
     * Token requirements depend on authTokenInfo configuration.
     */ EAPIAccessType["TOKEN_ACCESS"] = "TOKEN_ACCESS";
    return EAPIAccessType;
}({});
var EInstanceType = /*#__PURE__*/ function(EInstanceType) {
    /** MongoDB NoSQL database. */ EInstanceType["MONGO_DB"] = "MONGO_DB";
    /** MySQL relational database. */ EInstanceType["MYSQL_DB"] = "MYSQL_DB";
    /** MariaDB relational database. */ EInstanceType["MARIA_DB"] = "MARIA_DB";
    /** PostgreSQL relational database. */ EInstanceType["POSTGRE_SQL_DB"] = "POSTGRE_SQL_DB";
    return EInstanceType;
}({});
var EEncryptionAlgorithm = /*#__PURE__*/ function(EEncryptionAlgorithm) {
    EEncryptionAlgorithm["AES"] = "AES";
    EEncryptionAlgorithm["RC4"] = "RC4";
    EEncryptionAlgorithm["TRIPLEDES"] = "TRIPLEDES";
    return EEncryptionAlgorithm;
}({});
var EHashingAlgorithms = /*#__PURE__*/ function(EHashingAlgorithms) {
    EHashingAlgorithms["SHA256"] = "SHA256";
    return EHashingAlgorithms;
}({});
var ECustomAPIDataValidationType = /*#__PURE__*/ function(ECustomAPIDataValidationType) {
    ECustomAPIDataValidationType["BODY"] = "BODY";
    ECustomAPIDataValidationType["QUERY_PARAMS"] = "QUERY_PARAMS";
    return ECustomAPIDataValidationType;
}({});
var EWSEventType = /*#__PURE__*/ function(EWSEventType) {
    /** Database instance API events (CRUD operations). */ EWSEventType["INSTANCES"] = "INSTANCES";
    /** Custom API endpoint events. */ EWSEventType["CUSTOM_APIS"] = "CUSTOM_APIS";
    /** System-level API events. */ EWSEventType["SYSTEM_APIS"] = "SYSTEM_APIS";
    /** Custom WebSocket events defined by users. */ EWSEventType["CUSTOM_WS_EVENTS"] = "CUSTOM_WS_EVENTS";
    /** Local client synchronization events (desktop apps). */ EWSEventType["LOCAL_CLIENT_SYNC_EVENTS"] = "LOCAL_CLIENT_SYNC_EVENTS";
    /** Browser client synchronization events. */ EWSEventType["BROWSER_CLIENT_SYNC_EVENTS"] = "BROWSER_CLIENT_SYNC_EVENTS";
    return EWSEventType;
}({});
var EWSObjectType = /*#__PURE__*/ function(EWSObjectType) {
    /** Register new event listener. */ EWSObjectType["REGISTER"] = "REGISTER";
    /** Unregister existing event listener. */ EWSObjectType["UNREGISTER"] = "UNREGISTER";
    /** Connection established confirmation. */ EWSObjectType["CONNECTED"] = "CONNECTED";
    /** Unknown/unhandled message type. */ EWSObjectType["UNKNOWN"] = "UNKNOWN";
    /** Token validation request/response. */ EWSObjectType["TOKEN_VALIDATION"] = "TOKEN_VALIDATION";
    /** Event notification from server. */ EWSObjectType["NOTIFICATION"] = "NOTIFICATION";
    /** Local client data request/response. */ EWSObjectType["LC_DATA_REQ_RES"] = "LC_DATA_REQ_RES";
    /** Browser client data request/response. */ EWSObjectType["BROWSER_DATA_REQ_RES"] = "BROWSER_DATA_REQ_RES";
    return EWSObjectType;
}({});
var ELocalClientSubEventType = /*#__PURE__*/ function(ELocalClientSubEventType) {
    /** Request all data from local client. */ ELocalClientSubEventType["LC_SEND_ALL_DATA"] = "LC_SEND_ALL_DATA";
    /** Database modification notification to local client. */ ELocalClientSubEventType["LC_DATA_MODIFIED_IN_DATABASE"] = "LC_DATA_MODIFIED_IN_DATABASE";
    /** Local file system change notification from client. */ ELocalClientSubEventType["LC_FOLDER_CHANGED_ON_LOCAL_SYSTEM"] = "LC_FOLDER_CHANGED_ON_LOCAL_SYSTEM";
    /** Database modification notification to browser client. */ ELocalClientSubEventType["BROWSER_DATA_MODIFIED_IN_DATABASE"] = "BROWSER_DATA_MODIFIED_IN_DATABASE";
    /** Git pull event notification to browser client. */ ELocalClientSubEventType["BROWSER_GIT_PULL_HAPPENED"] = "BROWSER_GIT_PULL_HAPPENED";
    /** Live progress of a run of test cases. Payload is `ITestRunProgress`. */ ELocalClientSubEventType["BROWSER_TEST_RUN_PROGRESS"] = "BROWSER_TEST_RUN_PROGRESS";
    /** Live progress of a deployment. Payload is `IDeployAPIMakerProgress`. */ ELocalClientSubEventType["BROWSER_DEPLOY_API_MAKER_PROGRESS"] = "BROWSER_DEPLOY_API_MAKER_PROGRESS";
    /** Live progress of a running git pull. Payload is `IGitPullProgress`. */ ELocalClientSubEventType["BROWSER_GIT_PULL_PROGRESS"] = "BROWSER_GIT_PULL_PROGRESS";
    return ELocalClientSubEventType;
}({});
var EDeployAPIMakerStage = /*#__PURE__*/ function(EDeployAPIMakerStage) {
    /** Request accepted, bundle not yet in hand. Controller scope. */ EDeployAPIMakerStage["PREPARING"] = "PREPARING";
    /** Pulling the .tgz from the npm registry. Controller scope, reports byte progress. */ EDeployAPIMakerStage["DOWNLOADING"] = "DOWNLOADING";
    /** Bundle handed to every connected server. Controller scope. */ EDeployAPIMakerStage["DISPATCHING"] = "DISPATCHING";
    /** Bundle written to disk on this server. */ EDeployAPIMakerStage["WRITING_TAR"] = "WRITING_TAR";
    /** Bundle unpacked into the staging folder. */ EDeployAPIMakerStage["EXTRACTING"] = "EXTRACTING";
    /** Old install cleared, files that must survive an upgrade copied aside. */ EDeployAPIMakerStage["BACKUP"] = "BACKUP";
    /** New files copied over the live install. */ EDeployAPIMakerStage["COPYING"] = "COPYING";
    /** `npm install` running. Longest stage : output is streamed as it appears. */ EDeployAPIMakerStage["NPM_INSTALL"] = "NPM_INSTALL";
    /** Environment written into the bundled frontend. */ EDeployAPIMakerStage["SET_ENV_IN_FE"] = "SET_ENV_IN_FE";
    /** Staging folder removed. */ EDeployAPIMakerStage["CLEANUP"] = "CLEANUP";
    /** This server finished successfully. */ EDeployAPIMakerStage["COMPLETED"] = "COMPLETED";
    /** This server (or the controller) gave up. */ EDeployAPIMakerStage["FAILED"] = "FAILED";
    return EDeployAPIMakerStage;
}({});
var EDeployAPIMakerEventType = /*#__PURE__*/ function(EDeployAPIMakerEventType) {
    /** The roster of servers taking part, sent once before any work starts. */ EDeployAPIMakerEventType["PLAN"] = "PLAN";
    /** A stage started, advanced, or ended. */ EDeployAPIMakerEventType["STAGE"] = "STAGE";
    /** One or more raw output lines (npm, tar, …) from a server. */ EDeployAPIMakerEventType["LOG"] = "LOG";
    /** The whole deployment reached a terminal state on every server. */ EDeployAPIMakerEventType["FINISHED"] = "FINISHED";
    return EDeployAPIMakerEventType;
}({});
var EGitPullStage = /*#__PURE__*/ function(EGitPullStage) {
    /** Request accepted, nothing done yet. */ EGitPullStage["QUEUED"] = "QUEUED";
    /** A sandbox is being brought up so the pull itself does not have to wait for one. */ EGitPullStage["SANDBOX_WARMUP"] = "SANDBOX_WARMUP";
    /** Taking the cluster wide lock which keeps two pulls of the same user apart. */ EGitPullStage["LOCK"] = "LOCK";
    /** Cloning the branch into the in-memory file system. */ EGitPullStage["CLONING"] = "CLONING";
    /** Opening the mongo transaction every write of the pull runs inside. */ EGitPullStage["TRANSACTION_START"] = "TRANSACTION_START";
    /** Writing the admin user of this account. */ EGitPullStage["ADMIN_USER"] = "ADMIN_USER";
    /** Instances and custom APIs. */ EGitPullStage["CORE_APIS"] = "CORE_APIS";
    /** Utility classes. */ EGitPullStage["UTILITY_CLASSES"] = "UTILITY_CLASSES";
    /** Websocket events and events. */ EGitPullStage["EVENTS_AND_MASTERS"] = "EVENTS_AND_MASTERS";
    /** Schemas, groups, test cases, schedulers and every settings & hooks collection. */ EGitPullStage["SETTINGS_AND_HOOKS"] = "SETTINGS_AND_HOOKS";
    /** API users and auto increments, the collections holding encrypted fields. */ EGitPullStage["API_USERS"] = "API_USERS";
    /** Committing the transaction. Nothing of the pull is stored until this succeeds. */ EGitPullStage["COMMITTING"] = "COMMITTING";
    /** Running the pending data migration scripts. */ EGitPullStage["MIGRATION_SCRIPTS"] = "MIGRATION_SCRIPTS";
    /** Releasing the lock, resetting every cache and removing the sandboxes of this account. */ EGitPullStage["CACHE_RESET"] = "CACHE_RESET";
    /** Rebuilding type definitions and warming a fresh sandbox. */ EGitPullStage["POST_PROCESSING"] = "POST_PROCESSING";
    /** The pull finished and the database holds what the branch holds. */ EGitPullStage["COMPLETED"] = "COMPLETED";
    /** The pull gave up. Nothing was stored unless the failure came after the commit. */ EGitPullStage["FAILED"] = "FAILED";
    return EGitPullStage;
}({});
var EGitPullEventType = /*#__PURE__*/ function(EGitPullEventType) {
    /** A stage started. */ EGitPullEventType["STAGE"] = "STAGE";
    /** One or more detail lines belonging to the stage which is running. */ EGitPullEventType["LOG"] = "LOG";
    /** The pull reached a terminal state. */ EGitPullEventType["FINISHED"] = "FINISHED";
    return EGitPullEventType;
}({});
var EWSConditionType = /*#__PURE__*/ function(EWSConditionType) {
    /** Filter based on API response data. */ EWSConditionType["RESPONSE"] = "RESPONSE";
    return EWSConditionType;
}({});
var EFilesVariables = /*#__PURE__*/ function(EFilesVariables) {
    EFilesVariables["files"] = "files";
    EFilesVariables["files1"] = "files1";
    EFilesVariables["files2"] = "files2";
    EFilesVariables["files3"] = "files3";
    EFilesVariables["files4"] = "files4";
    EFilesVariables["files5"] = "files5";
    EFilesVariables["files6"] = "files6";
    EFilesVariables["files7"] = "files7";
    EFilesVariables["files8"] = "files8";
    EFilesVariables["files9"] = "files9";
    EFilesVariables["files10"] = "files10";
    EFilesVariables["files11"] = "files11";
    EFilesVariables["files12"] = "files12";
    EFilesVariables["files13"] = "files13";
    EFilesVariables["files14"] = "files14";
    EFilesVariables["files15"] = "files15";
    EFilesVariables["files16"] = "files16";
    EFilesVariables["files17"] = "files17";
    EFilesVariables["files18"] = "files18";
    EFilesVariables["files19"] = "files19";
    EFilesVariables["files20"] = "files20";
    EFilesVariables["files21"] = "files21";
    EFilesVariables["files22"] = "files22";
    EFilesVariables["files23"] = "files23";
    EFilesVariables["files24"] = "files24";
    EFilesVariables["files25"] = "files25";
    EFilesVariables["files26"] = "files26";
    EFilesVariables["files27"] = "files27";
    EFilesVariables["files28"] = "files28";
    EFilesVariables["files29"] = "files29";
    EFilesVariables["files30"] = "files30";
    EFilesVariables["files31"] = "files31";
    EFilesVariables["files32"] = "files32";
    EFilesVariables["files33"] = "files33";
    EFilesVariables["files34"] = "files34";
    EFilesVariables["files35"] = "files35";
    EFilesVariables["files36"] = "files36";
    EFilesVariables["files37"] = "files37";
    EFilesVariables["files38"] = "files38";
    EFilesVariables["files39"] = "files39";
    EFilesVariables["files40"] = "files40";
    EFilesVariables["files41"] = "files41";
    EFilesVariables["files42"] = "files42";
    EFilesVariables["files43"] = "files43";
    EFilesVariables["files44"] = "files44";
    EFilesVariables["files45"] = "files45";
    EFilesVariables["files46"] = "files46";
    EFilesVariables["files47"] = "files47";
    EFilesVariables["files48"] = "files48";
    EFilesVariables["files49"] = "files49";
    EFilesVariables["files50"] = "files50";
    return EFilesVariables;
}({});
var EGitSyncMode = /*#__PURE__*/ function(EGitSyncMode) {
    EGitSyncMode["SYNC_ALL"] = "SYNC_ALL";
    EGitSyncMode["SYNC_WITHOUT_SECRET"] = "SYNC_WITHOUT_SECRET";
    return EGitSyncMode;
}({});
