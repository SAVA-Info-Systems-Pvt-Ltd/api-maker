import { EAPIId } from '../../../enums/shared/EAPIId';
import { ETestCaseMockConditionType } from '../../../enums/shared/ETestCaseMockConditionType';
import { TEST_CASE_MOCK_METHODS } from '../../../enums/shared/ETestCaseMockMethods';
import { ITestCaseMock, ITestCaseMockCondition } from '../../../interfaces/shared/models/IAmTestCase';

/*
 * The words behind the mock editor of a test case (TestCaseMocksEditorC) : what a typed value means, the shape it is
 * saved in (the one SGeneralUtils.getDataFromTestCase matches in the sandbox), how a saved mock reads again, and the
 * g.sys calls with the arguments the sandbox hands to a mock (SysGlobal builds `args` for each of them).
 */

// ── values ──

export type TMockValueKind = 'empty' | 'object' | 'array' | 'text' | 'number' | 'boolean' | 'null' | 'invalid';

/** What a text typed for an argument or an answer means. */
export interface IMockValue {
    kind: TMockValueKind;
    value?: any;
    /** The text was JSON as typed : it is saved as typed. Text written the JavaScript way is saved as JSON. */
    json?: boolean;
    error?: string;
}

/**
 * The value of a typed text : JSON first (`{"collection": "orders"}`, `[1, 2]`, `"text"`, `42`, `true`, `null`), then
 * objects, arrays and strings written the JavaScript way (`{ collection: 'orders' }`), anything else is plain text.
 */
export function parseMockText(text: string): IMockValue {
    const trimmed = (text ?? '').trim();
    if (!trimmed) {
        return { kind: 'empty' };
    }
    if (trimmed === 'undefined') {
        return {
            kind: 'invalid',
            error: 'undefined can not be saved : write null.',
        };
    }
    try {
        return {
            ...kindOf(JSON.parse(trimmed)),
            json: true,
        };
    } catch (e) {
        // not JSON : read leniently below when it looks like an object, an array or a quoted string.
    }
    if (!/^[[{'"`]/.test(trimmed)) {
        return {
            kind: 'text',
            value: trimmed,
        };
    }
    try {
        return kindOf(new LenientParser(trimmed).parse());
    } catch (e) {
        return {
            kind: 'invalid',
            error: (<Error>e).message,
        };
    }
}

function kindOf(value: any): IMockValue {
    let kind: TMockValueKind = 'object';
    if (value === null) kind = 'null';
    else if (Array.isArray(value)) kind = 'array';
    else if (typeof value === 'string') kind = 'text';
    else if (typeof value === 'number') kind = 'number';
    else if (typeof value === 'boolean') kind = 'boolean';
    return {
        kind,
        value,
    };
}

/**
 * JSON with what people write in code : keys without quotes, strings in single quotes or backticks, comments and
 * trailing commas. Errors say where, the way an editor would.
 */
class LenientParser {
    private i = 0;

    constructor(private readonly s: string) {
    }

    parse(): any {
        this.space();
        const value = this.value();
        this.space();
        if (this.i < this.s.length) this.fail(`Unexpected ${JSON.stringify(this.s[this.i])}`);
        return value;
    }

    private fail(message: string): never {
        const before = this.s.slice(0, this.i);
        const line = before.split('\n').length;
        const column = this.i - before.lastIndexOf('\n');
        throw new Error(`${message}, line ${line} column ${column}.`);
    }

    private space() {
        for (;;) {
            const c = this.s[this.i];
            if (c === ' ' || c === '\t' || c === '\n' || c === '\r') {
                this.i++;
            } else if (c === '/' && this.s[this.i + 1] === '/') {
                while (this.i < this.s.length && this.s[this.i] !== '\n') this.i++;
            } else if (c === '/' && this.s[this.i + 1] === '*') {
                const end = this.s.indexOf('*/', this.i + 2);
                if (end < 0) this.fail('Unclosed comment');
                this.i = end + 2;
            } else {
                return;
            }
        }
    }

    private value(): any {
        const c = this.s[this.i];
        if (c === undefined) this.fail('Unexpected end');
        if (c === '{') return this.object();
        if (c === '[') return this.array();
        if (c === '"' || c === '\'' || c === '`') return this.string();
        if (c === '-' || c === '+' || c === '.' || (c >= '0' && c <= '9')) return this.number();
        const word = this.word();
        if (word === 'true') return true;
        if (word === 'false') return false;
        if (word === 'null') return null;
        if (word === 'undefined') this.fail('undefined can not be saved : write null');
        this.fail(word ? `Unexpected ${word} (text needs quotes inside an object or an array)` : `Unexpected ${JSON.stringify(c)}`);
    }

    private word(): string {
        const m = /^[A-Za-z_$][\w$]*/.exec(this.s.slice(this.i));
        if (!m) return '';
        this.i += m[0].length;
        return m[0];
    }

    private object(): any {
        this.i++;
        const out: any = {};
        for (;;) {
            this.space();
            if (this.s[this.i] === '}') {
                this.i++;
                return out;
            }
            const c = this.s[this.i];
            const quoted = c === '"' || c === '\'' || c === '`';
            const key = quoted ? this.string() : this.word();
            if (!quoted && !key) this.fail(`Expected a key, found ${c === undefined ? 'the end' : JSON.stringify(c)}`);
            this.space();
            if (this.s[this.i] !== ':') this.fail(`Expected ":" after ${JSON.stringify(key)}`);
            this.i++;
            this.space();
            out[key] = this.value();
            this.space();
            if (this.s[this.i] === ',') this.i++;
            else if (this.s[this.i] !== '}') this.fail('Expected "," or "}"');
        }
    }

    private array(): any[] {
        this.i++;
        const out: any[] = [];
        for (;;) {
            this.space();
            if (this.s[this.i] === ']') {
                this.i++;
                return out;
            }
            out.push(this.value());
            this.space();
            if (this.s[this.i] === ',') this.i++;
            else if (this.s[this.i] !== ']') this.fail('Expected "," or "]"');
        }
    }

    private string(): string {
        const quote = this.s[this.i++];
        const escapes: { [c: string]: string } = {
            n: '\n',
            r: '\r',
            t: '\t',
            b: '\b',
            f: '\f',
            v: '\v',
            0: '\0',
        };
        let out = '';
        while (this.i < this.s.length) {
            const c = this.s[this.i++];
            if (c === quote) return out;
            if (c === '\n' && quote !== '`') this.fail('Unterminated text');
            if (c !== '\\') {
                out += c;
                continue;
            }
            const e = this.s[this.i++];
            if (e === 'u') {
                const hex = this.s.substr(this.i, 4);
                if (!/^[0-9a-fA-F]{4}$/.test(hex)) this.fail('Bad \\u escape');
                out += String.fromCharCode(parseInt(hex, 16));
                this.i += 4;
            } else if (e !== '\n') {
                out += escapes[e] ?? e;
            }
        }
        this.fail('Unterminated text');
    }

    private number(): number {
        const m = /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?/.exec(this.s.slice(this.i));
        if (!m) this.fail('Bad number');
        this.i += m[0].length;
        return Number(m[0]);
    }
}

// ── saved shape ──

/** A condition on one argument of the call, in the shape the sandbox matches (SGeneralUtils.isConditionMatching). */
export function toCondition(parsed: IMockValue, text: string): ITestCaseMockCondition {
    if (parsed.kind === 'text') {
        return {
            type: ETestCaseMockConditionType.string,
            value: parsed.value,
        };
    }
    if (parsed.kind === 'number') {
        return {
            type: ETestCaseMockConditionType.number,
            value: parsed.value,
        };
    }
    if (parsed.kind === 'boolean') {
        return {
            type: ETestCaseMockConditionType.boolean,
            value: parsed.value,
        };
    }
    return {
        type: ETestCaseMockConditionType.object,
        value: jsonText(parsed, text),
    };
}

/** The answer of the mock, in the shape the sandbox returns it (SGeneralUtils.getMockDataFromMockItem). Nothing typed answers null. */
export function toAnswer(parsed: IMockValue, text: string): Pick<ITestCaseMock, 'mockReturnType' | 'mockReturnValue'> {
    if (parsed.kind === 'text') {
        return {
            mockReturnType: ETestCaseMockConditionType.string,
            mockReturnValue: parsed.value,
        };
    }
    if (parsed.kind === 'number') {
        return {
            mockReturnType: ETestCaseMockConditionType.number,
            mockReturnValue: parsed.value,
        };
    }
    if (parsed.kind === 'boolean') {
        return {
            mockReturnType: ETestCaseMockConditionType.boolean,
            mockReturnValue: parsed.value,
        };
    }
    return {
        mockReturnType: ETestCaseMockConditionType.object,
        mockReturnValue: parsed.kind === 'empty' ? 'null' : jsonText(parsed, text),
    };
}

/** JSON as it was typed, or the value written as JSON : on one line when it is short. */
function jsonText(parsed: IMockValue, text: string): string {
    if (parsed.json) return text.trim();
    const oneLine = JSON.stringify(parsed.value);
    return oneLine.length <= 80 ? oneLine : JSON.stringify(parsed.value, null, 2);
}

/** A saved condition, as the editor shows it. */
export function conditionToText(condition: ITestCaseMockCondition): string {
    return storedToText(condition?.type, condition?.value);
}

/** A saved answer, as the editor shows it : the errors of a mock which fails the call as they were typed. */
export function answerToText(mock: ITestCaseMock): string {
    if (mock?.mockReturnType === ETestCaseMockConditionType.error) return mock.mockReturnValue === undefined || mock.mockReturnValue === null ? '' : String(mock.mockReturnValue);
    return storedToText(mock?.mockReturnType, mock?.mockReturnValue);
}

/**
 * The errors a mock fails the call with, in the shape the sandbox reads them : a message, or the JSON of an error
 * (`{ "message": "…", "code": 503 }`) or of a list of them, as typed. Nothing typed : an error which says the mock
 * failed the call.
 */
export function toErrorAnswer(parsed: IMockValue, text: string): Pick<ITestCaseMock, 'mockReturnType' | 'mockReturnValue'> {
    let value = '';
    if (parsed.kind === 'object' || parsed.kind === 'array') value = jsonText(parsed, text);
    else if (parsed.kind === 'text') value = parsed.value;
    else if (parsed.kind !== 'empty') value = String(parsed.value);
    return {
        mockReturnType: ETestCaseMockConditionType.error,
        mockReturnValue: value,
    };
}

/** The errors a mock fails the call with, as the code of a test writes them : `{ message: '…', code: 503 }`. */
export function errorsOf(parsed: IMockValue): any {
    if (parsed.kind === 'object' || parsed.kind === 'array') return parsed.value;
    if (parsed.kind === 'empty' || parsed.kind === 'null') return true;
    return String(parsed.value);
}

/** How many calls a mock answers, as typed : a whole number above 0, or nothing for every call. */
export function timesOf(text: string): { times?: number; error?: string } {
    const trimmed = (text ?? '').trim();
    if (!trimmed) return {};
    const times = Number(trimmed);
    if (!Number.isInteger(times) || times < 1) return { error: 'A whole number above 0, or nothing for every call.' };
    return { times };
}

function storedToText(type: ETestCaseMockConditionType, value: any): string {
    if (type === ETestCaseMockConditionType.string) {
        const text = value === null || value === undefined ? '' : String(value);
        const back = parseMockText(text);
        return back.kind === 'text' && back.value === text ? text : JSON.stringify(text); // "42", "true", " padded " keep their quotes.
    }
    if (type === ETestCaseMockConditionType.number) return value === null || value === undefined ? '' : String(value);
    if (type === ETestCaseMockConditionType.boolean) return String(value === true || value === 'true');
    if (typeof value === 'string') return value;
    return value === undefined ? '' : JSON.stringify(value, null, 2);
}

/** Two values of JSON which are the same value : objects key by key, lists item by item. */
function sameValue(left: any, right: any): boolean {
    if (left === null || left === undefined) return right === null || right === undefined;
    if (typeof left !== 'object' || typeof right !== 'object' || right === null) return left === right;
    if (Array.isArray(left) !== Array.isArray(right)) return false;
    if (Array.isArray(left)) return left.length === right.length && left.every((item, i) => sameValue(item, right[i]));
    const keys = Object.keys(left).filter(key => left[key] !== undefined);
    return keys.length === Object.keys(right).filter(key => right[key] !== undefined).length && keys.every(key => sameValue(left[key], right[key]));
}

/**
 * Whether `given` has what `wanted` asks for, as the sandbox matches a condition (`containsValue`) : an object every
 * key of `wanted`, each with what `wanted` has under it, at any depth (a key whose value is null asks for null or no
 * key) ; a list as many items, each with what the item at its place asks for ; any other value the same value.
 */
export function containsValue(wanted: any, given: any): boolean {
    if (wanted && typeof wanted === 'object' && given && typeof given === 'object' && Array.isArray(wanted) === Array.isArray(given)) {
        if (Array.isArray(wanted)) return wanted.length === given.length && wanted.every((item, i) => containsValue(item, given[i]));
        return Object.keys(wanted).every(key => (given[key] === undefined ? wanted[key] === null || wanted[key] === undefined : containsValue(wanted[key], given[key])));
    }
    return sameValue(wanted, given);
}

/**
 * Every argument `specific` matches is matched by `general` too : the same value, or an object condition whose keys
 * (at any depth) are all in `specific` with the same values. The list uses it to tell that a mock hides a later one.
 */
export function conditionCovers(general: IMockValue, specific: IMockValue): boolean {
    if (general.kind === 'object' && specific.kind === 'object') return containsValue(general.value, specific.value);
    return general.kind === specific.kind && JSON.stringify(general.value) === JSON.stringify(specific.value);
}

// ── words ──

/** 1st, 2nd, 3rd, 4th. */
export function ordinal(n: number): string {
    if (n % 100 >= 11 && n % 100 <= 13) return `${n}th`;
    if (n % 10 === 1) return `${n}st`;
    if (n % 10 === 2) return `${n}nd`;
    if (n % 10 === 3) return `${n}rd`;
    return `${n}th`;
}

/** A value in a few characters, for the list of mocks : "orders", 42, { collection: "orders" }, 3 items. */
export function shortMockValue(parsed: IMockValue, max = 38): string {
    let out: string;
    if (parsed.kind === 'empty') out = 'null';
    else if (parsed.kind === 'invalid') out = 'not valid';
    else if (parsed.kind === 'array') out = `${parsed.value.length} item${parsed.value.length === 1 ? '' : 's'}`;
    else if (parsed.kind === 'object') out = toJs(parsed.value);
    else out = JSON.stringify(parsed.value);
    return out.length > max ? `${out.slice(0, max - 1)}…` : out;
}

/** A value written the way a test writes it : { collection: 'orders' }. */
export function toJs(value: any): string {
    if (value === null || value === undefined) return 'null';
    if (Array.isArray(value)) return `[${value.map(item => toJs(item)).join(', ')}]`;
    if (typeof value === 'string') return `'${value.replace(/\\/g, '\\\\').replace(/'/g, '\\\'').replace(/\n/g, '\\n').replace(/\r/g, '\\r').replace(/\t/g, '\\t')}'`;
    if (typeof value !== 'object') return String(value);
    const entries = Object.keys(value).map(key => `${/^[A-Za-z_$][\w$]*$/.test(key) ? key : toJs(key)}: ${toJs(value[key])}`);
    return entries.length ? `{ ${entries.join(', ')} }` : '{}';
}

/**
 * The same mock written in the code of a test (`mocks: [...]` next to it), see ITestCaseCodeMock : its answer, or the
 * errors it fails the call with (`fails`), and how many calls it answers.
 */
export function codeMockText(methodName: string, conditions: IMockValue[], answer: IMockValue, fails = false, times?: number): string {
    const parts = [`method: '${methodName}'`];
    if (conditions.length) parts.push(`when: [${conditions.map(c => toJs(c.value)).join(', ')}]`);
    if (fails) parts.push(`error: ${toJs(errorsOf(answer))}`);
    else parts.push(`return: ${toJs(answer.value)}`);
    if (times) parts.push(`times: ${times}`);
    return `{ ${parts.join(', ')} }`;
}

// ── the calls ──

/** A g.sys call a test case can mock. */
export interface IMockMethod {
    id: EAPIId | string;
    /** g.sys.db.getAll */
    name: string;
    /** db.getAll : the name a test uses (`method: 'db.getAll'`), and the one the list shows. */
    short: string;
    group: string;
    /** The arguments the sandbox hands to the mock, in order : a condition can only be about one of them. */
    args: string[];
    /** The answer is sent item by item to the callback of the call : it is an array. */
    stream: boolean;
    /** What the call answers, in words. */
    returns?: string;
    /** An answer of the right shape. */
    example?: string;
}

export interface IMockMethodGroup {
    label: string;
    icon: string;
    items: IMockMethod[];
}

const STREAMS: string[] = [EAPIId.SCHEMA_GET_ALL_STREAM, EAPIId.SCHEMA_POST_QUERY_STREAM, EAPIId.GEN_GET_ALL_STREAM, EAPIId.GEN_POST_QUERY_STREAM];

/** The calls whose `args` are not `[query, getFullResponse]` (database) or `[data, getFullResponse]` (system), see SysGlobal. */
const ARGS: { [id: string]: string[] } = {
    [EAPIId.ENCRYPT_DATA]: ['data'],
    [EAPIId.DECRYPT_DATA]: ['data'],
    [EAPIId.GET_SECRET]: ['name', 'fromSecretName', 'getFullResponse'],
    [EAPIId.EXECUTE_PLAIN_QUERY]: ['query', 'getFullResponse'],
    [EAPIId.EMIT_EVENT]: ['eventName'],
    [EAPIId.EMIT_EVENT_WS]: ['eventName'],
    [EAPIId.GET_REDIS_KEY]: ['keys', 'getFullResponse'],
    [EAPIId.SET_REDIS_KEY]: ['name'],
    [EAPIId.REMOVE_REDIS_KEY]: ['name', 'getFullResponse'],
    [EAPIId.RESET_REDIS_CACHE_DB]: ['params', 'getFullResponse'],
    [EAPIId.RESET_REDIS_CACHE_CUSTOM_APIS]: ['name', 'getFullResponse'],
    [EAPIId.RESET_REDIS_CACHE_SYSTEM_APIS]: ['name', 'getFullResponse'],
    RELEASE_LOCK: ['token', 'getFullResponse'],
};

const ROWS = '[\n    { "_id": 1, "name": "First" },\n    { "_id": 2, "name": "Second" }\n]';
const ROW = '{ "_id": 1, "name": "First" }';

/** What the common calls answer, and an answer of that shape. */
const ANSWERS: { [id: string]: [string, string] } = {};
for (const id of [EAPIId.SCHEMA_GET_ALL, EAPIId.SCHEMA_POST_QUERY, EAPIId.SCHEMA_POST_AGGREGATE, EAPIId.GEN_GET_ALL, EAPIId.GEN_POST_QUERY, EAPIId.GEN_POST_AGGREGATE]) ANSWERS[id] = ['the rows (an array)', ROWS];
for (const id of STREAMS) ANSWERS[id] = ['the rows, sent one by one to the callback', ROWS];
for (const id of [EAPIId.SCHEMA_GET_BY_ID, EAPIId.GEN_GET_BY_ID, EAPIId.SCHEMA_PUT_UPDATE_BY_ID, EAPIId.GEN_PUT_UPDATE_BY_ID, EAPIId.SCHEMA_PUT_REPLACE_BY_ID, EAPIId.GEN_PUT_REPLACE_BY_ID, EAPIId.SCHEMA_DEL_DELETE_BY_ID, EAPIId.GEN_DEL_DELETE_BY_ID]) ANSWERS[id] = ['one row (an object)', ROW];
for (const id of [EAPIId.SCHEMA_POST_BULK_INSERT, EAPIId.GEN_POST_BULK_INSERT, EAPIId.SCHEMA_MASTER_SAVE, EAPIId.GEN_MASTER_SAVE]) ANSWERS[id] = ['the saved row, or the rows', '{ "_id": 3, "name": "Third" }'];
for (const id of [EAPIId.SCHEMA_POST_COUNT, EAPIId.GEN_POST_COUNT]) ANSWERS[id] = ['a number', '2'];
for (const id of [EAPIId.SCHEMA_GET_DISTINCT, EAPIId.GEN_GET_DISTINCT, EAPIId.SCHEMA_POST_DISTINCT_QUERY, EAPIId.GEN_POST_DISTINCT_QUERY]) ANSWERS[id] = ['the distinct values (an array)', '["paid", "pending"]'];
for (const id of [EAPIId.IS_VALID_DATA_FOR_TABLE, EAPIId.IS_VALID_DATA_FOR_CUSTOM_API]) ANSWERS[id] = ['the errors, an empty array when the data is valid', '[]'];
ANSWERS[EAPIId.CALL_EXTERNAL_API] = ['{ statusCode, headers, body }', '{ "statusCode": 200, "headers": {}, "body": { "ok": true } }'];
ANSWERS[EAPIId.HASH_DATA] = ['the hash (text)', '"hashed-value"'];
ANSWERS[EAPIId.ENCRYPT_DATA] = ['the encrypted text', '"encrypted-text"'];
ANSWERS[EAPIId.DECRYPT_DATA] = ['the data which was encrypted', '{ "card": "4242" }'];
ANSWERS[EAPIId.GET_SECRET] = ['the value of the secret', '"sk_test_123"'];
ANSWERS[EAPIId.GET_REDIS_KEY] = ['the cached value', '{ "theme": "dark" }'];
ANSWERS.VERIFY_SIGNATURE = ['true when the signature is right', 'true'];
ANSWERS.GET_LOCK = ['the lock : acquired says whether it was taken', '{ "acquired": true, "name": "invoice-7", "token": "token-1" }'];
ANSWERS.RELEASE_LOCK = ['true when the lock was held until now', 'true'];

/** The areas of the picker, in the order it lists them. A call belongs to the area with the longest prefix of its name. */
const GROUPS: { prefix: string; label: string; icon: string }[] = [
    {
        prefix: 'g.sys.db.',
        label: 'Database',
        icon: 'fas fa-database',
    },
    {
        prefix: 'g.sys.db.gen.',
        label: 'Database · generated APIs',
        icon: 'fas fa-cogs',
    },
    {
        prefix: 'g.sys.system.',
        label: 'System',
        icon: 'fas fa-cog',
    },
    {
        prefix: 'g.sys.cache.',
        label: 'Cache',
        icon: 'fas fa-bolt',
    },
    {
        prefix: '', // anything else
        label: 'Other',
        icon: 'fas fa-ellipsis-h',
    },
];

function groupIndexOf(name: string): number {
    let best = GROUPS.length - 1;
    GROUPS.forEach((group, index) => {
        if (name.startsWith(group.prefix) && group.prefix.length > GROUPS[best].prefix.length) best = index;
    });
    return best;
}

/** Every call which can be mocked, by area, in the order of TEST_CASE_MOCK_METHODS. */
export const MOCK_METHOD_GROUPS: IMockMethodGroup[] = GROUPS.map(group => ({
    label: group.label,
    icon: group.icon,
    items: <IMockMethod[]>[],
}));

const METHODS: { [id: string]: IMockMethod } = {};
for (const method of TEST_CASE_MOCK_METHODS) {
    const groupIndex = groupIndexOf(method.name);
    const stream = STREAMS.includes(method.id);
    const item: IMockMethod = {
        id: method.id,
        name: method.name,
        short: method.name.replace(/^g\.sys\./, ''),
        group: GROUPS[groupIndex].label,
        args: ARGS[method.id] || (stream ? ['query'] : method.name.startsWith('g.sys.db.') ? ['query', 'getFullResponse'] : ['data', 'getFullResponse']),
        stream,
        returns: ANSWERS[method.id]?.[0],
        example: ANSWERS[method.id]?.[1],
    };
    METHODS[method.id] = item;
    MOCK_METHOD_GROUPS[groupIndex].items.push(item);
}
for (let i = MOCK_METHOD_GROUPS.length - 1; i >= 0; i--) if (!MOCK_METHOD_GROUPS[i].items.length) MOCK_METHOD_GROUPS.splice(i, 1);

export function mockMethodOf(id: string): IMockMethod | undefined {
    return id ? METHODS[id] : undefined;
}

/** The calls tests fake most, offered first. */
export const POPULAR_MOCK_METHODS: IMockMethod[] = [
    EAPIId.SCHEMA_GET_ALL,
    EAPIId.SCHEMA_GET_BY_ID,
    EAPIId.SCHEMA_POST_QUERY,
    EAPIId.SCHEMA_POST_COUNT,
    EAPIId.CALL_EXTERNAL_API,
    EAPIId.GET_SECRET,
    EAPIId.GET_REDIS_KEY,
].map(id => METHODS[id]).filter(method => !!method);

/** A mock to start from : the empty tab offers these. */
export interface IMockTemplate {
    icon: string;
    title: string;
    method: EAPIId;
    args: string[];
    answer: string;
    /** The call fails with the error of `answer`. */
    fails?: boolean;
}

export const MOCK_TEMPLATES: IMockTemplate[] = [
    {
        icon: 'fas fa-table',
        title: 'Rows of a table',
        method: EAPIId.SCHEMA_GET_ALL,
        args: ['{ "collection": "orders" }'],
        answer: '[\n    { "_id": 1, "total": 120 },\n    { "_id": 2, "total": 80 }\n]',
    },
    {
        icon: 'far fa-file-alt',
        title: 'One row by its id',
        method: EAPIId.SCHEMA_GET_BY_ID,
        args: ['{ "collection": "orders", "id": 1 }'],
        answer: '{ "_id": 1, "total": 120 }',
    },
    {
        icon: 'fas fa-hashtag',
        title: 'A count',
        method: EAPIId.SCHEMA_POST_COUNT,
        args: [],
        answer: '2',
    },
    {
        icon: 'fas fa-globe',
        title: 'An external API',
        method: EAPIId.CALL_EXTERNAL_API,
        args: [],
        answer: '{ "statusCode": 200, "headers": {}, "body": { "ok": true } }',
    },
    {
        icon: 'fas fa-key',
        title: 'A secret',
        method: EAPIId.GET_SECRET,
        args: ['"stripeKey"'],
        answer: '"sk_test_123"',
    },
    {
        icon: 'fas fa-bolt',
        title: 'A cached value',
        method: EAPIId.GET_REDIS_KEY,
        args: ['"settings"'],
        answer: '{ "theme": "dark" }',
    },
    {
        icon: 'fas fa-bug',
        title: 'A call which fails',
        method: EAPIId.SCHEMA_GET_ALL,
        args: [],
        answer: '{ "message": "The database is down.", "code": 503 }',
        fails: true,
    },
];
