// Written by clients/g_library.py from crates/am-core/assets/standalone/am-types/types.ts : change that file, then run `python3 clients/g_library.py`.
// The declarations of API Maker, as the code of an account has them (`import * as T from 'types'`) : what `g.sys`
// takes and answers. Your tables : `declare module '<this package>/types' { interface IAMDatabaseTables { … } }`.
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
 */
export interface IAMGlobal {
    /** What came in : headers, path parameters, query, body, event data, the opened tokens. */
    req: IAMGlobalRequest;
    /** What goes out : status code, content type, output, headers, errors, warnings. */
    res: IAMGlobalResponse;
    /**
     * The APIs at hand in code : `db` (your tables, with their schema), `db.gen` (the same without schema),
     * `system` (encryption, tokens, secrets, external APIs, plain queries, indexes, events...), `cache` (your Redis
     * keys and the cache resets), and `test` inside a test case.
     */
    sys: IAMGlobalSys;
    /** Writes lines shown with the response on the testing pages, and kept by a log profile. */
    logger: IAMGlobalLogger;
    /**
     * An object of the process which runs the code (a sandbox of your account) : every request this process runs
     * sees the same object, until the process restarts. Each sandbox has its own. To pass values from a pre hook to the
     * API and its post hooks within one request, use `g.res.shared`.
     */
    shared: any;
}

/**
 * Writes lines shown with the response on the testing pages, and kept by a log profile.
 * The five methods write the same line (the level is not kept) : the arguments joined without separator, objects
 * as indented JSON. Synchronous, no `await`. For an error, log `e.message` or `e.stack` : an Error object prints `{}`.
 */
export interface IAMGlobalLogger {
    /** Writes a line, like `log`. */
    debug(...data: any[]): void;
    /** Writes a line : the arguments joined without separator, objects as indented JSON. */
    log(...data: any[]): void;
    /** Writes a line, like `log`. */
    info(...data: any[]): void;
    /** Writes a line, like `log`. */
    warn(...data: any[]): void;
    /** Writes a line, like `log`. */
    error(...data: any[]): void;
}

/**
 * Request context object containing all incoming request data.
 */
export interface IAMGlobalRequest {
    /** The request headers, names in lower case. A pre hook can change them for the rest of the call. */
    headers: any;
    /** The path parameters : instanceName, database, collection, id, primaryKey... */
    params: IBaseParams;
    /**
     * The query parameters as an object. For the APIs of a table they are parsed already (find, select, sort, skip,
     * limit, deep...), and a pre hook can change them : that is how row level security is done.
     */
    query: any;
    /** The request body. A pre hook can change it. */
    body: any;
    /** The data of the event, in an event listener. */
    eventData: any;
    /** The opened tokens of the call : the API user, the person of a DB token generator, Google, AWS, Azure... */
    auth: ISandboxReqAuthObj;
    /** Which API runs : its url, category, method, id and name. */
    reqInfo: IRequestInfo;
    /**
     * In a scheduler : this run among the runs of the same moment. A scheduler which runs on every server (or in every
     * runner) starts several runs at once : `worker` and `workers` give each its share of the work. Not there in other
     * code.
     */
    scheduler: IAMSchedulerRun;

    /**
     * Indicates whether the request originates from an actual end user.
     * Will be `true` for direct user requests, `false` for internal code execution
     * (e.g., custom API calls, AM UI operations).
     */
    isApiRequestFromUser?: boolean;

    /** The body as it came, in Base64 : only for a custom API whose settings say `keepRawBody: true`. */
    rawBody?: string;
}

/** Where a scheduler runs. */
export enum ESchedulerRunOn {
    /** Each run happens once, on one server of the installation : the schedulers are spread over the servers. */
    ONE_SERVER = 'ONE_SERVER',
    /** Each run happens on every server, once on each. */
    EVERY_SERVER = 'EVERY_SERVER',
    /** Each run happens on every server, once in each runner of the sandbox of its language (as many as the server has processor cores). */
    EVERY_RUNNER = 'EVERY_RUNNER',
}

/**
 * A run of a scheduler among the runs of the same moment : a scheduler which runs on every server (or in every runner)
 * starts several runs at once, on all the servers.
 */
export interface IAMSchedulerRun {
    /** The name of the scheduler. */
    name: string;
    /** Where the scheduler runs : ONE_SERVER, EVERY_SERVER or EVERY_RUNNER. */
    runOn: ESchedulerRunOn | `${ESchedulerRunOn}`;
    /** The moment the runs were started for, in milliseconds since 1970 : the same in every run of that moment, on every server. */
    firedAt: number;
    /** This run among all the runs of the moment, from 0 : the items whose number % workers is worker are its share. */
    worker: number;
    /** How many runs the moment started, on all the servers. */
    workers: number;
    /** The id of the server of this run. */
    serverId: string;
    /** The name of the server of this run. */
    serverName: string;
    /** This server among the servers which run the scheduler, from 0. */
    serverIndex: number;
    /** How many servers run the scheduler. */
    servers: number;
    /** The runner of this run on its server, from 0. */
    runnerIndex: number;
    /** How many runs this server started for the moment. */
    runners: number;
}

/**
 * Authentication object containing tokens from various authentication providers.
 */
export interface ISandboxReqAuthObj {
    /** User authentication token. */
    authAMUser?: any;
    /** Database user authentication token. */
    authAMDB?: any;
    /** Custom authorization provided by user */
    authCustom?: any;

    /** Google authentication token. */
    authGoogle?: any;
    /** AWS (Amazon Web Services) authentication token. */
    authAWS?: any;
    /** Azure Active Directory authentication token. */
    authAzure?: any;
    /**
     * The claims of the caller of a project moved from Supabase : its JWT (`x-supabase-authorization`), else the API
     * key of the project (`apikey`). The role first : `anon`, `authenticated` or `service_role`.
     */
    authSupabase?: ISupabaseClaims;
}

/**
 * The claims of a token of a project moved from Supabase, as Supabase Auth writes them.
 */
export interface ISupabaseClaims {
    /** `anon`, `authenticated`, `service_role`. */
    role: string;
    /** The id of the user. */
    sub?: string;
    email?: string;
    phone?: string;
    /** `aal1`, `aal2`. */
    aal?: string;
    session_id?: string;
    is_anonymous?: boolean;
    app_metadata?: { [key: string]: any };
    user_metadata?: { [key: string]: any };
    exp?: number;
    iat?: number;
    iss?: string;
    aud?: string | string[];
    [claim: string]: any;
}

/**
 * Metadata about the current API request.
 */
export interface IRequestInfo {
    /** The requested URL path. */
    url: string;
    /** Category classification of the API endpoint. */
    apiCategory: EAPICategoryEnum;
    /** Detailed information about the API endpoint. */
    apiInfo: {
        /** Schema type indicating whether this is a schema-based or generated API. */
        schemaType: 'SCHEMA' | 'GEN',
        /** Unique identifier for the API endpoint. */
        id: EAPIIdEnum;
        /** Human-readable name of the API. */
        name: string;
        /** Full URL path to the API endpoint. */
        url: string;
    };
    /** HTTP request method (GET, POST, PUT, DELETE). */
    reqMethod?: ERequestMethod;
    /**
     * The address of the caller, IPv4 or IPv6, to count the tries of a login by it for example. Behind a proxy of this
     * machine or its private network it is the one the proxy names (`X-Forwarded-For`) ; else the one the connection
     * comes from. Missing where nobody called : a scheduler, an event.
     */
    clientIp?: string;
}

/**
 * Categories of API endpoints.
 */
export enum EAPICategoryEnum {
    /** Database instance APIs for CRUD operations. */
    INSTANCES = 'INSTANCES',
    /** User-defined custom APIs. */
    CUSTOM_APIS = 'CUSTOM_APIS',
    /** Built-in system APIs for platform operations. */
    SYSTEM_APIS = 'SYSTEM_APIS',
    /** Event handlers and listeners. */
    EVENTS = 'EVENTS',
    /** Scheduled tasks and cron jobs. */
    SCHEDULERS = 'SCHEDULERS',
    /** Database migration scripts. */
    MIGRATION_SCRIPT = 'MIGRATION_SCRIPT',
    /** WebSocket connection authorization handlers. */
    WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE = 'WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE',
    /** Process initialization scripts. */
    PROCESS_INITIALIZER = 'PROCESS_INITIALIZER',
    /** Reusable utility classes and functions. */
    UTILITY_CLASS = 'UTILITY_CLASS',
}

export enum EAPIIdEnum {
    // Schema APIs
    SCHEMA_GET_ALL = 'SCHEMA_GET_ALL',
    SCHEMA_GET_ALL_STREAM = 'SCHEMA_GET_ALL_STREAM',
    SCHEMA_GET_BY_ID = 'SCHEMA_GET_BY_ID',
    SCHEMA_POST_BULK_INSERT = 'SCHEMA_POST_BULK_INSERT',
    SCHEMA_MASTER_SAVE = 'SCHEMA_MASTER_SAVE',
    SCHEMA_ARRAY_OPERATIONS = 'SCHEMA_ARRAY_OPERATIONS',
    SCHEMA_UPDATE_MANY = 'SCHEMA_UPDATE_MANY',
    SCHEMA_PUT_UPDATE_BY_ID = 'SCHEMA_PUT_UPDATE_BY_ID',
    SCHEMA_PUT_REPLACE_BY_ID = 'SCHEMA_PUT_REPLACE_BY_ID',
    SCHEMA_DEL_DELETE_BY_ID = 'SCHEMA_DEL_DELETE_BY_ID',
    SCHEMA_POST_QUERY = 'SCHEMA_POST_QUERY',
    SCHEMA_POST_QUERY_STREAM = 'SCHEMA_POST_QUERY_STREAM',
    SCHEMA_POST_QUERY_DELETE = 'SCHEMA_POST_QUERY_DELETE',
    SCHEMA_POST_AGGREGATE = 'SCHEMA_POST_AGGREGATE',
    SCHEMA_POST_COUNT = 'SCHEMA_POST_COUNT',
    SCHEMA_GET_DISTINCT = 'SCHEMA_GET_DISTINCT',
    SCHEMA_POST_DISTINCT_QUERY = 'SCHEMA_POST_DISTINCT_QUERY',

    // GEN APIs
    GEN_GET_ALL = 'GEN_GET_ALL',
    GEN_GET_ALL_STREAM = 'GEN_GET_ALL_STREAM',
    GEN_GET_BY_ID = 'GEN_GET_BY_ID',
    GEN_POST_BULK_INSERT = 'GEN_POST_BULK_INSERT',
    GEN_MASTER_SAVE = 'GEN_MASTER_SAVE',
    GEN_ARRAY_OPERATIONS = 'GEN_ARRAY_OPERATIONS',
    GEN_UPDATE_MANY = 'GEN_UPDATE_MANY',
    GEN_PUT_UPDATE_BY_ID = 'GEN_PUT_UPDATE_BY_ID',
    GEN_PUT_REPLACE_BY_ID = 'GEN_PUT_REPLACE_BY_ID',
    GEN_DEL_DELETE_BY_ID = 'GEN_DEL_DELETE_BY_ID',
    GEN_POST_QUERY = 'GEN_POST_QUERY',
    GEN_POST_QUERY_STREAM = 'GEN_POST_QUERY_STREAM',
    GEN_POST_QUERY_DELETE = 'GEN_POST_QUERY_DELETE',
    GEN_POST_AGGREGATE = 'GEN_POST_AGGREGATE',
    GEN_POST_COUNT = 'GEN_POST_COUNT',
    GEN_GET_DISTINCT = 'GEN_GET_DISTINCT',
    GEN_POST_DISTINCT_QUERY = 'GEN_POST_DISTINCT_QUERY',

    // System APIs
    EXECUTE_PLAIN_QUERY = 'EXECUTE_PLAIN_QUERY',
    ENCRYPT_DATA = 'ENCRYPT_DATA',
    DECRYPT_DATA = 'DECRYPT_DATA',
    HASH_DATA = 'HASH_DATA',
    GET_TOKEN = 'GET_TOKEN',
    CALL_EXTERNAL_API = 'CALL_EXTERNAL_API',
    GET_SECRET = 'GET_SECRET',

    GET_REDIS_KEY = 'GET_REDIS_KEY',
    SET_REDIS_KEY = 'SET_REDIS_KEY',
    REMOVE_REDIS_KEY = 'REMOVE_REDIS_KEY',
    CUSTOM_USER_CACHING = 'CUSTOM_USER_CACHING', // it is used for CRUD of user keys from system API.

    RESET_REDIS_CACHE_DB = 'RESET_REDIS_CACHE_DB',
    RESET_REDIS_CACHE_CUSTOM_APIS = 'RESET_REDIS_CACHE_CUSTOM_APIS',
    RESET_REDIS_CACHE_SYSTEM_APIS = 'RESET_REDIS_CACHE_SYSTEM_APIS',
    GET_TABLE_META = 'GET_TABLE_META',
    EMIT_EVENT = 'EMIT_EVENT',
    EMIT_EVENT_WS = 'EMIT_EVENT_WS',

    IS_VALID_DATA_FOR_TABLE = 'IS_VALID_DATA_FOR_TABLE',
    IS_VALID_DATA_FOR_CUSTOM_API = 'IS_VALID_DATA_FOR_CUSTOM_API',

    IS_VALID_CONNECTION_STRING = 'IS_VALID_CONNECTION_STRING',
}

/**
 * HTTP Content-Type header values : what a request sends, and what `x-am-content-type-response` asks the answer in.
 */
export enum EContentType {
    /** JSON content type. */
    JSON = 'application/json',
    /** XML content type. */
    XML = 'text/xml',
    /** XML content type, as some clients name it. */
    APPLICATION_XML = 'application/xml',
    /** YAML content type. */
    YAML = 'text/yaml',
    /** Plain text content type. */
    TEXT = 'text/plain',
    /** HTML content type. */
    HTML = 'text/html',
    /** Binary/octet stream content type for file downloads. */
    OCTET_STREAM = 'application/octet-stream',
}

/**
 * HTTP request methods.
 */
export enum ERequestMethod {
    /** HTTP GET method for retrieving resources. */
    GET = 'GET',
    /** HTTP POST method for creating resources. */
    POST = 'POST',
    /** HTTP PUT method for updating resources. */
    PUT = 'PUT',
    /** HTTP PATCH method for changing a part of a resource : custom APIs only. */
    PATCH = 'PATCH',
    /** HTTP DELETE method for removing resources. */
    DELETE = 'DELETE',
}

/**
 * The request and response headers which have a meaning. The names are in lower case.
 */
export enum EHeader {
    /** The kind of the body of the request. */
    CONTENT_TYPE = 'content-type',
    /** How the answer may be compressed : 'br', 'gzip', 'deflate', or 'identity' for an answer as it is. */
    ACCEPT_ENCODING = 'accept-encoding',
    /** With this header the answer is not compressed. */
    NO_COMPRESSION_STD = 'x-no-compression',

    /** The token of an API user : every API which is not public needs it. */
    AUTHORIZATION_AM = 'x-am-authorization',
    /** The token of a user of one of your tables, made by a token generator (`T.EAuthTokenType.AM_DB`). */
    AUTHORIZATION_AM_USER = 'x-am-user-authorization',
    /** The token of a user of AWS Cognito (`T.EAuthTokenType.AWS`). */
    AUTHORIZATION_AWS = 'x-aws-authorization',
    /** The token of a user of Google (`T.EAuthTokenType.GOOGLE`). */
    AUTHORIZATION_GOOGLE = 'x-google-authorization',
    /** The token of a user of Azure Active Directory (`T.EAuthTokenType.AZURE`). */
    AUTHORIZATION_AZURE = 'x-azure-authorization',
    /** The token of a token generator with your own code (`T.EAuthTokenType.CUSTOM_TOKEN_GENERATOR`). */
    AUTHORIZATION_CUSTOM = 'x-custom-authorization',
    /** The token of a user of a project moved from Supabase, or one of its API keys (`T.EAuthTokenType.SUPABASE`). */
    AUTHORIZATION_SUPABASE = 'x-supabase-authorization',
    /** The API key of a project moved from Supabase, as supabase-js sends it (`T.EAuthTokenType.SUPABASE`). */
    SUPABASE_API_KEY = 'apikey',
    /** A number : the code of the request runs in one of that many of the oldest sandboxes of the account. */
    RUN_IN_SANDBOX = 'x-am-run-in-sandbox',

    /** Where the request comes from, as the browser sends it. */
    ORIGIN = 'origin',
    /** The token of a person of the admin panel, for the APIs of the panel. */
    AUTHORIZATION = 'authorization',
    /** 'true' : the answer comes with `meta` (who ran which code, how long it took) : in the admin panel only (its page of API testing), never for code or another caller. */
    META = 'x-am-meta',
    /** The kind of answer wanted : a value of `T.EContentType`. */
    CONTENT_TYPE_RESPONSE = 'x-am-content-type-response',
    /** What to do with a kept answer : a value of `T.ECacheControl`. */
    CACHE_CONTROL = 'x-am-cache-control',
    /** The hash of code the admin panel tries out before it is saved. */
    CODE_HASH = 'x-am-code-hash',
    /** How long the code of the request may run, in milliseconds. */
    SANDBOX_TIMEOUT = 'x-am-sandbox-timeout',
    /** Whether the answer comes encrypted : a value of `T.EGetEncryptedData`. */
    GET_ENCRYPTED_DATA = 'x-am-get-encrypted-data',
    /** 'true' : the body of the request is encrypted for the way. */
    ENCRYPTED_PAYLOAD = 'x-am-encrypted-payload',
    /** The case of the keys of the answer : a value of `T.EResponseCase`. */
    RESPONSE_CASE = 'x-am-response-case',
    /** The shape of the objects of the answer : a value of `T.EResponseObjectType`. */
    RESPONSE_OBJECT_TYPE = 'x-am-response-object-type',

    /** A header of the answer : where it came from, a value of `T.EDataSource`. */
    DATA_SOURCE = 'x-am-data-source',

    // The headers below are the ones of the admin panel and of the server itself.
    /** 'true' while a hook is tried out : only that hook runs. */
    TEST_HOOK = 'x-am-test-hook',
    /** Sent while the code of an event is tried out. */
    TEST_EVENT = 'x-am-test-event',
    /** 'true' : a stream sends its rows one object after the other, without the envelope of the answer. */
    SEND_ONLY_OBJECTS = 'x-am-send-only-objects-in-stream',
    /** The id of the request : also a header of the answer, and the same for the calls the code of the request makes. */
    AM_REQUEST_ID = 'x-am-request-id',
    /** The id of a run of code : the same for a custom API, a scheduler or an event and for every call made inside it. */
    AM_CODE_EXEC_ID = 'x-am-code-exec-id',
    /** The id of the web socket client which made the change : it is not told about its own change. */
    AM_WS_Client_ID = 'x-am-ws-client-id',
    /** Waits for the work earlier calls started after their answer (events, web socket events, logs) before this request runs. Used by test cases. */
    WAIT_BACKGROUND_TASKS = 'x-am-wait-background-tasks',
}

/** The values of the request header `x-am-cache-control`. */
export enum ECacheControl {
    /** The kept answer is dropped, and the API answers anew. */
    reset_cache = 'reset_cache',
    /** A kept answer is used when there is one. The default. */
    no_action = 'no_action',
}

/** Where an answer came from : the value of the response header `x-am-data-source`. */
export enum EDataSource {
    /** The API answered. */
    api = 'api',
    /** An answer which was kept. */
    cache = 'cache',
}

/** The values of the request header `x-am-get-encrypted-data`. */
export enum EGetEncryptedData {
    /** The answer as it is. The default. */
    no_encryption = 'no_encryption',
    /** Only the encrypted answer. */
    get_only_encryption = 'get_only_encryption',
    /** The answer, and the answer encrypted. */
    get_data_and_encryption = 'get_data_and_encryption',
}

/** The values of the request header `x-am-response-case` : the case of the keys of the answer. */
export enum EResponseCase {
    /** The keys as they are. The default. */
    noChange = 'noChange',
    camelCase = 'camelCase',
    capitalCase = 'capitalCase',
    constantCase = 'constantCase',
    dotCase = 'dotCase',
    headerCase = 'headerCase',
    noCase = 'noCase',
    paramCase = 'paramCase',
    pascalCase = 'pascalCase',
    pathCase = 'pathCase',
    sentenceCase = 'sentenceCase',
    snakeCase = 'snakeCase',
}

/** The values of the request header `x-am-response-object-type`. */
export enum EResponseObjectType {
    /** The objects as they are. The default. */
    no_action = 'no_action',
    /** Nested objects become one level : `{ a: { b: 1 } }` is `{ 'a.b': 1 }`. */
    make_flat = 'make_flat',
}

/** Whether an API reads data (its answers can be kept) or changes data (what was kept is dropped). */
export enum EAPICategoryRedis {
    GET_DATA = 'GET_DATA',
    MODIFY_DATA = 'MODIFY_DATA',
}

/** The kinds of body a request can have. */
export enum EApiRequestBodyType {
    FORM_DATA = 'FORM_DATA',
    JSON = 'JSON',
    TEXT = 'TEXT',
}

/** The kinds of value a header or a query parameter of an API takes. */
export enum ESupportedAPIParamType {
    // What is typed in.
    text = 'text',
    number = 'number',

    // The tokens.
    am_authorization = 'am_authorization',
    user_authorization = 'user_authorization',

    aws_authorization = 'aws_authorization',
    google_authorization = 'google_authorization',
    azure_authorization = 'azure_authorization',
    custom_authorization = 'custom_authorization',

    boolean = 'boolean',
    dropdown = 'dropdown',
    file = 'file',
    files = 'files',
}

/** A header or a query parameter an API takes. */
export interface ISupportedAPIParam {
    type: ESupportedAPIParamType;
    name: string;
    required: boolean;
    readonlyKey: boolean;
    readonlyValue: boolean;

    /** The values to pick from, for a dropdown. */
    valueArr?: any[];
    /** The value it has when none is given. */
    defaultValue?: any;
    value?: any,
    valueTemp?: any;
    /** `true` : it can not be taken out of the list. */
    nonRemovable?: boolean;

    // What the page which lists the parameters keeps.
    isChecked?: boolean;
    id?: number;
}

/**
 * Base parameters common to all API requests in the system.
 */
export interface IBaseParams {
    /** API endpoint path. */
    apiPath?: string;
    /** HTTP request method. */
    reqMethod?: ERequestMethod;

    // Instance API parameters
    /** Name of the database instance. */
    instanceName?: string;

    /**
     * @deprecated Use `dbEnvironment` or `dbUser` instead.
     * Database name (deprecated field).
     */
    database?: string;
    /** Collection name (MongoDB) or table name (SQL databases). */
    collection?: string;
    /** Column/field name for operations. */
    column?: string;
    /** Document/record identifier. */
    id?: any;
    /** Primary key field name (if different from default). */
    primaryKey?: any;

    // Distinct API parameters
    /** Field name for distinct value operations. */
    field?: string;
    /** Sort order ('asc' or 'desc'). */
    order?: string;

    // Calculated database fields
    /**
     * The database as the request names it.
     * @example "inventory_db"
     */
    dbEnvironment?: string;

    /**
     * The database the operation is performed in : the same as dbEnvironment.
     * @example "inventory_db"
     */
    dbUser?: string;

    /**
     * When `true`, this call is not checked for cycles : an API called again while it still runs for the same request
     * is not refused ("Duplicate API calls or cycle detected while calling api [...]").<br/>
     * true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call themselves.<br/>
     * false = Default in events, pre hooks and post hooks.
     */
    noCycle?: boolean;

    /**
     * Controls whether pre-hooks and post-hooks are executed.
     * This is typically set to `true` when calling from custom API code.
     * @default true
     */
    skipHookRunning?: boolean;

    /**
     * Controls optimistic concurrency control behavior.
     * When `true`, allows update/replace/master save operations without version validation,
     * preventing errors when version fields differ.
     * @default true
     */
    skipConcurrencyControl?: boolean;

    /**
     * Type of hook being executed.
     * Used internally for instance, database, and collection hooks.
     */
    hookType?: 'pre' | 'post';
}

/**
 * Response context object for configuring API response data.
 */
export interface IAMGlobalResponse {
    /**
     * HTTP status code of the response, `T.EStatusCode.CREATED` or any other code (409...). Set by your code, it wins
     * over the one of the API.
     * @example 200, 401, 500
     */
    statusCode?: EStatusCode | number;

    /**
     * Content-Type of the response : `T.EContentType.HTML`, or any other type ('text/csv'...) for a text output.
     * @default 'application/json'
     */
    contentType?: EContentType | (string & {});

    /**
     * Response data that will be sent to the client.
     * This is the main payload of the API response.
     */
    output?: any;

    /**
     * An object which travels with this request : what a pre hook puts in it, the API and the post hooks read.
     */
    shared?: any;

    /**
     * Array of error objects to be returned to the client.
     * Populated when validation or processing errors occur.
     */
    errors?: IResponseError[];

    /**
     * Array of warning objects to be returned to the client.
     * Populated for non-critical issues that don't prevent operation completion.
     */
    warnings?: IResponseError[];

    /**
     * Custom HTTP headers to include in the response.
     */
    headers?: any;
}

/**
 * Data types supported by the schema system.
 */
export enum EType {
    /** String/text data type. */
    string = 'string',
    /** Numeric data type. */
    number = 'number',
    /** Boolean data type (true/false). */
    boolean = 'boolean',
    /** Date/DateTime data type. */
    date = 'date',
    /** MongoDB ObjectId data type. */
    objectId = 'objectId',
    /**
     * Free data : an object or a list, whatever is in it. The schema says nothing of what is inside, and nothing of it is
     * checked or converted. A document in MongoDB, JSONB in PostgreSQL, JSON in MySQL and MariaDB : every API answers the
     * object or the list, on every database.
     */
    json = 'json',

    // File upload types (used in a request body)
    /** Single file upload. */
    file = 'file',
    /** Multiple file uploads. */
    files = 'files'
}

/**
 * Error types for validation and operation failures.
 */
export enum EErrorType {
    /** Required field validation error. */
    required = 'required',
    /** Minimum value validation error (for numbers/dates). */
    min = 'min',
    /** Maximum value validation error (for numbers/dates). */
    max = 'max',
    /** Minimum length validation error (for strings/arrays). */
    minLength = 'minLength',
    /** Maximum length validation error (for strings/arrays). */
    maxLength = 'maxLength',
    /** Unique constraint violation for a single field. */
    unique = 'unique',
    /** Unique constraint violation for combination of multiple fields. */
    uniqueCombination = 'uniqueCombination',
    /** Value doesn't match expected format or allowed values. */
    invalidValue = 'invalidValue',
    /** Referenced schema property/key not found. */
    schemaKeyNotFound = 'schemaKeyNotFound',
    /** Referenced schema definition not found. */
    schemaNotFound = 'schemaNotFound',
    /** Email format validation error. */
    emailNotValid = 'emailNotValid',
    /** Enumeration value validation error. */
    enumValidation = 'enumValidation',
    /** Virtual field incorrectly used in query find clause. */
    virtualFieldUsedInFind = 'virtualFieldUsedInFind',
}

// Main interfaces
export interface ISchemaType {
    [key: string]: IAnySchemaPropertyType;
}

export interface ISchemaTypeCustomApi {
    [key: string]: IAnySchemaPropertyTypeCustomApi;
}

export type IAnySchemaPropertyType = EType | [EType] | ISchemaProperty | [ISchemaProperty] | ISchemaType | [ISchemaType];
export type IAnySchemaPropertyTypeCustomApi = EType | [EType] | ISchemaPropertyCustomApi | [ISchemaPropertyCustomApi] | ISchemaTypeCustomApi | [ISchemaTypeCustomApi];

/**
 * Schema property definition with validation, conversion, and relationship configuration.
 * Remember to add new properties to ValidateDBSchema as well.
 */
export interface ISchemaProperty {
    /** Data type of the property. */
    __type?: EType;
    /** Conversion rules to apply before validation or storage. */
    conversions?: IPropertyConversion;
    /** Validation rules to enforce on the property value. */
    validations?: IPropertyValidation;

    // Relationship configuration fields
    /** Target instance name for relationships (supports dot notation with _.get). */
    instance?: string;
    /** Target database name for relationships (supports dot notation with _.get). */
    database?: string;
    /** Target collection name for relationships (supports dot notation with _.get). */
    collection?: string;
    /** Target table name for relationships. */
    table?: string;

    /**
     * Target collection column/field name.
     * Eliminates the need to define t_key in deeply nested properties.
     * The value returned after nested save operations will be from this column.
     */
    column?: string;

    /**
     * Source column for virtual field deep population.
     * Specifies which column in the current table is used to generate this virtual field.
     */
    s_columnVirtualLinker?: string;

    /**
     * Target column for virtual field linking.
     * Required for columns where isVirtualField is true.
     * Specifies the column name in the target table that holds the primary key reference to this table.
     * Optional when the target table has only one column where collection/table equals this collection/table name.
     */
    t_columnVirtualLinker?: string;

    /** Indicates if this field is the primary key. */
    isPrimaryKey?: boolean;

    /**
     * Database-managed auto-increment.
     * The database system will automatically assign incremental values to this field.
     */
    isAutoIncrementByDB?: boolean;

    /**
     * Managed auto-increment.
     * Incremental values are assigned to this field.
     * Note: Has no effect if isAutoIncrementByDB is true.
     */
    isAutoIncrementByAM?: boolean | IIsAutoIncrementByAM;

    /**
     * Managed auto-generation.
     * Random values are generated for this field based on configuration.
     * Values are only generated when not provided in the request.
     * Note: Has higher priority than isAutoIncrementByAM.
     * Note: Has no effect if isAutoIncrementByDB is true.
     */
    isAutoGenerateByAM?: IIsAutoGenerateByAM;

    /**
     * Optimistic concurrency control field.
     * When true, the system will fail update/replace operations if the value in the request
     * differs from the database value, preventing concurrent modification conflicts.
     *
     * Requirements:
     * - This field must be included in update requests (mandatory).
     * - Consider using conversions.conversionFun to generate version values automatically.
     *
     * Limitations:
     * - Does not work with SCHEMA_UPDATE_MANY API (direct batch database updates).
     *
     * Use optimistic concurrency control to maintain data integrity by preventing
     * overwriting of concurrent modifications.
     */
    isConcurrencyControlField?: boolean;

    /**
     * Virtual field indicator.
     * When true, this field doesn't exist in the actual database table but only in the schema.
     * Virtual fields enable deep population and master save operations to get/store
     * related data in a single API call.
     */
    isVirtualField?: boolean;
}

export type ISchemaPropertyCustomApi = Pick<ISchemaProperty, '__type' | 'conversions' | 'validations'>;

export interface IIsAutoIncrementByAM {
    start: number;
    step?: number; // default value will be 1
}

export interface IIsAutoGenerateByAM {
    valueGeneratorType: EValueGeneratorType;
}

export enum EValueGeneratorType {
    GUID_UUID = 'GUID_UUID',
    ObjectID = 'ObjectID',
    ULID = 'ULID',
    ShortUUID = 'ShortUUID',
}

/**
 * Property conversion rules applied before validation or database storage.
 */
export interface IPropertyConversion {
    /** Remove whitespace from the beginning of the string. */
    trimStart?: boolean;
    /** Remove whitespace from the end of the string. */
    trimEnd?: boolean;
    /** Remove whitespace from both ends of the string. */
    trim?: boolean;
    /** Convert string to lowercase. */
    toLowerCase?: boolean;
    /** Convert string to uppercase. */
    toUpperCase?: boolean;
    /** Custom conversion function for advanced transformations. */
    conversionFun?: Function;

    /**
     * Default value configuration.
     * When a property is absent from save/replace payloads, this default value is applied.
     * The default value is converted to the property's type before application.
     * Empty strings and null values are handled based on configuration flags.
     */
    defaults?: IPropertyConversionDefaults;

    /** Enable encryption for this property value. */
    encryption?: boolean | IEncryptionDescription;

    // /** Enable decryption for this property value. */
    // decryption?: boolean | IEncryptionDescription;

    /** Enable hashing for this property value. */
    hashing?: boolean | IPropertyHashing;
}

/**
 * Default value configuration for schema properties.
 */
export interface IPropertyConversionDefaults {
    /**
     * Default value to apply when property is missing.
     * This value will be converted to the property's type before assignment.
     */
    defaultValue?: any;

    /**
     * Function to generate default values dynamically.
     * Note: defaultValue has higher priority. This function is only executed when defaultValue is not present.
     */
    defaultFun?: Function;

    /**
     * When true, replaces null values with the default value.
     * @default false
     */
    shouldReplaceNullWithDefault?: boolean;

    /**
     * When true, replaces empty string values with the default value.
     * @default false
     */
    shouldReplaceEmptyStringWithDefault?: boolean;
}

/**
 * Encryption configuration for schema properties.
 */
export interface IEncryptionDescription {
    /**
     * Encryption direction.
     * @default 'DB' for encryption (when saving to database)
     * @default 'User' for decryption (when sending to user)
     */
    sendingTo?: ESendingToSchema;

    /**
     * Path to encryption algorithm within the secret object.
     * @default 'common.encryptionAlgorithm'
     */
    encryptionAlgorithm?: string;

    /**
     * Path to encryption secret within the secret object.
     * @default 'common.secret'
     */
    secret?: string;

    /**
     * Path to nonce value within the secret object.
     * @default 'common.nonce' or falls back to 'common.secret'
     */
    nonce?: string;
}

/**
 * Hashing configuration for schema properties.
 */
export interface IPropertyHashing {
    /**
     * Hashing direction.
     * @default 'DB' for hashing (when saving to database)
     * @default 'User' for verification (when sending to user)
     */
    sendingTo?: ESendingToSchema;

    /**
     * Path to hashing algorithm within the secret object.
     * @default 'common.hashingAlgorithm'
     */
    hashingAlgorithm?: string;

    /**
     * Path to hashing secret within the secret object.
     * @default 'common.secret'
     */
    secret?: string;
}

/**
 * Direction for encryption/hashing/decryption operations.
 */
export enum ESendingToSchema {
    /** Apply operation when sending data to the database. */
    DB = 'DB',
    /** Apply operation when sending data to the user. */
    USER = 'USER',
}

/**
 * Response configuration for file download operations.
 */
export interface IDownloadResponse {
    /**
     * Override the download filename.
     * @example 'report.pdf'
     */
    __am__downloadFolderFileName?: string;

    /**
     * Path to the file in the uploads folder.
     * Should typically be a unique/random identifier with the original filename.
     * @example 'my.zip' or '1234567890_document.txt'
     */
    __am__downloadFilePath?: string;

    /**
     * Single file path, array of file paths, or array of file mapping objects for zip creation.
     * When using objects, specify source file system path and destination path within archive.
     */
    __am__downloadFileOrFolderPaths?: string | string[] | { fsSource: string; archiveDestination: string }[];

    /**
     * Files or folders to delete after the download is sent to the user.
     * Paths are relative to the uploads directory.
     */
    __am__cleanupFileOrFolderPaths?: string | string[];
}

// Below interface is used in Secret Management.
export interface ISecretType {
    common?: ISecretTypeCommon; // it is general purpose secret key section.
}

export interface ISecretTypeCommon extends Pick<IAuthTokenInfoCommon, 'authProviders'> {
    hashingAlgorithm?: 'SHA256'; // change in IPropertyHashing also
    nonce?: string; // if it is available, it will be used for hashing, if not available secret will be used for hashing

    encryptionAlgorithm?: 'AES' | 'RC4' | 'TRIPLEDES'; // encryptionAlgorithm  // encryptionAlgorithmDBPersist
    secret?: string; // secret // secretDBPersist

    encryptionAlgorithmFETransfer?: 'AES' | 'RC4' | 'TRIPLEDES'; // encryption algo used to decrypt data sent by FE.
    secretFETransfer?: string; // secret used to decrypt data sent by FE.
    feTransferDataValidityInSeconds?: number; // to validate value of createdAt // to (now - createdAt) > this value, means payload is invalid.

    connectionString: {
        mongodb?: string;
        mysql?: string;
        mariadb?: string;
        postgreSQL?: string;
    };
}

export interface IAuthTokenInfo {
    authTokenType?: EAuthTokenType;
    authTokenAM?: IAuthTokenAM;
    authTokenAMDB?: IAuthTokenAMDBRequest;
    authTokenCustom?: IAuthTokenAMDBRequest;

    authTokenAWS?: IAuthTokenAWS;
    authTokenAzureAD?: IAuthTokenAzureAD;
    authTokenGoogle?: IAuthTokenGoogle;
    testObj?: any;
}

/**
 * User authentication credentials.
 */
export interface IAuthTokenAM {
    /** Username. */
    u: string;
    /** Password. */
    p: string;
    /** Token expiration time in seconds. */
    expiresInSeconds?: number;
}

// export interface IRefreshTokenAM {
//     name?: string;
//     refresh_token: string;
// }

/**
 * Database user authentication configuration.
 */
export interface IAuthTokenAMDB {
    /** Name of DB authorization token generator. It will be used in get-token api with username & pass to generate token. */
    name?: string;

    /** Database instance name. */
    instance?: string;
    /** Database name. */
    database?: string;
    /** Collection name (MongoDB). */
    collection?: string;
    /** Table name (SQL databases). */
    table?: string;
    /** Column name containing the username. */
    usernameColumn?: string;
    /** Column name containing the password. */
    passwordColumn?: string;
    /**
     * Column tracking password change timestamp.
     * When used, the password field is not stored in the JWT token.
     * Instead, this timestamp value is included to detect password changes.
     */
    passwordChangedAtColumn?: string;

    /**
     * column name which holds values of, comma separated groups assigned to this db user.
     * "*" = means all groups of api user.
     * DB user can hit API if he/she has access in any of these groups.
     */
    groupsColumn?: string;
    /**
     * Number of users to load for testing purposes.
     * Controls dropdown population size during development.
     */
    countOfUsersForTesting?: number;

    /** Filter conditions for user queries. */
    condition?: any;
    /** Sort order for user list in testing dropdown. */
    sortUsersForTesting?: any;
    /** Fields to select from user records. */
    select?: any;
    /** Token expiration time in seconds. */
    expiresInSeconds?: number;
    /** If true, code will be executed on native process otherwise executed on sandbox. */
    runOnNativeProcess?: boolean;
}

export interface IAuthTokenAMDBRequest {
    /** Name of token generator */
    name?: string;
    /** Username. */
    u: string;
    /** Password. */
    p: string;
}

/**
 * AWS Cognito authentication configuration.
 */
export interface IAuthTokenAWS extends IAuthTokenGroupsProperties {
    /** AWS Cognito User Pool identifier. */
    cognitoUserPoolId: string;
    /** AWS region where the user pool is located. */
    region: string;
    /**
     * Type of Cognito token to validate.
     * - `access`: Access token validation
     * - `id`: ID token validation
     */
    tokenUse: 'access' | 'id';
    /**
     * Token expiration duration in milliseconds.
     * @default 3600000 (1 hour)
     * @maximum 3600000
     */
    tokenExpiration: number;
}

/**
 * Azure Active Directory authentication configuration.
 */
export interface IAuthTokenAzureAD extends IAuthTokenGroupsProperties {
    /**
     * Azure AD application (client) ID.
     * Also known as client_id in OAuth terminology.
     */
    appId: string;
    /** Azure AD tenant identifier. */
    tenant: string;

    /** Expected audience claim value in the token. */
    audience: string;
    /** Expected issuer claim value in the token. */
    issuer: string;
    /** Maximum number of retry attempts for token validation. */
    maxRetries: number;
}

/**
 * Group/role assignment configuration for third-party authentication providers.
 */
export interface IAuthTokenGroupsProperties {
    /** Field name in the token containing the unique user identifier. */
    sourceFieldOfUniqueId?: string;
    /** Database configuration for retrieving user groups/roles. */
    groupsDataSource?: {
        /** Database instance name. */
        instance: string;
        /** Database name. */
        database: string;
        /** Collection name (MongoDB). */
        collection?: string;
        /** Table name (SQL databases). */
        table?: string;
        /** Column matching the unique user identifier. */
        targetFieldForUniqueId: string;
        /** Column containing group/role assignments. */
        groupsColumn: string;
        /** Fields to select from the groups table. */
        select?: any;
    };
}

/**
 * Google OAuth authentication configuration.
 */
export interface IAuthTokenGoogle extends IAuthTokenGroupsProperties {
    /** Google OAuth client ID for token validation. */
    clientId: string;
}

/**
 * Error or warning details returned in API responses.
 */
export interface IResponseError {
    /** Error type classification. */
    type?: EErrorType;
    /** Field name where the error occurred. */
    field?: string;
    /** Human-readable error message. */
    message?: string;
    /** Suggested action to resolve the error or issue. */
    action?: string;
    /** The actual value that caused the error. */
    value?: any;
    /** HTTP status code associated with this error. */
    code?: EStatusCode;
    /** System-generated technical error message. */
    systemMessage?: string;
    /** Array index where error occurred (for batch operations). */
    dataIndex?: number;
    /** Stack trace information (may be present for debugging). */
    stack?: any;
    /** Sequence of API calls leading to this error. */
    apiCallSequence?: string[];
}

export enum EApiPaths {
    API = '/api',
    GEN = '/gen',
    SCHEMA = '/schema',
    CUSTOM_API = '/custom-api',
    SYSTEM_API = '/system-api',
    SITES = '/sites',

    // test--hook is hard coded in eval utils so please change that also if changing.
    TEST_HOOK = '/test--hook', // it is special url for custom api for hook to test hook code.
    ENCRYPT_DATA = '/encrypt-data',
    DECRYPT_DATA = '/decrypt-data',
    HASH_DATA = '/hash-data',
    GET_TOKEN = '/token',
    CALL_EXTERNAL_API = '/call-external-api',
    EXECUTE_PLAIN_QUERY = '/execute-plain-query', // it is special url for executing
    GET_SECRET_BY_NAME = '/get-secret-by-name', // it is special url for executing
    GET_REDIS_KEY = '/get-redis-key',
    SET_REDIS_KEY = '/set-redis-key',
    REMOVE_REDIS_KEY = '/remove-redis-key',
    RESET_REDIS_CACHE_DB = '/reset-redis-cache-db',
    RESET_REDIS_CACHE_CUSTOM_APIS = '/reset-redis-cache-custom-apis',
    RESET_REDIS_CACHE_SYSTEM_APIS = '/reset-redis-cache-system-apis',

    GET_TABLE_META = '/get-table-meta', // get table meta data for sql databases in some common format.
    CREATE_INDEXES = '/create-indexes', // create indexes on tables and collections, skipping the ones which exist.
    DROP_INDEXES = '/drop-indexes',
    GET_INDEXES = '/get-indexes',
    EMIT_EVENT = '/emit-event',
    EMIT_EVENT_WS = '/emit-event-ws',

    // validations
    IS_VALID_DATA_FOR_TABLE = '/is-valid-data-for-table',
    IS_VALID_DATA_FOR_CUSTOM_API = '/is-valid-data-for-custom-api',

    IS_VALID_CONNECTION_STRING = '/is-valid-connection-string',
}

/**
 * Query format for database operations (find, sort, pagination, etc.).
 */
export interface IQueryFormat {
    /** Filter criteria for selecting records. */
    find?: any;
    /** Join conditions for querying related tables. */
    find_join?: IFindJoinFormat[];
    /** Sort order specification. */
    sort?: any;
    /** Number of records to skip (for pagination). */
    skip?: number;
    /** Maximum number of records to return. */
    limit?: number;
    /** Fields to include or exclude in the result. */
    select?: any;
    /** Deep population configuration for nested data. */
    deep?: IApiParamsDeepFormat[] | string[] | string;
    /** Update data for bulk update operations. */
    set?: any;
    /** Group by clause for SQL queries. */
    groupBy?: any;
    /** Update data for updateMany API operations. */
    updateData?: any;
    /**
     * When true, includes total count of matching records in the response.
     * @default false
     */
    getTotalCount?: boolean;
    /** Additional custom query parameters. */
    [key: string]: any;
}

/**
 * Configuration for deep population of nested data in API responses.
 */
export interface IApiParamsDeepFormat<R = any, P extends string = never> {
    /** The column of this table which holds the id of the related row (the source key). Required. */
    s_key: IAMColumnName<R> | P;

    /**
     * Source column for virtual field deep population.
     * Specifies which column value is used to compare with t_keyColumnVirtualLinker in the target collection.
     */
    s_keyColumnVirtualLinker?: string;

    // Target collection/table configuration
    // t_apiPath?: string;
    /** Instance of the related table. The one of this table when absent. */
    t_instance?: IAMInstanceName;
    /** Database of the related table. The one of this table when absent. */
    t_db?: IAMAnyDatabaseName;
    /** The related table or collection. Not needed when the schema of `s_key` names it. */
    t_col?: IAMAnyTableName;
    /** The column of the related table to match. Its primary key when absent. */
    t_key?: string;
    /** Column in target table that holds data linking to the current table. */
    t_keyColumnVirtualLinker?: string;

    /** Nested deep population configuration. */
    deep?: IApiParamsDeepFormat[] | string[] | string;
    /** Fields to select from the populated data. */
    select?: any;

    // Advanced population features
    /** When true, populates as an array of objects; otherwise as a single object. */
    isMultiple?: boolean;
    /** Filter criteria for the populated data. */
    find?: any;
    /** Sort order for the populated data. */
    sort?: any;

    /**
     * Number of records to skip in the populated data.
     * Note: Cannot be directly supported in queries because all IDs are fetched at once.
     * Skip and limit are processed while setting multiple data.
     */
    skip?: number;

    /**
     * Maximum number of records in the populated data.
     * Note: Cannot be directly supported in queries because all IDs are fetched at once.
     * Skip and limit are processed while setting multiple data.
     */
    limit?: number;

    /**
     * Data fetching strategy for virtual fields (isVirtualField: true).
     * - `chunk`: Fetches data in chunks from database (default method with chunk size = 1000)
     * - `one_by_one`: Fetches nested data individually for each object (use when applying limit & skip with large datasets)
     */
    fetchingTechnique?: 'chunk' | 'one_by_one';

    /**
     * Configuration options for the fetching technique.
     * Only applicable when field has isVirtualField: true in schema.
     */
    fetchingTechniqueSettings?: {
        /**
         * Number of records to fetch per chunk.
         * @default 1000
         */
        chunkSize?: number;
    }
}

export interface IDeepFormat extends IApiParamsDeepFormat {
    // below is used in deep
    selectFromNextDeep?: any;
}

export interface IFindJoinFormat {
    t_instance?: string;
    t_db?: string;
    t_col: string;
    find: any;

    find_key_target?: string; // after find, put list of ids in this key of find // ex: address.country, address
    find_id_source?: string; // get ids from this source key instead of find property // ex: address.country
    sourceTablePrimaryKey?: string; // it will be present when user defines column in source/parent table schema. We will use it instead of child table primary key.
}

/**
 * Data validation rule for complex constraints.
 * Create an array of these in your schema to validate records on every update/save operation.
 */
export interface IDataValidation {
    /** Human-readable name for this validation rule. */
    name?: string;
    /** Array of field paths that participate in this validation. */
    paths: string[];
    /** Type of validation to perform. */
    type: EDataValidationType;
    /**
     * Custom error message to return when validation fails.
     * Can be a string or any object structure.
     */
    errorMessage?: string | any;
}

/**
 * Types of data validation rules.
 */
export enum EDataValidationType {
    /**
     * Super key (composite unique key) validation.
     * Ensures the combination of specified fields is unique across all records.
     * Note: All fields in the combination should be marked as required.
     */
    SUPER_KEY = 'SUPER_KEY',
}

/**
 * HTTP status codes used in API responses.
 */
export enum EStatusCode {
    /** Request succeeded. */
    OK = 200,
    /**
     * No content to return.
     * Note: Avoid using this as it prevents returning data payloads.
     */
    NO_CONTENT = 204,
    /** Resource created successfully. */
    CREATED = 201,
    /** Malformed request or invalid parameters. */
    BAD_REQUEST = 400,
    /** Authentication required or invalid credentials. */
    UNAUTHORIZED = 401,
    /** Client authenticated but lacks access permissions, or CORS error. */
    FORBIDDEN = 403,
    /**
     * Resource not found.
     * Note: 405 (Method Not Allowed) errors are converted to 404.
     */
    RESOURCE_NOT_FOUND = 404,
    /** Server encountered an unexpected error. */
    INTERNAL_SERVER_ERROR = 500,
}

/**
 * Configuration for making external API calls from backend code.
 */
export interface ICallApiFromBackend {
    /** Target API endpoint URL. */
    url: string;
    /**
     * HTTP method for the request.
     * @default 'GET'
     */
    method?: 'GET' | 'HEAD' | 'POST' | 'PUT' | 'DELETE' | 'CONNECT' | 'OPTIONS' | 'TRACE' | 'PATCH';
    /** Request timeout in milliseconds. */
    timeout?: number;
    /**
     * Request body payload : an object or an array is sent as JSON, a text as it is. `bodyType` sends it as a form,
     * as a form of several parts with files, as XML or as bytes.
     */
    body?: any;
    /** URL query parameters. */
    queryParams?: any;
    /** HTTP request headers. */
    headers?: any;
    /** Unique identifier for this API call (useful for referencing in pre/post processing). */
    id?: string;
    /** Data transformations to apply before making the request. */
    preProcess?: ICallApiFromBackendDataProcess[];
    /** Data transformations to apply after receiving the response. */
    postProcess?: ICallApiFromBackendDataProcess[];
    /** Response data from the API call (populated after execution). */
    output?: any;
    /**
     * Values for the placeholders of the URL : `{ id: 42 }` fills `:id` and `{id}` of
     * 'https://api.example.com/customers/:id'. Each value is written as a part of a path (`a/b` is `a%2Fb`).
     */
    pathParams?: any;
    /**
     * How a list of `queryParams` is written : 'json' is `ids=[1,2]`, 'repeat' is `ids=1&ids=2`, 'brackets' is
     * `ids[]=1&ids[]=2`, 'comma' is `ids=1,2`.
     * @default 'json'
     */
    queryArrayFormat?: 'json' | 'repeat' | 'brackets' | 'comma';
    /**
     * The form the body is sent in : 'json', 'form' (application/x-www-form-urlencoded), 'multipart'
     * (multipart/form-data : every key of the body is a field, and `{ file: 'reports/a.pdf' }` a file of the uploads
     * folder), 'text', 'xml', or 'binary' (bytes, their Base64 text, or `{ file }`). Without it an object is sent as
     * JSON, or as the form its `content-type` header names, and a text as it is.
     */
    bodyType?: 'json' | 'form' | 'multipart' | 'text' | 'xml' | 'binary';
    /**
     * Who asks : `{ type: 'basic', username, password }`, `{ type: 'bearer', token }`,
     * `{ type: 'apiKey', name, value, in: 'header' | 'query' }`, or
     * `{ type: 'oauth2', tokenUrl, clientId, clientSecret, scope }`, whose token is asked for, kept until it ends and
     * renewed when the API refuses it.
     */
    auth?: ICallApiAuth;
    /**
     * How the body of the answer is given : 'auto' (JSON when it is JSON, else its text, and its bytes when it is no
     * text), 'json' (anything else is an error), 'text', 'base64' (its bytes as Base64 text) or 'buffer' (its bytes).
     * @default 'auto'
     */
    responseType?: 'auto' | 'json' | 'text' | 'base64' | 'buffer';
    /**
     * Saves the body of the answer as a file of the uploads folder, and answers with `file` : `true` for a place of
     * its own, the place of the file ('reports/a.pdf'), a folder ('reports/'), or `{ path, fileName }`. Redirects are
     * followed. An answer whose status is not 200 to 299 is no file : it is given as any other answer.
     */
    download?: boolean | string | ICallApiDownload;
    /**
     * Follows the redirects of the answer : `true` for 10 at most, or how many. Another server is not sent the
     * `authorization` and `cookie` headers.
     * @default false
     */
    followRedirects?: boolean | number;
    /**
     * Sends the request again when it failed : how many times, or `{ count, delay, factor, maxDelay, statusCodes,
     * onNetworkError }`. The statuses 408, 429, 500, 502, 503 and 504 are tried again, and a request which got no
     * answer ; a `Retry-After` header of the answer is waited for.
     */
    retry?: number | ICallApiRetry;
    /**
     * Throws when the status of the answer is 400 or above : the error has the status as its `code`, and the
     * `statusCode`, the `headers` and the `body` of the answer.
     * @default false
     */
    throwOnError?: boolean;
    /**
     * The call may fail : a failure is not thrown, the answer has `ok: false` and the `error`, and the calls after it
     * run.
     * @default false
     */
    allowFailure?: boolean;
    /** The most bytes of the answer : 64 MB when it is not given, 2 GB for a `download`. */
    maxResponseSize?: number;
    /**
     * The address has to be on the internet : for one somebody typed (a webhook, a domain). The server looks it up once and
     * refuses it when it leads to the machine itself, to a private network or to the metadata of a cloud, and so does each
     * redirect which is followed. The error says no more than that.
     * @default false
     */
    onlyPublicAddresses?: boolean;
}

/**
 * Who asks, for `callExternalApi`.
 */
export interface ICallApiAuth {
    /** The kind of credentials. Without it, it is told by the keys which are given. */
    type?: 'basic' | 'bearer' | 'apiKey' | 'oauth2';
    /** 'basic' : the name of the user. */
    username?: string;
    /** 'basic' : the password of the user. */
    password?: string;
    /** 'bearer' : the token, sent as `Authorization: Bearer <token>`. */
    token?: string;
    /**
     * 'bearer' : the word before the token.
     * @default 'Bearer'
     */
    prefix?: string;
    /** 'apiKey' : the name of the header, or of the query parameter, the key is sent in. */
    name?: string;
    /** 'apiKey' : the key. */
    value?: string;
    /**
     * 'apiKey' : where the key is sent.
     * @default 'header'
     */
    in?: 'header' | 'query';
    /** 'oauth2' : the URL the token is asked of. */
    tokenUrl?: string;
    /** 'oauth2' : the id of the client. */
    clientId?: string;
    /** 'oauth2' : the secret of the client. */
    clientSecret?: string;
    /** 'oauth2' : the scopes which are asked for, separated by spaces. */
    scope?: string;
    /** 'oauth2' : the audience which is asked for, for the servers which take one. */
    audience?: string;
    /**
     * 'oauth2' : the grant.
     * @default 'client_credentials'
     */
    grantType?: string;
    /**
     * 'oauth2' : where the id and the secret of the client are sent, in the form of the request or in its
     * `Authorization: Basic` header.
     * @default 'body'
     */
    credentialsIn?: 'body' | 'header';
    /** 'oauth2' : what else the request of the token holds : the `username` and `password` of a password grant, a `resource`. */
    params?: any;
}

/**
 * Where `callExternalApi` saves the file it downloads.
 */
export interface ICallApiDownload {
    /**
     * The place of the file in the uploads folder ('reports/2026/a.pdf'), or a folder ('reports/') the file is saved
     * in under its own name. Without it the file gets a place of its own.
     */
    path?: string;
    /** The name of the file, for who it is sent on to. Without it, the name the server gives it, or the one of its URL. */
    fileName?: string;
}

/**
 * When `callExternalApi` sends a request again.
 */
export interface ICallApiRetry {
    /**
     * How many times the request is sent again : 10 at most.
     * @default 3
     */
    count?: number;
    /**
     * The milliseconds before the second try.
     * @default 300
     */
    delay?: number;
    /**
     * What the wait is multiplied by from one try to the next : 1 to 10.
     * @default 2
     */
    factor?: number;
    /**
     * The longest wait, in milliseconds. A `Retry-After` header of the answer is waited for up to this long.
     * @default 30000
     */
    maxDelay?: number;
    /**
     * The statuses which are tried again.
     * @default [408, 429, 500, 502, 503, 504]
     */
    statusCodes?: number[];
    /**
     * Whether a request which got no answer at all is tried again : no connection, a timeout.
     * @default true
     */
    onNetworkError?: boolean;
}

/**
 * A file `callExternalApi` sends : the value of a key of a 'multipart' body, or a 'binary' body. A file a form sent to
 * your custom API (`g.req.files`) is sent on as it is.
 */
export interface ICallApiFile {
    /** The place of a file in the uploads folder : 'reports/a.pdf'. */
    file?: string;
    /** What is sent in place of a file : a text, or bytes. */
    content?: any;
    /**
     * How `content` is written, when it is a text : 'base64' for the Base64 text of bytes.
     * @default 'utf8'
     */
    encoding?: 'utf8' | 'base64';
    /** The name the file is sent under. Without it, the name of `file`. */
    fileName?: string;
    /** The content type of the file. Without it, the one the end of its name says. */
    contentType?: string;
}

/**
 * A file `callExternalApi` saved (`download`).
 */
export interface ICallExternalApiFile {
    /**
     * The place of the file in the uploads folder. Your code reads it at 'uploads/' + path, and sends it on by
     * returning `{ __am__downloadFilePath: path }`.
     */
    path: string;
    /** The name of the file : the one the server gave it, the one of its URL, or the one the call gives it. */
    name: string;
    /** How many bytes it holds. */
    size: number;
    /** Its content type. */
    contentType: string;
}

/**
 * Data transformation mapping for API call pre/post processing.
 */
export interface ICallApiFromBackendDataProcess {
    /**
     * Source path for data extraction.
     * @example '1.resp.id' - Get 'id' from response of API call with id='1'
     */
    from?: string;
    /**
     * Destination path for data placement.
     * @example 'body.orderId' - Set 'orderId' in request body
     */
    to?: string;
}

/**
 * Configuration for sequential or parallel API call execution.
 */
export interface ICallApiFromBackendProcess {
    /** Execution strategy for the API calls. */
    type: EApiCallType,
    /** Nested process configuration or array of API call configurations. */
    data: ICallApiFromBackendProcess | ICallApiFromBackend[];
}

/**
 * API call execution strategies.
 */
export enum EApiCallType {
    /** Execute all API calls concurrently. */
    parallel = 'parallel',
    /** Execute API calls one after another in sequence. */
    sequential = 'sequential',
}

export interface IArrayOperationBody<R = any> {
    /** The rows to change. */
    find: IAMFind<R>;
    /** The fields of the rows to answer with. Not sent by g.sys.db.arrayOperations : its rows hold `_id` and the changed field. */
    select?: any;
    /** Run one after the other, each on every row `find` matches. */
    operations: IArrayOperation<R>[];
}

/**
 * Array operation specification for modifying array fields.
 */
export interface IArrayOperation<R = any> {
    /** Type of array operation to perform. */
    operation?: EArrayOperation | `${EArrayOperation}`;
    /** Field path to the array being modified. */
    path?: IAMColumnName<R>;
    /** Data to push into the array ($push operation). */
    dataToPush?: any[];
    /** Query to identify items to remove from array ($pull operation). */
    queryToRemove?: any;
    /** Array of items to remove from array ($pullAll operation). */
    dataToPull?: any[];
    /**
     * Direction for pop operation.
     * -1: Remove first element, 1: Remove last element.
     */
    direction?: -1 | 1;
    /**
     * Position for inserting data in push operation.
     * Used with $each operator when dataToPush is an array.
     */
    position?: number;
    /**
     * Number of elements to keep in array after push.
     * Must be used with $each operator.
     * Positive: Keep first N elements, Negative: Keep last N elements.
     */
    slice?: number;
    /**
     * Sort order to apply after push.
     * Must be used with $each operator.
     */
    sort?: number;
    /** Object to be used with $set operator for updating array elements. */
    dataToSet?: any;
    /**
     * Array of filter objects for identifying specific array elements.
     * Used with $set operator to conditionally update array items.
     */
    arrayFilters?: any[];
    /**
     * When true and value not found in $set operation, inserts new value.
     * @default false
     */
    upsert?: boolean;
}

/**
 * Request structure for token generation API calls.
 */
export interface IGetTokenRequest {
    /** Name of token generator */
    name?: string;
    /** Username. */
    u: string;
    /** Password. */
    p: string;
    /** Refresh token for obtaining a new access token without re-authenticating. */
    refresh_token?: string;
    /** Token expiration time in seconds. Used to get only AM user token. */
    expiresInSeconds?: number;
}

/**
 * A new token without the password : the `refresh_token` of an earlier answer, with the `name` of the token generator
 * for a person.
 */
export interface IGetTokenRefreshRequest {
    /** Name of the token generator, for the token of a person. */
    name?: string;
    /** `refresh_token` of an earlier answer of getToken. */
    refresh_token: string;
}

/**
 * Response structure for token generation API calls.
 */
export interface IGetTokenResponse {
    /** JWT authentication token. */
    token: string;
    /** Refresh token for obtaining new access tokens. */
    refresh_token: string;
    /**
     * Token expiration time.
     * @unit seconds
     */
    expires_in: number;
}

export interface IAuthTokenInfoCommon {
    apiAccessType?: EAPIAccessType; // api level setting

    /** Provide names of token generators */
    authProviders?: string[];
}

export interface IInstanceApiSettingsTypes extends IAuthTokenInfoCommon {
    /** Folder name of this item in git. It has to be unique, and it can contain [a-zA-Z0-9_ -] characters only. */
    name?: string;
    enableCaching?: boolean; // collection level setting
    acceptOnlyEncryptedData?: boolean; // database & collection & api level setting
    /**
     * Whose the rows of the table are (collection level setting) :
     * - 'shared' : everybody who may call an API of the table may read all of its rows (countries, products).
     * - 'owner' : each person reads, changes and removes their own rows only, through every API of the table. `rowOwner`
     *   says which ones they are.
     *
     * Calls of your code (`g.sys.db`) are not limited : code decides itself.
     */
    rowAccess?: 'shared' | 'owner';
    /** Which rows are a person's, for `rowAccess: 'owner'` (collection level setting). */
    rowOwner?: IRowOwner;
    /**
     * The columns persons may write themselves though they look like ones only your system decides, a harmless `status`
     * (collection level setting) : the API Security Report asks about them no more.
     */
    personsMayWrite?: string[];
    /**
     * The columns the server writes, whatever a person sends for them (collection level setting) : a new row gets these values,
     * and a change through the APIs leaves the columns as they are. `'NOW'` is the time of the save.
     * ```ts
     * serverWrites: { status: 'OPEN', active: true, created_at: 'NOW' },
     * ```
     * Calls of your code (`g.sys.db`) and the persons of `rowOwner.everybody` write them as before.
     */
    serverWrites?: { [column: string]: any };
    /**
     * What the database is for (database level setting) : the API Security Report puts the findings of the production
     * databases first, and says one line only of an unused one.
     */
    databasePurpose?: 'production' | 'test' | 'unused';
}

/**
 * Which rows of a table are a person's, for `rowAccess: 'owner'`. The rows are filtered by it, and every row a person
 * saves gets it, whatever the request says.
 * ```ts
 * rowAccess: 'owner',
 * rowOwner: { column: 'customer_id', identity: 'authAMDB._id' },
 * ```
 * The messages of a ticket belong to the person whose ticket it is :
 * ```ts
 * rowOwner: {
 *     through: { column: 'ticket_id', table: 'tickets', ownerColumn: 'user_id' },
 *     authorColumn: 'user_id',
 *     identity: 'authAMDB._id',
 * },
 * ```
 */
export interface IRowOwner {
    /** The column of the table which holds the person. Give this one, or `through`. */
    column?: string;
    /**
     * For a table whose rows hang on rows of another table, which persons own. A list names the tables on the way, the
     * closest first : the last one has the `ownerColumn`.
     */
    through?: IRowOwnerThrough | IRowOwnerThrough[];
    /** With `through` : the column which says who wrote a row. The person is written into it on every save. */
    authorColumn?: string;
    /** The field of the token which is the person : 'authAMDB._id', 'authGoogle.sub'. */
    identity: string;
    /** Persons who reach every row. Their token alone decides it : take a field persons can not change themselves. */
    everybody?: IRowOwnerEverybody | IRowOwnerEverybody[];
}

/** A table the rows of another one hang on. */
export interface IRowOwnerThrough {
    /** The column which holds the key of a row of `table` : a column of the table of the settings, or of the table before in the list. */
    column: string;
    /** The table the rows hang on, in the same database unless `instance` and `database` name another one. */
    table: string;
    /** The column of `table` which holds the person (the last one of a list has it). */
    ownerColumn?: string;
    /** The column of `table` whose values `column` holds : its primary key when missing. */
    key?: string;
    instance?: string;
    database?: string;
}

/** Persons who reach every row of a table : `{ field: 'authAMDB.user_type', values: ['ROOT'] }`. */
export interface IRowOwnerEverybody {
    /** A field of the token of a person. A list, or a text with commas, matches with one of its parts. */
    field: string;
    values: (string | number | boolean)[];
}

export type IInstanceApiSettingsTypesForAPI = Omit<IInstanceApiSettingsTypes, 'enableCaching' | 'rowAccess' | 'rowOwner' | 'personsMayWrite' | 'serverWrites' | 'databasePurpose'>;

/**
 * Configuration settings for custom API endpoints.
 */
export interface ICustomApiSettingsTypes extends IAuthTokenInfoCommon {
    /** Unique name identifier for the custom API. */
    name: string;
    /** A name for people, next to `name`. It is kept in this file only. */
    label?: string;
    /**
     * URL path for accessing this API. A part which starts with `:` takes a value : `/users/:id` answers `/users/5`,
     * and the code reads `g.req.params.id` (`'5'`). A path written in full is found first : `/users/me` wins over
     * `/users/:id` for `/users/me`.
     */
    path: string;
    /** HTTP method(s) accepted by this API. */
    requestMethod: ERequestMethod;
    /**
     * The `Authorization` header is the caller's own : a value which is no token of the admin panel goes to the code
     * (`g.req.headers.authorization`) instead of being refused. For APIs which check tokens of their own.
     * @default false
     */
    ownAuthorizationHeader?: boolean;
    /**
     * The code gets the body as it came, byte for byte, in Base64 : `g.req.rawBody`. For webhooks which sign their body
     * (Stripe, GitHub, Shopify…). A form of several parts has none.
     * @default false
     */
    keepRawBody?: boolean;
    /** Enable response caching for this API. */
    enableCaching?: boolean;
    /**
     * Cache invalidation triggers.
     * Specifies which data changes should reset this API's cache.
     * @example ['ins.db.col', 'api_bundle.version']
     */
    resetCacheOnModificationOf?: string[];
    /** Require encrypted request payloads for this API. */
    acceptOnlyEncryptedData?: boolean;

    /** Schema definition for request body validation. */
    reqBodySchema?: ISchemaTypeCustomApi;
    /** Schema definition for query parameter validation. */
    reqQueryParametersSchema?: ISchemaTypeCustomApi;

    /**
     * Execute code on the machine of the server (a runner of its runtime : Node.js, Bun or Deno) instead of a sandbox.
     *
     * Benefits:
     * - Faster execution (no sandbox overhead)
     * - The packages of the Sandbox Settings of its language (or of its group of separate sandboxes) : installed on the
     *   machine of the server for it, the first time it runs
     * - Access to the packages of the folder the server runs in (its `node_modules`) and to the programs of the machine
     * - Full access to global variable 'g'
     *
     * Limitations:
     * - No Dockerfile, version or sandbox count : the runtime of the machine runs it
     *
     * ⚠️ WARNING: Use with extreme caution!
     * - Poor code can freeze the entire server
     * - May cause unexpected behavior
     * - Only use if you fully understand the implications
     *
     * @default false
     */
    runOnNativeProcess?: boolean;

    /**
     * Maximum time (in seconds) the system will allow this custom API to complete its operation.
     * Converted to milliseconds and sent as the 'x-am-sandbox-timeout' header.
     * @default 10
     */
    customApiTimeoutInSeconds?: number;

    /**
     * Dedicated sandbox configuration for this API, shared by every custom API which names the same group.
     * Note: with runOnNativeProcess the code runs on the machine of the server, on the runtime of the group and with
     * its packages : the version, Dockerfile, sandbox count and restart are the ones of sandboxes, which it has none of.
     * Note: "Automatic Sandbox Restart In Seconds" setting is overridden by this configuration.
     */
    separateSandboxSettings?: ISeparateSandboxSettings;

    /** File upload configuration and restrictions. */
    fileUpload?: IFileUploadSettings;

    /**
     * How an API which needs no token (`apiAccessType: T.EAPIAccessType.IS_PUBLIC`) knows who calls it : a webhook, a link in
     * a mail, an installed product. The API Security Report reads the code for the check you name here.
     * ```ts
     * publicAccess: { check: 'SIGNATURE', reason: 'Called by Stripe' },
     * ```
     */
    publicAccess?: IPublicAccess;
}

/** How an API which needs no token knows who calls it. */
export interface IPublicAccess {
    /**
     * - 'SIGNATURE' : the caller signs what it sends with a secret (`g.sys.system.verifySignature`).
     * - 'SHARED_KEY' : the caller sends a key only you two know.
     * - 'STORED_KEY' : each caller has a key of their own, which stands in a table (`table`, `column`). The code finds the row
     *   of the key first, and goes no further without one.
     * - 'NONE' : anybody may call it, and it gives and changes nothing which matters. The report asks no more about it then.
     */
    check: 'SIGNATURE' | 'SHARED_KEY' | 'STORED_KEY' | 'NONE';
    /** Who calls it, and why it can not send a token. */
    reason: string;
    /** 'STORED_KEY' : the table the keys stand in. */
    table?: string;
    /** 'STORED_KEY' : the column of the keys, or of their hashes : `apiTokenHash`. */
    column?: string;
}

/**
 * File upload configuration and validation rules.
 */
export interface IFileUploadSettings {
    /**
     * Enable or disable file upload functionality.
     * @default true
     */
    enable?: boolean;

    /**
     * Whitelist of form fields allowed for file uploads.
     * If specified, only these fields can receive file uploads.
     */
    allowFileUploadFields?: EFilesVariables[];

    /**
     * Field-specific validation rules for uploaded files.
     * Configure size limits and allowed file types per field.
     */
    validations?: {
        [key in EFilesVariables]?: IFileUploadSettingsValidations;
    }
}

/**
 * Validation rules for file uploads.
 */
export interface IFileUploadSettingsValidations {
    /**
     * Minimum allowed file size in bytes.
     * System throws error if uploaded file is smaller than this value.
     */
    minFileSizeBytes?: number;
    /**
     * Maximum allowed file size in bytes.
     * System throws error if uploaded file exceeds this value.
     */
    maxFileSizeBytes?: number;
    /**
     * Allowed file extensions (including the dot).
     * @example ['.png', '.jpeg', '.jpg', '.pdf']
     */
    allowedExtensionsArr?: string[];
}

/**
 * What code on Deno may do, by the names of Deno's own options (`net` : `--allow-net`). Each is true (all of it), false
 * (nothing), or a list (only these).
 */
export interface IDenoPermissions {
    /** The network : hosts, with a port or without (`api.stripe.com`, `10.0.0.5:8080`, `*.example.com`). */
    net?: boolean | string[];
    /** Files which are read : files and folders. */
    read?: boolean | string[];
    /** Files which are written : files and folders. */
    write?: boolean | string[];
    /** The variables of the environment, by their names (`STRIPE_KEY`, `AWS_*`). */
    env?: boolean | string[];
    /** Other programs, by their names (`ffmpeg`) : the Dockerfile of the sandbox installs them. */
    run?: boolean | string[];
    /** Native libraries : files and folders. */
    ffi?: boolean | string[];
    /** What the machine says of itself (`hostname`, `cpus`). */
    sys?: boolean | string[];
    /** The hosts code is imported from by its address (`esm.sh`) : packages of npm and JSR need none. */
    import?: boolean | string[];
}

/**
 * What one sandbox may take of its server. One which is left out is the one of the Sandbox Settings. 0 : no limit, whatever
 * they say.
 */
export interface ISandboxResources {
    /**
     * The most memory of one sandbox, in MB : all of its runners together, with the programs the code starts. 128 at the
     * least. Code which needs more ends with an error which says so, and only its runner does.
     * @example 1024
     */
    memoryMb?: number;
    /**
     * The most processors of one sandbox : 1.5 is one and a half.
     * @example 2
     */
    processors?: number;
    /**
     * The most runners (processes which run the code) one sandbox opens : a whole number up to 256. 0 is automatic, as many
     * as the server has CPU cores and the memory and the processors of the sandbox have room for.
     * @example 4
     */
    runners?: number;
    /**
     * The most memory of one runner, in MB, without the programs its code starts. 0 : as much as its sandbox has.
     * @example 512
     */
    runnerMemoryMb?: number;
    /**
     * The shared memory of one sandbox (/dev/shm), in MB : a browser (Playwright, Puppeteer) needs 1024. 0 : the 64 MB of
     * Docker. It is part of the memory of the sandbox.
     * @example 1024
     */
    sharedMemoryMb?: number;
}

/**
 * Configuration for dedicated sandbox environments.
 */
export interface ISeparateSandboxSettings {
    /**
     * Sandbox group identifier for resource sharing.
     *
     * When specified (e.g., "Sandbox_Group_1"), the system creates dedicated sandboxes
     * for this entity, independent of the global "Automatic Sandbox Restart In Seconds" setting.
     * The other settings below are the ones of these sandboxes : they need the group.
     *
     * All custom APIs with the same group identifier share the same sandboxes,
     * meaning all their packages are available during execution, and what one of them leaves in `g.shared` the
     * others find there. So they share the runtime, version, Dockerfile, resources, sandbox count and restart : name each
     * in one of them (or the same in each), another value in another API of the group is refused when it is saved.
     *
     * @example "Sandbox_Group_1"
     */
    enableSeparateSandboxForThis?: string;

    /**
     * The runtime of this sandbox : 'node', 'bun' or 'deno'. It wins over the runtime the code names. The runtime of the Sandbox Settings when absent, with
     * the version and Dockerfile the Sandbox Settings keep for that runtime.
     * Needs enableSeparateSandboxForThis.
     * @example 'bun'
     */
    runtime?: 'node' | 'bun' | 'deno';

    /**
     * The version of the image of the runtime : any tag of its official image. The version of the Sandbox Settings
     * for that runtime when absent. Needs enableSeparateSandboxForThis.
     * @example '24'
     */
    version?: string;

    /**
     * What the code of these sandboxes may do, for sandboxes of Deno : each permission is true (all of it), false (nothing)
     * or a list (only these). One which is left out is the one of the Sandbox Settings, where the code may do everything
     * inside its sandbox unless they say otherwise. Needs enableSeparateSandboxForThis.
     * @example { net: ['api.stripe.com'], run: false }
     */
    permissions?: IDenoPermissions;

    /**
     * The most sandboxes of this group at a time, on each server : a whole number from 1 to 50. The sandbox count of
     * the Sandbox Settings when absent. Needs enableSeparateSandboxForThis.
     * @example 2
     */
    sandboxCount?: number;

    /**
     * What one sandbox of this group may take of its server : memory, processors, how many runners. Each one which is left
     * out is the one of the Sandbox Settings. Needs enableSeparateSandboxForThis.
     * @example { memoryMb: 2048, processors: 2, sharedMemoryMb: 1024 }
     */
    resources?: ISandboxResources;

    /**
     * Custom Dockerfile for this sandbox, with the markers {{AM_BASE_IMAGE}}, {{AM_PACKAGES}} and {{AM_RUNNER}} the
     * server fills in. The Dockerfile of the language in the Sandbox Settings when absent.
     */
    dockerFileOfSandbox?: string;

    /**
     * Package installation configuration.
     * Only applies when enableSeparateSandboxForThis is set.
     */
    packages?: {
        /**
         * Grant access to all admin packages.
         * When true, this sandbox has the packages of its language in the Sandbox Settings, and its own ones
         * (sandboxPackages) on top of them.
         * @default false
         */
        allowAllPackagesOfAdmin?: boolean;

        /**
         * Custom package list for this sandbox, installed in it only.
         * With allowAllPackagesOfAdmin, they come on top of the packages of the Sandbox Settings : a package in both is
         * installed once, in the version given here.
         */
        sandboxPackages?: {
            /** The name of the package in npm. */
            name: string;
            /** Its version : empty for the latest one. */
            version: string;
        }[];
    }

    /**
     * Automatic restart configuration.
     * Sandbox restarts gracefully without failing any requests : a new sandbox starts while the old one still takes
     * the requests, then the old one takes no more and goes once its requests are over.
     */
    autoRestart?: {
        /**
         * Restart interval in seconds : 60 at least (0 : never).
         * Only effective when enableSeparateSandboxForThis is set.
         * Sandbox restarts automatically after this duration from its creation.
         */
        afterTheseMuchSeconds?: number;
    }
}

export interface ISystemApiSettingsTypes extends IAuthTokenInfoCommon {
    enableCaching?: boolean; // collection level setting
    acceptOnlyEncryptedData?: boolean; // database & collection & api level setting
}

/**
 * Supported authentication token types.
 */
export enum EAuthTokenType {
    /** Native user authentication. */
    AM = 'AM',
    /** Database-backed user authentication. */
    AM_DB = 'AM_DB',
    /** Write your own logic to generate token and validate token */
    CUSTOM_TOKEN_GENERATOR = 'CUSTOM_TOKEN_GENERATOR',
    /** Google OAuth authentication. */
    GOOGLE = 'GOOGLE',
    /** AWS Cognito authentication. */
    AWS = 'AWS',
    /** Azure Active Directory authentication. */
    AZURE = 'AZURE',
    /** The users of a project moved from Supabase : its JWTs and API keys (`g.req.auth.authSupabase`). */
    SUPABASE = 'SUPABASE',
    // Future authentication providers:
    // GITHUB = 'GITHUB',
    // FACEBOOK = 'FACEBOOK',
    // TWITTER = 'TWITTER',
}

/**
 * Array modification operations for MongoDB-style array manipulations.
 */
export enum EArrayOperation {
    /** Add elements to the end of an array. */
    push = 'push',
    /** Add elements to array only if they don't already exist (prevents duplicates). */
    addToSet = 'addToSet',
    /** Remove all array elements matching a query. */
    pull = 'pull',
    /** Remove all specified values from array. */
    pullAll = 'pullAll',
    /** Remove first or last element from array. */
    pop = 'pop',
    /** Update specific array elements matching filter criteria. */
    set = 'set',
}

/**
 * Access control levels for API endpoints.
 */
export enum EAPIAccessType {
    /**
     * API is not accessible from outside.
     * Can only be invoked from custom API code and internal global "g" object.
     */
    NO_ACCESS = 'NO_ACCESS',

    /**
     * API is publicly accessible without authentication.
     * No token required to access this endpoint.
     */
    IS_PUBLIC = 'IS_PUBLIC',

    /**
     * API requires authentication token.
     * Token requirements depend on authTokenInfo configuration.
     */
    TOKEN_ACCESS = 'TOKEN_ACCESS',
}

/**
 * The APIs at hand in your code. Every call is async : `await` it.
 * Without `getFullResponse` a call returns the `data` of the API and throws its `errors` (an array of IResponseError) ;
 * with `getFullResponse` true it returns the whole response `{ success, statusCode, data, errors, ... }` and does not
 * throw them.
 */
export interface IAMGlobalSys {
    /**
     * The schema APIs of your tables : getAll, getById, query, saveSingleOrMultiple, masterSave, updateById,
     * updateMany, replaceById, removeById, removeByQuery, aggregate, count, distinct... `db.gen` : the same without schema.
     */
    db: ICommonApisSchema;
    /**
     * The system APIs : encrypt, decrypt, hash, getToken, getSecret, callExternalApi, executeQuery, getTableMeta,
     * createIndexes, getIndexes, emitEvent, emitEventWS, data validations...
     */
    system: IAMGlobalSysSystem;
    /** Your own keys in Redis (getKey, setKey, removeKey) and the resets of the cached answers of APIs. */
    cache: IAMGlobalSysCache;
    /** Helpers of the test cases. Only available while a test case runs. */
    test: IAMGlobalSysTest;
}

/**
 * What a test case can do besides calling `g.sys` : run a custom API of the account inside the test, with its mocks,
 * mock a call from the code, and look at the calls the mocks answered.
 */
export interface IAMGlobalSysTest {
    /**
     * Runs a custom API of this account here, in the process of the test, with the mocks of the test in effect for
     * every `g.sys` call the API makes. Returns what the API returned. The errors it throws are thrown here.
     * The pre and post hooks of the API are not run : this is the code of the API alone.
     * With `getFullResponse` true : `{ data, statusCode, headers, logs, warnings, shared }`.
     */
    runCustomApi<T = any>(options: IRunCustomApiOptions, getFullResponse?: false): Promise<T>;
    runCustomApi<T = any>(options: IRunCustomApiOptions, getFullResponse?: true): Promise<IRunCustomApiFullResponse<T>>;
    runCustomApi<T = any>(options: IRunCustomApiOptions, getFullResponse?: boolean): Promise<T | IRunCustomApiFullResponse<T>>;
    /**
     * Adds one or more mocks for the rest of the small test. They win over the mocks of the test case document. A mock
     * answers with a value, with errors (`error`), or with a function of the arguments of the call, as many times as
     * it says (`times`).
     */
    mock(mock: ITestCaseCodeMock | ITestCaseCodeMock[]): void;
    /** Removes the mocks of `method` for the rest of the small test, or every mock when no method is given. */
    clearMocks(method?: string): void;
    /** The calls the mocks answered so far in this small test, optionally only those of `method`. */
    calls(method?: string): ITestCaseMockCall[];
}

export interface IRunCustomApiOptions {
    /** Name of the custom API. */
    name: string;
    /** Version of the API to run (`version` or `name` of the version). Default : the code the API serves now. */
    version?: string;
    /** The body of the request the API is run with. */
    body?: any;
    /** Its query parameters. */
    query?: any;
    /** Path parameters of the API. */
    params?: any;
    /** Its headers. */
    headers?: any;
}

export interface IRunCustomApiFullResponse<T> {
    /** What the API returned. */
    data: T;
    /** The status code its code set. */
    statusCode?: number;
    /** The headers its code set. */
    headers: any;
    /** The lines its code logged. */
    logs: string[];
    /** The warnings its code added. */
    warnings: any[];
    /** What its code left in `g.res.shared`. */
    shared: any;
}

/**
 * A mock written in the code of a test case, next to the small test (`mocks: [...]`) or added while it runs
 * (`g.sys.test.mock(...)`). It answers a `g.sys` call instead of the real API.
 */
export interface ITestCaseCodeMock {
    /** The mocked call : the id of the API (`SCHEMA_GET_ALL`) or its name in code (`g.sys.db.getAll`, `db.getAll`). */
    method: string;
    /**
     * When the mock applies : one entry per argument of the call, in order. An object matches an argument which has
     * (at least) the same keys with the same values, at any depth, a string, a number or a boolean must be equal, a
     * function is called with the argument and must return true. No `when` : the mock answers every call of the method.
     */
    when?: any | any[];
    /**
     * The answer : a value, or a function called with the arguments of the call (it may be async) : what it returns is
     * the answer, what it throws the failure of the call.
     */
    return?: any | ((...args: any[]) => any);
    /**
     * The call fails with these errors instead, as the API would fail : a text (the message), an error
     * `{ message, code }`, a list of errors, or `true`. An error without a `code` has 500.
     */
    error?: any;
    /** The mock answers this many calls, then the next mock (or the real API) answers. No `times` : every call. */
    times?: number;
}

/** One call a mock answered, see `g.sys.test.calls()`. */
export interface ITestCaseMockCall {
    /** Id of the API, e.g. `SCHEMA_GET_ALL`. */
    method: string;
    /** Its name in code, e.g. `g.sys.db.getAll`. */
    name: string;
    /** The arguments of the call. */
    args: any[];
}

/**
 * The schema APIs of your tables, from code. Write the instance, database and table names as text : the editor
 * suggests them, the rows come back with the columns of the table (from its schema), and `find`, `select`, `sort`,
 * `deep`, `saveData`, `updateData` suggest those columns.
 * ```ts
 * const rows = await g.sys.db.query({ instance: 'mysql8', database: 'inventory', collection: 'customers', find: { pincode: { $gte: 382345 } } });
 * rows[0].first_name;
 * ```
 * - The hooks of the called API are skipped, unless `skipHookRunning: false`.
 * - Without `getFullResponse` a call returns the `data` of the API and throws its `errors` (an array of IResponseError).
 *   With `getFullResponse` true it returns the whole response `{ success, statusCode, data, errors, ... }`.
 * - Another row type than the one of the table : give it, `g.sys.db.getAll<db.mysql8.inventory.ICustomers>({ ... })`.
 * - A column populated by `deep` holds the related row : its type becomes `any`.
 */
export interface ICommonApisSchema {
    /** The same calls on the generated APIs : getAllGen, queryGen... without schema, `find` compares the values as you send them. */
    gen: ICommonApisGen;

    /**
     * Rows of a table : the get all schema API. `queryParams` : find, sort, skip, limit, select, deep, getTotalCount.
     * ```ts
     * const rows = await g.sys.db.getAll({
     *     instance: 'mongodb', database: 'shop', collection: 'products',
     *     queryParams: { find: { price: { $gt: 10 } }, sort: '-price', limit: 10 },
     * });
     * ```
     * @param getFullResponse true : the whole response (with `totalCount` for getTotalCount) instead of the rows.
     */
    getAll<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsGetAll<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: false,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P>[]>;
    getAll<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsGetAll<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P>[]>>;
    getAll<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsGetAll<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: boolean,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P>[] | IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P>[]>>;

    /**
     * Rows of a table one by one, without holding them all in memory : `callback` gets each row as it is read, and a
     * promise it returns is awaited. Resolves when every row was given, throws the errors of the API.
     * ```ts
     * await g.sys.db.getAllByStream({ instance: 'mongodb', database: 'shop', collection: 'orders' }, async (order) => {
     *     total += order.amount;
     * });
     * ```
     */
    getAllByStream<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsGetAll<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        callback: (row: IAMPopulated<IAMRow<T, I, D, C>, P>) => any,
    ): Promise<void>;

    /**
     * One row by its primary key, or by the column named in `primaryKey`. `null` when there is none.
     * ```ts
     * const customer = await g.sys.db.getById({ instance: 'mysql8', database: 'inventory', collection: 'customers', id: 1 });
     * ```
     */
    getById<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsGetById<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: false,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P> | null>;
    getById<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsGetById<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P> | null>>;
    getById<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsGetById<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: boolean,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P> | null | IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P> | null>>;

    /**
     * Inserts one row (an object in `saveData`) or several (an array). The schema checks, converts and completes the
     * values first (ids, defaults, encryption...) ; an error refuses the whole call. Returns the saved row, or the saved
     * rows for an array. With `returnData: false` it returns `{ savedRowsCount }` only, and does not read the rows back.
     * ```ts
     * const product = await g.sys.db.saveSingleOrMultiple({ instance: 'mongodb', database: 'shop', collection: 'products', saveData: { name: 'Pen', price: 2 } });
     * const { savedRowsCount } = await g.sys.db.saveSingleOrMultiple({ instance: 'mongodb', database: 'shop', collection: 'products', saveData: rows, returnData: false });
     * ```
     */
    saveSingleOrMultiple<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsSave<I, D, C, S>, 'skipConcurrencyControl'> & { returnData: false },
        getFullResponse?: false,
    ): Promise<ISavedCountAPIResponse>;
    saveSingleOrMultiple<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsSave<I, D, C, S>, 'skipConcurrencyControl'> & { returnData: false },
        getFullResponse: true,
    ): Promise<IAPIResponse<ISavedCountAPIResponse>>;
    saveSingleOrMultiple<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsSave<I, D, C, S>, 'skipConcurrencyControl'>,
        getFullResponse?: false,
    ): Promise<IAMSaved<IAMRow<T, I, D, C>, S>>;
    saveSingleOrMultiple<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsSave<I, D, C, S>, 'skipConcurrencyControl'>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMSaved<IAMRow<T, I, D, C>, S>>>;
    saveSingleOrMultiple<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsSave<I, D, C, S>, 'skipConcurrencyControl'>,
        getFullResponse?: boolean,
    ): Promise<IAMSaved<IAMRow<T, I, D, C>, S> | IAPIResponse<IAMSaved<IAMRow<T, I, D, C>, S>>>;

    /**
     * Saves a tree of related rows in one call : each object is inserted, or updated when it has its primary key ;
     * nested objects go to their own tables (the relations of the schema) and arrays fill one-to-many relations. A
     * failure reverts everything. Returns the saved row, or rows for an array, with the ids of the nested rows. With
     * `returnData: false` it returns `{ savedRowsCount }` only.
     */
    masterSave<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: IApiParamsSave<I, D, C, S> & { returnData: false },
        getFullResponse?: false,
    ): Promise<ISavedCountAPIResponse>;
    masterSave<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: IApiParamsSave<I, D, C, S> & { returnData: false },
        getFullResponse: true,
    ): Promise<IAPIResponse<ISavedCountAPIResponse>>;
    masterSave<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: IApiParamsSave<I, D, C, S>,
        getFullResponse?: false,
    ): Promise<IAMSaved<IAMRow<T, I, D, C>, S>>;
    masterSave<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: IApiParamsSave<I, D, C, S>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMSaved<IAMRow<T, I, D, C>, S>>>;
    masterSave<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: IApiParamsSave<I, D, C, S>,
        getFullResponse?: boolean,
    ): Promise<IAMSaved<IAMRow<T, I, D, C>, S> | IAPIResponse<IAMSaved<IAMRow<T, I, D, C>, S>>>;

    /**
     * MongoDB : changes array fields of every row `find` matches, one operation after the other : push, addToSet, pull,
     * pullAll, pop, set. Returns one entry per operation : the rows `find` matches, with `_id` and the changed field.
     * ```ts
     * await g.sys.db.arrayOperations({
     *     instance: 'mongodb', database: 'shop', collection: 'carts', find: { _id: cartId },
     *     operations: [{ operation: 'push', path: 'items', dataToPush: [{ sku: 'PEN', qty: 1 }] }],
     * });
     * ```
     */
    arrayOperations<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IArrayOperationBody<IAMNoInfer<IAMRow<T, I, D, C>>> & IAMGlobalBaseParams<I, D, C>,
        getFullResponse?: false,
    ): Promise<IAMPartialRow<IAMRow<T, I, D, C>>[][]>;
    arrayOperations<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IArrayOperationBody<IAMNoInfer<IAMRow<T, I, D, C>>> & IAMGlobalBaseParams<I, D, C>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMPartialRow<IAMRow<T, I, D, C>>[][]>>;
    arrayOperations<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IArrayOperationBody<IAMNoInfer<IAMRow<T, I, D, C>>> & IAMGlobalBaseParams<I, D, C>,
        getFullResponse?: boolean,
    ): Promise<IAMPartialRow<IAMRow<T, I, D, C>>[][] | IAPIResponse<IAMPartialRow<IAMRow<T, I, D, C>>[][]>>;

    /**
     * Updates the row with this `id` : only the columns of `updateData` change. Returns the row after the change
     * (`returnDocument: 'before'` : as it was), `null` when there is no such row (`throwErrorIfRecordNotFound` : a 404).
     * ```ts
     * const product = await g.sys.db.updateById({ instance: 'mongodb', database: 'shop', collection: 'products', id: productId, updateData: { price: 3 } });
     * ```
     */
    updateById<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsUpdate<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: false,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P> | null>;
    updateById<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsUpdate<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P> | null>>;
    updateById<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsUpdate<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: boolean,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P> | null | IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P> | null>>;

    /**
     * Updates the columns of `updateData` in every row `find` matches. Returns `{ updatedRowsCount }`, the rows the
     * database really changed. With `returnData: true` it returns `updatedRows` too : the rows `find` matched, as they
     * are after the update.
     */
    updateMany<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsUpdateMany<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: false,
    ): Promise<IUpdateManyAPIResponse<IAMRow<T, I, D, C>>>;
    updateMany<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsUpdateMany<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IUpdateManyAPIResponse<IAMRow<T, I, D, C>>>>;
    updateMany<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsUpdateMany<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: boolean,
    ): Promise<IUpdateManyAPIResponse<IAMRow<T, I, D, C>> | IAPIResponse<IUpdateManyAPIResponse<IAMRow<T, I, D, C>>>>;

    /** Replaces the whole row with this `id` by `updateData`. Returns the new row, `null` when there is no such row. */
    replaceById<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsUpdate<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: false,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P> | null>;
    replaceById<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsUpdate<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P> | null>>;
    replaceById<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsUpdate<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: boolean,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P> | null | IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P> | null>>;

    /** Removes the row with this `id`. Returns the removed row, `null` when there was none. */
    removeById<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsRemove<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: false,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P> | null>;
    removeById<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsRemove<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P> | null>>;
    removeById<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsRemove<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: boolean,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P> | null | IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P> | null>>;

    /**
     * Removes every row `find` matches. Without `find`, or with `{}`, every row of the table goes.
     * Returns `{ deletedRowsCount }`. With `returnData: true` it returns `{ deletedRows, deletedRowsCount, ids }` : the
     * rows are read before they go, as they were.
     */
    removeByQuery<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsRemoveByQuery<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: false,
    ): Promise<IDeleteAPIResponse<IAMRow<T, I, D, C>>>;
    removeByQuery<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsRemoveByQuery<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IDeleteAPIResponse<IAMRow<T, I, D, C>>>>;
    removeByQuery<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsRemoveByQuery<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: boolean,
    ): Promise<IDeleteAPIResponse<IAMRow<T, I, D, C>> | IAPIResponse<IDeleteAPIResponse<IAMRow<T, I, D, C>>>>;

    /**
     * Rows matching `find` : the query schema API, with sort, skip, limit, select, deep, groupBy (SQL), getTotalCount.
     * `find` takes the MongoDB operators on every database, and dotted keys reach columns of related tables.
     * ```ts
     * const customers = await g.sys.db.query({
     *     instance: 'mysql8', database: 'inventory', collection: 'customers',
     *     find: { $or: [{ pincode: { $gte: 382345 } }, { 'orders.status': 'PAID' }] }, sort: { pincode: -1 }, limit: 20,
     * });
     * ```
     */
    query<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsQuery<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: false,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P>[]>;
    query<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsQuery<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P>[]>>;
    query<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsQuery<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: boolean,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P>[] | IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P>[]>>;

    /**
     * Like query, the rows given one by one to `callback` (a promise it returns is awaited), without holding them all in
     * memory. Resolves when every row was given, throws the errors of the API.
     */
    queryByStream<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsQueryStream<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        callback: (row: IAMPopulated<IAMRow<T, I, D, C>, P>) => any,
    ): Promise<void>;

    /**
     * MongoDB : runs the aggregation pipeline `aggregateQuery` (an array of stages). Returns the documents of the last
     * stage ; give their type as `T`.
     * ```ts
     * const totals = await g.sys.db.aggregate<{ _id: number; total: number }>({
     *     instance: 'mongodb', database: 'shop', collection: 'orders',
     *     aggregateQuery: [{ $group: { _id: '$customer_id', total: { $sum: '$amount' } } }],
     * });
     * ```
     */
    aggregate<T = any, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsAggregate<I, D, C>,
        getFullResponse?: false,
    ): Promise<T[]>;
    aggregate<T = any, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsAggregate<I, D, C>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<T[]>>;
    aggregate<T = any, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsAggregate<I, D, C>,
        getFullResponse?: boolean,
    ): Promise<T[] | IAPIResponse<T[]>>;

    /** Counts the rows `find` matches. Without `find`, or with `{}`, the rows of the whole table. */
    count<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsCount<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: false,
    ): Promise<number>;
    count<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsCount<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<number>>;
    count<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsCount<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: boolean,
    ): Promise<number | IAPIResponse<number>>;

    /**
     * The distinct values of a column, or the distinct combinations of several ("first_name,pincode"), sorted :
     * an array of objects, `[{ pincode: 382345 }, { pincode: 382346 }]`. With a filter : distinctQuery.
     */
    distinct<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, K extends IAMColumnName<IAMRow<T, I, D, C>> = IAMColumnName<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsDistinct<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, K>, 'find'>,
        getFullResponse?: false,
    ): Promise<IAMDistinctRow<IAMRow<T, I, D, C>, K>[]>;
    distinct<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, K extends IAMColumnName<IAMRow<T, I, D, C>> = IAMColumnName<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsDistinct<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, K>, 'find'>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMDistinctRow<IAMRow<T, I, D, C>, K>[]>>;
    distinct<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, K extends IAMColumnName<IAMRow<T, I, D, C>> = IAMColumnName<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsDistinct<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, K>, 'find'>,
        getFullResponse?: boolean,
    ): Promise<IAMDistinctRow<IAMRow<T, I, D, C>, K>[] | IAPIResponse<IAMDistinctRow<IAMRow<T, I, D, C>, K>[]>>;

    /** distinct with a `find` : the distinct values of the column(s) among the rows `find` matches. */
    distinctQuery<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, K extends IAMColumnName<IAMRow<T, I, D, C>> = IAMColumnName<IAMRow<T, I, D, C>>>(
        query: IApiParamsDistinct<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, K>,
        getFullResponse?: false,
    ): Promise<IAMDistinctRow<IAMRow<T, I, D, C>, K>[]>;
    distinctQuery<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, K extends IAMColumnName<IAMRow<T, I, D, C>> = IAMColumnName<IAMRow<T, I, D, C>>>(
        query: IApiParamsDistinct<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, K>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMDistinctRow<IAMRow<T, I, D, C>, K>[]>>;
    distinctQuery<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, K extends IAMColumnName<IAMRow<T, I, D, C>> = IAMColumnName<IAMRow<T, I, D, C>>>(
        query: IApiParamsDistinct<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, K>,
        getFullResponse?: boolean,
    ): Promise<IAMDistinctRow<IAMRow<T, I, D, C>, K>[] | IAPIResponse<IAMDistinctRow<IAMRow<T, I, D, C>, K>[]>>;
}

/**
 * The generated APIs of your tables, from code : the calls of `g.sys.db` without schema. Values are not converted nor
 * validated, `find` compares them as you send them, and `deep` needs its target (`t_col`, `t_key`).
 */
export interface ICommonApisGen {
    /** getAll without schema : rows of a table, `queryParams` with find, sort, skip, limit, select, deep, getTotalCount. */
    getAllGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsGetAll<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: false,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P>[]>;
    getAllGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsGetAll<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P>[]>>;
    getAllGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsGetAll<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: boolean,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P>[] | IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P>[]>>;

    /** getAllByStream without schema : the rows given one by one to `callback`. */
    getAllByStreamGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsGetAll<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        callback: (row: IAMPopulated<IAMRow<T, I, D, C>, P>) => any,
    ): Promise<void>;

    /** getById without schema : one row by its primary key, `null` when there is none. */
    getByIdGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsGetById<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: false,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P> | null>;
    getByIdGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsGetById<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P> | null>>;
    getByIdGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsGetById<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: boolean,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P> | null | IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P> | null>>;

    /**
     * saveSingleOrMultiple without schema : inserts `saveData` as it is, one object or an array, and answers what the
     * database gives for it : on PostgreSQL the saved rows, a list even for one row. With `returnData: false` it
     * returns `{ savedRowsCount }` only.
     */
    saveSingleOrMultipleGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsSave<I, D, C, S>, 'skipConcurrencyControl'> & { returnData: false },
        getFullResponse?: false,
    ): Promise<ISavedCountAPIResponse>;
    saveSingleOrMultipleGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsSave<I, D, C, S>, 'skipConcurrencyControl'> & { returnData: false },
        getFullResponse: true,
    ): Promise<IAPIResponse<ISavedCountAPIResponse>>;
    saveSingleOrMultipleGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsSave<I, D, C, S>, 'skipConcurrencyControl'>,
        getFullResponse?: false,
    ): Promise<IAMSavedGen<IAMRow<T, I, D, C>, S>>;
    saveSingleOrMultipleGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsSave<I, D, C, S>, 'skipConcurrencyControl'>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMSavedGen<IAMRow<T, I, D, C>, S>>>;
    saveSingleOrMultipleGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsSave<I, D, C, S>, 'skipConcurrencyControl'>,
        getFullResponse?: boolean,
    ): Promise<IAMSavedGen<IAMRow<T, I, D, C>, S> | IAPIResponse<IAMSavedGen<IAMRow<T, I, D, C>, S>>>;

    /**
     * masterSave without schema : the rows are inserted as saveSingleOrMultipleGen inserts them, with the same
     * answer. With `returnData: false` it returns `{ savedRowsCount }` only.
     */
    masterSaveGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsSave<I, D, C, S>, 'skipConcurrencyControl'> & { returnData: false },
        getFullResponse?: false,
    ): Promise<ISavedCountAPIResponse>;
    masterSaveGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsSave<I, D, C, S>, 'skipConcurrencyControl'> & { returnData: false },
        getFullResponse: true,
    ): Promise<IAPIResponse<ISavedCountAPIResponse>>;
    masterSaveGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsSave<I, D, C, S>, 'skipConcurrencyControl'>,
        getFullResponse?: false,
    ): Promise<IAMSavedGen<IAMRow<T, I, D, C>, S>>;
    masterSaveGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsSave<I, D, C, S>, 'skipConcurrencyControl'>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMSavedGen<IAMRow<T, I, D, C>, S>>>;
    masterSaveGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, S extends IAMSaveData<IAMRow<T, I, D, C>> = IAMSaveData<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsSave<I, D, C, S>, 'skipConcurrencyControl'>,
        getFullResponse?: boolean,
    ): Promise<IAMSavedGen<IAMRow<T, I, D, C>, S> | IAPIResponse<IAMSavedGen<IAMRow<T, I, D, C>, S>>>;

    /** arrayOperations without schema (MongoDB) : one entry per operation, the matched rows with `_id` and the changed field. */
    arrayOperationsGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IArrayOperationBody<IAMNoInfer<IAMRow<T, I, D, C>>> & IAMGlobalBaseParams<I, D, C>,
        getFullResponse?: false,
    ): Promise<IAMPartialRow<IAMRow<T, I, D, C>>[][]>;
    arrayOperationsGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IArrayOperationBody<IAMNoInfer<IAMRow<T, I, D, C>>> & IAMGlobalBaseParams<I, D, C>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMPartialRow<IAMRow<T, I, D, C>>[][]>>;
    arrayOperationsGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IArrayOperationBody<IAMNoInfer<IAMRow<T, I, D, C>>> & IAMGlobalBaseParams<I, D, C>,
        getFullResponse?: boolean,
    ): Promise<IAMPartialRow<IAMRow<T, I, D, C>>[][] | IAPIResponse<IAMPartialRow<IAMRow<T, I, D, C>>[][]>>;

    /** updateById without schema : the columns of `updateData` of the row with this `id`. Returns the row, `null` when there is none. */
    updateByIdGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: Omit<IApiParamsUpdate<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>, 'skipConcurrencyControl'>,
        getFullResponse?: false,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P> | null>;
    updateByIdGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: Omit<IApiParamsUpdate<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>, 'skipConcurrencyControl'>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P> | null>>;
    updateByIdGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: Omit<IApiParamsUpdate<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>, 'skipConcurrencyControl'>,
        getFullResponse?: boolean,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P> | null | IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P> | null>>;

    /** updateMany without schema : the columns of `updateData` in every row `find` matches. Returns `{ updatedRowsCount }`, and `updatedRows` with `returnData: true`. */
    updateManyGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsUpdateMany<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: false,
    ): Promise<IUpdateManyAPIResponse<IAMRow<T, I, D, C>>>;
    updateManyGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsUpdateMany<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IUpdateManyAPIResponse<IAMRow<T, I, D, C>>>>;
    updateManyGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsUpdateMany<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: boolean,
    ): Promise<IUpdateManyAPIResponse<IAMRow<T, I, D, C>> | IAPIResponse<IUpdateManyAPIResponse<IAMRow<T, I, D, C>>>>;

    /** replaceById without schema : the whole row with this `id` becomes `updateData`. */
    replaceByIdGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: Omit<IApiParamsUpdate<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>, 'skipConcurrencyControl'>,
        getFullResponse?: false,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P> | null>;
    replaceByIdGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: Omit<IApiParamsUpdate<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>, 'skipConcurrencyControl'>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P> | null>>;
    replaceByIdGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: Omit<IApiParamsUpdate<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>, 'skipConcurrencyControl'>,
        getFullResponse?: boolean,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P> | null | IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P> | null>>;

    /** removeById without schema : returns the removed row, `null` when there was none. */
    removeByIdGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsRemove<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: false,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P> | null>;
    removeByIdGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsRemove<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P> | null>>;
    removeByIdGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsRemove<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: boolean,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P> | null | IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P> | null>>;

    /** removeByQuery without schema : removes every row `find` matches (without `find`, every row). Returns `{ deletedRowsCount }`, and `{ deletedRows, deletedRowsCount, ids }` with `returnData: true`. */
    removeByQueryGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsRemoveByQuery<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: false,
    ): Promise<IDeleteAPIResponse<IAMRow<T, I, D, C>>>;
    removeByQueryGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsRemoveByQuery<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IDeleteAPIResponse<IAMRow<T, I, D, C>>>>;
    removeByQueryGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsRemoveByQuery<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: boolean,
    ): Promise<IDeleteAPIResponse<IAMRow<T, I, D, C>> | IAPIResponse<IDeleteAPIResponse<IAMRow<T, I, D, C>>>>;

    /** query without schema : rows matching `find`, with sort, skip, limit, select, deep, groupBy, getTotalCount. */
    queryGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsQuery<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: false,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P>[]>;
    queryGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsQuery<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P>[]>>;
    queryGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsQuery<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        getFullResponse?: boolean,
    ): Promise<IAMPopulated<IAMRow<T, I, D, C>, P>[] | IAPIResponse<IAMPopulated<IAMRow<T, I, D, C>, P>[]>>;

    /** queryByStream without schema : the rows given one by one to `callback`. */
    queryByStreamGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, P extends string = never>(
        query: IApiParamsQueryStream<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, P>,
        callback: (row: IAMPopulated<IAMRow<T, I, D, C>, P>) => any,
    ): Promise<void>;

    /** aggregate without schema (MongoDB) : the documents of the last stage of `aggregateQuery`. */
    aggregateGen<T = any, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsAggregate<I, D, C>,
        getFullResponse?: false,
    ): Promise<T[]>;
    aggregateGen<T = any, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsAggregate<I, D, C>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<T[]>>;
    aggregateGen<T = any, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsAggregate<I, D, C>,
        getFullResponse?: boolean,
    ): Promise<T[] | IAPIResponse<T[]>>;

    /** count without schema : the rows `find` matches (without `find`, the whole table). */
    countGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsCount<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: false,
    ): Promise<number>;
    countGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsCount<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<number>>;
    countGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        query: IApiParamsCount<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: boolean,
    ): Promise<number | IAPIResponse<number>>;

    /** distinct without schema : the distinct values of a column, or combinations of several, as objects. */
    distinctGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, K extends IAMColumnName<IAMRow<T, I, D, C>> = IAMColumnName<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsDistinct<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, K>, 'find'>,
        getFullResponse?: false,
    ): Promise<IAMDistinctRow<IAMRow<T, I, D, C>, K>[]>;
    distinctGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, K extends IAMColumnName<IAMRow<T, I, D, C>> = IAMColumnName<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsDistinct<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, K>, 'find'>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMDistinctRow<IAMRow<T, I, D, C>, K>[]>>;
    distinctGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, K extends IAMColumnName<IAMRow<T, I, D, C>> = IAMColumnName<IAMRow<T, I, D, C>>>(
        query: Omit<IApiParamsDistinct<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, K>, 'find'>,
        getFullResponse?: boolean,
    ): Promise<IAMDistinctRow<IAMRow<T, I, D, C>, K>[] | IAPIResponse<IAMDistinctRow<IAMRow<T, I, D, C>, K>[]>>;

    /** distinctQuery without schema : the distinct values among the rows `find` matches. */
    distinctQueryGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, K extends IAMColumnName<IAMRow<T, I, D, C>> = IAMColumnName<IAMRow<T, I, D, C>>>(
        query: IApiParamsDistinct<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, K>,
        getFullResponse?: false,
    ): Promise<IAMDistinctRow<IAMRow<T, I, D, C>, K>[]>;
    distinctQueryGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, K extends IAMColumnName<IAMRow<T, I, D, C>> = IAMColumnName<IAMRow<T, I, D, C>>>(
        query: IApiParamsDistinct<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, K>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IAMDistinctRow<IAMRow<T, I, D, C>, K>[]>>;
    distinctQueryGen<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>, K extends IAMColumnName<IAMRow<T, I, D, C>> = IAMColumnName<IAMRow<T, I, D, C>>>(
        query: IApiParamsDistinct<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>, K>,
        getFullResponse?: boolean,
    ): Promise<IAMDistinctRow<IAMRow<T, I, D, C>, K>[] | IAPIResponse<IAMDistinctRow<IAMRow<T, I, D, C>, K>[]>>;
}

/**
 * The system APIs from code. Your code can call every one of them : the settings of a system API only guard its HTTP
 * access. Without `getFullResponse` a call returns the `data` of the API and throws its `errors` ; with
 * `getFullResponse` true it returns the whole response.
 */
export interface IAMGlobalSysSystem {
    /**
     * Encrypts any value (serialized first, so decrypt gives the same type back) with `common.encryptionAlgorithmFETransfer`
     * and `common.secretFETransfer` of your secret (the keys an app can decrypt with), or with the `algorithm` and `pass`
     * given. Returns the encrypted text.
     * ```ts
     * const text = await g.sys.system.encrypt({ card: '4111 1111 1111 1111' });
     * const value = await g.sys.system.decrypt(text); // { card: '4111 1111 1111 1111' }
     * ```
     */
    encrypt(data: any, getFullResponse?: false): Promise<string>;
    encrypt(data: any, getFullResponse?: true): Promise<IAPIResponse<string>>;
    encrypt(data: any, getFullResponse?: boolean): Promise<string | IAPIResponse<string>>;
    encrypt(data: any, algorithm: EEncryptionAlgorithm | `${EEncryptionAlgorithm}`, pass?: string, getFullResponse?: false): Promise<string>;
    encrypt(data: any, algorithm: EEncryptionAlgorithm | `${EEncryptionAlgorithm}`, pass?: string, getFullResponse?: true): Promise<IAPIResponse<string>>;
    encrypt(data: any, algorithm: EEncryptionAlgorithm | `${EEncryptionAlgorithm}`, pass?: string, getFullResponse?: boolean): Promise<string | IAPIResponse<string>>;

    /**
     * Decrypts a text of encrypt, with the same algorithm and key : the value comes back with its type (an object for
     * an object). `null` when the text does not decrypt with the key. Give the type of the value as `T`.
     */
    decrypt<T = any>(data: string, getFullResponse?: false): Promise<T>;
    decrypt<T = any>(data: string, getFullResponse?: true): Promise<IAPIResponse<T>>;
    decrypt<T = any>(data: string, getFullResponse?: boolean): Promise<T | IAPIResponse<T>>;
    decrypt<T = any>(data: string, algorithm: EEncryptionAlgorithm | `${EEncryptionAlgorithm}`, pass?: string, getFullResponse?: false): Promise<T>;
    decrypt<T = any>(data: string, algorithm: EEncryptionAlgorithm | `${EEncryptionAlgorithm}`, pass?: string, getFullResponse?: true): Promise<IAPIResponse<T>>;
    decrypt<T = any>(data: string, algorithm: EEncryptionAlgorithm | `${EEncryptionAlgorithm}`, pass?: string, getFullResponse?: boolean): Promise<T | IAPIResponse<T>>;

    /**
     * Hashes any value (SHA256, with `common.nonce` of your secret, else `common.secret`) : the same value always gives
     * the same hex string, the one a field with `conversions: { hashing: true }` stores. Compare hashes, not values.
     */
    hash(data: any, getFullResponse?: false): Promise<string>;
    hash(data: any, getFullResponse?: true): Promise<IAPIResponse<string>>;
    hash(data: any, getFullResponse?: boolean): Promise<string | IAPIResponse<string>>;

    /**
     * Whether what a caller sent was signed with a secret only you two know : the webhooks of Stripe, GitHub, Shopify. The
     * comparison takes as long for a wrong signature as for a right one, so nobody finds the right one by its time.
     * `true` or `false`, never an error for a wrong signature. Without `payload` the `signature` is compared with the
     * secret itself : a shared key. Code only : no system API answers it over HTTP.
     * ```ts
     * const signed = await g.sys.system.verifySignature({
     *     secret: await g.sys.system.getSecret('github.webhookSecret'),
     *     payload: g.req.rawBody, payloadEncoding: 'base64', // keepRawBody: true in the settings of the API
     *     signature: g.req.headers['x-hub-signature-256'],
     * });
     * if (!signed) { g.res.statusCode = T.EStatusCode.UNAUTHORIZED; throw new Error('Wrong signature.'); }
     * ```
     */
    verifySignature(data: IVerifySignatureRequest, getFullResponse?: false): Promise<boolean>;
    verifySignature(data: IVerifySignatureRequest, getFullResponse?: true): Promise<IAPIResponse<boolean>>;
    verifySignature(data: IVerifySignatureRequest, getFullResponse?: boolean): Promise<boolean | IAPIResponse<boolean>>;

    /**
     * Reads your secret : `name` is a path with dots ('stripe.apiKey', 'common.connectionString.mysql_8'), a path to an
     * object gives the object, and an array of paths gives an array of values. `fromSecretName` reads another secret of
     * your account than the default one.
     * A name your default secret has no value for is read from the environment : the variables the server lists in
     * `am__secretsFromEnvironment`, and for a project moved from Supabase the secrets of its Edge Functions. The page
     * Secrets shows them as read-only cards.
     * ```ts
     * const key = await g.sys.system.getSecret('stripe.apiKey');
     * const [ stripeKey, mysql ] = await g.sys.system.getSecret([ 'stripe.apiKey', 'common.connectionString.mysql_8' ]);
     * const fromEnvironment = await g.sys.system.getSecret('STRIPE_WEBHOOK_SECRET');
     * ```
     */
    getSecret<T = any>(name: string | string[], fromSecretName?: string, getFullResponse?: false): Promise<T>;
    getSecret<T = any>(name: string | string[], fromSecretName?: string, getFullResponse?: true): Promise<IAPIResponse<T>>;
    getSecret<T = any>(name: string | string[], fromSecretName?: string, getFullResponse?: boolean): Promise<T | IAPIResponse<T>>;
    getSecret<T = any>(name: string | string[], getFullResponse: false): Promise<T>;
    getSecret<T = any>(name: string | string[], getFullResponse: true): Promise<IAPIResponse<T>>;
    getSecret<T = any>(name: string | string[], getFullResponse: boolean): Promise<T | IAPIResponse<T>>;

    /**
     * Calls an HTTP API from the server : `{ url, method, headers, queryParams, body, timeout }`. Returns its answer
     * `{ statusCode, ok, headers, body }`, the body parsed when it is JSON ; give the type of the body as `T`.
     * `bodyType` sends a form, files or bytes, `auth` says who asks, `responseType` and `download` say how the answer
     * is given, `followRedirects`, `retry`, `throwOnError` and `allowFailure` what happens on the way.
     * ```ts
     * const resp = await g.sys.system.callExternalApi<{ id: number }>({ url: 'https://api.example.com/customers/42' });
     * if (resp.ok) g.logger.log(resp.body.id);
     * const saved = await g.sys.system.callExternalApi({ url: 'https://api.example.com/invoices/42.pdf', download: true });
     * return { __am__downloadFilePath: saved.file.path, __am__downloadFolderFileName: saved.file.name };
     * ```
     */
    callExternalApi<T = any>(data: ICallApiFromBackend, getFullResponse?: false): Promise<ICallExternalApiResp<T>>;
    callExternalApi<T = any>(data: ICallApiFromBackend, getFullResponse?: true): Promise<IAPIResponse<ICallExternalApiResp<T>>>;
    callExternalApi<T = any>(data: ICallApiFromBackend, getFullResponse?: boolean): Promise<ICallExternalApiResp<T> | IAPIResponse<ICallExternalApiResp<T>>>;
    /**
     * Several calls : an array runs them one after the other, `{ type: 'parallel', data: [...] }` at once, and groups
     * nest. `id` names a call, `preProcess` / `postProcess` copy values between calls ({ from: 'saveApi.output.body.id',
     * to: 'setApi.body.customerId' }). Returns an array of answers, nested like the calls.
     */
    callExternalApi(data: ICallApiFromBackendProcess | (ICallApiFromBackend | ICallApiFromBackendProcess)[], getFullResponse?: false): Promise<any[]>;
    callExternalApi(data: ICallApiFromBackendProcess | (ICallApiFromBackend | ICallApiFromBackendProcess)[], getFullResponse?: true): Promise<IAPIResponse<any[]>>;
    callExternalApi(data: ICallApiFromBackendProcess | (ICallApiFromBackend | ICallApiFromBackendProcess)[], getFullResponse?: boolean): Promise<any[] | IAPIResponse<any[]>>;

    /**
     * A token : of an API user (`{ u, p }`, without name), of a person with the `name` of a DB token generator
     * (`{ name, u, p }`), or a new one from a `refresh_token`. Returns `{ token, refresh_token, expires_in }`.
     * ```ts
     * const { token } = await g.sys.system.getToken({ name: 'users_tg', u: g.req.body.email, p: g.req.body.password });
     * ```
     */
    getToken(data: IGetTokenRequest | IGetTokenRefreshRequest, getFullResponse?: false): Promise<IGetTokenResponse>;
    getToken(data: IGetTokenRequest | IGetTokenRefreshRequest, getFullResponse?: true): Promise<IAPIResponse<IGetTokenResponse>>;
    getToken(data: IGetTokenRequest | IGetTokenRefreshRequest, getFullResponse?: boolean): Promise<IGetTokenResponse | IAPIResponse<IGetTokenResponse>>;
    /** Several tokens in one call : the answers in the same order. */
    getToken(data: (IGetTokenRequest | IGetTokenRefreshRequest)[], getFullResponse?: false): Promise<IGetTokenResponse[]>;
    getToken(data: (IGetTokenRequest | IGetTokenRefreshRequest)[], getFullResponse?: true): Promise<IAPIResponse<IGetTokenResponse[]>>;
    getToken(data: (IGetTokenRequest | IGetTokenRefreshRequest)[], getFullResponse?: boolean): Promise<IGetTokenResponse[] | IAPIResponse<IGetTokenResponse[]>>;

    /**
     * Runs a query of your own on an instance : SQL text on SQL databases, a command object on MongoDB (`{ dbStats: 1 }`).
     * Returns what the driver returns, the rows for a SELECT ; give their type as `T`. `database` : required on
     * MongoDB and PostgreSQL.
     * ```ts
     * const rows = await g.sys.system.executeQuery<{ status: string; orders: number }[]>({
     *     instance: 'mysql8', query: 'SELECT status, COUNT(*) AS orders FROM inventory.orders GROUP BY status',
     * });
     * ```
     */
    executeQuery<T = any, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>>(query: IExecuteQuery<I, D>, getFullResponse?: false): Promise<T>;
    executeQuery<T = any, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>>(query: IExecuteQuery<I, D>, getFullResponse?: true): Promise<IAPIResponse<T>>;
    executeQuery<T = any, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>>(query: IExecuteQuery<I, D>, getFullResponse?: boolean): Promise<T | IAPIResponse<T>>;

    /**
     * The columns of a table as the database sees them : name, path, type... On MongoDB, sampled from the documents.
     * Handy in a migration which adds a column once.
     * ```ts
     * const columns = await g.sys.system.getTableMeta({ instance: 'mysql8', database: 'inventory', table: 'orders' });
     * if (!columns.find(c => c.name === 'description')) { ... }
     * ```
     */
    getTableMeta<I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        data: Omit<IAMGlobalBaseParams<I, D, C>, 'headers'>,
        getFullResponse?: false,
    ): Promise<ITableMetaField[]>;
    getTableMeta<I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        data: Omit<IAMGlobalBaseParams<I, D, C>, 'headers'>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<ITableMetaField[]>>;
    getTableMeta<I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        data: Omit<IAMGlobalBaseParams<I, D, C>, 'headers'>,
        getFullResponse?: boolean,
    ): Promise<ITableMetaField[] | IAPIResponse<ITableMetaField[]>>;
    /** Several tables : an array of column lists, in the same order. */
    getTableMeta(data: Omit<IAMGlobalBaseParams, 'headers'>[], getFullResponse?: false): Promise<ITableMetaField[][]>;
    getTableMeta(data: Omit<IAMGlobalBaseParams, 'headers'>[], getFullResponse?: true): Promise<IAPIResponse<ITableMetaField[][]>>;
    getTableMeta(data: Omit<IAMGlobalBaseParams, 'headers'>[], getFullResponse?: boolean): Promise<ITableMetaField[][] | IAPIResponse<ITableMetaField[][]>>;

    /**
     * Creates indexes on your tables and collections, on any of your databases, in one call.
     * With ifNotExists (the default) an index that is there already, by name or by the same fields, is reported as
     * EXISTS and left alone, so the call can run again and again : a migration script can rely on it.
     */
    createIndexes(data: ICreateIndexesRequest, getFullResponse?: false): Promise<IIndexOperationResult[]>;
    createIndexes(data: ICreateIndexesRequest, getFullResponse?: true): Promise<IAPIResponse<IIndexOperationResult[]>>;
    createIndexes(data: ICreateIndexesRequest, getFullResponse?: boolean): Promise<IIndexOperationResult[] | IAPIResponse<IIndexOperationResult[]>>;
    /** Drops indexes by name. With ifExists (the default) a missing index is reported as NOT_FOUND, not as an error. */
    dropIndexes(data: IDropIndexesRequest | IDropIndexesRequest[], getFullResponse?: false): Promise<IIndexOperationResult[]>;
    dropIndexes(data: IDropIndexesRequest | IDropIndexesRequest[], getFullResponse?: true): Promise<IAPIResponse<IIndexOperationResult[]>>;
    dropIndexes(data: IDropIndexesRequest | IDropIndexesRequest[], getFullResponse?: boolean): Promise<IIndexOperationResult[] | IAPIResponse<IIndexOperationResult[]>>;
    /** The indexes of a table or collection : name, fields with their order, unique. */
    getIndexes(data: IGetIndexesRequest, getFullResponse?: false): Promise<IIndexInfo[]>;
    getIndexes(data: IGetIndexesRequest, getFullResponse?: true): Promise<IAPIResponse<IIndexInfo[]>>;
    getIndexes(data: IGetIndexesRequest, getFullResponse?: boolean): Promise<IIndexInfo[] | IAPIResponse<IIndexInfo[]>>;
    /** The indexes of several tables : one list per table, in the same order. */
    getIndexes(data: IGetIndexesRequest[], getFullResponse?: false): Promise<IIndexInfo[][]>;
    getIndexes(data: IGetIndexesRequest[], getFullResponse?: true): Promise<IAPIResponse<IIndexInfo[][]>>;
    getIndexes(data: IGetIndexesRequest[], getFullResponse?: boolean): Promise<IIndexInfo[][] | IAPIResponse<IIndexInfo[][]>>;

    /**
     * Makes the changes the panel recorded into a migration script, in order, and is safe to run again and again :
     * what a change makes and is there already is left as it is (ALREADY_APPLIED), what it made before and is missing
     * (a table removed by hand) is made again (APPLIED), the rest runs once per server. The first which fails throws.
     * Any code can call it : a migration script, a custom API, a scheduler, code sent from the API Testing page.
     * ```ts
     * const results = await g.sys.system.applyRecordedChanges({ changes: CHANGES });
     * ```
     */
    applyRecordedChanges(data: IApplyRecordedChangesRequest, getFullResponse?: false): Promise<IRecordedChangeResult[]>;
    applyRecordedChanges(data: IApplyRecordedChangesRequest, getFullResponse?: true): Promise<IAPIResponse<IRecordedChangeResult[]>>;
    applyRecordedChanges(data: IApplyRecordedChangesRequest, getFullResponse?: boolean): Promise<IRecordedChangeResult[] | IAPIResponse<IRecordedChangeResult[]>>;

    /**
     * Takes a lock shared by every run of your code, on every server and in every runner : one run at a time does what
     * it guards (or `maxHolders` runs). Give a name, or `{ name, ttlSeconds, waitSeconds, tries, retryDelayMs, maxHolders }`.
     * While others hold it the answer is `acquired: false` at once, unless the call waits for it. The lock frees itself
     * after ttlSeconds (60 by default) : a run which crashes never blocks the others. Code only : no system API answers it
     * over HTTP.
     * ```ts
     * const lock = await g.sys.system.getLock({ name: `invoice-${id}`, ttlSeconds: 30, waitSeconds: 5 });
     * if (lock.acquired) {
     *     try { await sendInvoice(id); } finally { await g.sys.system.releaseLock(lock); }
     * }
     * ```
     */
    getLock(data: IGetLockRequest, getFullResponse?: false): Promise<ILock>;
    getLock(data: IGetLockRequest, getFullResponse?: true): Promise<IAPIResponse<ILock>>;
    getLock(data: IGetLockRequest, getFullResponse?: boolean): Promise<ILock | IAPIResponse<ILock>>;
    /** The lock of a name, taken with the defaults : asked for once, held for 60 seconds at most. */
    getLock(name: string, getFullResponse?: false): Promise<ILock>;
    getLock(name: string, getFullResponse?: true): Promise<IAPIResponse<ILock>>;
    getLock(name: string, getFullResponse?: boolean): Promise<ILock | IAPIResponse<ILock>>;
    /**
     * Releases a lock getLock gave you : a run which waits for it gets it at once. `true` when your code held it until
     * now, `false` when its hold had ended (its ttlSeconds were over : others may have held it meanwhile). Give the lock,
     * or its token ; a lock which was not taken releases nothing (`false`). Code only, as getLock.
     */
    releaseLock(token: string | ILock, getFullResponse?: false): Promise<boolean>;
    releaseLock(token: string | ILock, getFullResponse?: true): Promise<IAPIResponse<boolean>>;
    releaseLock(token: string | ILock, getFullResponse?: boolean): Promise<boolean | IAPIResponse<boolean>>;

    /**
     * Emits an event of your account : its listeners run with `eventData` (their `g.req.eventData`), every one of them
     * or only the ones named in `executeListeners`. Returns the event with `outputArr`, what each listener returned.
     * ```ts
     * const event = await g.sys.system.emitEvent('order-placed', { order_no: 1001 });
     * ```
     */
    emitEvent<D = any>(eventName: string, eventData?: D, executeListeners?: string[], getFullResponse?: false): Promise<IEmitEvent<D>>;
    emitEvent<D = any>(eventName: string, eventData?: D, executeListeners?: string[], getFullResponse?: true): Promise<IAPIResponse<IEmitEvent<D>>>;
    emitEvent<D = any>(eventName: string, eventData?: D, executeListeners?: string[], getFullResponse?: boolean): Promise<IEmitEvent<D> | IAPIResponse<IEmitEvent<D>>>;
    /** Sends `eventData` to the clients subscribed to this WebSocket event of your account. Returns how many subscriptions it reached. */
    emitEventWS<D = any>(eventName: string, eventData?: D, getFullResponse?: false): Promise<number>;
    emitEventWS<D = any>(eventName: string, eventData?: D, getFullResponse?: true): Promise<IAPIResponse<number>>;
    emitEventWS<D = any>(eventName: string, eventData?: D, getFullResponse?: boolean): Promise<number | IAPIResponse<number>>;

    /**
     * Runs the schema of a table on `data` without writing anything : the errors a save would give (`sendingTo:
     * 'UPDATE'` : an update by id, only the fields present are checked). `[]` when the data is fine ; an array of data
     * gives one list per object.
     * ```ts
     * const errors = await g.sys.system.isValidDataForTable({ instance: 'mongodb', database: 'shop', collection: 'products', data: g.req.body });
     * ```
     */
    isValidDataForTable<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        data: IIsValidDataForTable<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: false,
    ): Promise<IResponseError[]>;
    isValidDataForTable<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        data: IIsValidDataForTable<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<IResponseError[]>>;
    isValidDataForTable<T = never, I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        data: IIsValidDataForTable<I, D, C, IAMNoInfer<IAMRow<T, I, D, C>>>,
        getFullResponse?: boolean,
    ): Promise<IResponseError[] | IAPIResponse<IResponseError[]>>;
    /** Several checks : one error list per item, in the same order. */
    isValidDataForTable(data: IIsValidDataForTable[], getFullResponse?: false): Promise<IResponseError[][]>;
    isValidDataForTable(data: IIsValidDataForTable[], getFullResponse?: true): Promise<IAPIResponse<IResponseError[][]>>;
    isValidDataForTable(data: IIsValidDataForTable[], getFullResponse?: boolean): Promise<IResponseError[][] | IAPIResponse<IResponseError[][]>>;

    /** Checks `data` against the body (`type: 'BODY'`) or query params (`'QUERY_PARAMS'`) schema of a custom API, without calling it. `[]` when fine. */
    isValidDataForCustomAPI(data: IAMEnumsAsText<IIsValidDataForCustomAPI>, getFullResponse?: false): Promise<IResponseError[]>;
    isValidDataForCustomAPI(data: IAMEnumsAsText<IIsValidDataForCustomAPI>, getFullResponse?: true): Promise<IAPIResponse<IResponseError[]>>;
    isValidDataForCustomAPI(data: IAMEnumsAsText<IIsValidDataForCustomAPI>, getFullResponse?: boolean): Promise<IResponseError[] | IAPIResponse<IResponseError[]>>;
    /** Several checks : one error list per item, in the same order. */
    isValidDataForCustomAPI(data: IAMEnumsAsText<IIsValidDataForCustomAPI>[], getFullResponse?: false): Promise<IResponseError[][]>;
    isValidDataForCustomAPI(data: IAMEnumsAsText<IIsValidDataForCustomAPI>[], getFullResponse?: true): Promise<IAPIResponse<IResponseError[][]>>;
    isValidDataForCustomAPI(data: IAMEnumsAsText<IIsValidDataForCustomAPI>[], getFullResponse?: boolean): Promise<IResponseError[][] | IAPIResponse<IResponseError[][]>>;

    /**
     * Opens a connection with this connection string and closes it : `{ success: true, data: true }` when the database
     * answers, else `{ success: false, data: false, error }`. An array gives an array.
     */
    isValidConnectionString(data: IAMEnumsAsText<IIsValidConnectionString>, getFullResponse?: false): Promise<IAPIResponseSmall<boolean>>;
    isValidConnectionString(data: IAMEnumsAsText<IIsValidConnectionString>, getFullResponse?: true): Promise<IAPIResponse<IAPIResponseSmall<boolean>>>;
    isValidConnectionString(data: IAMEnumsAsText<IIsValidConnectionString>, getFullResponse?: boolean): Promise<IAPIResponseSmall<boolean> | IAPIResponse<IAPIResponseSmall<boolean>>>;
    isValidConnectionString(data: IAMEnumsAsText<IIsValidConnectionString>[], getFullResponse?: false): Promise<IAPIResponseSmall<boolean>[]>;
    isValidConnectionString(data: IAMEnumsAsText<IIsValidConnectionString>[], getFullResponse?: true): Promise<IAPIResponse<IAPIResponseSmall<boolean>[]>>;
    isValidConnectionString(data: IAMEnumsAsText<IIsValidConnectionString>[], getFullResponse?: boolean): Promise<IAPIResponseSmall<boolean>[] | IAPIResponse<IAPIResponseSmall<boolean>[]>>;
}

/** A column of getTableMeta. */
export interface ITableMetaField {
    /** The column. */
    name: string;
    /** Its path : 'address.city' for a nested MongoDB field. */
    path?: string;
    /** Its type ('Number', 'String'...), or the types seen in the sample on MongoDB. */
    type?: string | string[];
    /** MongoDB : in how many of the sampled documents the field is. */
    count?: number;
    /** Whether a value appears twice in the sample. */
    has_duplicates?: boolean;
    [key: string]: any;
}

/** X, its enum properties also taking the text of the enum : `type: 'BODY'` as well as `type: T.ECustomAPIDataValidationType.BODY`. */
export type IAMEnumsAsText<X> = { [K in keyof X]: X[K] extends string ? X[K] | `${X[K]}` : X[K] };

/**
 * Supported database instance types.
 * Note: Duplicated in multiple locations ($$$$_8796864_Duplicate).
 */
export enum EInstanceType {
    /** MongoDB NoSQL database. */
    MONGO_DB = 'MONGO_DB',
    /** MySQL relational database. */
    MYSQL_DB = 'MYSQL_DB',
    /** MariaDB relational database. */
    MARIA_DB = 'MARIA_DB',
    /** PostgreSQL relational database. */
    POSTGRE_SQL_DB = 'POSTGRE_SQL_DB',
}

export interface ICallExternalApiResp<T> {
    /** The HTTP status code the API answered with. */
    statusCode: number;
    /** The headers of its answer. */
    headers: any;
    /**
     * The body of its answer, parsed when it is JSON. With `responseType` : its text, its Base64, or its bytes.
     * `null` for a `download` which was saved.
     */
    body: T;
    /** Whether the status says that the request went well : 200 to 299. */
    ok?: boolean;
    /** The URL the answer came from, when redirects are followed (`followRedirects`, `download`). */
    url?: string;
    /** Whether a redirect was followed on the way to the answer, when redirects are followed. */
    redirected?: boolean;
    /** How many times the request was sent, when `retry` is asked for. */
    attempts?: number;
    /** The file the body of the answer was saved as (`download`). */
    file?: ICallExternalApiFile;
    /** Why the call failed, for a call which may fail (`allowFailure`) : its `message`, and its `code` when it has one. */
    error?: IResponseError;
}

export interface IResetCacheApiFormat {
    name: string;
}

/**
 * Your own keys in Redis, kept under the namespace of your account, and the resets of the cached answers of APIs.
 * ```ts
 * await g.sys.cache.setKey('captcha:' + id, code, 180);
 * const code = await g.sys.cache.getKey('captcha:' + id); // null once expired
 * ```
 */
export interface IAMGlobalSysCache {
    /** The value of a key, a string (`JSON.parse` what you stored with JSON.stringify), `null` when it is not there. */
    getKey(name: string, getFullResponse?: false): Promise<string | null>;
    getKey(name: string, getFullResponse?: true): Promise<IAPIResponse<string | null>>;
    getKey(name: string, getFullResponse?: boolean): Promise<string | null | IAPIResponse<string | null>>;
    /** The values of several keys, in the same order. */
    getKey(names: string[], getFullResponse?: false): Promise<(string | null)[]>;
    getKey(names: string[], getFullResponse?: true): Promise<IAPIResponse<(string | null)[]>>;
    getKey(names: string[], getFullResponse?: boolean): Promise<(string | null)[] | IAPIResponse<(string | null)[]>>;
    /**
     * Writes a key : the value is a string (JSON.stringify an object), `ttlSeconds` the seconds before it expires.
     * Returns the answer of Redis.
     */
    setKey(name: string, value: string, ttlSeconds?: number, getFullResponse?: false): Promise<any>;
    setKey(name: string, value: string, ttlSeconds?: number, getFullResponse?: true): Promise<IAPIResponse<any>>;
    setKey(name: string, value: string, ttlSeconds?: number, getFullResponse?: boolean): Promise<any | IAPIResponse<any>>;
    /** Writes several keys : `{ key, value, ttl, NX }`, NX (only when the key does not exist yet) together with a ttl. */
    setKey(items: ISetRedisInternalRequestObj[]): Promise<any>;
    /** Removes keys. No wildcards. Returns true. */
    removeKey(name: string | string[], getFullResponse?: false): Promise<boolean>;
    removeKey(name: string | string[], getFullResponse?: true): Promise<IAPIResponse<boolean>>;
    removeKey(name: string | string[], getFullResponse?: boolean): Promise<boolean | IAPIResponse<boolean>>;
    /**
     * Removes the cached answers of the APIs of a table, of a database (no collection) or of an instance (no database).
     * Returns how many were removed, -1 for an unknown instance ; an array gives an array.
     */
    resetCacheDB<I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        params: IResetRedisCacheDB<I, D, C>,
        getFullResponse?: false,
    ): Promise<number>;
    resetCacheDB<I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        params: IResetRedisCacheDB<I, D, C>,
        getFullResponse?: true,
    ): Promise<IAPIResponse<number>>;
    resetCacheDB<I extends IAMInstanceName = IAMInstanceName, D extends IAMDatabaseName<I> = IAMDatabaseName<I>, C extends IAMTableName<I, D> = IAMTableName<I, D>>(
        params: IResetRedisCacheDB<I, D, C>,
        getFullResponse?: boolean,
    ): Promise<number | IAPIResponse<number>>;
    resetCacheDB(params: IResetRedisCacheDB[], getFullResponse?: false): Promise<number[]>;
    resetCacheDB(params: IResetRedisCacheDB[], getFullResponse?: true): Promise<IAPIResponse<number[]>>;
    resetCacheDB(params: IResetRedisCacheDB[], getFullResponse?: boolean): Promise<number[] | IAPIResponse<number[]>>;
    /**
     * Removes the cached answers of a custom API, by the name of its settings. Returns how many were removed, -1 for an
     * unknown name.
     */
    resetCacheCustomApis(name: string | IResetCacheApiFormat, getFullResponse?: false): Promise<number>;
    resetCacheCustomApis(name: string | IResetCacheApiFormat, getFullResponse?: true): Promise<IAPIResponse<number>>;
    resetCacheCustomApis(name: string | IResetCacheApiFormat, getFullResponse?: boolean): Promise<number | IAPIResponse<number>>;
    /** Removes the cached answers of a system API, by its name. Returns how many were removed, -1 for an unknown name. */
    resetCacheSystemApis(name: string | IResetCacheApiFormat, getFullResponse?: false): Promise<number>;
    resetCacheSystemApis(name: string | IResetCacheApiFormat, getFullResponse?: true): Promise<IAPIResponse<number>>;
    resetCacheSystemApis(name: string | IResetCacheApiFormat, getFullResponse?: boolean): Promise<number | IAPIResponse<number>>;
}

export enum EEncryptionAlgorithm {
    AES = 'AES',
    RC4 = 'RC4',
    TRIPLEDES = 'TRIPLEDES',
}

export enum EHashingAlgorithms {
    SHA256 = 'SHA256',
}

// ── Your tables in the code editor ─────────────────────────────────────────────────────────────────

/**
 * Your tables and collections : instance → database → table → the interface of its rows.
 *
 * Empty in this file. The code editor fills it from the schemas of your tables (the file of
 * `import * as db from 'db-interfaces'`), and the calls of `g.sys.db` read it : with the names written as text, the
 * rows come back with the columns of their table.
 * ```ts
 * const rows = await g.sys.db.getAll({ instance: 'mongodb', database: 'shop', collection: 'products' });
 * rows[0].price; // a column of shop.products, with its type
 * ```
 * A table without schema, or names held in variables of type string, give rows of type `any`.
 */
export interface IAMDatabaseTables {
}

/** An instance name : the ones of your tables are suggested, any other text is accepted. */
export type IAMInstanceName = Extract<keyof IAMDatabaseTables, string> | (string & {});

/**
 * The databases of instance I in IAMDatabaseTables (database → tables), never when I is not one of its instances.
 * Matched with `infer` : an indexed access with a type parameter makes TypeScript walk every table of the account.
 */
export type IAMDatabasesOf<I extends string> = string extends I ? never : IAMDatabaseTables extends { [K in I]: infer X } ? X : never;

/** The tables of database D of instance I (table → row interface), never when there is no such database. */
export type IAMTablesOf<I extends string, D extends string> = string extends D ? never : [IAMDatabasesOf<I>] extends [never]
    ? never
    : IAMDatabasesOf<I> extends { [K in D]: infer X } ? X : never;

/** A database name of instance I : the ones of your tables are suggested, any other text is accepted. */
export type IAMDatabaseName<I extends string> = ([IAMDatabasesOf<I>] extends [never] ? never : Extract<keyof IAMDatabasesOf<I>, string>) | (string & {});

/** A table or collection name of database D of instance I : the ones with a schema are suggested, any other text is accepted. */
export type IAMTableName<I extends string, D extends string> = ([IAMTablesOf<I, D>] extends [never] ? never : Extract<keyof IAMTablesOf<I, D>, string>) | (string & {});

/** A database name of any instance of your tables. */
export type IAMAnyDatabaseName = { [I in keyof IAMDatabaseTables]: Extract<keyof IAMDatabaseTables[I], string> }[keyof IAMDatabaseTables] | (string & {});

/** A table name of any database of your tables. */
export type IAMAnyTableName = {
    [I in keyof IAMDatabaseTables]: { [D in keyof IAMDatabaseTables[I]]: Extract<keyof IAMDatabaseTables[I][D], string> }[keyof IAMDatabaseTables[I]]
}[keyof IAMDatabaseTables] | (string & {});

/** The row of a table : its interface in IAMDatabaseTables, `any` for a table which is not there. */
export type IAMTableRow<I extends string, D extends string, C extends string> = string extends C ? any : [IAMTablesOf<I, D>] extends [never]
    ? any
    : IAMTablesOf<I, D> extends { [K in C]: infer R } ? R : any;

/** The row type of a g.sys.db call : T when the call gives it, else the row of the table. */
export type IAMRow<T, I extends string, D extends string, C extends string> = [T] extends [never] ? IAMTableRow<I, D, C> : T;

/** X, without TypeScript inferring the type parameters of a call from it. */
export type IAMNoInfer<X> = [X][X extends any ? 0 : never];

/** Row R with the columns P populated by `deep` : they hold the related rows, of type any. */
export type IAMPopulated<R, P extends string> = 0 extends (1 & R) ? R : [P] extends [never] ? R : Omit<R, P> & { [K in P]: any };

/** Some columns of row R. */
export type IAMPartialRow<R> = 0 extends (1 & R) ? any : Partial<R>;

/** A column name of row R : its columns are suggested, any other text is accepted ("address.city"...). */
export type IAMColumnName<R> = 0 extends (1 & R) ? string : Extract<keyof R, string> | (string & {});

/**
 * The operators of a condition of `find` : the query operators of MongoDB, on every database. On MySQL, MariaDB and
 * PostgreSQL the ones a table can answer are written as SQL.
 */
export interface IAMFindOperators {
    /** Equal to the value. `null` : the rows without a value (SQL : `IS NULL`). */
    $eq?: any;
    /** Not equal to the value. `null` : the rows with a value (SQL : `IS NOT NULL`). */
    $ne?: any;
    /** Greater than the value. */
    $gt?: any;
    /** Greater than or equal to the value. */
    $gte?: any;
    /** Less than the value. */
    $lt?: any;
    /** Less than or equal to the value. */
    $lte?: any;
    /** One of the values. An empty array matches no row. */
    $in?: any[];
    /** None of the values. An empty array matches every row. */
    $nin?: any[];
    /** The opposite of the operators : `{ $not: { $gt: 5 } }`, `{ $not: /^ma/i }`. */
    $not?: IAMFindOperators | RegExp;
    /** With the field (true), or without it (false). SQL : `IS NOT NULL`, `IS NULL`. */
    $exists?: boolean;
    /** MongoDB : the BSON type of the value, by its name or its number ("string", 2, ["int", "double"]). */
    $type?: string | number | (string | number)[];
    /** Regular expression : "^ma", /^ma/i. SQL : the regular expression of the database. */
    $regex?: string | RegExp;
    /** The options of `$regex` : i (any case), m (`^` and `$` at every line), s (`.` matches a line break), x. */
    $options?: string;
    /** The value divided by the first number leaves the second : `{ $mod: [2, 0] }`. */
    $mod?: [number, number];
    /** MongoDB : the array holds every value. Takes `$elemMatch` items too. */
    $all?: any[];
    /** MongoDB : one item of the array meets every condition : `{ $elemMatch: { qty: { $gt: 5 }, status: 'PAID' } }`. */
    $elemMatch?: any;
    /** MongoDB : the array has that many items. */
    $size?: number;
    /** Every one of the bits is set. The bits : a number, or the array of their positions (the first one is 0). */
    $bitsAllSet?: number | number[];
    /** One of the bits is set. */
    $bitsAnySet?: number | number[];
    /** None of the bits is set. */
    $bitsAllClear?: number | number[];
    /** One of the bits is not set. */
    $bitsAnyClear?: number | number[];
    /** MongoDB : the place is inside the shape (`$geometry`, `$centerSphere`, `$box`, `$polygon`). */
    $geoWithin?: any;
    /** MongoDB : the place meets the shape of `$geometry`. */
    $geoIntersects?: any;
    /** MongoDB : the places from the nearest on : `{ $near: { $geometry: point, $maxDistance: 500 } }`. */
    $near?: any;
    /** MongoDB : `$near`, on a sphere. */
    $nearSphere?: any;
    /** SQL pattern : `%` any text, `_` one character. */
    $like?: string;
    /** SQL databases : null (true), or not null (false). */
    $isNull?: boolean;
    /** Any other operator of the database. */
    [operator: string]: any;
}

/**
 * `find` of row R : a value per column (equal ; a regular expression is matched against), operators `{ $gte: 5 }`,
 * `$and` / `$or` / `$nor` lists, and dotted keys which reach the columns of related tables ("orders.status") or the
 * items of an array ("orders.0.qty"). The schema APIs convert the values to the types of the columns.
 */
export type IAMFind<R = any> = 0 extends (1 & R) ? any : { [K in keyof R]?: string | number | boolean | null | Date | RegExp | IAMFindOperators } & {
    /** Every condition. */
    $and?: IAMFind<R>[];
    /** Any condition. */
    $or?: IAMFind<R>[];
    /** None of the conditions. SQL : `NOT (a OR b)`. */
    $nor?: IAMFind<R>[];
    /** An expression which compares columns : `{ $gt: ['$spent', '$budget'] }`. SQL : comparisons and arithmetic. */
    $expr?: any;
    /** MongoDB : the rows the text index finds : `{ $search: 'coffee' }`. */
    $text?: any;
    /** MongoDB : JavaScript which is true for the rows. */
    $where?: string;
    /** MongoDB : the rows which are valid against the schema. */
    $jsonSchema?: any;
    /** A note next to the conditions : it filters nothing. */
    $comment?: string;
    /** A column of a related table ("orders.status"), or any other condition. */
    [path: string]: any;
};

/** `sort` of row R : "-last_update,first_name" (- for descending), or `{ last_update: -1, first_name: 1 }`. */
export type IAMSort<R = any> = 0 extends (1 & R) ? any : string | ({ [K in keyof R]?: 1 | -1 } & { [path: string]: any });

/**
 * How `select` shapes an array field of MongoDB : `$slice` returns some of its items (`2` the first two, `-2` the last
 * two, `[10, 5]` five after the first ten), `$elemMatch` its first item which meets the conditions of a `find`.
 */
export type IAMSelectArray = { $slice: number | [number, number] } | { $elemMatch: { [path: string]: any } };

/**
 * `select` of row R : "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`. An array field of
 * MongoDB can be shaped where it is selected : `{ tags: { $slice: 2 } }`, `{ orders: { $elemMatch: { status: 'PAID' } } }`.
 */
export type IAMSelect<R = any> = 0 extends (1 & R) ? any : string | ({ [K in keyof R]?: 0 | 1 | boolean | IAMSelectArray } & { [path: string]: any });

/**
 * `deep` of row R : deep items `{ s_key, t_col, t_key, ... }`, or column names, which replace the ids of the columns
 * `s_key` by the related rows. P : the columns populated.
 */
export type IAMDeep<R = any, P extends string = never> = 0 extends (1 & R)
    ? IApiParamsDeepFormat[] | string[] | string
    : (IApiParamsDeepFormat<R, P> | P | string)[] | string;

/** A row to save in table R : its columns are suggested. */
export type IAMSaveRow<R> = 0 extends (1 & R) ? any : { [K in keyof R]?: any } & { [column: string]: any };

/** `saveData` of table R : one row, or an array of rows. */
export type IAMSaveData<R> = 0 extends (1 & R) ? any : IAMSaveRow<R> | IAMSaveRow<R>[];

/** What a save returns : the saved row, or the saved rows when an array was saved. */
export type IAMSaved<R, S> = 0 extends (1 & S) ? R | R[] : S extends readonly any[] ? R[] : R;

/**
 * What a save without schema returns (`saveSingleOrMultipleGen`, `masterSaveGen`) : what the database gives.
 * - PostgreSQL : the saved rows, a list even for one row.
 * - MongoDB : the saved row for one row, the saved rows for an array.
 *
 * For one row, check which it is : `const [row] = [saved].flat()`. MySQL and MariaDB answer the header of the statement
 * (`insertId`, `affectedRows`), and SQL Server the number its server gave the last row (`[{ ID }]`), not the rows :
 * read them again by their key.
 */
export type IAMSavedGen<R, S> = 0 extends (1 & S) ? R | R[] : S extends readonly any[] ? R[] : R | R[];

/** The column names of "first_name, pincode". */
export type IAMCsv<S extends string> = S extends `${infer A},${infer B}` ? IAMTrim<A> | IAMCsv<B> : IAMTrim<S>;

/** S without the spaces around it. */
export type IAMTrim<S extends string> = S extends ` ${infer X}` ? IAMTrim<X> : S extends `${infer X} ` ? IAMTrim<X> : S;

/** A row of distinct : the columns K of row R. */
export type IAMDistinctRow<R, K extends string> = 0 extends (1 & R) ? any : Pick<R, Extract<IAMCsv<K>, keyof R>> & { [P in Exclude<IAMCsv<K>, keyof R>]: any };

export interface ICollectionIdentity<I extends string = string, D extends string = string, C extends string = string> {
    /** Instance name. */
    instance: I;
    /** Database name. */
    database?: D;
    /** Table or collection name. On PostgreSQL with its schema : "public.orders". */
    collection?: C;
    /** Same as collection. */
    table?: C;
    /**
     * If true, it will not throw cycle error.<br/>
     * true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call themselves.<br/>
     * false = Default in Events & pre hooks & post hooks.<br/>
     * If utility class is called from default true category like custom API, it is true, otherwise false.<br/>
     */
    noCycle?: boolean;

    /**
     * Default: true, If true, it will skip pre hook & post hook running.
     */
    skipHookRunning?: boolean;
}

export interface IAMGlobalBaseParams<I extends string = string, D extends string = string, C extends string = string> extends ICollectionIdentity<I, D, C> {
    /** Headers of the call : x-am-response-case, x-am-cache-control... */
    headers?: any;
}

export interface IApiParamsGetAll<I extends string = string, D extends string = string, C extends string = string, R = any, P extends string = never> extends IAMGlobalBaseParams<I, D, C> {
    /** find, sort, skip, limit, select, deep, getTotalCount, and any column as a filter. */
    queryParams?: IGetAllQueryParams<R, P>;
}

export interface IGetAllQueryParams<R = any, P extends string = never> {
    /** The filter : a value per column, MongoDB operators ($gte, $in, $or...), dotted keys for related tables. */
    find?: IAMFind<R>;
    /** Rows to leave out first. */
    skip?: number;
    /** At most this many rows. */
    limit?: number;
    /** "-last_update,first_name" (- for descending), or `{ last_update: -1 }`. */
    sort?: IAMSort<R>;
    /** "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`. */
    select?: IAMSelect<R>;
    /** Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers' }]`. */
    deep?: IAMDeep<R, P>;
    /** true : the full response holds `totalCount`, the rows `find` matches before skip and limit. */
    getTotalCount?: boolean;
    [key: string]: any;
}

export interface IApiParamsGetById<I extends string = string, D extends string = string, C extends string = string, R = any, P extends string = never> extends IAMGlobalBaseParams<I, D, C> {
    /** Value of the primary key, or of the column `primaryKey`. */
    id: any;
    /** Another column to find the row by. */
    primaryKey?: IAMColumnName<R>;
    select?: IAMSelect<R>;
    deep?: IAMDeep<R, P>;
}

export interface IApiParamsSave<I extends string = string, D extends string = string, C extends string = string, S = any> extends IAMGlobalBaseParams<I, D, C> {
    /** The row to save (an object), or the rows (an array). */
    saveData?: S;

    /** Default true, if true, it will allow update by id & replace by id & master save without version field and it will not throw error when version is different. */
    skipConcurrencyControl?: boolean;

    /** Default true : the saved rows are returned. false : only `{ savedRowsCount }`, and the rows are not read back. */
    returnData?: boolean;
}

export interface IApiParamsQueryStream<I extends string = string, D extends string = string, C extends string = string, R = any, P extends string = never> extends IAMGlobalBaseParams<I, D, C> {
    /** The filter : a value per column, MongoDB operators ($gte, $in, $or...), dotted keys for related tables. */
    find?: IAMFind<R>;
    /** "-last_update,first_name" (- for descending), or `{ last_update: -1 }`. */
    sort?: IAMSort<R>;
    /** Rows to leave out first. */
    skip?: number;
    /** At most this many rows. */
    limit?: number;
    /** "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`. */
    select?: IAMSelect<R>;
    /** Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers' }]`. */
    deep?: IAMDeep<R, P>;
    /** SQL databases : the columns the rows are grouped by. */
    groupBy?: any; // it is used in mysql query
    updateData?: any;
}

export interface IApiParamsQuery<I extends string = string, D extends string = string, C extends string = string, R = any, P extends string = never> extends IApiParamsQueryStream<I, D, C, R, P> {
    /** true : the full response holds `totalCount`, the rows `find` matches before skip and limit. */
    getTotalCount?: boolean;
}

export interface IApiParamsCount<I extends string = string, D extends string = string, C extends string = string, R = any> extends IAMGlobalBaseParams<I, D, C> {
    /** The rows to count. Without it, the whole table. */
    find?: IAMFind<R>;
}

export interface IApiParamsUpdate<I extends string = string, D extends string = string, C extends string = string, R = any, P extends string = never> extends IAMGlobalBaseParams<I, D, C> {
    /** Value of the primary key, or of the column `primaryKey`. */
    id?: any;
    /** The columns to change (update by id), or the whole new row (replace by id). */
    updateData?: IAMSaveRow<R>; // It will be used for bulk update.
    /** Another column to find the row by. */
    primaryKey?: IAMColumnName<R>;
    /** true : inserts the row when there is none with this id. */
    upsert?: boolean; // insert if item not available.
    /** 'before' : answer with the row as it was before the change. 'after' by default. */
    returnDocument?: 'before' | 'after' | (string & {});
    select?: IAMSelect<R>; // to select which rows will return in response.
    deep?: IAMDeep<R, P>;

    /** System will throw when record not found for the operation */
    throwErrorIfRecordNotFound?: boolean;

    /** Default true, if true, it will allow update by id & replace by id & master save without version field and it will not throw error when version is different. */
    skipConcurrencyControl?: boolean;
}

export interface IApiParamsUpdateMany<I extends string = string, D extends string = string, C extends string = string, R = any> extends IAMGlobalBaseParams<I, D, C> {
    /** The rows to change. `{}` : every row. */
    find: IAMFind<R>;
    /** The columns to change, with their new values. */
    updateData: IAMSaveRow<R>;
    /** Default false. true : `updatedRows` is returned too, the rows `find` matched as they are after the update. */
    returnData?: boolean;
}

export interface IApiParamsAggregate<I extends string = string, D extends string = string, C extends string = string> extends IAMGlobalBaseParams<I, D, C> {
    /** The pipeline, an array of stages : `[{ $match: { ... } }, { $group: { ... } }]`. */
    aggregateQuery?: any; // It will be used for aggregate body
}

export interface IApiParamsRemove<I extends string = string, D extends string = string, C extends string = string, R = any, P extends string = never> extends IAMGlobalBaseParams<I, D, C> {
    /** Value of the primary key, or of the column `primaryKey`. */
    id?: any;
    /** Another column to find the row by. */
    primaryKey?: IAMColumnName<R>;
    select?: IAMSelect<R>;
    deep?: IAMDeep<R, P>;

    /** System will throw when record not found for the operation */
    throwErrorIfRecordNotFound?: boolean;
}

export interface IApiParamsRemoveByQuery<I extends string = string, D extends string = string, C extends string = string, R = any> extends IAMGlobalBaseParams<I, D, C> {
    /** The rows to remove. Without it, or with `{}`, every row of the table. */
    find?: IAMFind<R>;
    /** Default false : only `deletedRowsCount` is returned. true : `deletedRows` and `ids` too, the rows read before they go. */
    returnData?: boolean;
}

export interface IApiParamsDistinct<I extends string = string, D extends string = string, C extends string = string, R = any, K extends string = string> extends IAMGlobalBaseParams<I, D, C> {
    /** The column, or the columns of a combination : "first_name,pincode". */
    distinctField: K;
    /** 'asc' (default) or 'desc', one per column : "asc,desc". Also 1 / -1, true / false. */
    order?: 'asc' | 'desc' | any; // asc/desc/dsc , true/false, yes/no, 1/0
    /** The rows to look at (distinctQuery). */
    find?: IAMFind<R>; // not supported by mongoDB, and supported in SQL dbs.
}

/**
 * Order of a field inside an index. HASHED and TEXT are MongoDB only. ASC when missing.
 */
export type IIndexFieldOrder = 'ASC' | 'DESC' | 'HASHED' | 'TEXT';

export interface IIndexFieldDefinition {
    /** Column of a table, or field of a collection ("address.city" reaches into a document on MongoDB). */
    name: string;
    /** ASC (when missing) or DESC ; HASHED and TEXT on MongoDB only. */
    order?: IIndexFieldOrder;
    /** PostgreSQL only : NULLS FIRST instead of NULLS LAST. */
    nullsFirst?: boolean;
}

/**
 * An index, in the words every database understands. It is what sys.system.createIndexes takes.
 */
export interface IIndexDefinition {
    /** Instance name. */
    instance: string;
    database: string;
    /** Table or collection. On PostgreSQL with its schema : "public.orders". */
    collection?: string;
    /** Same as collection, for those who think in tables. */
    table?: string;
    /** Given to the index. When missing a deterministic one is built from the table and the fields. */
    name?: string;
    /** The columns of the index, in their order. */
    fields: IIndexFieldDefinition[];
    /** true : no two rows may hold the same values in the columns of the index. */
    unique?: boolean;
    /**
     * The rows the index holds, when it does not hold them all : columns with the values they have, joined by and. "One
     * open operation per environment" is a unique index on the environment with { state: 'OPEN' }. Compared with $eq, $ne,
     * $gt, $gte, $lt, $lte, $in and $exists ; null is a column without a value. MongoDB and PostgreSQL keep it for
     * every index, MySQL and MariaDB for a unique one.
     */
    where?: { [column: string]: any };
    /**
     * Kind of index of the database : MySQL and MariaDB FULLTEXT or SPATIAL, PostgreSQL btree, hash, gist, gin, spgist
     * or brin. A plain index when missing.
     */
    type?: string;
    /** MySQL and MariaDB only : BTREE or HASH. */
    method?: string;
}

export interface ICreateIndexesRequest {
    /** The indexes to create. */
    indexes: IIndexDefinition[];
    /** Default true : an index which exists already (same name, or same fields) is reported as EXISTS, not created twice. */
    ifNotExists?: boolean;
    /** Default true : a failed index does not stop the others, its result says FAILED. False : the first failure throws. */
    continueOnError?: boolean;
    /** Default true : a field the database can not put in a plain index (TEXT, BLOB, JSON...) makes the index SKIPPED instead of FAILED. */
    skipUnindexable?: boolean;
    /** Who asks, for the index log : "MIGRATION_SCRIPT" from a migration script, "SYSTEM_API" when missing. */
    source?: string;
}

export interface IDropIndexesRequest {
    instance: string;
    database: string;
    collection?: string;
    table?: string;
    /** Names of the indexes to drop. */
    indexes: string[];
    /** Default true : a missing index is reported as NOT_FOUND. */
    ifExists?: boolean;
    /** Default true. */
    continueOnError?: boolean;
}

export interface IGetIndexesRequest {
    instance: string;
    database: string;
    collection?: string;
    table?: string;
}

export type IIndexOperationStatus = 'CREATED' | 'EXISTS' | 'DROPPED' | 'NOT_FOUND' | 'SKIPPED' | 'FAILED';

/** What happened to one index of a createIndexes or dropIndexes call. */
export interface IIndexOperationResult {
    instance: string;
    database: string;
    collection: string;
    /** Name of the index. */
    name: string;
    /** The columns of the index. */
    fields: string[];
    /** CREATED, EXISTS, DROPPED, NOT_FOUND, SKIPPED or FAILED. */
    status: IIndexOperationStatus;
    /** The reason of a SKIPPED, the error of a FAILED, the name of the existing index of an EXISTS. */
    message?: string;
}

/** What `applyRecordedChanges` takes : the changes the panel recorded into the migration script. */
export interface IApplyRecordedChangesRequest {
    /** The CHANGES list of the script, in order. */
    changes: IRecordedChange[];
    /** True : nothing runs, each change says whether it would (PENDING). */
    dryRun?: boolean;
    /** The name of the script, kept in the log of this server. */
    script?: string;
}

/**
 * A change the admin panel made to a table, a collection, an index or a database, as it is recorded into a migration
 * script. Every server makes it once.
 */
export interface IRecordedChange {
    /** Unique in every environment : `20261022-101502-a3f9c1`, when it was recorded and six letters of chance. */
    id: string;
    /** What the panel did. */
    operation: 'CREATE_TABLE' | 'ALTER_TABLE' | 'DROP_TABLE' | 'RUN_SCRIPT' | 'CREATE_DATABASE' | 'ALTER_DATABASE' | 'DROP_DATABASE' | 'CREATE_INDEX' | 'DROP_INDEX';
    /** What the change does, in words. */
    summary?: string;
    /** The instance, by its name. */
    instance: string;
    /** The database. */
    database?: string;
    /** The table or the collection (`schema.table` where tables are in schemas). */
    table?: string;
    /**
     * The statements, as they ran : SQL, or commands of the MongoDB shell. The panel writes each between backticks (in a
     * statement, \` is a backtick and \\ a backslash) ; the indentation its lines after the first share with the code
     * around it is no part of it. A statement over several lines can also be the list of its lines (scripts recorded
     * before the backticks).
     */
    statements?: (string | string[])[];
    /** Run in one transaction, on the databases which can (PostgreSQL) : all of it is made, or nothing. */
    atomic?: boolean;
    /** A database made or changed : its design, written again into statements on each server, for its names. */
    design?: { [option: string]: any };
    /** The design a database was changed from. */
    original?: { [option: string]: any };
    /** An index made or removed, in the words of createIndexes. */
    index?: IIndexDefinition | { name: string; [key: string]: any };
    /** A database removed : the connections to it closed first. */
    force?: boolean;
    /** When it was recorded (ISO 8601). */
    recordedAt?: string;
    /** Who recorded it. */
    recordedBy?: string;
}

/** What became of one recorded change on this server. */
export interface IRecordedChangeResult {
    /** The id of the change. */
    id: string;
    /** CREATE_TABLE, ALTER_TABLE... */
    operation: string;
    /** What it does, in words. */
    summary: string;
    instance: string;
    database: string;
    table: string;
    /**
     * APPLIED (made by this run : new here, or made again because what it made was not there), ALREADY_APPLIED
     * (nothing to do : there already), FAILED (see `message`), NOT_RUN (one before it failed) or PENDING (a dry run).
     */
    status: 'APPLIED' | 'ALREADY_APPLIED' | 'FAILED' | 'NOT_RUN' | 'PENDING';
    /** How many of its statements ran. */
    statements: number;
    /** How long it took. */
    executionTimeMS: number;
    /** What failed ; what was made again, or found there already. */
    message?: string;
}

/** What verifySignature takes. */
export interface IVerifySignatureRequest {
    /** The secret you share with the caller. An empty one is an error : it would let everybody in. */
    secret: string;
    /** What the caller signed : the body as it came, often with a time before it. Without it, `signature` is a shared key : compared with the secret itself. */
    payload?: string;
    /** 'utf8' (the default), or 'base64' for a payload like `g.req.rawBody`. */
    payloadEncoding?: 'utf8' | 'base64';
    /** The signature as the caller sent it, in hex or in Base64. What stands before it (`sha256=`) is left out. */
    signature: string;
    /** The hash of the HMAC : 'sha256' by default. */
    algorithm?: 'sha256' | 'sha1' | 'sha512';
    /** When the caller signed it (seconds or milliseconds since 1970, or a date), for a signature which counts for a while only. Sign it with the payload, else anybody can change it. */
    timestamp?: string | number;
    /** With `timestamp` : how old a signature may be. 300 by default. */
    toleranceSeconds?: number;
}

/**
 * What getLock takes : the name of the lock, and how it is taken. The name alone is enough : the lock is then asked for
 * once, and held for a minute at most.
 */
export interface IGetLockRequest {
    /** The name of the lock : any text of up to 256 characters, of your account only. Runs which ask for the same name share the lock, on every server. */
    name: string;
    /** The lock frees itself this many seconds after it was taken (or kept longer), even when the code which holds it never releases it : a crash, a timeout, a server which went away. 60 by default ; fractions allowed, up to 30 days. */
    ttlSeconds?: number;
    /** How long to wait for the lock while others hold it, in seconds : 0 (the default) answers at once. A waiting call gets the lock as soon as it is released. */
    waitSeconds?: number;
    /** How many times to ask for the lock at most. Without waitSeconds : 1 by default ; with it, as many as the wait leaves room for. */
    tries?: number;
    /** The pause between two tries, in milliseconds : 100 by default. A release wakes a waiting call at once, whatever the pause. */
    retryDelayMs?: number;
    /** How many runs may hold the lock at once : 1 by default (one at a time). With 3, three runs work at once and the fourth waits : a limit of how many call a service together. */
    maxHolders?: number;
    /** The token of a lock you hold : getLock keeps that hold for ttlSeconds more, with the same token, and takes nothing else. A hold which ended is taken again when the lock is free. */
    token?: string;
    /** Throw an error when the lock was not taken, instead of answering acquired false. */
    throwIfNotAcquired?: boolean;
}

/** What getLock answers : whether your code holds the lock, and the token which says so. */
export interface ILock {
    /** Whether your code holds the lock now. */
    acquired: boolean;
    /** The name of the lock. */
    name: string;
    /** What says that your code holds the lock : give it to releaseLock, or to getLock to keep the lock longer. Empty when the lock was not taken. */
    token: string;
    /** When the hold ends, in milliseconds since 1970. When the lock was not taken : when the first hold of the others ends. */
    expiresAt: number;
    /** How long the lock is held, in seconds. */
    ttlSeconds: number;
    /** How many hold the lock now, your code among them when it took it. */
    holders: number;
    /** How many may hold it at once. */
    maxHolders: number;
    /** How many times it was asked for. */
    tries: number;
    /** How long the call waited for it, in milliseconds. */
    waitedMs: number;
}

/** An index of a table or collection, the same shape on every database. */
export interface IIndexInfo {
    /** Name of the index. */
    name: string;
    /** field -> 1 (ascending), -1 (descending), or the kind of key on MongoDB ("hashed", "text"). */
    key: { [field: string]: 1 | -1 | string };
    /** Whether no two rows may hold the same values in its columns. */
    unique: boolean;
    /** PostgreSQL : btree, hash, gin... */
    method?: string;
}

export interface IExecuteQuery<I extends string = string, D extends string = string> {
    /** Instance name. */
    instance: I;
    /** Required on PostgreSQL and MongoDB. */
    database?: D; // required for postgresql, mongodb only
    collection?: string; // required for mongodb only

    /**
     * You can give SQL query for SQL based databases.<br/>
     * PostgreSQL = { text: "SELECT * FROM tasks WHERE owner = $1", values: [owner] } keeps the values apart from the SQL.<br/>
     * MongoDB = You can give object which will be passed in "command" function.
     * ex: https://www.mongodb.com/docs/drivers/node/current/usage-examples/command/
     * Supported commands : https://www.mongodb.com/docs/v6.0/reference/command/
     */
    query: string | any;
    headers?: any;
}

// it can be value or TTL
export interface ISetRedisInternalRequestObj {
    /** The key. */
    key: string;
    /** Its value, a text. */
    value?: string;
    /** The seconds before the key expires. */
    ttl?: number; // in seconds
    /** true : the key is written only when it does not exist yet. Together with a ttl. */
    NX?: boolean; // NX: true → ensures the key is set only if it doesn’t exist.
}

export interface IResetRedisCacheDB<I extends string = string, D extends string = string, C extends string = string> extends ICollectionIdentity<I, D, C> {
}

export interface IEmitEvent<D> {
    /** Name of the event. */
    name: string;
    /** What the event carries : the `g.req.eventData` of its listeners. */
    eventData?: D;
    /** The listeners which were asked for. Every listener of the event ran when it is missing. */
    executeListeners?: string[];
    /** What each listener returned. */
    outputArr?: [{ listenerName: string; output: any; }];
    /** The events this one was emitted from : an event does not start itself again. */
    executedEvents?: IExecutedEvents;
}

export interface IUpdateManyAPIResponse<R = any> {
    /** When actual update operation happens, it has value greater than 0 */
    updatedRowsCount: number;
    /** With `returnData: true` : the rows `find` matched, as they are after the update. */
    updatedRows?: R[];
}

export interface ISavedCountAPIResponse {
    /** How many rows were saved : what a save returns with `returnData: false`. */
    savedRowsCount: number;
}

export interface IAPIResponse<T> {
    /** What the API answers. */
    data?: T;
    /** With getTotalCount : the rows the filter matches, before skip and limit. */
    totalCount?: number;
    /** The answer encrypted, when the request asks for it (`x-am-get-encrypted-data`). */
    encryptedData?: string;
    /** The errors of the call : it failed. */
    errors?: IResponseError[];
    /** The lines the code of the API logged. */
    logs?: any[];
    /** How the call ran : the time it took, who ran its code. */
    meta?: IAPIResponseMeta;
    /** The stack traces of the errors, where the API gives them. */
    stackTraceErrors?: any[];
    /** The HTTP status code of the answer. */
    statusCode: EStatusCode;
    /** Whether the call succeeded. */
    success: boolean;
    /** The warnings of the call : it succeeded, and has something to say. */
    warnings?: IResponseError[];
}

export type IAPIResponseSmall<T> = Pick<IAPIResponse<T>, 'success' | 'data'> & { error?: any };

/**
 * WebSocket response format for all WS communications.
 * Provides typed responses for different WebSocket event types.
 */
export interface IWSResponse {
    /** Type of WebSocket event/response. */
    type: EWSObjectType;
    /** Typed response data based on event type. */
    response?: IWSRegisterResponse | IWSConnectedResponse | IWSUnregisterResponse | IWSNotificationResponse | IWSLocalClientDataResponse;
    /** Errors encountered during WebSocket operation. */
    errors?: IResponseError[];
}

/**
 * Response after registering WebSocket event listeners.
 * Indicates which event subscriptions succeeded or failed.
 */
export interface IWSRegisterResponse {
    /** Successfully registered event listeners. */
    validOnEvents: IWSRegisterOnEvent[];
    /** Failed event listener registrations. */
    invalidOnEvents: IWSRegisterOnEvent[];
}

/**
 * WebSocket connection status response.
 */
export interface IWSConnectedResponse {
    /** True if WebSocket connection is established. */
    connected?: boolean;
}

/**
 * Unregister event confirmation (same structure as register).
 */
export type IWSUnregisterResponse = IWSObject;

/**
 * Real-time notification response from WebSocket.
 * Triggered when subscribed events occur (database changes, API calls, etc.).
 */
export interface IWSNotificationResponse {
    /** Unique identifier of the registered event. */
    eventId: string;
    /** Type of event that triggered the notification. */
    eventType: ELocalClientSubEventType;
    /** Event payload data (structure depends on event type). */
    eventData: any;
}

/**
 * Local client data synchronization response.
 * Used for desktop/local client data exchange.
 */
export interface IWSLocalClientDataResponse {
    /** Synchronized data payload. */
    data: any;
}

export interface IAPIResponseMeta {
    executionTime?: string;
    executionTimeMS?: number;
    executionPlan?: any[]; // IMongodbExplainPlan[];
    apiAccessGroups?: IAPIAccessGroupMeta[];
    runBy?: ICodeRunByResponse[];
}

export interface ICodeRunByResponse {
    apiCategory: any; // EAPICategory enum value.
    serverId: string;
    processId: string;
    workerId: string;
    port: number | null; // The port of the sandbox which ran the code. null when it ran on the native process.
    publishToRedis?: boolean; // true = if request received by redis.
    enableSeparateSandboxForThis: string;
    allowAllPackagesOfAdmin: boolean;
    runtime?: string; // The runtime which ran the code : node, bun or deno.
    runOnNativeProcess?: boolean; // true = the code ran on the native process of the server (runOnNativeProcess), not in a sandbox.
}

export interface IAPIAccessGroupMeta {
    groupId?: string;
    groupName?: string;
    hasAccess?: boolean;
}

export interface IDeleteAPIResponse<R = any> {
    /** With `returnData: true` : the removed rows, as they were. */
    deletedRows?: R[];
    /** How many rows were removed. */
    deletedRowsCount: number;
    /** With `returnData: true` : their primary keys. */
    ids?: any[];
}

export interface IExecutedEvents {
    eventNameArr: string[];
    eventNameMap: any;
}

export interface IIsValidDataForTable<I extends string = string, D extends string = string, C extends string = string, R = any> extends ICollectionIdentity<I, D, C> {
    /** One object, or an array of objects : then one error list per object. */
    data: IAMSaveData<R>;
    /** 'SAVE' (default) : the required fields must be there. 'UPDATE' : only the fields present are checked. */
    sendingTo?: 'SAVE' | 'UPDATE';
}

export enum ECustomAPIDataValidationType {
    BODY = 'BODY',
    QUERY_PARAMS = 'QUERY_PARAMS',
}

export interface IIsValidDataForCustomAPI {
    /** Name of the custom API. */
    name: string;
    /** The data to check. */
    data: any;
    /** 'BODY' : against the schema of the body of the API. 'QUERY_PARAMS' : against the schema of its query params. */
    type: ECustomAPIDataValidationType;
}

export interface IIsValidConnectionString {
    /** The connection string to try. */
    connectionString: string;
    /** The kind of its database : 'MONGO_DB', 'MYSQL_DB', 'MARIA_DB' or 'POSTGRE_SQL_DB'. */
    instanceType: EInstanceType;
}

/**
 * WebSocket event categories for subscription.
 */
export enum EWSEventType {
    /** Database instance API events (CRUD operations). */
    INSTANCES = 'INSTANCES',
    /** Custom API endpoint events. */
    CUSTOM_APIS = 'CUSTOM_APIS',
    /** System-level API events. */
    SYSTEM_APIS = 'SYSTEM_APIS',
    /** Custom WebSocket events defined by users. */
    CUSTOM_WS_EVENTS = 'CUSTOM_WS_EVENTS',

    /** Local client synchronization events (desktop apps). */
    LOCAL_CLIENT_SYNC_EVENTS = 'LOCAL_CLIENT_SYNC_EVENTS',

    /** Browser client synchronization events. */
    BROWSER_CLIENT_SYNC_EVENTS = 'BROWSER_CLIENT_SYNC_EVENTS',
}

/**
 * WebSocket message/operation types.
 */
export enum EWSObjectType {
    /** Register new event listener. */
    REGISTER = 'REGISTER',
    /** Unregister existing event listener. */
    UNREGISTER = 'UNREGISTER',
    /** Connection established confirmation. */
    CONNECTED = 'CONNECTED',
    /** Unknown/unhandled message type. */
    UNKNOWN = 'UNKNOWN',
    /** Token validation request/response. */
    TOKEN_VALIDATION = 'TOKEN_VALIDATION',
    /** Event notification from server. */
    NOTIFICATION = 'NOTIFICATION',

    /** Local client data request/response. */
    LC_DATA_REQ_RES = 'LC_DATA_REQ_RES',

    /** Browser client data request/response. */
    BROWSER_DATA_REQ_RES = 'BROWSER_DATA_REQ_RES',
}

/**
 * Event sub-types for local and browser client synchronization.
 */
export enum ELocalClientSubEventType {
    /** Request all data from local client. */
    LC_SEND_ALL_DATA = 'LC_SEND_ALL_DATA',
    /** Database modification notification to local client. */
    LC_DATA_MODIFIED_IN_DATABASE = 'LC_DATA_MODIFIED_IN_DATABASE',
    /** Local file system change notification from client. */
    LC_FOLDER_CHANGED_ON_LOCAL_SYSTEM = 'LC_FOLDER_CHANGED_ON_LOCAL_SYSTEM',

    /** Database modification notification to browser client. */
    BROWSER_DATA_MODIFIED_IN_DATABASE = 'BROWSER_DATA_MODIFIED_IN_DATABASE',
    /** Git pull event notification to browser client. */
    BROWSER_GIT_PULL_HAPPENED = 'BROWSER_GIT_PULL_HAPPENED',
    /** Live progress of a run of test cases. Payload is `ITestRunProgress`. */
    BROWSER_TEST_RUN_PROGRESS = 'BROWSER_TEST_RUN_PROGRESS',
    /** Live progress of a deployment. Payload is `IDeployAPIMakerProgress`. */
    BROWSER_DEPLOY_API_MAKER_PROGRESS = 'BROWSER_DEPLOY_API_MAKER_PROGRESS',
    /** Live progress of a running git pull. Payload is `IGitPullProgress`. */
    BROWSER_GIT_PULL_PROGRESS = 'BROWSER_GIT_PULL_PROGRESS',
}

/**
 * Stages a deployment moves through.
 *
 * The first three run once, on the server that answers the HTTP request : it has to get hold of the
 * bundle before anything can be handed out. Everything from `WRITING_TAR` onwards runs once per
 * server, in parallel, because every server in the cluster installs its own copy.
 */
export enum EDeployAPIMakerStage {
    /** Request accepted, bundle not yet in hand. Controller scope. */
    PREPARING = 'PREPARING',
    /** Pulling the .tgz from the npm registry. Controller scope, reports byte progress. */
    DOWNLOADING = 'DOWNLOADING',
    /** Bundle handed to every connected server. Controller scope. */
    DISPATCHING = 'DISPATCHING',

    /** Bundle written to disk on this server. */
    WRITING_TAR = 'WRITING_TAR',
    /** Bundle unpacked into the staging folder. */
    EXTRACTING = 'EXTRACTING',
    /** Old install cleared, files that must survive an upgrade copied aside. */
    BACKUP = 'BACKUP',
    /** New files copied over the live install. */
    COPYING = 'COPYING',
    /** `npm install` running. Longest stage : output is streamed as it appears. */
    NPM_INSTALL = 'NPM_INSTALL',
    /** Environment written into the bundled frontend. */
    SET_ENV_IN_FE = 'SET_ENV_IN_FE',
    /** Staging folder removed. */
    CLEANUP = 'CLEANUP',

    /** This server finished successfully. */
    COMPLETED = 'COMPLETED',
    /** This server (or the controller) gave up. */
    FAILED = 'FAILED',
}

/** What a `IDeployAPIMakerProgress` event is reporting about. */
export enum EDeployAPIMakerEventType {
    /** The roster of servers taking part, sent once before any work starts. */
    PLAN = 'PLAN',
    /** A stage started, advanced, or ended. */
    STAGE = 'STAGE',
    /** One or more raw output lines (npm, tar, …) from a server. */
    LOG = 'LOG',
    /** The whole deployment reached a terminal state on every server. */
    FINISHED = 'FINISHED',
}

/**
 * One live update of a running deployment, pushed to the browser over the
 * `BROWSER_DEPLOY_API_MAKER_PROGRESS` websocket event.
 *
 * Events from every server of the cluster arrive on the same socket interleaved, so `deployId` tells
 * the page which run they belong to and `serverId` tells it which card to update. Events carrying no
 * `serverId` describe the deployment as a whole rather than one server.
 */
export interface IDeployAPIMakerProgress {
    /** Correlates every event of one deployment run. Generated by the browser that started it. */
    deployId: string;
    /** What this event is reporting. */
    eventType: EDeployAPIMakerEventType;
    /** `Date.now()` on the server that emitted it. */
    at: number;

    /** Which server this is about. Absent for controller-wide events (`PLAN`, `FINISHED`, download). */
    serverId?: string;
    /** `am.serverName` of that server, falling back to its hostname. */
    serverName?: string;

    /** Roster of `serverId`s taking part, on the `PLAN` event. */
    servers?: { serverId: string; serverName?: string }[];

    /** Stage this event belongs to. */
    stage?: EDeployAPIMakerStage;
    /** Human readable one-liner for the stage. */
    message?: string;
    /** 0-100 completion of this server, monotonically increasing. */
    percent?: number;

    /** Raw output lines, already split and trimmed of trailing newlines. */
    logLines?: string[];
    /** True when the lines came from stderr. */
    isErrorLog?: boolean;

    /** Bytes downloaded / total, on `DOWNLOADING` stage events. `total` is 0 when unknown. */
    downloaded?: { bytes: number; total: number };

    /** Version found in the bundle once it is installed, e.g. `3.4.1`. */
    deployedVersion?: string;
    /** Set when this server, or the whole run, failed. */
    error?: string;
    /** On `FINISHED` : true when every server succeeded. */
    success?: boolean;
}

/**
 * Stages a git pull moves through, in the order they happen.
 *
 * A pull is one long server side operation with no output of its own : everything below is a
 * milestone of `GitUtils.gitPullAndSyncBranch`, which is the only honest progress it has. They are
 * reported as they are reached so the browser can say what the server is doing right now instead of
 * showing a spinner for a minute and a half.
 */
export enum EGitPullStage {
    /** Request accepted, nothing done yet. */
    QUEUED = 'QUEUED',
    /** A sandbox is being brought up so the pull itself does not have to wait for one. */
    SANDBOX_WARMUP = 'SANDBOX_WARMUP',
    /** Taking the cluster wide lock which keeps two pulls of the same user apart. */
    LOCK = 'LOCK',
    /** Cloning the branch into the in-memory file system. */
    CLONING = 'CLONING',
    /** Opening the mongo transaction every write of the pull runs inside. */
    TRANSACTION_START = 'TRANSACTION_START',
    /** Writing the admin user of this account. */
    ADMIN_USER = 'ADMIN_USER',
    /** Instances and custom APIs. */
    CORE_APIS = 'CORE_APIS',
    /** Utility classes. */
    UTILITY_CLASSES = 'UTILITY_CLASSES',
    /** Websocket events and events. */
    EVENTS_AND_MASTERS = 'EVENTS_AND_MASTERS',
    /** Schemas, groups, test cases, schedulers and every settings & hooks collection. */
    SETTINGS_AND_HOOKS = 'SETTINGS_AND_HOOKS',
    /** API users and auto increments, the collections holding encrypted fields. */
    API_USERS = 'API_USERS',
    /** Committing the transaction. Nothing of the pull is stored until this succeeds. */
    COMMITTING = 'COMMITTING',
    /** Running the pending data migration scripts. */
    MIGRATION_SCRIPTS = 'MIGRATION_SCRIPTS',
    /** Releasing the lock, resetting every cache and removing the sandboxes of this account. */
    CACHE_RESET = 'CACHE_RESET',
    /** Rebuilding type definitions and warming a fresh sandbox. */
    POST_PROCESSING = 'POST_PROCESSING',

    /** The pull finished and the database holds what the branch holds. */
    COMPLETED = 'COMPLETED',
    /** The pull gave up. Nothing was stored unless the failure came after the commit. */
    FAILED = 'FAILED',
}

/** What a `IGitPullProgress` event is reporting about. */
export enum EGitPullEventType {
    /** A stage started. */
    STAGE = 'STAGE',
    /** One or more detail lines belonging to the stage which is running. */
    LOG = 'LOG',
    /** The pull reached a terminal state. */
    FINISHED = 'FINISHED',
}

/**
 * One live update of a running git pull, pushed to the browser over the `BROWSER_GIT_PULL_PROGRESS`
 * websocket event.
 *
 * A pull runs on whichever server answered the HTTP request, so unlike a deployment there is only
 * ever one reporter. `pullId` is generated by the browser that started it : a tab which did not start
 * this pull still receives its events, and showing them is useful, but only the tab holding the id
 * may act on the outcome.
 */
export interface IGitPullProgress {
    /** Correlates every event of one pull. Generated by the browser that started it. */
    pullId: string;
    /** What this event is reporting. */
    eventType: EGitPullEventType;
    /** `Date.now()` on the server that emitted it. */
    at: number;
    /** Milliseconds since the pull started, as measured on the server. */
    elapsedMS?: number;

    /** Stage this event belongs to. */
    stage?: EGitPullStage;
    /** Human readable one-liner for the stage. */
    message?: string;
    /** 0-100 completion of the pull, monotonically increasing. */
    percent?: number;

    /** Detail lines, already split and trimmed of trailing newlines. */
    logLines?: string[];
    /** True when the lines report something which went wrong. */
    isErrorLog?: boolean;

    /** Branch being pulled. Sent on the first stage so the browser can title the run. */
    branch?: string;
    /** `am.serverName` of the server running the pull, falling back to its hostname. */
    serverName?: string;
    /** Email of the user whose account is being pulled, so another tab knows who started it. */
    startedBy?: string;

    /** Set when the pull failed. */
    error?: string;
    /** On `FINISHED` : true when the transaction committed and nothing reported an error. */
    success?: boolean;
    /** On `FINISHED` : how many errors were collected, so the browser can offer to show them. */
    errorCount?: number;
    /**
     * On `FINISHED` : what else the pull did for the branch, one sentence each : an item which got a guid of its own
     * (the branch gave its guid to another item of its part).
     */
    notes?: string[];
}

/**
 * WebSocket event subscription object.
 * Defines what events to listen for and how to handle them.
 */
export interface IWSObject {
    /** Globally unique identifier for this WebSocket client. */
    guid: string;
    /** Type of WebSocket operation (register, unregister, etc.). */
    objType: EWSObjectType;
    /** Array of events to subscribe to. */
    onEvents: IWSRegisterOnEvent[];
    /** Validated authentication tokens for API and AM users. */
    validatedTokens: {
        /** API user authentication object. */
        apiUser?: any; // IApiUser
        /** User authentication object. */
        amUser?: any; // IUser
        /**
         * Names of the auth providers whose token was actually validated during the connection handshake.
         * Registering for a websocket event requires the auth provider of that event to be in this list.
         */
        authProviderNames?: string[];
    };
    /** Authentication object for sandbox requests. */
    auth: ISandboxReqAuthObj;
    /** Local client synchronization configuration (desktop apps). */
    localClientWSReqRes?: {
        /** Type of local client event. */
        eventType: ELocalClientSubEventType;
        /** Data about file system changes on local machine. */
        folderChangedOnLocalSystem: any;
        /** Git sync category. */
        category: any; // EGitSyncType
        /** If true, replaces all existing items in category with received items. */
        shouldReplaceAllItemsOfCategory?: boolean;
    }
}

/**
 * Configuration for a specific WebSocket event listener.
 * Defines which API events to subscribe to and what data to receive.
 */
export interface IWSRegisterOnEvent {
    /** Unique identifier for this WebSocket client (auto-assigned). */
    wsClientId?: string;
    /** Event registration ID (auto-generated by backend). */
    eventId?: string;
    /** WebSocket event record ID from IWebSocketEvents collection. */
    wsEventId?: string;
    /** Category of event to subscribe to. */
    eventType: EWSEventType;

    // Instance API filtering
    /** Database instance name. */
    instance?: string;
    /** Database name within instance. */
    database?: string;
    /** Collection name (MongoDB). */
    collection?: string;
    /** Table name (SQL databases). */
    table?: string;

    /** API endpoint name to monitor. */
    apiName: string;

    /** Filter condition - only receive events matching this criteria. */
    condition?: IWSCondition;
    /** Fields to include in event data (projection). */
    select?: any;
    /** If true, sends event data based on select; if false, omits eventData. */
    getEventData?: boolean;

    /** Event payload data (read-only, populated by server). */
    eventData?: any;
    /** API path from authenticated user token (auto-populated). */
    apiPath: string;
}

/**
 * Filter condition for WebSocket event subscriptions.
 * Only receive notifications when condition is met.
 */
export interface IWSCondition {
    /** Type of condition to evaluate. */
    conditionType: EWSConditionType;
    /** Condition criteria (structure depends on conditionType). */
    criteria: any;
}

/**
 * Types of conditions that can be applied to WebSocket event filtering.
 */
export enum EWSConditionType {
    /** Filter based on API response data. */
    RESPONSE = 'RESPONSE',
}

export interface ITestCaseSuccess {
    name?: string;
    testCasePass: true;
    smallTestCases?: ITestCaseResult[];
}

export interface ITestCaseFail {
    name?: string;
    testCasePass: false;
    message?: string;
    actual?: any; // variable value.
    expected?: any; // variable value should be this expected value.
    smallTestCases?: ITestCaseResult[];
    stack?: any;
    errors?: any;
}

export type ITestCaseResult = ITestCaseSuccess | ITestCaseFail; // _id is test case _id.

export enum EFilesVariables {
    files = 'files',
    files1 = 'files1',
    files2 = 'files2',
    files3 = 'files3',
    files4 = 'files4',
    files5 = 'files5',
    files6 = 'files6',
    files7 = 'files7',
    files8 = 'files8',
    files9 = 'files9',
    files10 = 'files10',
    files11 = 'files11',
    files12 = 'files12',
    files13 = 'files13',
    files14 = 'files14',
    files15 = 'files15',
    files16 = 'files16',
    files17 = 'files17',
    files18 = 'files18',
    files19 = 'files19',
    files20 = 'files20',
    files21 = 'files21',
    files22 = 'files22',
    files23 = 'files23',
    files24 = 'files24',
    files25 = 'files25',
    files26 = 'files26',
    files27 = 'files27',
    files28 = 'files28',
    files29 = 'files29',
    files30 = 'files30',
    files31 = 'files31',
    files32 = 'files32',
    files33 = 'files33',
    files34 = 'files34',
    files35 = 'files35',
    files36 = 'files36',
    files37 = 'files37',
    files38 = 'files38',
    files39 = 'files39',
    files40 = 'files40',
    files41 = 'files41',
    files42 = 'files42',
    files43 = 'files43',
    files44 = 'files44',
    files45 = 'files45',
    files46 = 'files46',
    files47 = 'files47',
    files48 = 'files48',
    files49 = 'files49',
    files50 = 'files50',
}

export enum EGitSyncMode {
    SYNC_ALL = 'SYNC_ALL',
    SYNC_WITHOUT_SECRET = 'SYNC_WITHOUT_SECRET',
}

export interface IPropertyValidation {
    /**
     * Field is mandatory and must have a non-null, non-empty value.
     * Applicable to all data types.
     */
    required?: boolean;
    /**
     * Minimum allowed value.
     * Applicable to: number, date
     */
    min?: number;
    /**
     * Maximum allowed value.
     * Applicable to: number, date
     */
    max?: number;
    /**
     * Minimum string/array length.
     * Applicable to: string, array
     */
    minLength?: number;
    /**
     * Maximum string/array length.
     * Applicable to: string, array
     */
    maxLength?: number;
    /**
     * Value must be unique across all records.
     * @deprecated Uniqueness is maintained internally.
     * Avoid using on tables with frequent updates due to performance impact.
     */
    unique?: boolean;
    /**
     * Validate email address format.
     * Applicable to: string
     */
    email?: boolean;
    /**
     * Custom validation function.
     * Return true if valid, false or error message if invalid.
     */
    validatorFun?: Function;

    /**
     * Enumeration constraint - value must be from this array.
     * @example ['active', 'inactive', 'pending']
     */
    enum?: any[];
}
