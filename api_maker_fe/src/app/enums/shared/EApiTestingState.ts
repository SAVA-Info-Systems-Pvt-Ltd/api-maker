/**
 * API Testing page : the request states which the page records for the user.
 *
 * Two things are stored in the same collection, told apart by "kind":
 * - AUTO  : written by the page itself on every "Send", so the last requests can be replayed. Always personal,
 *           never stored in git, trimmed to the newest few per API, and its response is kept as a head/tail
 *           excerpt only.
 * - SAVED : written when the user names a state. Keeps the whole response, and when it is shared it travels
 *           with the repository like every other item of the project.
 */
export enum EApiTestingStateKind {
    AUTO = 'AUTO',
    SAVED = 'SAVED',
}

export enum EApiTestingStateScope {
    /** Only the user who wrote it can see it. */
    PERSONAL = 'PERSONAL',
    /** Every user of the admin account can see it, and it is committed to / pulled from git. */
    SHARED = 'SHARED',
}

/** How much of the response the auto recorder keeps: the first and the last of these many lines. */
export const API_TESTING_STATE_RESPONSE_EXCERPT_LINES = 20;

/** How many auto entries are kept per API, and in total per user. The oldest above these are dropped. */
export const API_TESTING_STATE_AUTO_LIMIT_PER_API = 25;
export const API_TESTING_STATE_AUTO_LIMIT_PER_USER = 500;

/** Separator of the parts of a "targetKey". Not a character which can appear in a name of the product. */
export const API_TESTING_STATE_KEY_SEPARATOR = '::';

/**
 * The parts of a state which say what was being tested.
 *
 * Declared here rather than taken from "IApiTestingState" because that interface imports this file, and because both
 * the page (which builds it from its tab) and the backend (which builds it from a row) have to be able to hand these
 * few fields over without owning a whole state.
 */
export interface IApiTestingStateTarget {
    apiCategory?: string;
    apiGuid?: string;
    apiIdentifier?: string;
    apiName?: string;
    instanceName?: string;
    databaseName?: string;
    collectionName?: string;
    bundleName?: string;
    apiVersion?: string;
    eventName?: string;
    eventListenerName?: string;
}

/**
 * Categories whose rows are documents of their own, so their "guid" survives a rename and is the better identity.
 *
 * Everything else (instance APIs, system APIs, the hooks) is derived from something else at runtime and is identified
 * by its "id" instead — those have no guid of their own, or share one with the row their hooks live in.
 *
 * Values are of "EAPICategory", written out so that this file stays free of imports and can be used from the backend,
 * the browser & the tests alike.
 */
const GUID_FIRST_CATEGORIES: string[] = [
    'CUSTOM_APIS',
    'EVENTS',
    'SCHEDULERS',
    'MIGRATION_SCRIPT',
    'PROCESS_INITIALIZER',
    'TOKEN_GENERATORS',
    'WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE',
    'UTILITY_CLASS',
];

/**
 * Stable key of the item a state belongs to, so "the states of this API" is one indexed lookup.
 *
 * The key is built out of names & guids rather than out of database ids, because a state outlives the row it points
 * at: the API can be deleted and pulled again from a branch, which gives it a new "_id" while it stays the same API
 * to the user. Empty parts are dropped so that a category which does not use a part (an instance API has no bundle,
 * a custom API has no database) does not end up with a key full of separators.
 *
 * Both sides must call this — never build the key by hand — otherwise the page would write states under a key which
 * the listing does not look at, and the history would silently come back empty.
 */
export function getApiTestingTargetKey(target: IApiTestingStateTarget): string {
    if (!target) return '';

    const identity = GUID_FIRST_CATEGORIES.indexOf(target.apiCategory) >= 0
        ? (target.apiGuid || target.apiIdentifier || target.apiName)
        : (target.apiIdentifier || target.apiGuid || target.apiName);

    const parts: string[] = [
        target.apiCategory,
        target.instanceName,
        target.databaseName,
        target.collectionName,
        target.bundleName,
        target.apiVersion,
        target.eventName,
        target.eventListenerName,
        identity,
    ];

    return parts
        .filter(part => part !== undefined && part !== null && `${part}` !== '')
        .join(API_TESTING_STATE_KEY_SEPARATOR);
}

/** What "buildApiTestingResponseExcerpt" produces. Mirrors the response part of "IApiTestingState". */
export interface IApiTestingResponseExcerpt {
    totalLines: number;
    omittedLines: number;
    truncated: boolean;
    head: string;
    tail: string;
    sizeBytes: number;
}

/**
 * Cuts a response body down to what is stored.
 *
 * A state the user saved on purpose keeps the whole body ("keepWholeBody"), the automatic recorder keeps only the
 * first & the last "API_TESTING_STATE_RESPONSE_EXCERPT_LINES" lines of it, so that a page which is used all day does
 * not fill the database with response bodies. A body which is short enough to fit in the two ends is kept whole
 * either way — splitting it would store the same text in two fields and claim it was truncated.
 */
export function buildApiTestingResponseExcerpt(body: string, keepWholeBody: boolean,
    excerptLines: number = API_TESTING_STATE_RESPONSE_EXCERPT_LINES): IApiTestingResponseExcerpt {
    const text = body || '';
    const lines = text.length ? text.split('\n') : [];

    const excerpt: IApiTestingResponseExcerpt = {
        totalLines: lines.length,
        omittedLines: 0,
        truncated: false,
        head: text,
        tail: '',
        sizeBytes: getByteLength(text),
    };

    if (keepWholeBody || lines.length <= excerptLines * 2) return excerpt;

    excerpt.truncated = true;
    excerpt.head = lines.slice(0, excerptLines).join('\n');
    excerpt.tail = lines.slice(lines.length - excerptLines).join('\n');
    excerpt.omittedLines = lines.length - (excerptLines * 2);
    return excerpt;
}

/**
 * Size of the body in bytes rather than in characters, so the dialog reports what really travelled.
 *
 * "TextEncoder" is there in the browser & in node, but this file is also loaded by the sandbox, so the length in
 * characters is used when it is not.
 */
function getByteLength(text: string): number {
    if (!text) return 0;
    if (typeof TextEncoder !== 'undefined') return new TextEncoder().encode(text).length;
    return text.length;
}
