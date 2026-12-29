import {
    ESecurityActionKind,
    ESecurityApiFamily,
    ESecurityAutoScanOutcome,
    ESecurityCategory,
    ESecurityFindingStatus,
    ESecurityFindingType,
    ESecurityHookLevel,
    ESecurityIdentity,
    ESecuritySeverity,
    ISecuritySeverityCounts,
    TSecurityGrade,
} from '../../../enums/shared/security/ESecurityReport';
import { IModelBase } from './IModelBase';

/**
 * The one "API Security Report" document of an admin account.
 *
 * It is rebuilt by every scan. What survives a scan is what the user decided : the skipped findings (also the only
 * part read back from git), the log of the actions taken from the page and the history of the score.
 */
export interface ISecurityReport extends IModelBase {
    name: string; // SECURITY_REPORT_NAME
    formatVersion: number;

    generatedAt?: Date;
    /** "name (email)" of the admin or developer who ran the scan. */
    generatedBy?: string;
    durationMs?: number;

    scope?: ISecurityReportScope;
    summary?: ISecurityReportSummary;
    findings: ISecurityFinding[];

    /** Findings the user marked as acceptable, by finding key. Kept across scans, committed to git and read back on a pull. */
    skipped: { [findingKey: string]: ISecuritySkipRecord };
    /** Newest first. */
    actionLog: ISecurityActionRecord[];
    /** One point per scan, oldest first. */
    history: ISecurityHistoryPoint[];
    settings?: ISecurityScanSettings;
    /** Hash of the findings and the scope of the last scan, so an automatic scan can tell it found the same report. */
    digest?: string;
    /** What the automatic scans did lately. Local to the server : never written to git. */
    autoScan?: ISecurityAutoScanState;

    user: string; // _id of IUser
}

export type ISecurityReport_P = Partial<ISecurityReport>;
export type ISecurityReport_S = { [Property in keyof ISecurityReport_P]: 1 | -1 };

export interface ISecurityScanSettings {
    /** Also list the collections of the live databases, not only the ones API Maker already knows (schemas, hooks, settings, grants). */
    includeLiveCatalog?: boolean;
    /** Scan the account on its own while a local client is connected. Default true. */
    autoScan?: boolean;
}

/** What the automatic scans did lately, written by SecurityAutoScanUtils straight to the document (no hooks, no git). */
export interface ISecurityAutoScanState {
    /** When the loop last looked at the account, scan or not. */
    lastCheckedAt?: Date;
    /** When a scan last ran for the loop. */
    lastRunAt?: Date;
    lastDurationMs?: number;
    /** When the next scan is due at the earliest. */
    nextRunAt?: Date;
    lastOutcome?: ESecurityAutoScanOutcome;
    lastMessage?: string;
    /** How many automatic scans ran, and how many of them changed the report. */
    runs: number;
    changedRuns: number;
    lastChangeAt?: Date;
}

export interface ISecurityReportScope {
    instances: ISecurityScopeInstance[];
    databases: number;
    collections: number;
    /** How many of the collections were only found by asking the databases. */
    collectionsFromLiveCatalog: number;
    groups: number;
    apiUsers: number;
    authProviders: number;
    customApis: number;
    hooksAnalyzed: number;
    /** The pieces of code the scan of the code read (custom APIs, hooks, schedulers ...), when the account has code. */
    codeUnits?: number;
    /** The languages they are written in, by their names. */
    codeLanguages?: string[];
    liveCatalog: boolean;
    /** Things the scan could not look at (an instance which did not answer, a hook which did not parse ...). */
    warnings: string[];
    /** The databases of the tables, each with how many of them the groups open, and what its settings say it is for. */
    databaseList?: ISecurityScopeDatabase[];
    /** Who reads every row of a table which is limited to the rows of each person : an administrator by a role of the token, a group a hook leaves out. */
    seesAllRows?: ISecuritySeesAllRows[];
    /** Methods of utility classes the scan could not follow a call into. */
    codeNotFollowed?: string[];
}

export interface ISecurityScopeDatabase {
    instanceName: string;
    databaseName: string;
    tables: number;
    reached: number;
    purpose?: string;
}

export interface ISecuritySeesAllRows {
    /** "shop.orders" */
    table: string;
    /** "persons whose userType is ROOT" */
    who: string;
    /** What says so : a hook, the settings of the table. */
    by: string;
}

export interface ISecurityScopeInstance {
    name: string;
    type: string; // EInstanceType
    databases: string[];
    reachable: boolean;
}

export interface ISecurityReportSummary {
    score: number;
    grade: TSecurityGrade;
    gradeLabel: string;
    /** Open findings by severity. */
    counts: ISecuritySeverityCounts;
    /** Every finding, whatever its status. */
    total: number;
    open: number;
    fixed: number;
    skipped: number;
    byCategory: { [category: string]: number };
    /** The open findings which go with no other one : fixing them closes them all. */
    causes?: number;
    /** The fewest fixes which bring a better grade, the ones to begin with. */
    nextGrade?: { grade: TSecurityGrade; fixes: number; first: { key: string; title: string }[] };
    /** What was fixed since the scan which had the most open findings : when it ran (from), and what was open then. */
    progress?: { from: Date; open: number; fixed: number; counts?: ISecuritySeverityCounts };
}

export interface ISecurityHistoryPoint {
    at: Date;
    score: number;
    grade: TSecurityGrade;
    counts: ISecuritySeverityCounts;
    open: number;
}

export interface ISecurityFinding {
    /** Stable across scans : the type plus what it is about, so a skip and the history of a finding survive a rescan. */
    key: string;
    type: ESecurityFindingType;
    category: ESecurityCategory;
    severity: ESecuritySeverity;
    title: string;
    /** Why it matters, in plain words. */
    description: string;
    target: ISecurityFindingTarget;
    evidence: ISecurityEvidenceItem[];
    /** A request which shows the problem, for the reader to try. */
    attackExample?: string;
    /** What to do about it. */
    remediation: string;
    /** Code the page offers to apply (a hook, a settings file ...), also printed for a human or an LLM to use. */
    suggestedCode?: string;
    /** The language of the editor for it : 'typescript', 'javascript', 'json', 'yaml' or 'text'. */
    suggestedCodeLanguage?: string;
    /** The hooks which were read for a row gate finding, with what each one does. */
    hooksReviewed?: ISecurityHookReview[];
    actions: ISecurityActionOption[];
    docsUrl?: string;
    /** The finding it goes with : fixing that one closes this one too. */
    cause?: { key: string; title: string };
    /** How many findings go with it. */
    closes?: number;
    /** The same finding of other databases with the same tables : one fix is made in all of them. */
    alsoKeys?: string[];

    status: ESecurityFindingStatus;
    statusAt?: Date;
    statusBy?: string;
    statusNote?: string;
    firstSeenAt?: Date;
    lastSeenAt?: Date;
}

export interface ISecurityEvidenceItem {
    label: string;
    value: string;
}

export interface ISecurityFindingTarget {
    instanceName?: string;
    instanceType?: string;
    databaseName?: string;
    collectionName?: string;
    /** The databases which have the same table and the same finding. */
    alsoIn?: string[];
    /** The columns the finding is about. */
    columns?: string[];

    groupName?: string;
    groupId?: string;
    apiUserName?: string;
    apiUserId?: string;
    providerName?: string;
    providerId?: string;
    customApiName?: string;
    customApiId?: string;
    /** A system API whose settings make it public : its id (EXECUTE_PLAIN_QUERY) and its name (Execute plain query). */
    systemApiId?: string;
    systemApiName?: string;

    /** The instance API ids the finding is about (ex : the ones a hook leaves unscoped). */
    apiIds?: string[];
    apiFamilies?: ESecurityApiFamily[];

    hookLevel?: ESecurityHookLevel;
    hookDocId?: string;
    hookId?: string;
    hookName?: string;

    // A finding of the scan of the code (category CODE) : the piece of code, where it is kept, the place of the issue.
    /** CUSTOM_API, CUSTOM_API_HOOK, INSTANCE_HOOK, DATABASE_HOOK, COLLECTION_HOOK, API_HOOK, SYSTEM_API_HOOK, SCHEDULER, EVENT_LISTENER, WEB_SOCKET_EVENT, UTILITY_CLASS, PROCESS_INITIALIZER, DATABASE_MIGRATION, AUTH_PROVIDER */
    codeKind?: string;
    codeName?: string;
    /** As the code is saved (codeLanguage), see getSecurityCodeLanguage. */
    codeLanguage?: string;
    /** From 1. */
    line?: number;
    column?: number;
    endLine?: number;
    /** The lines of the issue, as they are written. */
    snippet?: string;
    /** The collection of API Maker which keeps the code, and the document. */
    codeCollection?: string;
    codeDocId?: string;
    codePlace?: ISecurityCodePlace;

    /** Route of the admin panel page where the target lives, with the query params which select it. */
    pageRoute?: string;
    pageQuery?: { [param: string]: string };
    /** Path of the item in the repository, when it has one. */
    gitPath?: string;
}

/** Where a piece of code is kept in its document. */
export interface ISecurityCodePlace {
    /** The field of the code : functionCode, hookCode, apiCodeStr, schedulerCode ... */
    field: string;
    /** The list of the document the item holding the code is in : preHooks, postHooks, eventListeners. */
    list?: string;
    itemId?: string;
    /** The version of a custom API the hook is of. */
    versionName?: string;
    /** The holder has versions : the version in use is changed too. */
    versioned?: boolean;
}

/** What one pre-hook does, as read from its code. Shown on the row gate findings so the verdict can be checked. */
export interface ISecurityHookReview {
    level: ESecurityHookLevel;
    docId?: string;
    hookId?: string;
    name: string;
    isActive: boolean;
    groupNames?: string[];
    identities: ESecurityIdentity[];
    scopesQueryFind: boolean;
    scopesBodyFind: boolean;
    scopesCountBody: boolean;
    stampsBody: boolean;
    deniesUnscopable: boolean;
    guardsInternalCalls: boolean;
    mergeStyle: TSecurityMergeStyle;
    /** Collections the code names, for a hook above collection level. Empty means it does not pick collections. */
    collectionsMentioned: string[];
    apiIdsMentioned: string[];
    /**
     * The APIs the person reaches the filter or the rows of, when the hook picks its APIs by their id
     * (`if (apiId === 'SCHEMA_GET_ALL')`) and leaves out some of a family : the others get nothing from it.
     * Absent when every API of the families it scopes gets it.
     */
    pickedApis?: string[];
    verdict: TSecurityHookVerdict;
    parseError?: string;
    /** The language of the hook when it is not TypeScript. */
    codeLanguage?: string;
}

/** OR and NOT let the rows of others through : the hook which writes so scopes nothing (`NOT_A_ROW_SCOPE`). */
export type TSecurityMergeStyle = 'AND' | 'SPREAD' | 'REPLACE' | 'OR' | 'NOT' | 'NONE';
/**
 * SCOPES : reads a person identity and filters or stamps rows with it.
 * PARTIAL : reads a person identity but only touches part of the request.
 * NOT_A_ROW_SCOPE : does something else (validation, logging, defaults ...).
 */
export type TSecurityHookVerdict = 'SCOPES' | 'PARTIAL' | 'NOT_A_ROW_SCOPE';

export interface ISecurityActionOption {
    kind: ESecurityActionKind;
    label: string;
    description?: string;
    isRecommended?: boolean;
    /** Defaults for the parameters of the action. The page lets the user change them before applying. */
    params?: ISecurityActionParams;
    /** What the page can offer for some of the parameters. */
    choices?: ISecurityActionChoices;
    /** The same fix as a change of the git repository of the account, with the parameters above (`report.md` writes it under "How to fix it"). */
    repository?: ISecurityRepositoryChange;
}

/** A fix as the change of the git repository of the account it makes : the files a person or an AI agent changes to make the fix the action makes. */
export interface ISecurityRepositoryChange {
    changes: ISecurityFileChange[];
    /** What else to know : what the dialog of the fix asks first, or why the change is not in the repository (the secrets). */
    note?: string;
}

/**
 * One change of a file of the repository : `CREATE` or `REPLACE` it with `content`, `EDIT` its lines (from `line`, the
 * `lines` lines `before` become the `newLines` lines `after`), `DELETE` it, `SET` a `key` of a YAML file to `value`,
 * `ADD` or `REMOVE` `values` of a list of a YAML file (`omitted` : how many more values only the button writes).
 */
export interface ISecurityFileChange {
    change: 'CREATE' | 'REPLACE' | 'EDIT' | 'DELETE' | 'SET' | 'ADD' | 'REMOVE';
    /** From the root of the repository : `src/groups/app/app.yaml`. */
    file?: string;
    /** What the code is, for code whose file the scan could not name. */
    what?: string;
    /** The language of the code, as the editor names it. */
    language?: string;
    content?: string;
    line?: number;
    lines?: number;
    newLines?: number;
    before?: string;
    after?: string;
    /** A key of a YAML file, dotted : `apisRegex.allInstances`. */
    key?: string;
    value?: unknown;
    values?: string[];
    omitted?: number;
}

/** A table on the way from a collection to the rows persons own : the row scoping hook reads the keys of the rows of the
 * person table after table. */
export interface ISecurityThroughStep {
    instance: string;
    database: string;
    collection: string;
    /** The column a row is found by : the id of the person on the first table, the key of a row of the table before on
     * the others. */
    by: string;
    /** The column whose values the next table holds. */
    key: string;
}

export interface ISecurityActionParams {
    /** OPEN_PAGE : what the page opens on, for a page which is not the one of the finding. */
    pageQuery?: { [name: string]: string };
    // ADD_ROW_SCOPE_HOOK
    level?: ESecurityHookLevel;
    ownerColumn?: string;
    identity?: ESecurityIdentity;
    /** Property of the identity object which holds the id of the person (ex : "_id", "customer_id", "sub"). */
    identityField?: string;
    hookName?: string;
    groupNames?: string[];
    denyUnscopableApis?: boolean;
    stampOwnerOnWrites?: boolean;
    guardInternalCalls?: boolean;
    /** The code to install instead of the generated one, when the user edited it on the page. */
    hookCode?: string;
    /** The language the hook is written in (codeLanguage) : the one of the hooks which run for the collection. */
    codeLanguage?: string;
    /** The runtime of those hooks, when they name one. */
    codeRuntime?: string;
    /** Hooks already run for the collection : no other language can be chosen. */
    languageLocked?: boolean;
    /**
     * A collection whose rows hang on rows persons own (ROW_SCOPE_THROUGH_PARENT) : the tables on the way, the one
     * persons own first. ownerColumn is then the column of the collection which holds the key of a row of the last one.
     */
    through?: ISecurityThroughStep[];

    // ACTIVATE_HOOK, REPLACE_HOOK_CODE, ADD_INTERNAL_GUARD, SET_HOOK_GROUPS (with groupNames)
    hookLevel?: ESecurityHookLevel;
    hookDocId?: string;
    hookId?: string;

    // REQUIRE_TOKEN_ACCESS : the settings of a collection, a custom API, or the settings of a system API
    settingsId?: string;
    settingsName?: string;
    customApiId?: string;
    customApiName?: string;
    systemApiSettingsId?: string;
    systemApiId?: string;

    // APPLY_CODE_FIX : the change, where the code is kept, and the code the scan read (it is refused once that changed)
    codeCollection?: string;
    codeDocId?: string;
    codePlace?: ISecurityCodePlace;
    /** Places in the code, in bytes of UTF-8. */
    start?: number;
    end?: number;
    replacement?: string;
    /** The text the change replaces. */
    original?: string;
    /** sha1 of the code the scan read. */
    codeHash?: string;

    // REQUIRE_PERSON_TOKEN
    providerNames?: string[];

    // ADD_TOKEN_FIELD
    providerId?: string;
    providerName?: string;
    /** The column of the users table to carry in the token. */
    tokenField?: string;

    // NARROW_GROUP
    groupId?: string;
    flag?: string; // key of IGroupModelApisRegex
    /** "freeze" keeps today's reach as an explicit allow-list before turning the flag off, "off" only turns it off. */
    mode?: 'freeze' | 'off';
    /** The APIs the group does not keep, whatever granted them (ids : "GEN_POST_AGGREGATE"). */
    without?: string[];

    // REVOKE_GRANT
    grantField?: string; // key of IGroupModelQueryParams
    grantValues?: string[];

    // SET_ROW_ACCESS (with ownerColumn, identity, identityField, through)
    rowAccess?: 'owner' | 'shared';
    /** The column which says who wrote a row, stamped on every save next to the owner. */
    authorColumn?: string;

    // MARK_WRITABLE_COLUMNS, SET_SERVER_WRITES, SET_COLUMN_RULES
    columns?: string[];
    /** SET_SERVER_WRITES : the value of each column in a new row, as it is typed, and the types of the columns. */
    values?: { [column: string]: string };
    types?: { [column: string]: string };
    groupName?: string;
    /** The grants which go with the rules : APIs which follow no schema know no rules of columns. */
    revokes?: string[];

    // SET_DATABASE_PURPOSE
    instanceName?: string;
    databaseName?: string;
    databasePurpose?: string;

    // SET_PUBLIC_ACCESS (with reason) : a custom API (customApiId)
    check?: string;
    /** Where the keys of the callers stand (check : STORED_KEY). */
    table?: string;
    column?: string;

    // MOVE_SECRET
    /** Where the secret is kept : common.stripeKey. */
    secretKey?: string;
    places?: { what: string }[];

    // SKIP, SET_PUBLIC_ACCESS
    reason?: string;
}

export interface ISecurityActionChoices {
    ownerColumns?: ISecurityOwnerColumnChoice[];
    identities?: ISecurityIdentityChoice[];
    providers?: ISecurityProviderChoice[];
    /** The groups of the account with their API users, the ones which reach the collection first, for the groupNames of a hook. */
    groups?: ISecurityGroupChoice[];
    /** Every column of the collection, so the user can pick one the scan did not suggest. */
    columns?: string[];
    /** The languages a new hook can be written in. */
    languages?: ISecurityLanguageChoice[];
    /** How a public custom API can know its callers. */
    checks?: string[];
    /** The value a new row most likely has in a column the server writes. */
    values?: { [column: string]: string };
}

export interface ISecurityLanguageChoice {
    /** As it is saved (codeLanguage). */
    value: string;
    label: string;
    /** The language of the editor. */
    editor: string;
}

export interface ISecurityGroupChoice {
    name: string;
    /** Active API users which belong to the group. */
    apiUserNames: string[];
    /** Whether the group reaches the collection of the finding through its grants. */
    reachesCollection: boolean;
}

export interface ISecurityOwnerColumnChoice {
    name: string;
    /** 0-100, how sure the scan is that the column names the owner of a row. */
    score: number;
    reason: string;
}

export interface ISecurityIdentityChoice {
    identity: ESecurityIdentity;
    providerName: string;
    /** The property of the token which identifies the person. */
    identityField: string;
    label: string;
}

export interface ISecurityProviderChoice {
    name: string;
    generatorType: string;
}

export interface ISecurityActionRecord {
    at: Date;
    by: string;
    findingKey: string;
    findingTitle: string;
    kind: ESecurityActionKind;
    params?: ISecurityActionParams;
    success: boolean;
    message: string;
}

export interface ISecuritySkipRecord {
    key: string;
    type: ESecurityFindingType | string;
    title: string;
    target?: ISecurityFindingTarget;
    reason: string;
    at: Date;
    by: string;
}

// ---- requests of the page ----

export interface ISecurityScanRequest {
    includeLiveCatalog?: boolean;
}

export interface ISecurityActionRequest {
    /** Missing for what is set on the overview : what a database is for. */
    findingKey?: string;
    kind: ESecurityActionKind;
    params?: ISecurityActionParams;
    /** Run a scan after the action so the report shows what it changed. Default true. */
    rescan?: boolean;
}

export interface ISecurityActionResponse {
    report: ISecurityReport;
    record: ISecurityActionRecord;
}

/** What an action which changes code would change (SECURITY_CODE_ACTIONS), nothing saved : the request is ISecurityActionRequest. */
export interface ISecurityPreviewResponse {
    /** What the code is : 'Hook "Row scope - orders"', 'Custom API "report"' ... */
    what?: string;
    codeLanguage?: string;
    /** The language of the editor. */
    editor?: string;
    languageLabel?: string;
    /** Empty for new code (a new hook). */
    before?: string;
    after?: string;
    /** The first line which changes, from 1. */
    line?: number;
    /** What the report reads in a row scoping hook after the change. */
    verdict?: TSecurityHookVerdict;
    covered?: ESecurityApiFamily[];
    guardsInternalCalls?: boolean;
    /** The code after the change does not parse : the action refuses it. */
    parseError?: string;
    /** Nothing to change : message says why. */
    unchanged?: boolean;
    message?: string;
    /** The action would be refused, and why. */
    refused?: string;
}

/** Changes one or more settings of the report without a scan. Absent keys are left as they are. */
export type ISecuritySettingsRequest = ISecurityScanSettings;

export interface ISecurityAutoScanRunRequest {
    /** Scan even when the fingerprint of the inputs did not change and when automatic scans are off. */
    force?: boolean;
}

export interface ISecurityAutoScanRunResponse {
    outcome: ESecurityAutoScanOutcome;
    message?: string;
    state: ISecurityAutoScanState | null;
    /** The report after the cycle, when the account has one. */
    report: ISecurityReport | null;
}

/** What the page shows about the automatic scans of the account. */
export interface ISecurityAutoScanStatus {
    /** A local client is connected to the account (on any server of the cluster). */
    localClientConnected: boolean;
    /** The switch of the report settings, with its default applied. */
    autoScan: boolean;
    state: ISecurityAutoScanState | null;
    /** The pace, for the page to explain it. */
    pace: {
        tickMs: number;
        factor: number;
        minIntervalMs: number;
        maxIntervalMs: number;
    };
}

export type TSecurityExportFormat = 'md' | 'yaml' | 'json';

export interface ISecurityExportRequest {
    format: TSecurityExportFormat;
}

export interface ISecurityExportResponse {
    fileName: string;
    content: string;
}
