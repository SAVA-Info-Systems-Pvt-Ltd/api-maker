import { EAPIIdToName } from '../../../enums/shared/EAPIId';
import { ESecurityActionKind, ESecurityApiFamily, ESecurityCategory, ESecurityIdentity, ESecuritySeverity } from '../../../enums/shared/security/ESecurityReport';

/**
 * Words for the codes of the API Security Report : what the page, its dialogs and the printed report show instead of
 * API ids (SCHEMA_GET_ALL), hook verdicts (NOT_A_ROW_SCOPE) or group flags (allCollections). Pure functions only.
 */

// ---------------------------------------------------------------------------------------------------- APIs

/** What an API lets its caller do, the way the report groups APIs. */
export type TSecurityApiKind = 'READ' | 'WRITE' | 'DELETE' | 'SYSTEM';

interface ISecurityApiOp {
    label: string;
    method: string;
    kind: TSecurityApiKind;
    /** Path after the collection, as the API list of a collection shows it. */
    path: string;
}

const op = (label: string, method: string, kind: TSecurityApiKind, path: string): ISecurityApiOp => ({
    label,
    method,
    kind,
    path,
});

/** The generated APIs of a collection by their id without the SCHEMA_ / GEN_ prefix, in the order the report lists them. */
const INSTANCE_API_OPS: { [op: string]: ISecurityApiOp } = {
    GET_ALL: op('Get all', 'GET', 'READ', ''),
    GET_ALL_STREAM: op('Get all by stream', 'GET', 'READ', '/stream'),
    GET_BY_ID: op('Get by id', 'GET', 'READ', '/get-by-id/:id'),
    POST_QUERY: op('Query', 'POST', 'READ', '/query'),
    POST_QUERY_STREAM: op('Query by stream', 'POST', 'READ', '/query-stream'),
    POST_COUNT: op('Count', 'POST', 'READ', '/count'),
    GET_DISTINCT: op('Distinct', 'GET', 'READ', '/distinct/:field/:order'),
    POST_DISTINCT_QUERY: op('Distinct with query', 'POST', 'READ', '/distinct/:field/:order'),
    POST_AGGREGATE: op('Aggregate', 'POST', 'READ', '/aggregate'),
    POST_BULK_INSERT: op('Save one or many', 'POST', 'WRITE', '/save-single-or-multiple'),
    MASTER_SAVE: op('Master save', 'POST', 'WRITE', '/master-save'),
    PUT_UPDATE_BY_ID: op('Update by id', 'PUT', 'WRITE', '/update-by-id/:id'),
    PUT_REPLACE_BY_ID: op('Replace by id', 'PUT', 'WRITE', '/replace-by-id/:id'),
    UPDATE_MANY: op('Update many', 'PUT', 'WRITE', '/update-many'),
    ARRAY_OPERATIONS: op('Array operations', 'PUT', 'WRITE', '/array-operations'),
    DEL_DELETE_BY_ID: op('Remove by id', 'DELETE', 'DELETE', '/:id'),
    POST_QUERY_DELETE: op('Remove by query', 'POST', 'DELETE', '/query/delete'),
};
const INSTANCE_API_ORDER = Object.keys(INSTANCE_API_OPS);

/** System APIs the report names (the sensitive ones), shorter than their names in the API list. */
const SYSTEM_API_LABELS: { [id: string]: string } = {
    EXECUTE_PLAIN_QUERY: 'Execute plain query',
    GET_SECRET: 'Get secret keys',
    GET_REDIS_KEY: 'Get Redis keys',
    SET_REDIS_KEY: 'Set Redis keys',
    REMOVE_REDIS_KEY: 'Remove Redis keys',
    CUSTOM_USER_CACHING: 'Custom user caching',
    RESET_REDIS_CACHE_DB: 'Reset the database cache',
    RESET_REDIS_CACHE_CUSTOM_APIS: 'Reset the custom API cache',
    RESET_REDIS_CACHE_SYSTEM_APIS: 'Reset the system API cache',
};

/** One API as the report wrote it : an API id, or "instance:database:collection:API_ID" for a grant of a group. */
export interface ISecurityApiRef {
    raw: string;
    id: string;
    /** Instance APIs : the id without its SCHEMA_ / GEN_ prefix. */
    op?: string;
    variant: 'schema' | 'gen' | 'system';
    instanceName?: string;
    databaseName?: string;
    collectionName?: string;
}

/** The API behind one entry of an evidence list, or null when the entry is not an API. */
export function parseSecurityApiRef(raw: string): ISecurityApiRef | null {
    const value = String(raw || '').trim();
    const parts = value.split(':');
    const id = parts.pop() || '';
    if (!/^[A-Z][A-Z0-9_]*$/.test(id) || (parts.length && parts.length < 3)) return null;
    const ref: ISecurityApiRef = {
        raw: value,
        id,
        variant: 'system',
    };
    if (parts.length) {
        ref.instanceName = parts[0];
        ref.databaseName = parts[1];
        ref.collectionName = parts.slice(2).join(':');
    }
    const instanceApi = /^(SCHEMA|GEN)_(.+)$/.exec(id);
    if (instanceApi && INSTANCE_API_OPS[instanceApi[2]]) {
        ref.op = instanceApi[2];
        ref.variant = instanceApi[1] === 'GEN' ? 'gen' : 'schema';
        return ref;
    }
    if (!parts.length && (SYSTEM_API_LABELS[id] || (<any>EAPIIdToName)[id])) return ref;
    return null;
}

/** The APIs of an evidence value ("SCHEMA_GET_ALL, GEN_GET_ALL, ..."), or null when any entry is not an API. */
export function parseSecurityApiList(value: string): ISecurityApiRef[] | null {
    const refs = String(value || '').split(',').map(o => o.trim()).filter(o => !!o).map(o => parseSecurityApiRef(o));
    return refs.length && refs.every(o => !!o) ? refs : null;
}

/** The readable name of one API id or grant ("Get all", "Execute plain query"), the id itself when it is unknown. */
export function getSecurityApiLabel(idOrGrant: string): string {
    const ref = parseSecurityApiRef(idOrGrant);
    if (!ref) return idOrGrant;
    const name = ref.op ? INSTANCE_API_OPS[ref.op].label : (SYSTEM_API_LABELS[ref.id] || (<any>EAPIIdToName)[ref.id] || ref.id);
    return ref.collectionName ? `${ref.collectionName} : ${name}` : name;
}

/** One grant of a group ("instance:database:collection:API_ID" or a system API id) in words, for the lists of the dialogs. */
export function describeSecurityGrant(value: string): { label: string; method: string; detail: string } {
    const ref = parseSecurityApiRef(value);
    if (!ref) {
        return {
            label: value,
            method: '',
            detail: '',
        };
    }
    if (!ref.op) {
        return {
            label: SYSTEM_API_LABELS[ref.id] || (<any>EAPIIdToName)[ref.id] || ref.id,
            method: '',
            detail: 'system API',
        };
    }
    const info = INSTANCE_API_OPS[ref.op];
    return {
        label: info.label,
        method: info.method,
        detail: [ref.collectionName, ref.variant === 'gen' ? 'gen API' : 'schema API'].filter(o => !!o).join(' · '),
    };
}

/** One name on the page : the schema API and its gen twin (which follows no schema) share it. */
export interface ISecurityApiChip {
    key: string;
    label: string;
    kind: TSecurityApiKind;
    method: string;
    collectionName?: string;
    ids: string[];
    variants: string[];
    /** The API is what the finding is about (unscoped, bypassing ...), as opposed to merely reachable. */
    flagged: boolean;
    tooltip: string;
}

export interface ISecurityApiKindGroup {
    kind: TSecurityApiKind;
    title: string;
    hint: string;
    icon: string;
    chips: ISecurityApiChip[];
    /** API ids in the group (a chip holds one or two). */
    count: number;
    flaggedCount: number;
}

const KIND_META: { kind: TSecurityApiKind; title: string; hint: string; icon: string }[] = [
    {
        kind: 'READ',
        title: 'Read',
        hint: 'list, search and read rows',
        icon: 'fas fa-eye',
    },
    {
        kind: 'WRITE',
        title: 'Change',
        hint: 'create and edit rows',
        icon: 'fas fa-pen',
    },
    {
        kind: 'DELETE',
        title: 'Delete',
        hint: 'remove rows',
        icon: 'fas fa-trash-alt',
    },
    {
        kind: 'SYSTEM',
        title: 'System',
        hint: 'account wide actions',
        icon: 'fas fa-cogs',
    },
];

const VARIANT_WORDS: { [variant: string]: string } = {
    schema: 'schema API',
    gen: 'gen API (MongoDB without a schema)',
    system: 'system API',
};

/**
 * The APIs grouped by what they let the caller do (read, change, delete), one chip per name. With `flaggedIds`, only
 * those APIs are flagged and the others are shown as reachable ; without it, every API is flagged.
 */
export function groupSecurityApis(refs: ISecurityApiRef[], flaggedIds?: string[] | null, collectionName?: string): ISecurityApiKindGroup[] {
    const flagged = flaggedIds ? new Set(flaggedIds) : null;
    const chips = new Map<string, ISecurityApiChip>();
    for (const ref of refs) {
        const info = ref.op ? INSTANCE_API_OPS[ref.op] : null;
        const key = `${ref.collectionName || ''}|${ref.op || ref.id}`;
        let chip = chips.get(key);
        if (!chip) {
            chip = {
                key,
                label: info ? info.label : (SYSTEM_API_LABELS[ref.id] || (<any>EAPIIdToName)[ref.id] || ref.id),
                kind: info ? info.kind : 'SYSTEM',
                method: info ? info.method : '',
                collectionName: ref.collectionName,
                ids: [],
                variants: [],
                flagged: false,
                tooltip: '',
            };
            chips.set(key, chip);
        }
        if (chip.ids.indexOf(ref.id) < 0) chip.ids.push(ref.id);
        if (chip.variants.indexOf(ref.variant) < 0) chip.variants.push(ref.variant);
        if (!flagged || flagged.has(ref.id) || flagged.has(ref.raw)) chip.flagged = true;
    }

    const rank = (chip: ISecurityApiChip) => {
        const opKey = chip.key.split('|')[1];
        const index = INSTANCE_API_ORDER.indexOf(opKey);
        return index >= 0 ? index : INSTANCE_API_ORDER.length;
    };
    return KIND_META.map(meta => {
        const list = Array.from(chips.values())
            .filter(o => o.kind === meta.kind)
            .sort((a, b) => (a.collectionName || '').localeCompare(b.collectionName || '') || rank(a) - rank(b) || a.label.localeCompare(b.label));
        for (const chip of list) chip.tooltip = chipTooltip(chip, collectionName);
        return {
            kind: meta.kind,
            title: meta.title,
            hint: meta.hint,
            icon: meta.icon,
            chips: list,
            count: list.reduce((n, o) => n + o.ids.length, 0),
            flaggedCount: list.filter(o => o.flagged).reduce((n, o) => n + o.ids.length, 0),
        };
    }).filter(g => g.chips.length);
}

function chipTooltip(chip: ISecurityApiChip, collectionName?: string): string {
    const opKey = chip.key.split('|')[1];
    const info = INSTANCE_API_OPS[opKey];
    const variants = chip.variants.map(v => VARIANT_WORDS[v] || v).join(' + ');
    if (!info) return `${chip.ids.join(', ')} : ${variants}`;
    const collection = chip.collectionName || collectionName;
    return `${info.method} …${collection ? `/${collection}` : ''}${info.path} : ${variants}`;
}

/** A line for text and print : "Read : Get all, Get by id · Change : Update by id". */
export function summarizeSecurityApis(idsOrGrants: string[]): string {
    const refs = idsOrGrants.map(o => parseSecurityApiRef(o));
    if (!refs.length || refs.some(o => !o)) return idsOrGrants.join(', ');
    return groupSecurityApis(refs).map(g => `${g.title} : ${g.chips.map(c => (c.collectionName ? `${c.label} (${c.collectionName})` : c.label)).join(', ')}`).join(' · ');
}

// ---------------------------------------------------------------------------------------------------- hooks

export interface ISecurityVerdictMeta {
    label: string;
    tone: 'good' | 'warn' | 'none';
    icon: string;
    hint: string;
}

export const SECURITY_HOOK_VERDICTS: { [verdict: string]: ISecurityVerdictMeta } = {
    SCOPES: {
        label: 'Scopes rows',
        tone: 'good',
        icon: 'fas fa-check-circle',
        hint: 'Reads the person behind the request and filters or stamps the rows with it.',
    },
    PARTIAL: {
        label: 'Scopes some APIs',
        tone: 'warn',
        icon: 'fas fa-adjust',
        hint: 'Reads the person behind the request but only touches part of it.',
    },
    NOT_A_ROW_SCOPE: {
        label: 'Does not scope rows',
        tone: 'none',
        icon: 'fas fa-minus-circle',
        hint: 'Does something else : validation, logging, defaults ...',
    },
};

/** The families of the APIs of a collection a row scoping hook covers, as what they are. */
export const SECURITY_API_FAMILY_LABELS: { [family: string]: string } = {
    [ESecurityApiFamily.QUERY_FIND]: 'get / update / remove by id and get all',
    [ESecurityApiFamily.BODY_FIND]: 'query, count, update many, remove by query',
    [ESecurityApiFamily.STAMP_OWNER]: 'owner stamped on saves',
    [ESecurityApiFamily.UNSCOPABLE]: 'aggregate and distinct refused',
};

export const SECURITY_MERGE_STYLES: { [style: string]: string } = {
    AND: 'with $and (safe)',
    SPREAD: 'with an object spread (can be overridden)',
    REPLACE: 'by replacing the filter of the caller',
    OR: 'as a choice of an $or beside the filter of the caller (any caller reads every row)',
    NOT: 'under $ne, $nin, $not, $gt ... (it keeps the rows of everybody else)',
    NONE: 'not at all',
};

export const SECURITY_IDENTITY_LABELS: { [identity: string]: string } = {
    [ESecurityIdentity.AM_DB]: 'database user token',
    [ESecurityIdentity.CUSTOM]: 'custom token',
    [ESecurityIdentity.AWS]: 'AWS Cognito token',
    [ESecurityIdentity.GOOGLE]: 'Google token',
    [ESecurityIdentity.AZURE]: 'Azure token',
};

// ---------------------------------------------------------------------------------------------------- groups

/** The broad flags of a group (IGroupModelApisRegex), as what they grant. */
export const SECURITY_GROUP_FLAGS: { [flag: string]: string } = {
    allInstances: 'Every instance, database, collection and API',
    allDatabases: 'Every database of its instances',
    allCollections: 'Every collection of its databases',
    allInstanceApis: 'Every API of its collections',
    allFields: 'Every field, the fields section is ignored',
    allSystemApis: 'Every system API',
    allCustomApis: 'Every custom API',
    allWebSocketEvents: 'Every WebSocket event',
};

/** The grant lists of a group (IGroupModelQueryParams), as what they hold. */
export const SECURITY_GRANT_FIELDS: { [field: string]: string } = {
    instanceNames: 'Instances',
    databaseNames: 'Databases',
    collectionNames: 'Collections',
    supportedApiNames: 'Collection APIs',
    fields: 'Fields',
    customApiNames: 'Custom APIs',
    systemApiNames: 'System APIs',
    eventNames: 'Events',
    schedulerNames: 'Schedulers',
    webSocketEventNames: 'WebSocket events',
};

// ---------------------------------------------------------------------------------------------------- categories and severities

export interface ISecurityCategoryMeta {
    key: ESecurityCategory;
    title: string;
    question: string;
    icon: string;
}

/** The categories in the order the report lists them, with the question each one answers.
 *  The overview grid fills column by column : the first three on the left, the last three on the right. */
export const SECURITY_CATEGORIES: ISecurityCategoryMeta[] = [
    {
        key: ESecurityCategory.API_GATE,
        title: 'API gate',
        question: 'What do the groups let the API users call ?',
        icon: 'fas fa-door-open',
    },
    {
        key: ESecurityCategory.ROW_GATE,
        title: 'Row gate',
        question: 'Are persons limited to their own rows ?',
        icon: 'fas fa-user-lock',
    },
    {
        key: ESecurityCategory.PUBLIC_ACCESS,
        title: 'Public access',
        question: 'Which APIs answer without any token ?',
        icon: 'fas fa-globe',
    },
    {
        key: ESecurityCategory.AUTH_PROVIDER,
        title: 'Auth providers',
        question: 'Are the tokens of the persons made safely ?',
        icon: 'fas fa-id-badge',
    },
    {
        key: ESecurityCategory.CODE,
        title: 'Code',
        question: 'What does the code itself leak ?',
        icon: 'fas fa-file-code',
    },
    {
        key: ESecurityCategory.HYGIENE,
        title: 'Hygiene',
        question: 'Loose ends which hide the real problems',
        icon: 'fas fa-broom',
    },
];

export function getSecurityCategory(category: ESecurityCategory | string): ISecurityCategoryMeta {
    return SECURITY_CATEGORIES.find(o => o.key === category) || {
        key: <ESecurityCategory>category,
        title: String(category || ''),
        question: '',
        icon: 'fas fa-shield-alt',
    };
}

// ---------------------------------------------------------------------------------------------------- actions

/** The icon of an action : on its button in the detail pane, and in the header of the dialog which collects its parameters. */
export function securityActionIcon(kind: ESecurityActionKind): string {
    switch (kind) {
    case ESecurityActionKind.ADD_ROW_SCOPE_HOOK: return 'fas fa-code-branch';
    case ESecurityActionKind.ACTIVATE_HOOK: return 'fas fa-toggle-on';
    case ESecurityActionKind.REQUIRE_PERSON_TOKEN: return 'fas fa-id-card';
    case ESecurityActionKind.ADD_TOKEN_FIELD: return 'fas fa-key';
    case ESecurityActionKind.NARROW_GROUP: return 'fas fa-compress-alt';
    case ESecurityActionKind.REVOKE_GRANT: return 'fas fa-minus-circle';
    case ESecurityActionKind.REPLACE_HOOK_CODE: return 'fas fa-sync-alt';
    case ESecurityActionKind.ADD_INTERNAL_GUARD: return 'fas fa-shield-alt';
    case ESecurityActionKind.SET_HOOK_GROUPS: return 'fas fa-users-cog';
    case ESecurityActionKind.REQUIRE_TOKEN_ACCESS: return 'fas fa-lock';
    case ESecurityActionKind.APPLY_CODE_FIX: return 'fas fa-magic';
    case ESecurityActionKind.SET_ROW_ACCESS: return 'fas fa-user-lock';
    case ESecurityActionKind.MARK_WRITABLE_COLUMNS: return 'fas fa-pen';
    case ESecurityActionKind.SET_SERVER_WRITES: return 'fas fa-server';
    case ESecurityActionKind.SET_COLUMN_RULES: return 'fas fa-columns';
    case ESecurityActionKind.SET_DATABASE_PURPOSE: return 'fas fa-database';
    case ESecurityActionKind.SET_PUBLIC_ACCESS: return 'fas fa-globe';
    case ESecurityActionKind.DELETE_GROUP: return 'fas fa-trash-alt';
    case ESecurityActionKind.MOVE_SECRET: return 'fas fa-key';
    case ESecurityActionKind.SKIP: return 'fas fa-forward';
    default: return 'fas fa-wrench';
    }
}

// ---------------------------------------------------------------------------------------------------- code

/** The pieces of code the scan of the code reads (target.codeKind), in words. */
export const SECURITY_CODE_KINDS: { [kind: string]: string } = {
    CUSTOM_API: 'Custom API',
    CUSTOM_API_HOOK: 'Hook of a custom API',
    INSTANCE_HOOK: 'Instance hook',
    DATABASE_HOOK: 'Database hook',
    COLLECTION_HOOK: 'Collection hook',
    API_HOOK: 'API hook',
    SYSTEM_API_HOOK: 'System API hook',
    SCHEDULER: 'Scheduler',
    EVENT_LISTENER: 'Event listener',
    WEB_SOCKET_EVENT: 'WebSocket event',
    UTILITY_CLASS: 'Utility class',
    PROCESS_INITIALIZER: 'Process initializer',
    DATABASE_MIGRATION: 'Database migration',
    AUTH_PROVIDER: 'Auth provider',
};

export const SECURITY_SEVERITIES: { [severity: string]: { label: string; icon: string } } = {
    [ESecuritySeverity.CRITICAL]: {
        label: 'Critical',
        icon: 'fas fa-fire-alt',
    },
    [ESecuritySeverity.HIGH]: {
        label: 'High',
        icon: 'fas fa-exclamation-triangle',
    },
    [ESecuritySeverity.MEDIUM]: {
        label: 'Medium',
        icon: 'fas fa-exclamation-circle',
    },
    [ESecuritySeverity.LOW]: {
        label: 'Low',
        icon: 'fas fa-arrow-circle-down',
    },
    [ESecuritySeverity.INFO]: {
        label: 'Info',
        icon: 'fas fa-info-circle',
    },
};
