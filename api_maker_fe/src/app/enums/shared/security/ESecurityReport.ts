/**
 * API Security Report & Actions.
 *
 * Shared by the backend (which scans and fixes), the admin panel (which shows and drives it) and the tests, so this
 * file holds only enums, constants and pure functions : no imports.
 *
 * The report looks at the two identities every request carries :
 * - the API user (x-am-authorization) and the groups it belongs to, which decide WHICH APIs may be called, and
 * - the person behind the request (x-am-user-authorization / x-aws-authorization / x-google-authorization /
 *   x-azure-authorization / x-custom-authorization), which the pre-hooks have to use to decide WHICH ROWS that
 *   person may see or change. Nothing else in API Maker scopes rows, so a collection without such a hook hands
 *   every row to every person the API user lets in.
 */

/** Name of the one report document every admin account has, and of its folder in git. */
export const SECURITY_REPORT_NAME = 'API Security Report';

/** Bumped whenever the shape of the findings or of the written files changes, so a reader can tell them apart. */
export const SECURITY_REPORT_FORMAT_VERSION = 1;

/** Files written into the "API Security Report" folder of the repository. */
export const SECURITY_REPORT_FILES = {
    README: 'README.md',
    REPORT_MD: 'report.md',
    REPORT_YAML: 'report.yaml',
    ACTIONS_YAML: 'actions.yaml',
    /** One small file per open finding, and the code many of them share. */
    FINDINGS: 'findings/',
    TEMPLATES: 'templates/',
};

/** How many scans are remembered for the trend of the score. */
export const SECURITY_REPORT_HISTORY_LIMIT = 60;

/** How many action records are kept in the log of the report. */
export const SECURITY_REPORT_ACTION_LOG_LIMIT = 200;

export enum ESecuritySeverity {
    CRITICAL = 'CRITICAL',
    HIGH = 'HIGH',
    MEDIUM = 'MEDIUM',
    LOW = 'LOW',
    INFO = 'INFO',
}

/** Severities from the worst to the mildest, the order the report lists them in. */
export const SECURITY_SEVERITY_ORDER: ESecuritySeverity[] = [
    ESecuritySeverity.CRITICAL,
    ESecuritySeverity.HIGH,
    ESecuritySeverity.MEDIUM,
    ESecuritySeverity.LOW,
    ESecuritySeverity.INFO,
];

export enum ESecurityCategory {
    /** x-am-authorization : what the groups of the API users let them call. */
    API_GATE = 'API_GATE',
    /** The person token : whether pre-hooks scope every reachable collection to the rows of the caller. */
    ROW_GATE = 'ROW_GATE',
    /** The auth providers which mint and validate the person tokens. */
    AUTH_PROVIDER = 'AUTH_PROVIDER',
    /** APIs reachable without any token. */
    PUBLIC_ACCESS = 'PUBLIC_ACCESS',
    /** Things which are not a leak by themselves but make one easier or harder to notice. */
    HYGIENE = 'HYGIENE',
    /**
     * The code of the account itself (custom APIs, hooks, schedulers, events, WebSocket events, utility classes,
     * process initializers, migrations, auth providers) : what it leaks on its own, whatever the groups and the hooks
     * say.
     */
    CODE = 'CODE',
}

export enum ESecurityFindingType {
    // API gate
    GROUP_ALL_INSTANCES = 'GROUP_ALL_INSTANCES',
    GROUP_ALL_DATABASES = 'GROUP_ALL_DATABASES',
    GROUP_ALL_COLLECTIONS = 'GROUP_ALL_COLLECTIONS',
    GROUP_ALL_INSTANCE_APIS = 'GROUP_ALL_INSTANCE_APIS',
    GROUP_ALL_FIELDS = 'GROUP_ALL_FIELDS',
    GROUP_ALL_SYSTEM_APIS = 'GROUP_ALL_SYSTEM_APIS',
    GROUP_ALL_CUSTOM_APIS = 'GROUP_ALL_CUSTOM_APIS',
    GROUP_ALL_WEB_SOCKET_EVENTS = 'GROUP_ALL_WEB_SOCKET_EVENTS',
    GROUP_DANGEROUS_SYSTEM_API = 'GROUP_DANGEROUS_SYSTEM_API',
    GROUP_BULK_WRITE_APIS = 'GROUP_BULK_WRITE_APIS',
    /** A group opens the aggregate API : its callers send pipelines of their own to MongoDB. */
    GROUP_AGGREGATE_APIS = 'GROUP_AGGREGATE_APIS',
    /** Fields a group closes, which the generated APIs give all the same : they follow no schema and know no rules of fields. */
    GROUP_CLOSED_FIELDS_OPEN = 'GROUP_CLOSED_FIELDS_OPEN',
    GROUP_UNUSED = 'GROUP_UNUSED',
    API_USER_NO_GROUPS = 'API_USER_NO_GROUPS',
    /** The settings of a database say that it is unused, and groups still open its tables. */
    DATABASE_UNUSED_REACHABLE = 'DATABASE_UNUSED_REACHABLE',

    // Row gate
    ROW_SCOPE_MISSING = 'ROW_SCOPE_MISSING',
    ROW_SCOPE_PARTIAL = 'ROW_SCOPE_PARTIAL',
    ROW_SCOPE_BYPASS_APIS = 'ROW_SCOPE_BYPASS_APIS',
    ROW_SCOPE_WEAK_MERGE = 'ROW_SCOPE_WEAK_MERGE',
    ROW_SCOPE_HOOK_INACTIVE = 'ROW_SCOPE_HOOK_INACTIVE',
    ROW_SCOPE_GROUP_GATED = 'ROW_SCOPE_GROUP_GATED',
    ROW_SCOPE_OWNER_NOT_STAMPED = 'ROW_SCOPE_OWNER_NOT_STAMPED',
    ROW_SCOPE_NO_INTERNAL_GUARD = 'ROW_SCOPE_NO_INTERNAL_GUARD',
    /** A pre-hook which runs after the row scoping one sets the filter or the owner again. */
    ROW_SCOPE_UNDONE_BY_LATER_HOOK = 'ROW_SCOPE_UNDONE_BY_LATER_HOOK',
    ROW_SCOPE_NO_PERSON_TOKEN = 'ROW_SCOPE_NO_PERSON_TOKEN',
    /**
     * Nothing of its own says whose a row is, but each row hangs on a row a person owns (`order_items.order_id` →
     * `orders`, or the virtual field `orders.items`), and no hook keeps a person to those rows. `deep` and the rows of
     * virtual fields go through its APIs too.
     */
    ROW_SCOPE_THROUGH_PARENT = 'ROW_SCOPE_THROUGH_PARENT',
    /** Persons write a column only the system should decide : a balance, a role, the state of a payment. */
    ROW_WRITE_TRUSTED_COLUMN = 'ROW_WRITE_TRUSTED_COLUMN',
    /** A table everybody may read (rowAccess: 'shared') which persons may change too. */
    SHARED_TABLE_WRITABLE = 'SHARED_TABLE_WRITABLE',
    /** The settings which say whose the rows are name a column or an identity which is not there : the table answers nobody. */
    ROW_OWNER_NOT_READY = 'ROW_OWNER_NOT_READY',
    /** Persons can write the column which lets some of them see every row. */
    ROW_SCOPE_EXCEPTION_WRITABLE = 'ROW_SCOPE_EXCEPTION_WRITABLE',
    USERS_TABLE_EXPOSED = 'USERS_TABLE_EXPOSED',
    /** The users table is scoped to the row of each person, but the groups may write it : a person changes their own groups or password. */
    USERS_TABLE_WRITABLE = 'USERS_TABLE_WRITABLE',
    NO_PERSON_TOKEN_ANYWHERE = 'NO_PERSON_TOKEN_ANYWHERE',

    // Auth providers
    /** No longer found : a token holds a fingerprint of the password, never the password. Kept for the reports made before. */
    PROVIDER_PASSWORD_IN_TOKEN = 'PROVIDER_PASSWORD_IN_TOKEN',
    /** No longer found : the password column is never put into a token, whatever "select" says. Kept for the reports made before. */
    PROVIDER_PASSWORD_SELECTED = 'PROVIDER_PASSWORD_SELECTED',
    PROVIDER_PASSWORD_NOT_HASHED = 'PROVIDER_PASSWORD_NOT_HASHED',
    PROVIDER_NO_GROUPS_COLUMN = 'PROVIDER_NO_GROUPS_COLUMN',
    PROVIDER_LONG_EXPIRY = 'PROVIDER_LONG_EXPIRY',
    PROVIDER_NO_CONDITION = 'PROVIDER_NO_CONDITION',
    PROVIDER_UNUSED = 'PROVIDER_UNUSED',
    SSO_NO_GROUPS_SOURCE = 'SSO_NO_GROUPS_SOURCE',
    /** A provider of Google (no clientId) or Azure (no audience) takes the tokens made for any application. */
    SSO_AUDIENCE_NOT_CHECKED = 'SSO_AUDIENCE_NOT_CHECKED',

    // Public access
    INSTANCE_API_PUBLIC = 'INSTANCE_API_PUBLIC',
    CUSTOM_API_PUBLIC = 'CUSTOM_API_PUBLIC',
    /** The settings of a public custom API say how it knows its callers, and its code does not check it. */
    PUBLIC_CHECK_MISSING = 'PUBLIC_CHECK_MISSING',
    /** The settings of a system API make it public : anyone calls it, without a token. */
    SYSTEM_API_PUBLIC = 'SYSTEM_API_PUBLIC',

    // Code (SECURITY_CODE_RULES)
    CODE_HARDCODED_SECRET = 'CODE_HARDCODED_SECRET',
    CODE_SECRET_RETURNED = 'CODE_SECRET_RETURNED',
    CODE_TOKEN_ECHOED = 'CODE_TOKEN_ECHOED',
    CODE_SENSITIVE_LOGGED = 'CODE_SENSITIVE_LOGGED',
    CODE_USERS_TABLE_UNSELECTED = 'CODE_USERS_TABLE_UNSELECTED',
    CODE_CALLER_CONTROLS_FILTER = 'CODE_CALLER_CONTROLS_FILTER',
    CODE_OWNED_ROWS_UNSCOPED = 'CODE_OWNED_ROWS_UNSCOPED',
    CODE_ID_FROM_REQUEST = 'CODE_ID_FROM_REQUEST',
    CODE_MASS_ASSIGNMENT = 'CODE_MASS_ASSIGNMENT',
    CODE_ERROR_DETAILS_RETURNED = 'CODE_ERROR_DETAILS_RETURNED',
    CODE_SQL_INJECTION = 'CODE_SQL_INJECTION',
    CODE_COMMAND_EXECUTION = 'CODE_COMMAND_EXECUTION',
    CODE_DYNAMIC_EVAL = 'CODE_DYNAMIC_EVAL',
    CODE_SSRF = 'CODE_SSRF',
    CODE_PATH_TRAVERSAL = 'CODE_PATH_TRAVERSAL',
    CODE_TLS_VERIFY_DISABLED = 'CODE_TLS_VERIFY_DISABLED',
    CODE_WEAK_PASSWORD_HASH = 'CODE_WEAK_PASSWORD_HASH',
    CODE_INSECURE_RANDOM = 'CODE_INSECURE_RANDOM',
    CODE_HOOK_FORGES_IDENTITY = 'CODE_HOOK_FORGES_IDENTITY',
    CODE_HOOK_CALLER_BYPASS = 'CODE_HOOK_CALLER_BYPASS',
    /** The caller says whose rows the code reads or writes : the person of the token is not looked at. */
    CODE_OWNER_FROM_REQUEST = 'CODE_OWNER_FROM_REQUEST',
}

/** The rules of the scan of the code, in the order the report runs them. */
export const SECURITY_CODE_RULES: ESecurityFindingType[] = [
    ESecurityFindingType.CODE_HARDCODED_SECRET,
    ESecurityFindingType.CODE_SECRET_RETURNED,
    ESecurityFindingType.CODE_TOKEN_ECHOED,
    ESecurityFindingType.CODE_SENSITIVE_LOGGED,
    ESecurityFindingType.CODE_USERS_TABLE_UNSELECTED,
    ESecurityFindingType.CODE_CALLER_CONTROLS_FILTER,
    ESecurityFindingType.CODE_OWNED_ROWS_UNSCOPED,
    ESecurityFindingType.CODE_ID_FROM_REQUEST,
    ESecurityFindingType.CODE_MASS_ASSIGNMENT,
    ESecurityFindingType.CODE_ERROR_DETAILS_RETURNED,
    ESecurityFindingType.CODE_SQL_INJECTION,
    ESecurityFindingType.CODE_COMMAND_EXECUTION,
    ESecurityFindingType.CODE_DYNAMIC_EVAL,
    ESecurityFindingType.CODE_SSRF,
    ESecurityFindingType.CODE_PATH_TRAVERSAL,
    ESecurityFindingType.CODE_TLS_VERIFY_DISABLED,
    ESecurityFindingType.CODE_WEAK_PASSWORD_HASH,
    ESecurityFindingType.CODE_INSECURE_RANDOM,
    ESecurityFindingType.CODE_HOOK_FORGES_IDENTITY,
    ESecurityFindingType.CODE_HOOK_CALLER_BYPASS,
    ESecurityFindingType.CODE_OWNER_FROM_REQUEST,
];

export enum ESecurityFindingStatus {
    OPEN = 'OPEN',
    /** The last scan no longer found it, or an action of this page removed its cause. */
    FIXED = 'FIXED',
    /** The user decided it is acceptable. Kept across scans and in git, and left out of the score. */
    SKIPPED = 'SKIPPED',
}

export enum ESecurityActionKind {
    /** Add a pre-hook which merges the owner of the rows into every filter and stamps it on every write. */
    ADD_ROW_SCOPE_HOOK = 'ADD_ROW_SCOPE_HOOK',
    /** Switch an inactive row scoping hook back on. */
    ACTIVATE_HOOK = 'ACTIVATE_HOOK',
    /** Add collection settings which name the auth providers, so the person token becomes mandatory. */
    REQUIRE_PERSON_TOKEN = 'REQUIRE_PERSON_TOKEN',
    /** Put a column of the users table into the "select" of a DB token provider, so the token carries it and a hook can read it. */
    ADD_TOKEN_FIELD = 'ADD_TOKEN_FIELD',
    /** Turn a broad flag of a group off, keeping today's reach (all of it, or without some APIs) as an explicit allow-list when asked to. */
    NARROW_GROUP = 'NARROW_GROUP',
    /** Take one or more explicit grants away from a group. */
    REVOKE_GRANT = 'REVOKE_GRANT',
    /** Rewrite the code of a hook of the collection as the row scoping hook, in the language of the hook. */
    REPLACE_HOOK_CODE = 'REPLACE_HOOK_CODE',
    /** Put the guard of the internal calls (custom APIs, schedulers, events) at the top of main of a hook. */
    ADD_INTERNAL_GUARD = 'ADD_INTERNAL_GUARD',
    /** Set the groups a hook runs for (none : every caller). */
    SET_HOOK_GROUPS = 'SET_HOOK_GROUPS',
    /** Turn apiAccessType IS_PUBLIC into TOKEN_ACCESS in the settings of a collection or the Basic Info of a custom API. */
    REQUIRE_TOKEN_ACCESS = 'REQUIRE_TOKEN_ACCESS',
    /** Make the change of code a rule of the code scan found for an issue, where the code is kept. */
    APPLY_CODE_FIX = 'APPLY_CODE_FIX',
    /** Say in the settings of a table whose its rows are (each person's own, or everybody's) : API Maker keeps to it, no hook is needed. */
    SET_ROW_ACCESS = 'SET_ROW_ACCESS',
    /** Note in the settings of a table which columns persons decide themselves. */
    MARK_WRITABLE_COLUMNS = 'MARK_WRITABLE_COLUMNS',
    /** Say in the settings of a table which columns its server writes, and with which values : what a person sends for them is thrown away. */
    SET_SERVER_WRITES = 'SET_SERVER_WRITES',
    /** Let a group read columns of a table without writing them. */
    SET_COLUMN_RULES = 'SET_COLUMN_RULES',
    /** Say in the settings of a database what it is for : production, test, unused. */
    SET_DATABASE_PURPOSE = 'SET_DATABASE_PURPOSE',
    /** Say in the Basic Info of a public custom API how it knows its callers, and why they send no token. */
    SET_PUBLIC_ACCESS = 'SET_PUBLIC_ACCESS',
    /** Delete a group nobody has. */
    DELETE_GROUP = 'DELETE_GROUP',
    /** Keep a secret of the code once in the default secret, and read it from there in every place. */
    MOVE_SECRET = 'MOVE_SECRET',
    /** Nothing to automate : the page opens the place where the change is made and explains it. */
    OPEN_PAGE = 'OPEN_PAGE',
    /** Record that the finding is acceptable, with a reason. */
    SKIP = 'SKIP',
    /** Take a skip back. */
    UNSKIP = 'UNSKIP',
}

/** The actions which change code : the page shows the change (before and after) before it is made. */
export const SECURITY_CODE_ACTIONS: ESecurityActionKind[] = [
    ESecurityActionKind.ADD_ROW_SCOPE_HOOK,
    ESecurityActionKind.REPLACE_HOOK_CODE,
    ESecurityActionKind.ADD_INTERNAL_GUARD,
    ESecurityActionKind.REQUIRE_TOKEN_ACCESS,
    ESecurityActionKind.APPLY_CODE_FIX,
    ESecurityActionKind.ADD_TOKEN_FIELD,
    ESecurityActionKind.SET_ROW_ACCESS,
    ESecurityActionKind.MARK_WRITABLE_COLUMNS,
    ESecurityActionKind.SET_SERVER_WRITES,
    ESecurityActionKind.SET_DATABASE_PURPOSE,
    ESecurityActionKind.SET_PUBLIC_ACCESS,
];

/** What a database is for (databasePurpose of its settings), with what the report makes of it. */
export const SECURITY_DATABASE_PURPOSES: { value: string; label: string; hint: string; }[] = [
    {
        value: 'production',
        label: 'Production',
        hint: 'The real data : its findings count in full.',
    },
    {
        value: 'test',
        label: 'Test',
        hint: 'No real data : its findings weigh one step less.',
    },
    {
        value: 'unused',
        label: 'Unused',
        hint: 'Nobody needs it : one finding, as long as a group still opens its tables.',
    },
];

/** How a public custom API knows its callers (publicAccess.check of its Basic Info). */
export const SECURITY_PUBLIC_CHECKS: { value: string; label: string; hint: string; }[] = [
    {
        value: 'SIGNATURE',
        label: 'A signature',
        hint: 'The caller signs the body (Stripe, GitHub) : the code checks it with g.sys.system.verifySignature.',
    },
    {
        value: 'SHARED_KEY',
        label: 'A shared key',
        hint: 'The caller sends a key only both know : the code compares it with a secret of the account.',
    },
    {
        value: 'STORED_KEY',
        label: 'A key of their own',
        hint: 'Each caller has a key, which stands in a table (hashed) : the code finds the row by it, and refuses everybody without one.',
    },
    {
        value: 'NONE',
        label: 'Nobody has to be known',
        hint: 'A health check, a price list : anybody may call it. With a rate limit and nothing of a person in it, the report only tells it.',
    },
];

/** The languages code is written in, as it is saved (codeLanguage), with their names and the language of the editor. */
export const SECURITY_CODE_LANGUAGES: { value: string; label: string; editor: string; }[] = [
    {
        value: 'typescript',
        label: 'JavaScript / TypeScript',
        editor: 'typescript',
    },
];

/** The language of code as saved (codeLanguage, any of its names), TypeScript when none is named. */
export function getSecurityCodeLanguage(codeLanguage?: string): { value: string; label: string; editor: string; } {
    const named = (codeLanguage || 'typescript').trim().toLowerCase();
    const aliases: { [name: string]: string } = {
        ts: 'typescript',
        javascript: 'typescript',
        js: 'typescript',
    };
    const value = aliases[named] || named;
    return SECURITY_CODE_LANGUAGES.find(language => language.value === value) || {
        value: named,
        label: codeLanguage || named,
        editor: 'plaintext',
    };
}

/** Where a row scoping hook is attached. */
export enum ESecurityHookLevel {
    INSTANCE = 'INSTANCE',
    DATABASE = 'DATABASE',
    COLLECTION = 'COLLECTION',
    API = 'API',
}

/** The identity a hook scopes rows by, as the property of "g.req.auth" it reads. */
export enum ESecurityIdentity {
    AM_DB = 'authAMDB',
    CUSTOM = 'authCustom',
    AWS = 'authAWS',
    GOOGLE = 'authGoogle',
    AZURE = 'authAzure',
}

/** Families of instance APIs by where the filter of the request lives, see the row scoping hook template. */
export enum ESecurityApiFamily {
    /** get-all, get-all-stream, get-by-id, update-by-id, replace-by-id, remove-by-id : the filter is g.req.query.find. */
    QUERY_FIND = 'QUERY_FIND',
    /** query, query-stream, remove-by-query, update-many, distinct-query, array-operations, count : the filter is g.req.body.find. */
    BODY_FIND = 'BODY_FIND',
    /** save and master-save : nothing to filter, the owner has to be stamped on the rows. */
    STAMP_OWNER = 'STAMP_OWNER',
    /** aggregate and distinct : no generic place to put a filter, the hook has to refuse them. */
    UNSCOPABLE = 'UNSCOPABLE',
}

/** The instance API ids of every family, schema and gen alike. An SQL database has all but aggregate, replace by id and array operations. */
export const SECURITY_API_FAMILIES: { [family: string]: string[] } = {
    [ESecurityApiFamily.QUERY_FIND]: [
        'SCHEMA_GET_ALL', 'SCHEMA_GET_ALL_STREAM', 'SCHEMA_GET_BY_ID', 'SCHEMA_PUT_UPDATE_BY_ID', 'SCHEMA_PUT_REPLACE_BY_ID', 'SCHEMA_DEL_DELETE_BY_ID',
        'GEN_GET_ALL', 'GEN_GET_ALL_STREAM', 'GEN_GET_BY_ID', 'GEN_PUT_UPDATE_BY_ID', 'GEN_PUT_REPLACE_BY_ID', 'GEN_DEL_DELETE_BY_ID',
    ],
    [ESecurityApiFamily.BODY_FIND]: [
        'SCHEMA_POST_QUERY', 'SCHEMA_POST_QUERY_STREAM', 'SCHEMA_POST_QUERY_DELETE', 'SCHEMA_UPDATE_MANY', 'SCHEMA_POST_DISTINCT_QUERY', 'SCHEMA_ARRAY_OPERATIONS', 'SCHEMA_POST_COUNT',
        'GEN_POST_QUERY', 'GEN_POST_QUERY_STREAM', 'GEN_POST_QUERY_DELETE', 'GEN_UPDATE_MANY', 'GEN_POST_DISTINCT_QUERY', 'GEN_ARRAY_OPERATIONS', 'GEN_POST_COUNT',
    ],
    [ESecurityApiFamily.STAMP_OWNER]: [
        'SCHEMA_POST_BULK_INSERT', 'SCHEMA_MASTER_SAVE',
        'GEN_POST_BULK_INSERT', 'GEN_MASTER_SAVE',
    ],
    [ESecurityApiFamily.UNSCOPABLE]: [
        'SCHEMA_POST_AGGREGATE', 'SCHEMA_GET_DISTINCT',
        'GEN_POST_AGGREGATE', 'GEN_GET_DISTINCT',
    ],
};

/** The family of one instance API id, or undefined for an id which is not an instance API. */
export function getSecurityApiFamily(apiId: string): ESecurityApiFamily | undefined {
    for (const family of Object.keys(SECURITY_API_FAMILIES)) {
        if (SECURITY_API_FAMILIES[family].indexOf(apiId) >= 0) return <ESecurityApiFamily>family;
    }
    return undefined;
}

/** Every instance API id the report reasons about. */
export function getAllSecurityInstanceApiIds(): string[] {
    const ids: string[] = [];
    for (const family of Object.keys(SECURITY_API_FAMILIES)) ids.push(...SECURITY_API_FAMILIES[family]);
    return ids;
}

/** Instance APIs which write or delete many rows in one call. Worth a look when granted to an application group. */
export const SECURITY_BULK_WRITE_API_IDS: string[] = [
    'SCHEMA_POST_QUERY_DELETE', 'SCHEMA_UPDATE_MANY', 'GEN_POST_QUERY_DELETE', 'GEN_UPDATE_MANY',
];

/**
 * System APIs which hand out secrets, run raw SQL, read or touch the cache of the whole account, change the tables, or
 * make the server itself call an address the caller chooses (another service of its network, the metadata of the cloud).
 */
export const SECURITY_DANGEROUS_SYSTEM_API_IDS: string[] = [
    'EXECUTE_PLAIN_QUERY', 'GET_SECRET', 'GET_REDIS_KEY', 'SET_REDIS_KEY', 'REMOVE_REDIS_KEY', 'CUSTOM_USER_CACHING',
    'RESET_REDIS_CACHE_DB', 'RESET_REDIS_CACHE_CUSTOM_APIS', 'RESET_REDIS_CACHE_SYSTEM_APIS',
    'CREATE_INDEXES', 'DROP_INDEXES', // DDL on the tables of the account
    'CALL_EXTERNAL_API', 'IS_VALID_CONNECTION_STRING', // the server reaches an address the caller names
];

/** A person token which lives longer than this is worth a warning. */
export const SECURITY_MAX_TOKEN_EXPIRY_SECONDS = 30 * 24 * 3600;

/** What each open finding takes away from the score. Skipped and fixed findings take nothing. */
export const SECURITY_SEVERITY_WEIGHT: { [severity: string]: number } = {
    [ESecuritySeverity.CRITICAL]: 20,
    [ESecuritySeverity.HIGH]: 10,
    [ESecuritySeverity.MEDIUM]: 4,
    [ESecuritySeverity.LOW]: 1,
    [ESecuritySeverity.INFO]: 0,
};

export interface ISecuritySeverityCounts {
    CRITICAL: number;
    HIGH: number;
    MEDIUM: number;
    LOW: number;
    INFO: number;
}

export function getEmptySecurityCounts(): ISecuritySeverityCounts {
    return {
        CRITICAL: 0,
        HIGH: 0,
        MEDIUM: 0,
        LOW: 0,
        INFO: 0,
    };
}

/** 100 minus the weight of every open finding, never below 0. */
export function computeSecurityScore(openCounts: ISecuritySeverityCounts): number {
    let penalty = 0;
    for (const severity of SECURITY_SEVERITY_ORDER) penalty += (openCounts[severity] || 0) * SECURITY_SEVERITY_WEIGHT[severity];
    return Math.max(0, 100 - penalty);
}

export type TSecurityGrade = 'A' | 'B' | 'C' | 'D' | 'F';

export function getSecurityGrade(score: number): TSecurityGrade {
    if (score >= 90) return 'A';
    if (score >= 75) return 'B';
    if (score >= 60) return 'C';
    if (score >= 40) return 'D';
    return 'F';
}

/** A short line the page and the printed report put under the score. */
export function getSecurityGradeLabel(grade: TSecurityGrade): string {
    switch (grade) {
    case 'A': return 'Well protected';
    case 'B': return 'Good, a few gaps';
    case 'C': return 'Needs attention';
    case 'D': return 'Data at risk';
    default: return 'Unprotected';
    }
}

/** Column names which usually say who owns a row, best first. Matched case-insensitively, also as camelCase. */
export const SECURITY_OWNER_COLUMN_HINTS: string[] = [
    'user_id', 'userid', 'owner_id', 'ownerid', 'owner', 'created_by', 'createdby', 'customer_id', 'customerid',
    'account_id', 'accountid', 'member_id', 'memberid', 'client_id', 'clientid', 'author_id', 'authorid', 'author',
    'employee_id', 'employeeid', 'seller_id', 'sellerid', 'buyer_id', 'buyerid', 'assigned_to', 'assignedto',
    'tenant_id', 'tenantid', 'uid', 'user', 'customer', 'created_by_id', 'createdbyid', 'submitted_by', 'submittedby',
];

// ---------------------------------------------------------------------------------------------------- automatic scans

/**
 * While a local client is connected to the account, the backend scans it on its own (see SecurityAutoScanUtils) :
 * the developer is working on the project, so the report on their disk follows what they change, and an AI
 * assistant working in the same folder reads a fresh one. The pace comes from the account itself : the next scan is
 * scheduled SECURITY_AUTO_SCAN_DURATION_FACTOR times the duration of the last one after it, within the two bounds,
 * so a scan which takes 300 ms runs every minute and one which takes 20 s runs every 30 minutes. Between two scans
 * only a fingerprint of the inputs is read ; when nothing changed, nothing is scanned or saved. The backend never
 * commits the report : the person does, from the Git page or with their own tools.
 */

/** How often the loop looks at the connected local clients, the cost of a tick is a look at a map in memory. */
export const SECURITY_AUTO_SCAN_TICK_MS = 20_000;
/** The next automatic scan is this many times the duration of the last one after it ... */
export const SECURITY_AUTO_SCAN_DURATION_FACTOR = 100;
/** ... never closer than this ... */
export const SECURITY_AUTO_SCAN_MIN_INTERVAL_MS = 60_000;
/** ... never further than this. */
export const SECURITY_AUTO_SCAN_MAX_INTERVAL_MS = 30 * 60_000;
/** A scan whose inputs look unchanged still runs after this long, so a table added to a live database is seen. */
export const SECURITY_AUTO_SCAN_FORCE_AFTER_MS = 30 * 60_000;
/** After a failed automatic scan the next try waits this long. */
export const SECURITY_AUTO_SCAN_RETRY_AFTER_MS = 5 * 60_000;
/** Event loop utilization above which the process is left alone and the scan waits for the next tick. */
export const SECURITY_AUTO_SCAN_BUSY_THRESHOLD = 0.5;

/** The delay before the next automatic scan, from the duration of the last one. */
export function computeSecurityAutoScanDelay(lastDurationMs: number): number {
    const wanted = Math.max(0, lastDurationMs || 0) * SECURITY_AUTO_SCAN_DURATION_FACTOR;
    return Math.min(SECURITY_AUTO_SCAN_MAX_INTERVAL_MS, Math.max(SECURITY_AUTO_SCAN_MIN_INTERVAL_MS, wanted));
}

/** What one cycle of the automatic scan did. */
export enum ESecurityAutoScanOutcome {
    /** The scan ran and the findings differ from the stored report : it was saved and sent to the local client. */
    CHANGED = 'CHANGED',
    /** The scan ran and found the same report : nothing was saved. */
    UNCHANGED = 'UNCHANGED',
    /** The fingerprint of the inputs (groups, hooks, settings ...) is the one of the last scan : nothing was scanned. */
    NO_INPUT_CHANGE = 'NO_INPUT_CHANGE',
    /** The process was busy or a scan of the account was already running : tried again at the next tick. */
    BUSY = 'BUSY',
    /** The scan threw : the error is kept in the state and the next try waits SECURITY_AUTO_SCAN_RETRY_AFTER_MS. */
    FAILED = 'FAILED',
    /** Automatic scans are off in the settings of the report. */
    DISABLED = 'DISABLED',
}
