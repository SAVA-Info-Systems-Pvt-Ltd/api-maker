// The process which runs the code of the accounts : hooks, custom APIs, the functions of schemas, schedulers,
// events and test cases. It is started by the backend (as a process of its own, or inside the sandbox of an
// account) and talks to it over its standard input and output :
//
//   frames   : 4 bytes (length, big endian) + UTF-8 JSON
//   backend  → { t: 'hello', v }                                    answered with { t: 'hello', v, runtime }
//            → { t: 'run', id, admin, adminPath, codes, req, res, classes?, classesVersion? }
//                                                                    answered with { t: 'done', id, req, res }
//            → a run in parts (a runner which says `parts` in its hello is sent every run so) : `=`, the length of
//              its head as eight hex digits, the head ({ t: 'run', …, parts: [name, length, …], output? } without
//              `req`), then the JSON of each part of `g.req`, one after the other, and of `g.res.output` when the
//              head names its length : a part is read by itself, and held against its own text when the code is done.
//            → { t: 'result', id, ok, value | errors, logs }        the answer of a call
//            → { t: 'evict', admin }                                the utility classes of an account changed
//            → { t: 'ask', id, what, of }                           do this here : a request of HTTP, rows for a
//                                                                    function of the code, a function of a schema;
//                                                                    answered with { t: 'told', id, ok, value }
//   runner   → { t: 'call', id, run, api, args }                    a call of `g.sys`
//            → { t: 'out', text }                                    what the code printed
//
// A call of `g.sys` only carries the name of the function and what it was called with : who answers it does the
// work (the agent of this runner, see below ; the backend for a runner without one). Values keep their kind on the
// way (see `enc` / `dec`) : a date arrives as a date.
//
// A runner whose image has the agent (`agent.node`, the core of API Maker as an addon of Node-API : crate `am-napi`,
// loaded by Node.js, Bun and Deno alike) hands it the input and the output when it starts : the agent reads and
// writes them from then on, and hands this file what is for the code. The runner says in its `hello` that it has an
// agent, and the backend then starts its core ({ t: 'agent', brief, sandbox }, a frame the agent reads itself) :
// from then on a call of `g.sys` is a call of a function of the addon : the agent answers it in this process, and no
// frame goes to the backend for it. Code the agent has to run for such a call arrives here from the agent, in the
// process. This file then speaks to two : the backend, and the agent in its own process (the "peers" below).
'use strict';

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const Module = require('node:module');

const VERSION = 1;
const MAIN_SANDBOX_FILE = 'MainSandbox.ts';
const MAIN_WRAPPER_OFFSET = 2; // the lines `new Function` puts before the code
const COMPILED_FUNCTIONS_MAX = 10000;
const MAX_DEPTH = 200;

// ───────────────────────────────────────── frames ─────────────────────────────────────────

// What the code of an account prints must not get between the frames : it is handed to the backend as frames of
// its own, in the order it was printed. The backend keeps it as the console of the account. What the runner
// itself has to say goes to the error output.
const out = process.stdout;
const writeFrame = out.write.bind(out);
/** The descriptors of the pipe to the backend. */
const INPUT = 0;
const OUTPUT = 1;
const writeError = process.stderr.write.bind(process.stderr);
/** The agent of this runner, when its image has one (see the end of this file). */
let agent = null;
/** The agent has the input and the output : nothing is read or written here any more. */
let attached = false;

/** What the code printed : to the backend as a frame, or through the agent (the console of the account, once its core started). */
function print(text) {
    if (attached) agent.print(text);
    else send({ t: 'out', text });
}

const printed = (chunk, encoding, callback) => {
    const text = typeof chunk === 'string' ? chunk : Buffer.from(chunk).toString('utf8');
    if (text) print(text);
    const done = typeof encoding === 'function' ? encoding : callback;
    if (typeof done === 'function') done();
    return true;
};
process.stdout.write = printed;
process.stderr.write = printed;
// Bun and Deno print from `console` without passing through `process.stdout` : the methods of `console` are replaced
// too, so that what the code prints never gets between the frames, whatever runs it.
{
    const util = require('node:util');
    const formatted = (...args) => `${util.format(...args)}\n`;
    for (const name of ['log', 'info', 'warn', 'error', 'debug']) console[name] = (...args) => print(formatted(...args));
    console.trace = (...args) => {
        const trace = new Error(util.format(...args));
        trace.name = 'Trace';
        print(`${trace.stack}\n`);
    };
    console.dir = (value, options) => print(`${util.inspect(value, options)}\n`);
    console.table = (...args) => print(formatted(...args));
}

function send(message) {
    sendText(JSON.stringify(message));
}

/** The messages for the backend which wait to be written : everything which is said in one turn goes out in one write. */
let waiting = [];

/**
 * Whether the pipe is written to with a call of the system instead of the stream of Node.js, whose work for a small answer
 * is as much as all the rest of a run. Bun and Deno keep their streams.
 */
const WRITES_AT_ONCE = !process.versions.bun && !process.versions.deno;
/** How long the rooms are which frames are written in, and read into : all but the ones with a large body fit. */
const ROOM_LENGTH = 64 * 1024;
/** Where the frames of a turn are put together, when they fit : the system has copied them once it took them. */
const ROOM = WRITES_AT_ONCE ? Buffer.allocUnsafeSlow(ROOM_LENGTH) : null;

function writeWaiting() {
    if (!waiting.length) return;
    const texts = waiting;
    waiting = [];
    // A letter takes three bytes at the most.
    let most = 0;
    for (let i = 0; i < texts.length; i++) most += 4 + 3 * texts[i].length;
    const frames = ROOM !== null && most <= ROOM.length ? ROOM : Buffer.allocUnsafe(texts.reduce((sum, text) => sum + 4 + Buffer.byteLength(text, 'utf8'), 0));
    let at = 0;
    for (let i = 0; i < texts.length; i++) {
        const length = frames.write(texts[i], at + 4, 'utf8');
        frames.writeUInt32BE(length, at);
        at += 4 + length;
    }
    let written = 0;
    // What the stream still holds goes first.
    if (WRITES_AT_ONCE && out.writableLength === 0) {
        try {
            written = fs.writeSync(OUTPUT, frames, 0, at);
        } catch (e) {
            // The pipe is full : the stream waits until the backend read some of it, and it says when the backend is gone.
        }
        if (written === at) return;
    }
    const rest = frames.subarray(written, at);
    writeFrame(frames === ROOM ? Buffer.from(rest) : rest);
}

/** A message for the backend which is JSON already. */
function sendText(json) {
    // The agent writes the output once it has it : a frame written here would land between its own.
    if (attached) {
        agent.say(false, json);
        return;
    }
    // Written once the code which runs now has nothing more to say : the runs which were read together answer together.
    if (waiting.push(json) === 1) process.nextTick(writeWaiting);
}

// Who this runner speaks to : the backend, and the agent in its own process. A run is answered to who started it.
const toBackend = { local: false, send, sendText };
const toAgent = { local: true, send: message => agent.say(true, JSON.stringify(message)), sendText: json => agent.say(true, json) };

// The frames of the backend are read once everything below is defined (see the end of the file) : some runtimes
// hand the first bytes of the input over at once.

// ───────────────────────────────────────── values ─────────────────────────────────────────

// The packages of the accounts are installed in the folder the runner works in, not next to the runner.
const requirePackage = Module.createRequire(path.join(process.cwd(), 'code-of-an-account.js'));

const NAMED_BY_REGISTRY = /^(?:npm|jsr):\/?(@[^/@]+\/[^/@]+|[^/@]+)(?:@[^/]*)?(\/.*)?$/;

/**
 * The name `require` knows a package by. Deno, and the Edge Functions of Supabase, name one with its registry and its
 * version (`npm:zod@3`, `jsr:@std/encoding@1/hex`) : code brought from there finds the package which is installed, on
 * every runtime.
 */
function installedName(moduleName) {
    const named = typeof moduleName === 'string' && NAMED_BY_REGISTRY.exec(moduleName);
    return named ? named[1] + (named[2] || '') : moduleName;
}

// The folders `NODE_PATH` names (the packages of the folder API Maker runs in) : Node.js and Bun look there by themselves,
// Deno does not.
const requiresOfNodePath = (process.versions.deno ? process.env.NODE_PATH || '' : '').split(path.delimiter).filter(folder => folder)
    .map(folder => Module.createRequire(path.join(path.basename(folder) === 'node_modules' ? path.dirname(folder) : folder, 'code-of-an-account.js')));

/** What requires an installed package : the folder of the packages, else one of `NODE_PATH`, else the runner itself. */
function whoRequires(installed) {
    const found = [requirePackage, ...requiresOfNodePath].find(from => {
        try {
            from.resolve(installed);
            return true;
        } catch (e) {
            return false;
        }
    });
    return found || require;
}

/** `require` of a package : from the folder of the packages, else what the runner itself reaches. */
function requireInstalled(moduleName) {
    const installed = installedName(moduleName);
    return whoRequires(installed)(installed);
}

let ObjectId;
try {
    ObjectId = requireInstalled('bson').ObjectId; // the one the drivers of the account use, when it is installed.
} catch (e) {
    ObjectId = class ObjectId {
        constructor(hex) {
            this.hex = String(hex);
        }

        get _bsontype() {
            return 'ObjectId';
        }

        toHexString() {
            return this.hex;
        }

        toString() {
            return this.hex;
        }

        toJSON() {
            return this.hex;
        }

        equals(other) {
            return other !== null && other !== undefined && String(other) === this.hex;
        }

        [Symbol.for('nodejs.util.inspect.custom')]() {
            return `new ObjectId('${this.hex}')`;
        }
    };
}

/** Whether a value is bytes : a `Buffer`, or any other `Uint8Array`. */
function isBytes(value) {
    return Buffer.isBuffer(value) || value instanceof Uint8Array;
}

// A value as JSON which says what it is : `undefined`, dates, regular expressions, bytes, numbers JSON has no
// text for and the ids of MongoDB are objects with the one key `$am`.
function enc(value, depth = 0) {
    if (value === undefined) return { $am: 'u' };
    if (value === null) return null;
    switch (typeof value) {
        case 'string':
        case 'boolean':
            return value;
        case 'number':
            return Number.isFinite(value) ? value : { $am: 'n', v: String(value) };
        case 'bigint':
            return { $am: 'i', v: value.toString() };
        case 'function':
        case 'symbol':
            return { $am: 'u' };
    }
    if (depth > MAX_DEPTH) throw new TypeError('Converting circular structure to JSON');
    if (value instanceof Date) return { $am: 'd', v: Number.isNaN(value.getTime()) ? null : value.getTime() };
    if (value instanceof RegExp) return { $am: 'r', v: [value.source, value.flags] };
    if (isBytes(value)) return { $am: 'b', v: Buffer.from(value).toString('base64') };
    if (typeof value._bsontype === 'string') {
        if (value._bsontype === 'ObjectId' || value._bsontype === 'ObjectID') return { $am: 'o', v: value.toString() };
        return { $am: 'x', k: value._bsontype, v: String(value) };
    }
    if (Array.isArray(value)) {
        const items = new Array(value.length);
        for (let i = 0; i < value.length; i++) items[i] = encInside(value[i], depth);
        return items;
    }
    if (value instanceof Error) {
        const error = {};
        for (const key of Object.getOwnPropertyNames(value)) error[key] = enc(value[key], depth + 1);
        return error;
    }
    if (typeof value.toJSON === 'function') return enc(value.toJSON(), depth + 1);
    const object = {};
    let escape = false;
    const keys = Object.keys(value);
    for (let i = 0; i < keys.length; i++) {
        const key = keys[i];
        if (key === '$am') escape = true;
        object[key] = encInside(value[key], depth);
    }
    return escape ? { $am: 'w', v: object } : object;
}

/**
 * `enc` of what a list or an object of depth `depth` holds : a text, a yes or no, a finite number or `null` is
 * itself, without a call (most of the values of rows are those).
 */
function encInside(value, depth) {
    if (value === null) return null;
    const kind = typeof value;
    if (kind === 'string' || kind === 'boolean' || (kind === 'number' && Number.isFinite(value))) return value;
    return enc(value, depth + 1);
}

// The values of a list or an object are written back only when they are not what they were : most of them are texts
// and numbers, which are themselves, and an object is changed where it is.
function dec(value) {
    if (value === null || typeof value !== 'object') return value;
    if (Array.isArray(value)) {
        for (let i = 0; i < value.length; i++) {
            const item = value[i];
            if (item !== null && typeof item === 'object') {
                const decoded = dec(item);
                if (decoded !== item) value[i] = decoded;
            }
        }
        return value;
    }
    if (typeof value.$am === 'string') {
        switch (value.$am) {
            case 'u':
                return undefined;
            case 'd':
                return new Date(value.v === null ? NaN : value.v);
            case 'r':
                return new RegExp(value.v[0], value.v[1]);
            case 'b':
                return Buffer.from(value.v, 'base64');
            case 'n':
                return Number(value.v);
            case 'i':
                return BigInt(value.v);
            case 'o':
                return new ObjectId(value.v);
            case 'x':
                return value.v;
            case 'w':
                return decInside(value.v);
        }
    }
    return decInside(value);
}

/** `dec` of each value of an object, in place. A key whose value becomes `undefined` is still a key. */
function decInside(object) {
    const keys = Object.keys(object);
    for (let i = 0; i < keys.length; i++) {
        const key = keys[i];
        const item = object[key];
        if (item !== null && typeof item === 'object') {
            const decoded = dec(item);
            if (decoded !== item) object[key] = decoded;
        }
    }
    return object;
}

// ───────────────────────────────────────── dates as JSON ─────────────────────────────────────────

// A date is written as JSON by `Date.prototype.toJSON`, which the engine does through a formatter of texts : half a
// microsecond a date, and rows are full of them. The same text is made here with whole numbers, for a date which is
// nothing but a date ; anything else (a date of a year outside 0000-9999, an object which borrows the method, a date
// whose `toISOString` or `valueOf` was replaced) is written by the method of the engine, as before.
{
    const builtIn = Date.prototype.toJSON;
    const toISOString = Date.prototype.toISOString;
    const valueOf = Date.prototype.valueOf;
    const toPrimitive = Date.prototype[Symbol.toPrimitive];
    const getTime = Date.prototype.getTime;
    const two = new Array(100);
    for (let i = 0; i < 100; i++) two[i] = (i < 10 ? '0' : '') + i;
    const three = new Array(1000);
    for (let i = 0; i < 1000; i++) three[i] = (i < 10 ? '00' : i < 100 ? '0' : '') + i;
    const MS_PER_DAY = 86400000;
    // The day which was written last : rows are read by the day, and its text is made once.
    let dayWritten = NaN;
    let dayText = '';
    // The texts of the moments written last, each at the place its number gives it : the same rows are read again and
    // again, and their dates are the same moments.
    const KEPT = 4096;
    const keptMoments = new Float64Array(KEPT).fill(NaN);
    const keptTexts = new Array(KEPT).fill('');
    const textOfDay = days => {
        // Days since 1970-01-01 as a year, a month and a day of the Gregorian calendar (the eras of 400 years).
        const shifted = days + 719468;
        const era = Math.floor(shifted / 146097);
        const dayOfEra = shifted - era * 146097;
        const yearOfEra = Math.floor((dayOfEra - Math.floor(dayOfEra / 1460) + Math.floor(dayOfEra / 36524) - Math.floor(dayOfEra / 146096)) / 365);
        const dayOfYear = dayOfEra - (365 * yearOfEra + Math.floor(yearOfEra / 4) - Math.floor(yearOfEra / 100));
        const shiftedMonth = Math.floor((5 * dayOfYear + 2) / 153);
        const day = dayOfYear - Math.floor((153 * shiftedMonth + 2) / 5) + 1;
        const month = shiftedMonth < 10 ? shiftedMonth + 3 : shiftedMonth - 9;
        const year = yearOfEra + era * 400 + (month <= 2 ? 1 : 0);
        if (year < 0 || year > 9999) return '';
        return `${two[Math.floor(year / 100)]}${two[year % 100]}-${two[month]}-${two[day]}T`;
    };
    const toJSON = function toJSON(key) {
        if (this instanceof Date && this.toISOString === toISOString && this.valueOf === valueOf && this[Symbol.toPrimitive] === toPrimitive) {
            const time = getTime.call(this);
            if (time !== time) return null; // no date : `null`, as the engine writes it.
            const days = Math.floor(time / MS_PER_DAY);
            const inDay = time - days * MS_PER_DAY;
            // Both are small whole numbers : the place is counted with them, not with the moment itself.
            const place = ((days | 0) ^ (inDay | 0)) & (KEPT - 1);
            if (keptMoments[place] === time) return keptTexts[place];
            if (days !== dayWritten) {
                dayText = textOfDay(days);
                dayWritten = days;
            }
            if (dayText !== '') {
                const seconds = Math.floor(inDay / 1000);
                const minutes = Math.floor(seconds / 60);
                const text = `${dayText}${two[Math.floor(minutes / 60)]}:${two[minutes % 60]}:${two[seconds % 60]}.${three[inDay - seconds * 1000]}Z`;
                keptMoments[place] = time;
                keptTexts[place] = text;
                return text;
            }
        }
        return builtIn.call(this, key);
    };
    Object.defineProperty(Date.prototype, 'toJSON', { value: toJSON, configurable: true, writable: true, enumerable: false });
}

// ───────────────────────────────────────── errors ─────────────────────────────────────────

// Errors are written with what they hold (`stack`, `message`, what the code added), not as `{}`.
Object.defineProperty(Error.prototype, 'toJSON', {
    value: function() {
        const alt = {};
        for (const key of Object.getOwnPropertyNames(this)) alt[key] = this[key];
        return alt;
    },
    configurable: true,
    writable: true,
});

function isEmpty(value) {
    if (value === null || value === undefined) return true;
    if (typeof value === 'string' || Array.isArray(value)) return value.length === 0;
    if (typeof value === 'object') return Object.keys(value).length === 0;
    return true;
}

const PLACE_OF_DENO = /([^\s(),][^(),\n]*), <anonymous>:(\d+:\d+)/g;

/** The stack of an error, its places as Node.js writes them : `(MainSandbox.ts:4:9)`, which Deno writes `(MainSandbox.ts, <anonymous>:4:9)`. */
function stackOf(e) {
    return typeof e.stack === 'string' && process.versions.deno ? e.stack.replace(PLACE_OF_DENO, '$1:$2') : e.stack;
}

function cloneError(e, isFromArrayRecursive) {
    if (Array.isArray(e)) return e.map(item => cloneError(item, true));
    if (typeof e === 'string') {
        const error = new Error(e);
        error.stack = undefined;
        return error;
    }
    let err;
    if (e && e.toJSON) err = e.toJSON();
    else {
        try {
            err = JSON.parse(JSON.stringify(e));
            err.message = e.message || err.message;
            if (!err.message) {
                const text = e.toString() || '';
                if (text === '[object Object]') {
                    if (!isFromArrayRecursive) err.message = JSON.stringify(e);
                } else err.message = text.replace('VMError: ', '');
            }
        } catch (er) {
            if (typeof e === 'number' || typeof e === 'boolean') err = { message: e };
            else if (e === null || typeof e === 'undefined') err = { message: e };
            else {
                err = new Error((e && e.message) || 'Unknown error.');
                err.stack = undefined;
            }
        }
    }
    if (isEmpty(err) && e && e.message) err = new Error(e.message);
    if (e && e.stack) err.stack = stackOf(e);
    if (e && e.code) err.code = e.code;
    if (e && e.systemMessage) err.systemMessage = e.systemMessage;
    if (e && e.field) err.field = e.field;
    return err;
}

function handleSandboxError(e) {
    if (Array.isArray(e)) return e;
    if (e && e.name === 'AssertionError') {
        if (e.stack && typeof e.stack === 'string') e.stack = stackOf(e).split('\n');
        return [{ code: 500, ...e }];
    }
    const text = (e && e.message) || (e !== null && e !== undefined ? e.toString() : undefined);
    const err = cloneError(e, false);
    let stack;
    if (err.stack && typeof err.stack === 'string') stack = err.stack = err.stack.split('\n');
    const error = {
        code: 500,
        message: typeof err.message !== 'undefined' ? err.message : (text || 'Error in code.'),
        stack,
    };
    if (err instanceof Error && isEmpty(stack)) error.value = err;
    return [error];
}

// ─────────────────────────────────────── source maps ───────────────────────────────────────

const BASE64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
const BASE64_VALUES = new Map([...BASE64].map((letter, index) => [letter, index]));
const GREATEST_LOWER_BOUND = 1;
const LEAST_UPPER_BOUND = 2;

// The mappings of a source map (version 3), by generated line : [generated column, original line, original column].
function parseMappings(sourceMap) {
    const map = typeof sourceMap === 'string' ? JSON.parse(sourceMap) : sourceMap;
    const lines = [];
    let sourceIndex = 0;
    let originalLine = 0;
    let originalColumn = 0;
    for (const lineText of String(map.mappings || '').split(';')) {
        const segments = [];
        let generatedColumn = 0;
        for (const segmentText of lineText.split(',')) {
            if (!segmentText) continue;
            const fields = [];
            let value = 0;
            let shift = 0;
            for (const letter of segmentText) {
                const digit = BASE64_VALUES.get(letter);
                if (digit === undefined) throw new Error(`Invalid source map : '${letter}'.`);
                value += (digit & 31) << shift;
                if (digit & 32) shift += 5;
                else {
                    fields.push(value & 1 ? -(value >>> 1) : value >>> 1);
                    value = 0;
                    shift = 0;
                }
            }
            generatedColumn += fields[0];
            if (fields.length >= 4) {
                sourceIndex += fields[1];
                originalLine += fields[2];
                originalColumn += fields[3];
                segments.push([generatedColumn, originalLine + 1, originalColumn]);
            } else segments.push([generatedColumn, null, null]);
        }
        segments.sort((a, b) => a[0] - b[0]);
        lines.push(segments);
    }
    return lines;
}

const parsedSourceMaps = new Map(); // source map text → its mappings; the oldest goes when there are too many.
function originalPositionFor(sourceMap, position) {
    let lines = parsedSourceMaps.get(sourceMap);
    if (!lines) {
        lines = parseMappings(sourceMap);
        if (parsedSourceMaps.size >= 50) parsedSourceMaps.delete(parsedSourceMaps.keys().next().value);
        parsedSourceMaps.set(sourceMap, lines);
    }
    const nothing = { line: null, column: null };
    const segments = lines[position.line - 1];
    if (!segments || !segments.length) return nothing;
    let found;
    if (position.bias === LEAST_UPPER_BOUND) found = segments.find(segment => segment[0] >= position.column);
    else {
        for (const segment of segments) {
            if (segment[0] > position.column) break;
            found = segment;
        }
    }
    return found ? { line: found[1], column: found[2] } : nothing;
}

function escapeRegExp(text) {
    return text.replace(/[\\^$.*+?()[\]{}|]/g, '\\$&');
}

// The name a script gets in V8 : a name with a space or a quote would be dropped.
function sourceUrlOf(sourceName) {
    return String(sourceName || '').replace(/[\s"'%]/g, char => `%${char.charCodeAt(0).toString(16).toUpperCase().padStart(2, '0')}`);
}

// The lines of the stack of an error as the account wrote them : the lines of the compiled code are replaced by
// the ones of the TypeScript it was made of.
function withOriginalLines(e, codeToRun, utilityClasses, isFromArrayRecursive) {
    if (!codeToRun.codeSourceMap) return e;
    if (!e) return e;
    const err = cloneError(e, isFromArrayRecursive);
    if (Array.isArray(err)) return err.map(item => withOriginalLines(item, codeToRun, utilityClasses, true));
    if (!err.stack || typeof err.stack !== 'string') return err;

    const sourceFile = codeToRun.sourceFile || MAIN_SANDBOX_FILE;
    const lineNo = new RegExp(`\\(?${escapeRegExp(sourceFile)}:(.*):(.*)\\)?`);
    const sourceUrl = sourceUrlOf(sourceFile);
    if (sourceUrl !== sourceFile) err.stack = err.stack.split(sourceUrl).join(sourceFile);
    let stackLines = err.stack.split('\n').filter(line => line.indexOf('node_modules') === -1
        && line.indexOf('node:internal') === -1
        && line.indexOf(RUNNER_FILE) === -1);

    // Nothing below the last line of the code itself is the business of the reader.
    let last = 1;
    stackLines.forEach((line, index) => {
        if (line.indexOf(sourceFile) >= 0 || line.indexOf(MAIN_SANDBOX_FILE) >= 0) last = index;
    });
    stackLines = stackLines.slice(0, last + 1);

    let named = false;
    for (let index = 0; index < stackLines.length; index++) {
        const stackLine = stackLines[index];
        try {
            const found = stackLine.match(lineNo);
            if (found && found.length && found[1] && found[2]) {
                const line = parseInt(found[1].replace(/[(*)*]/, ''));
                const column = parseInt(found[2].replace(/[(*)*]/, ''));
                const original = originalPositionFor(codeToRun.codeSourceMap, { line: Math.max(1, line - MAIN_WRAPPER_OFFSET), column });
                const at = `${sourceFile}:${line}:${column}`;
                const originalAt = `${sourceFile}:${original.line}:${original.column}`;
                if (!named && codeToRun.codeType && codeToRun.codeName) {
                    stackLines[index] = stackLine.replace(at, `[${codeToRun.codeType} → ${codeToRun.codeName}] ${originalAt}`);
                } else stackLines[index] = stackLine.replace(at, originalAt);
                named = true;
                continue;
            }
        } catch (errMain) {
            writeError(`[runner] ${errMain && errMain.message}\n`);
        }

        try {
            for (const utilityClass of utilityClasses ? utilityClasses.values() : []) {
                if (!utilityClass.utilityClassCodeMap) continue;
                if (stackLine.indexOf(utilityClass.name) === -1) continue;
                let match = stackLine.match(new RegExp(`\\(.*(${escapeRegExp(utilityClass.name)})(\\.(ts|js)):(\\d+)(?::(\\d+))?\\)`));
                if (replaceUtilityClassLine(match, utilityClass, stackLines, index)) break;
                match = stackLine.match(/\(.*(<anonymous>)(\.(ts|js))*:(\d+)(?::(\d+))?\)/);
                if (replaceUtilityClassLine(match, utilityClass, stackLines, index)) break;
            }
        } catch (errClass) {
            writeError(`[runner] ${errClass && errClass.message}\n`);
        }
    }
    // A covered run compiles under "am-coverage/<category>/<hash>/<file>" (scriptUrlOf) : the reader gets the file
    // name alone.
    err.stack = stackLines.join('\n').replace(COVERED_IN_STACK, '');
    return err;
}

function replaceUtilityClassLine(match, utilityClass, stackLines, index) {
    if (!match || !match.length || !match[4]) return false;
    const hasColumn = match[5] !== undefined;
    const original = originalPositionFor(utilityClass.utilityClassCodeMap, {
        line: parseInt(match[4]),
        column: hasColumn ? parseInt(match[5]) : 0,
        bias: hasColumn ? GREATEST_LOWER_BOUND : LEAST_UPPER_BOUND,
    });
    let line = stackLines[index].replace(match[0], `(${utilityClass.folderPath}${utilityClass.name}.ts:${original.line}:${original.column})`);
    line = line.replace(' Object.<anonymous> ', ' ');
    stackLines[index] = line;
    return true;
}

// ──────────────────────────────── modules of the accounts ────────────────────────────────

const RUNNER_FILE = path.basename(__filename);
const ASSETS = process.env.AM_RUNNER_ASSETS || __dirname;
/**
 * A folder as `require` names the files in it : its symbolic links followed (on macOS, /var is /private/var). The
 * folder can be made later : the part of it which is there already is followed.
 */
function realFolder(folder) {
    const missing = [];
    let at = path.resolve(folder);
    for (;;) {
        try {
            return path.join(fs.realpathSync(at), ...missing.reverse());
        } catch (e) {
            const parent = path.dirname(at);
            if (parent === at) return path.resolve(folder);
            missing.push(path.basename(at));
            at = parent;
        }
    }
}
// The files of the utility classes are known by the paths `require` and the coverage of V8 give them. A runner which is not
// told its folder (`AM_RUNNER_TEMP`) makes one of its own, below `AM_RUNNER_TEMP_IN` when it is told that one : the folder
// of a sandbox which is no container, which goes with the sandbox.
const TEMP = path.join(realFolder(process.env.AM_RUNNER_TEMP || fs.mkdtempSync(path.join(process.env.AM_RUNNER_TEMP_IN || os.tmpdir(), 'am-runner-'))), 'temp');
const typesPath = path.join(ASSETS, 'types.js');
/** `store-types` : what code saved before imports the enums of the requests from. They are in `types`. */
const TYPES_OF_BEFORE = 'store-types';

/** The utility classes of each account : admin id → `folderPath + name` → the class. */
const utilityClassesOf = new Map();
/** The name of the state the classes of an account are in, as the backend gave it with them. */
const utilityClassesVersionOf = new Map();
/** What was compiled : `admin:hash` → { admin, code, main }. */
const compiledFunctions = new Map();

/** The account whose utility class a file is. A file which is not below TEMP is none, whatever its folders are called. */
function adminOfPath(filePath) {
    const below = `${TEMP}${path.sep}`;
    if (filePath && filePath.startsWith(below)) return filePath.slice(below.length).split(path.sep)[0];
    return undefined;
}

function tempPathOf(admin, moduleName) {
    return path.join(TEMP, admin, `${moduleName}.js`);
}

/** The accounts whose utility classes are written in the temp folder, all of them. */
const writtenAdmins = new Set();

/**
 * A link, unless something is there already. On Windows a link to a folder is a junction : a symbolic link there needs
 * the right to make one (an administrator, or the developer mode), which a server started by a person does not have,
 * and every utility class of its native code failed with EPERM.
 */
function linkOnce(target, linkPath) {
    // Deno asks `Module._load` (the hook below) for what a file requires, as Node.js does : no link is needed. It makes one
    // only for code which may read and write every file.
    if (process.versions.deno) return;
    try {
        fs.symlinkSync(target, linkPath, process.platform === 'win32' ? 'junction' : 'dir');
    } catch (e) {
        if (e.code !== 'EEXIST') throw e;
    }
}

/**
 * Writes every utility class of an account in the temp folder, once, so that `require` finds them by the plain rules of
 * modules too : Bun does not ask `Module._load` (the hook below) for what a file requires. In the folder of the
 * account, `node_modules` is the folder itself (`require('utils/Round')` from `utils/Tax.js` is `utils/Round.js`),
 * `types.js` (and `store-types.js`, its name in code saved before) leads to the one of the runner, and `node_modules` of
 * the temp folder is the one of the packages of the account.
 */
/**
 * The text of the file of a utility class. While the profiler runs, it names its session : V8 would take the code it
 * compiled in an earlier session from its cache, which counts the calls of its functions only, not its blocks.
 */
function utilityClassText(utilityClass) {
    const code = utilityClass.utilityClassCodeJS || '';
    if (coverage.active) return `${code}\n// coverage session ${coverage.epoch}\n`;
    return code;
}

function writeUtilityClasses(admin) {
    if (writtenAdmins.has(admin)) return;
    const folder = path.join(TEMP, admin);
    fs.mkdirSync(folder, { recursive: true });
    const packages = path.join(process.cwd(), 'node_modules');
    if (fs.existsSync(packages)) linkOnce(packages, path.join(TEMP, 'node_modules'));
    linkOnce('.', path.join(folder, 'node_modules'));
    fs.writeFileSync(path.join(folder, 'types.js'), `module.exports = require(${JSON.stringify(typesPath)});\n`);
    fs.writeFileSync(path.join(folder, `${TYPES_OF_BEFORE}.js`), `module.exports = require(${JSON.stringify(typesPath)});\n`);
    for (const [moduleName, utilityClass] of utilityClassesOf.get(admin) || []) {
        const filePath = tempPathOf(admin, moduleName);
        if (require.cache[filePath]) continue;
        fs.mkdirSync(path.dirname(filePath), { recursive: true });
        fs.writeFileSync(filePath, utilityClassText(utilityClass));
    }
    writtenAdmins.add(admin);
}

function requireUtilityClass(admin, moduleName, utilityClass) {
    const filePath = tempPathOf(admin, moduleName);
    writeUtilityClasses(admin);
    if (!require.cache[filePath] && !fs.existsSync(filePath)) {
        fs.mkdirSync(path.dirname(filePath), { recursive: true });
        fs.writeFileSync(filePath, utilityClassText(utilityClass));
    }
    return require(filePath);
}

// `require` inside a utility class : `types` and the other utility classes of its account.
const originalLoad = Module._load;
Module._load = function(request, parent) {
    if (request === 'types' || request === TYPES_OF_BEFORE) return originalLoad.call(this, typesPath, parent);
    const admin = adminOfPath(parent && parent.filename);
    if (admin) {
        const utilityClass = utilityClassesOf.get(admin) && utilityClassesOf.get(admin).get(request);
        if (utilityClass) return requireUtilityClass(admin, request, utilityClass);
        // A package : a utility class is a file of the runner, which has none next to it.
        if (!request.startsWith('.') && !path.isAbsolute(request)) return requireInstalled(request);
    }
    return originalLoad.apply(this, arguments);
};

function forget(admin) {
    for (const key of Object.keys(require.cache)) {
        if (key.indexOf(admin) < 0) continue;
        const removed = require.cache[key];
        delete require.cache[key];
        // A module also sits in `children` of the module which required it : it would never be collected.
        for (const parentKey of Object.keys(require.cache)) {
            const children = require.cache[parentKey] && require.cache[parentKey].children;
            if (!children || !children.length) continue;
            const at = children.indexOf(removed);
            if (at >= 0) children.splice(at, 1);
        }
    }
    for (const [key, compiled] of compiledFunctions) if (compiled.admin === admin) compiledFunctions.delete(key);
    utilityClassesOf.delete(admin);
    utilityClassesVersionOf.delete(admin);
    writtenAdmins.delete(admin);
    fs.rmSync(path.join(TEMP, admin), { recursive: true, force: true });
}

function compile(admin, code, sourceName) {
    const utilityClasses = utilityClassesOf.get(admin);
    function customRequire(moduleName) {
        if (moduleName === 'types' || moduleName === TYPES_OF_BEFORE) return require(typesPath);
        const utilityClass = utilityClasses && utilityClasses.get(moduleName);
        if (utilityClass) return requireUtilityClass(admin, moduleName, utilityClass);
        return requireInstalled(moduleName); // what is installed.
    }
    customRequire.resolve = moduleName => {
        if (moduleName === 'types' || moduleName === TYPES_OF_BEFORE) return typesPath;
        const installed = installedName(moduleName);
        return whoRequires(installed).resolve(installed);
    };
    customRequire.cache = require.cache;
    customRequire.main = require.main;

    const module = { exports: {} };
    // A line break before the end : the last line of the code can be a comment. A covered run names its session of
    // the profiler after the code : V8 would take the code it compiled in an earlier session from its cache, which
    // counts the calls of its functions only, not its blocks (every line of a function which ran would seem to run).
    const session = sourceName.startsWith(COVERAGE_PREFIX) ? `// coverage session ${coverage.epoch}\n` : '';
    const named = `//# sourceURL=${sourceUrlOf(sourceName)}`;
    const source = `${code}\n; return module.exports;\n${session}${named}`;
    // eslint-disable-next-line no-new-func
    const fn = new Function('require', 'module', 'exports', '__filename', '__dirname', source);
    // The line of a stack for the code itself (not for a function inside it) reads `at fn (MainSandbox.ts:7:24)`
    // in the Node.js backend, which names that line after the variable the code is called by. V8 alone calls it
    // `eval`. The name does not move a line.
    Object.defineProperty(fn, 'name', { value: 'fn' });
    return fn(customRequire, module, module.exports, sourceName, process.cwd());
}

// ──────────────────────────────── test cases : their mocks ────────────────────────────────

/** The methods of `g.sys` a test case can mock (`TEST_CASE_MOCK_METHODS`) : `{ id, name }`, name `g.sys.db.getAll`. */
const MOCK_METHODS = (() => {
    try {
        return JSON.parse(fs.readFileSync(path.join(ASSETS, 'mock-methods.json'), 'utf8'));
    } catch (e) {
        return [];
    }
})();
const mockMethodOf = new Map();
const mockNameOf = new Map();
for (const method of MOCK_METHODS) {
    mockNameOf.set(method.id, method.name);
    mockMethodOf.set(method.id.toLowerCase(), method.id);
    const name = method.name.toLowerCase();
    mockMethodOf.set(name, method.id);
    mockMethodOf.set(name.replace(/^g\./, ''), method.id);
    mockMethodOf.set(name.replace(/^g\.sys\./, ''), method.id);
}
/** `ETestCaseMockConditionType` */
const MOCK_TYPE = { object: 'object', string: 'string', number: 'number', boolean: 'boolean' };

/** `SCHEMA_GET_ALL`, `g.sys.db.getAll`, `sys.db.getAll` or `db.getAll` : the id of the API (`resolveMockMethod`). */
function resolveMockMethod(method) {
    if (typeof method !== 'string' || !method.trim()) return undefined;
    return mockMethodOf.get(method.trim().toLowerCase());
}

function mockMethodNames() {
    return MOCK_METHODS.map(method => method.name);
}

function unknownMockMethod(method, where) {
    return new Error(`Unknown mock method '${method}'${where ? ` in '${where}'` : ''}. Use the id of the API or its name in code, one of : ${mockMethodNames().join(', ')}.`);
}

/** One argument of a mock written in code, as the matcher reads it (`toCondition`). */
function toCondition(value) {
    if (typeof value === 'function') return { type: MOCK_TYPE.object, value };
    if (typeof value === 'string') return { type: MOCK_TYPE.string, value };
    if (typeof value === 'number') return { type: MOCK_TYPE.number, value };
    if (typeof value === 'boolean') return { type: MOCK_TYPE.boolean, value };
    return { type: MOCK_TYPE.object, value: JSON.stringify(value === undefined ? null : value) };
}

function setMockReturn(item, value) {
    if (typeof value === 'function') {
        item.mockReturnFunction = value;
        return;
    }
    if (typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean') {
        item.mockReturnType = typeof value;
        item.mockReturnValue = value;
    } else {
        item.mockReturnType = MOCK_TYPE.object;
        item.mockReturnValue = JSON.stringify(value === undefined ? null : value);
    }
}

/** The errors a mock fails a call with (`errorsOf`) : a text is the message of one error, an object one error, a list
 * the errors, `true` an error which says the mock failed the call. Each has a `code` (500 when it gives none) and a
 * `message`. `undefined` for `null`, `false` or nothing : no error. */
function mockErrorsOf(given, apiId) {
    if (given === undefined || given === null || given === false) return undefined;
    const failed = () => `${mockNameOf.get(apiId) || apiId} failed : a mock of the test answered with an error.`;
    const one = item => {
        if (item && typeof item === 'object' && !Array.isArray(item)) {
            const error = { ...item };
            if (typeof error.code !== 'number' || !Number.isFinite(error.code)) error.code = 500;
            if (!error.message) error.message = failed();
            return error;
        }
        return { code: 500, message: typeof item === 'string' ? item : JSON.stringify(item) };
    };
    if (given === true || (Array.isArray(given) && !given.length)) return [{ code: 500, message: failed() }];
    return Array.isArray(given) ? given.map(one) : [one(given)];
}

/** How many calls a mock answers : `times` when it is a whole number above 0, else every call. */
function mockTimesOf(given) {
    const times = typeof given === 'string' ? Number(given.trim()) : given;
    return typeof times === 'number' && Number.isFinite(times) && times >= 1 ? Math.floor(times) : undefined;
}

/** Mocks written in code, in the shape of the mocks of the document (`normalizeCodeMocks`) : `{ method, when, return
 * (or returns), error, times }`. */
function normalizeCodeMocks(mocks, testName) {
    if (!mocks) return [];
    const list = Array.isArray(mocks) ? mocks : [mocks];
    const normalized = [];
    for (const mock of list) {
        if (!mock || typeof mock !== 'object') throw new Error(`A mock of '${testName}' is not an object.`);
        const method = resolveMockMethod(mock.method);
        if (!method) throw unknownMockMethod(mock.method, testName);
        const when = mock.when === undefined ? [] : (Array.isArray(mock.when) ? mock.when : [mock.when]);
        const item = {
            method,
            conditionArr: when.map(value => toCondition(value)),
            mockReturnType: MOCK_TYPE.object,
            mockReturnValue: 'null',
            isCodeMock: true,
        };
        const errors = mockErrorsOf(mock.error, method);
        if (errors) item.mockErrors = errors;
        else setMockReturn(item, mock.return !== undefined ? mock.return : mock.returns);
        const times = mockTimesOf(mock.times);
        if (times) item.times = times;
        normalized.push(item);
    }
    return normalized;
}

/** The test case one small test runs with : the mocks of its code first, then the ones of the document. Each small
 * test counts the calls its mocks answered from 0 (`mockUses`). */
function testCaseForSmallTest(testCase, codeMocks, testName) {
    const base = testCase || {};
    return { ...base, mocks: [...normalizeCodeMocks(codeMocks, testName), ...(base.mocks || [])], mockCalls: [], mockUses: new Map() };
}

/** The calls the mocks answered, for `g.sys.test.calls()`. */
function mockCallsOf(testCase, method) {
    const wanted = method ? resolveMockMethod(method) : undefined;
    if (method && !wanted) throw unknownMockMethod(method);
    return ((testCase && testCase.mockCalls) || [])
        .filter(call => !wanted || call.method === wanted)
        .map(call => ({ method: call.method, name: mockNameOf.get(call.method) || call.method, args: call.args }));
}

/** Two values of JSON which are the same value (`same` of the backend) : objects key by key, lists item by item,
 * `null` and `undefined` alike. */
function sameValue(left, right) {
    if (left === undefined || left === null) return right === undefined || right === null;
    if (typeof left !== 'object' || typeof right !== 'object' || right === null) return left === right;
    if (Array.isArray(left) !== Array.isArray(right)) return false;
    if (Array.isArray(left)) return left.length === right.length && left.every((item, i) => sameValue(item, right[i]));
    const keys = Object.keys(left).filter(key => left[key] !== undefined);
    const otherKeys = Object.keys(right).filter(key => right[key] !== undefined);
    return keys.length === otherKeys.length && keys.every(key => sameValue(left[key], right[key]));
}

/** Whether `given` has what `wanted` asks for (`contains` of the backend) : an object every key of `wanted`, each with
 * what `wanted` has under it, at any depth (a key whose value is `null` asks for `null` or no key) ; a list as many
 * items, each with what the item of `wanted` at its place asks for ; any other value the same value. */
function containsValue(wanted, given) {
    if (wanted && typeof wanted === 'object' && given && typeof given === 'object' && Array.isArray(wanted) === Array.isArray(given)) {
        if (Array.isArray(wanted)) return wanted.length === given.length && wanted.every((item, i) => containsValue(item, given[i]));
        return Object.keys(wanted).every(key => (given[key] === undefined
            ? wanted[key] === null || wanted[key] === undefined
            : containsValue(wanted[key], given[key])));
    }
    return sameValue(wanted, given);
}

/** Whether an argument matches a condition of a mock (`isConditionMatching`). */
function isConditionMatching(arg, condition) {
    if (typeof arg === 'undefined') return false;
    if (typeof condition === 'undefined') return true;
    if (typeof condition.value === 'function') {
        try {
            return !!condition.value(arg);
        } catch (e) {
            return false;
        }
    }
    if (condition.type === MOCK_TYPE.string) return arg === condition.value;
    if (condition.type === MOCK_TYPE.boolean) return typeof condition.value === 'string' ? arg === (condition.value === 'true') : arg === condition.value;
    if (condition.type === MOCK_TYPE.number) return typeof condition.value === 'string' ? arg === Number(condition.value) : arg === condition.value;
    if (condition.type === MOCK_TYPE.object) {
        let conditionValue;
        try {
            conditionValue = JSON.parse(condition.value);
        } catch (e) {
            return false;
        }
        if (typeof conditionValue !== 'object') return false;
        if (typeof arg !== typeof conditionValue) return false;
        if (Array.isArray(arg) !== Array.isArray(conditionValue)) return false;
        // An object asks an object, a list a list : each object of a list asks the argument at its place.
        const conditions = Array.isArray(conditionValue) ? conditionValue : [conditionValue];
        const args = Array.isArray(arg) ? arg : [arg];
        for (let i = 0; i < conditions.length; i++) {
            const wanted = conditions[i];
            if (!wanted || typeof wanted !== 'object' || Array.isArray(wanted) || !Object.keys(wanted).length) continue;
            const given = args[i];
            if (!given || typeof given !== 'object' || Array.isArray(given) || !containsValue(wanted, given)) return false;
        }
    }
    return true;
}

/** What a mock answers : its errors as what the call throws (a list, as the API throws it), the value its function
 * gives, or its value. */
function mockAnswerOf(item, args) {
    if (item.mockErrors) return Promise.reject(errorsOfCall(item.mockErrors.map(error => ({ ...error }))));
    if (typeof item.mockReturnFunction === 'function') {
        // Arguments which were not given are not handed to the function.
        const given = [...(args || [])];
        while (given.length && given[given.length - 1] === undefined) given.pop();
        return item.mockReturnFunction(...given);
    }
    if (item.mockReturnType === MOCK_TYPE.object) return JSON.parse(item.mockReturnValue);
    if (item.mockReturnType === MOCK_TYPE.string) return (item.mockReturnValue || '').toString();
    if (item.mockReturnType === MOCK_TYPE.number) return Number(item.mockReturnValue);
    if (item.mockReturnType === MOCK_TYPE.boolean) return typeof item.mockReturnValue === 'string' ? item.mockReturnValue === 'true' : item.mockReturnValue === true;
    if (item.mockReturnType === 'error') {
        let given = item.mockReturnValue;
        if (typeof given === 'string') {
            try {
                const parsed = JSON.parse(given);
                if (parsed && typeof parsed === 'object') given = parsed;
            } catch (e) { /* the text of the message */ }
            if (typeof given === 'string' && !given.trim()) given = true;
        }
        return Promise.reject(errorsOfCall(mockErrorsOf(given === undefined || given === null ? true : given, item.method)));
    }
    return undefined;
}

/** How many calls a mock answers at most : `times` of the code, or of the document. */
function mockLimitOf(item) {
    return mockTimesOf(item.times);
}

/** The mock of a test case which answers a call, `undefined` when none of them matches (`getDataFromTestCase`) : the
 * first one of the call whose conditions the arguments meet, which is not used up. Its count goes up. */
function mockOfCall(apiId, args, testCase) {
    for (const item of (testCase && testCase.mocks) || []) {
        if (apiId !== item.method) continue;
        if (!testCase.mockUses) testCase.mockUses = new Map();
        const limit = mockLimitOf(item);
        const used = testCase.mockUses.get(item) || 0;
        if (limit !== undefined && used >= limit) continue;
        const conditions = item.conditionArr || [];
        let matching = true;
        for (let i = 0; i < conditions.length; i++) {
            if (!isConditionMatching(args[i], conditions[i])) {
                matching = false;
                break;
            }
        }
        if (!matching) continue;
        testCase.mockUses.set(item, used + 1);
        if (!testCase.mockCalls) testCase.mockCalls = [];
        if (testCase.mockCalls.length < 10000) testCase.mockCalls.push({ method: apiId, args: args || [] });
        return item;
    }
    return undefined;
}

/** What the mocks of a test case answer a call with, `undefined` when none of them matches : the answer, a promise of
 * it, or a promise which rejects with the errors of the mock. */
function mockedAnswer(apiId, args, testCase) {
    const item = mockOfCall(apiId, args, testCase);
    return item ? mockAnswerOf(item, args) : undefined;
}

/** Whether a call asks for the whole answer of the API : the flag where each call takes it. */
function fullAskedOf(api, args) {
    const a = args || [];
    const flag = index => a[index] === true;
    const flagOr = (index, or) => (typeof a[index] === 'boolean' ? flag(index) : flag(or));
    switch (api) {
        case 'system.encrypt':
        case 'system.decrypt':
            return flagOr(1, 3);
        case 'system.getSecret':
            return flagOr(1, 2);
        case 'system.emitEvent':
        case 'cache.setKey':
            return flag(3);
        case 'system.emitEventWS':
            return flag(2);
        default:
            return !/ByStream(Gen)?$/.test(api) && flag(1);
    }
}

/** The whole answer of a mocked call, as the API gives it with `getFullResponse` : what the mock answers is its data,
 * the errors of a mock which fails the call are in it, nothing is thrown. */
async function fullMockedAnswer(answer) {
    try {
        const data = await answer;
        return { success: true, statusCode: 200, data: data === undefined ? null : data };
    } catch (e) {
        const errors = Array.isArray(e) ? e : [{ code: 500, message: (e && e.message !== undefined) ? String(e.message) : String(e) }];
        const code = errors[0] && typeof errors[0].code === 'number' && errors[0].code >= 100 && errors[0].code < 600 ? errors[0].code : 500;
        return { success: false, statusCode: code, errors };
    }
}

/** The arguments of a call of `g.sys` as the Node.js backend hands them to the mocks (`SysGlobal`). */
function mockArgsOf(api, given) {
    const a = given || [];
    const defined = (from, to) => a.slice(from, to).filter(value => typeof value !== 'undefined');
    if (/^db\.(gen\.)?(getAllByStream|queryByStream)(Gen)?$/.test(api)) return [a[0]];
    if (api.startsWith('db.')) return [a[0], a[1]];
    switch (api) {
        case 'system.encrypt':
        case 'system.decrypt':
        case 'system.emitEvent':
        case 'cache.setKey':
            return [a[0], ...defined(1, 4)];
        case 'system.emitEventWS':
            return [a[0], ...defined(1, 3)];
        case 'system.getSecret': {
            let from;
            let full = a[2];
            if (typeof a[1] === 'boolean') full = a[1];
            if (typeof a[1] === 'string' && a[1]) from = a[1];
            return [a[0], from, full];
        }
        default:
            return [a[0], a[1]];
    }
}

// ──────────────────────────────── test cases : the files ────────────────────────────────

/**
 * The small tests of a test case file (`module.exports = [{ name, code, mocks? }, ...]`), one after the other
 * (`runTestCaseFile`). With `req.testCaseListOnly` nothing runs : the names only.
 */
async function runTestCaseFile(g, context, tests, codeToRun, utilityClasses) {
    const req = context.req;
    const outputArr = [];
    const testCaseOfDocument = req.testCase;
    for (let index = 0; index < tests.length; index++) {
        const testCase = tests[index];
        const name = (testCase && typeof testCase.name === 'string' && testCase.name.trim()) ? testCase.name : `Test ${index + 1}`;
        const mockMethods = Array.isArray(testCase && testCase.mocks) ? testCase.mocks.map(mock => resolveMockMethod(mock && mock.method) || String(mock && mock.method)) : undefined;
        if (req.testCaseListOnly) {
            outputArr.push({ name, mockMethods });
            continue;
        }
        const startedAt = Date.now();
        try {
            if (typeof (testCase && testCase.code) !== 'function') throw new Error(`'${name}' has no 'code' function. Every test of the file is an object like { name: '...', code: async (g) => { ... } }.`);
            req.testCase = testCaseForSmallTest(testCaseOfDocument, testCase.mocks, name);
            await testCase.code(g);
            outputArr.push({ smallTestCasePass: true, name, durationMS: Date.now() - startedAt, mockMethods });
        } catch (e) {
            const error = Array.isArray(e) ? e : withOriginalLines(cloneError(e, false), codeToRun, utilityClasses, false);
            outputArr.push({ smallTestCasePass: false, name, error, durationMS: Date.now() - startedAt, mockMethods });
        } finally {
            req.testCase = testCaseOfDocument;
        }
    }
    return outputArr;
}

/** What a custom API threw, as an error again : `assert.rejects` and `instanceof Error` want one (`asThrowable`). */
function asThrowable(e) {
    if (Array.isArray(e) || e instanceof Error || !e || typeof e !== 'object') return e;
    const error = new Error(typeof e.message === 'string' ? e.message : 'Error in the custom API.');
    for (const key of Object.keys(e)) if (key !== 'message') error[key] = e[key];
    if (e.stack) error.stack = Array.isArray(e.stack) ? e.stack.join('\n') : e.stack;
    return error;
}

/**
 * `g.sys.test.runCustomApi` : the code of a custom API of the account, run here with the request the test
 * describes, its `g.sys` calls answered by the mocks of the test (`runCustomApiForTest`). Its hooks do not run.
 */
async function runCustomApiForTest(context, admin, options, getFullResponse) {
    const parentReq = context.req;
    const parentRes = context.res;
    if (!parentReq || !parentReq.testCase) throw new Error('g.sys.test.runCustomApi is only available inside a test case.');
    if (!options || typeof options !== 'object' || typeof options.name !== 'string' || !options.name.trim()) {
        throw new Error('g.sys.test.runCustomApi needs the name of the custom API : { name: \'...\' }.');
    }
    const found = await callBackend(context, 'test.customApi', [{ name: options.name.trim(), version: options.version }]);
    const req = {
        ...parentReq,
        body: options.body === undefined ? {} : options.body,
        query: options.query === undefined ? {} : options.query,
        params: { ...(parentReq.params || {}), ...(options.params || {}) },
        headers: { ...(parentReq.headers || {}), ...(options.headers || {}) },
        eventData: undefined,
        postHooks: undefined,
        executedEvents: undefined,
        stopExecutionOnReturn: undefined,
        isApiRequestFromUser: false,
        testCaseListOnly: false,
        testCase: parentReq.testCase,
        coverage: parentReq.coverage,
        reqInfo: { url: found.path, apiCategory: 'CUSTOM_APIS', apiInfo: { name: found.name, url: found.path }, reqMethod: found.requestMethod },
    };
    const res = { logs: [] };
    try {
        await runCodes({ id: context.id, req, res, peer: context.peer, native: context.native }, admin, [{
            apiCategory: 'CUSTOM_APIS',
            code: found.code,
            codeSourceMap: found.codeSourceMap,
            codeName: found.name,
            sourceFile: `custom-api/${found.name}.ts`,
        }]);
    } catch (e) {
        throw asThrowable(e);
    } finally {
        if (parentRes && Array.isArray(parentRes.logs) && res.logs.length) parentRes.logs.push(...res.logs);
    }
    if (getFullResponse) {
        return { data: res.output, statusCode: res.statusCode, headers: res.headers, logs: res.logs, warnings: res.warnings, shared: res.shared };
    }
    return res.output;
}

/** `g.sys.test` : only inside a test case, the request carries the test case then. */
function testOf(context, admin) {
    const testCaseOf = helper => {
        if (!context.req || !context.req.testCase) throw new Error(`${helper} is only available inside a test case.`);
        return context.req.testCase;
    };
    return {
        runCustomApi: (options, getFullResponse) => runCustomApiForTest(context, admin, options, getFullResponse),
        mock: mock => {
            const testCase = testCaseOf('g.sys.test.mock');
            testCase.mocks = [...normalizeCodeMocks(mock, 'g.sys.test.mock'), ...(testCase.mocks || [])];
        },
        clearMocks: method => {
            const testCase = testCaseOf('g.sys.test.clearMocks');
            if (!method) {
                testCase.mocks = [];
                return;
            }
            const apiId = resolveMockMethod(method);
            if (!apiId) throw unknownMockMethod(method);
            testCase.mocks = (testCase.mocks || []).filter(item => item.method !== apiId);
        },
        calls: method => mockCallsOf(testCaseOf('g.sys.test.calls'), method),
    };
}

// ──────────────────────────────── code coverage ────────────────────────────────

/**
 * Code coverage of the code of the accounts (`SCoverageUtils`) : V8's precise coverage through the `inspector`
 * module. A request which names a coverage session (`req.coverage.sessionId`) starts the profiler the first time ;
 * what was compiled before is forgotten then, V8 reports blocks only for code compiled after. Every covered
 * request takes what ran since the last take, in `res.coverage`.
 */
const COVERAGE_PREFIX = 'am-coverage/';
const COVERED_IN_STACK = /am-coverage\/[^/\s]+\/[^/\s]+\//g;
const COVERAGE_IDLE_STOP_MS = 5 * 60 * 1000;
const coverage = { session: null, active: false, starting: null, sessionIds: new Set(), idleTimer: null, bodyOffset: -1, epoch: 0 };

function coverageAvailable() {
    if (process.versions.bun) return false;
    try {
        return typeof require('node:inspector').Session === 'function';
    } catch (e) {
        return false;
    }
}

function coverageUnavailableReason() {
    if (process.versions.bun) return 'Code coverage needs a Node.js sandbox : this sandbox runs on Bun, which has no V8 profiler.';
    return 'Code coverage is not available in this runtime : the inspector module is missing.';
}

function coveragePost(method, params) {
    return new Promise((resolve, reject) => {
        if (!coverage.session) return reject(new Error('No profiler session.'));
        coverage.session.post(method, params || {}, (err, result) => (err ? reject(err) : resolve(result)));
    });
}

/** What `new Function(params, body)` puts in front of the body : measured on a probe. */
function measureBodyOffset() {
    // eslint-disable-next-line no-new-func
    const probe = new Function('require', 'module', 'exports', '__filename', '__dirname', 'return 1;');
    const source = probe.toString();
    const bodyStart = source.indexOf('{\n');
    if (bodyStart === -1) return -1;
    return 1 + bodyStart + 2;
}

/** Everything of the accounts compiled before the profiler : compiled again with it on. */
function forgetCompiledCode() {
    compiledFunctions.clear();
    for (const key of Object.keys(require.cache)) {
        if (!key.startsWith(TEMP)) continue;
        const removed = require.cache[key];
        delete require.cache[key];
        for (const parentKey of Object.keys(require.cache)) {
            const children = require.cache[parentKey] && require.cache[parentKey].children;
            const at = children ? children.indexOf(removed) : -1;
            if (at >= 0) children.splice(at, 1);
        }
    }
}

async function startCoverage() {
    const inspector = require('node:inspector');
    const session = new inspector.Session();
    session.connect();
    coverage.session = session;
    try {
        await coveragePost('Profiler.enable');
        await coveragePost('Profiler.startPreciseCoverage', { callCount: true, detailed: true });
    } catch (e) {
        try {
            session.disconnect();
        } catch (err) {
            // gone already.
        }
        coverage.session = null;
        throw e;
    }
    forgetCompiledCode();
    coverage.epoch += 1;
    coverage.bodyOffset = measureBodyOffset();
    coverage.active = true;
    // The files of the utility classes are written again, for this session.
    writtenAdmins.clear();
}

function touchCoverage() {
    if (coverage.idleTimer) clearTimeout(coverage.idleTimer);
    coverage.idleTimer = setTimeout(() => stopCoverage().then(), COVERAGE_IDLE_STOP_MS);
    if (coverage.idleTimer.unref) coverage.idleTimer.unref();
}

async function ensureCoverage(sessionId) {
    if (!coverageAvailable()) return false;
    coverage.sessionIds.add(sessionId);
    touchCoverage();
    if (coverage.active) return true;
    if (!coverage.starting) coverage.starting = startCoverage().finally(() => { coverage.starting = null; });
    await coverage.starting;
    return coverage.active;
}

async function stopCoverage() {
    if (coverage.idleTimer) clearTimeout(coverage.idleTimer);
    coverage.idleTimer = null;
    coverage.sessionIds.clear();
    if (!coverage.active) return;
    coverage.active = false;
    try {
        await coveragePost('Profiler.stopPreciseCoverage');
        await coveragePost('Profiler.disable');
    } catch (e) {
        // the session is going away anyway.
    }
    try {
        if (coverage.session) coverage.session.disconnect();
    } catch (e) {
        // gone already.
    }
    coverage.session = null;
}

/** The url a script compiled while a session is on gets : the category and the hash of its code (`scriptUrl`). */
function scriptUrlOf(category, code, fileName) {
    let hash = 0;
    for (let i = 0; i < (code || '').length; i++) {
        hash = ((hash << 5) - hash) + code.charCodeAt(i);
        hash |= 0;
    }
    return `${COVERAGE_PREFIX}${category}/${Math.abs(hash)}/${fileName || MAIN_SANDBOX_FILE}`;
}

function isUtilityClassUrl(url) {
    let filePath = url || '';
    if (filePath.startsWith('file://')) {
        try {
            filePath = decodeURIComponent(filePath.slice('file://'.length));
        } catch (e) {
            return false;
        }
    }
    return filePath.startsWith(TEMP + path.sep) || filePath.startsWith(TEMP + '/');
}

/** What ran since the last take, only the scripts of the accounts (`take`). */
async function takeCoverage() {
    const taken = { bodyOffset: coverage.bodyOffset, tempDir: TEMP, scripts: [] };
    if (!coverage.active) return taken;
    const { result } = await coveragePost('Profiler.takePreciseCoverage');
    for (const script of result || []) {
        const url = script.url || '';
        if (!url.startsWith(COVERAGE_PREFIX) && !isUtilityClassUrl(url)) continue;
        taken.scripts.push({
            url,
            functions: (script.functions || []).map(fn => ({
                name: fn.functionName || '',
                block: !!fn.isBlockCoverage,
                ranges: (fn.ranges || []).map(range => [range.startOffset, range.endOffset, range.count]),
            })),
        });
    }
    return taken;
}

function unavailableCoverage(reason) {
    return { bodyOffset: -1, tempDir: '', scripts: [], unavailable: reason };
}

async function startCoverageForRequest(sessionId, res) {
    try {
        if (!await ensureCoverage(sessionId)) res.coverage = unavailableCoverage(coverageUnavailableReason());
    } catch (e) {
        res.coverage = unavailableCoverage(`Unable to start the coverage profiler : ${(e && e.message) || e}`);
    }
}

async function takeCoverageOfRequest(req, res) {
    try {
        if (!res.coverage) res.coverage = await takeCoverage();
    } catch (e) {
        res.coverage = unavailableCoverage(`Unable to read the coverage : ${(e && e.message) || e}`);
    }
    if (req.coverage && req.coverage.end) {
        coverage.sessionIds.delete(req.coverage.sessionId);
        if (!coverage.sessionIds.size) {
            try {
                await stopCoverage();
            } catch (e) {
                // stopped anyway.
            }
        }
    }
}

// ───────────────────────────────────────── g ─────────────────────────────────────────

/** One object for all the code of this process (`g.shared`). */
const sharedSpace = {};

const pendingCalls = new Map(); // id of a call → { resolve, reject, res }
let callSequence = 0;

function callBackend(context, api, args) {
    if (context.native) return callAgent(context, api, args);
    return new Promise((resolve, reject) => {
        const id = ++callSequence;
        pendingCalls.set(id, { resolve, reject, res: context.res });
        try {
            send({ t: 'call', id, run: context.id, api, args: enc(args) });
        } catch (e) {
            pendingCalls.delete(id);
            reject(e);
        }
    });
}

const agentCalls = new Map(); // number of a call the agent answers → { resolve, reject, context }
let agentCallSequence = 0;

/**
 * A call of `g.sys` the agent answers in this process : a function of the addon, no frame. What it is called with and
 * what it answers are the texts a frame would carry, so the values are the same either way. The answer comes back
 * through `agentAnswered`, under the number of the call.
 */
function callAgent(context, api, args) {
    return new Promise((resolve, reject) => {
        const id = ++agentCallSequence;
        agentCalls.set(id, { resolve, reject, context });
        try {
            if (!agent.call(context.peer.local, context.id, api, JSON.stringify(enc(args)), id)) throw new Error('The agent of this runner did not start.');
        } catch (e) {
            agentCalls.delete(id);
            reject(e);
        }
    });
}

/** The answer of a call the agent answered (`callAgent`). */
function agentAnswered(id, text) {
    const pending = agentCalls.get(id);
    if (!pending) return;
    agentCalls.delete(id);
    let answer;
    try {
        answer = JSON.parse(text);
    } catch (e) {
        pending.reject(e);
        return;
    }
    const { res } = pending.context;
    if (answer.logs && answer.logs.length && res && Array.isArray(res.logs)) res.logs.push(...answer.logs);
    if (answer.ok) pending.resolve(dec(answer.value));
    else pending.reject(errorsOfCall(dec(answer.errors)));
}

/**
 * What a call of `g.sys` which fails rejects with : the list of its errors, as ever, which says its reason the way code
 * asks any error for it (`e.message`, `${e}`) : the messages of the errors, one after the other. Neither is a key of the
 * list : it has the same items, and is the same JSON.
 */
function errorsOfCall(errors) {
    if (!Array.isArray(errors)) return errors;
    const reasonOf = error => {
        if (!error || typeof error !== 'object') return String(error);
        return typeof error.message === 'string' ? error.message : JSON.stringify(error);
    };
    const message = errors.map(reasonOf).join(' ; ');
    const hidden = value => ({ value, enumerable: false, configurable: true, writable: true });
    return Object.defineProperties(errors, { message: hidden(message), toString: hidden(() => message) });
}

const DB_METHODS = ['getAll', 'query', 'getById', 'saveSingleOrMultiple', 'masterSave', 'arrayOperations', 'updateById', 'updateMany',
    'replaceById', 'removeById', 'removeByQuery', 'aggregate', 'count', 'distinct', 'distinctQuery'];
const SYSTEM_METHODS = ['encrypt', 'decrypt', 'hash', 'getSecret', 'callExternalApi', 'getToken', 'executeQuery', 'getTableMeta',
    'createIndexes', 'dropIndexes', 'getIndexes', 'applyRecordedChanges', 'getLock', 'releaseLock', 'verifySignature', 'emitEvent',
    'emitEventWS', 'isValidDataForTable', 'isValidDataForCustomAPI', 'isValidConnectionString'];
const CACHE_METHODS = ['getKey', 'setKey', 'removeKey', 'resetCacheDB', 'resetCacheCustomApis', 'resetCacheSystemApis'];

/** The calls which hand their rows to a function of the code as they arrive. */
const STREAM_METHODS = ['getAllByStream', 'queryByStream'];
// Each method of `g.sys.db` with the names the backend knows its calls by : the method itself, and its twin for a
// table without a schema.
const namesOfDb = methods => methods.map(name => ({ name, call: `db.${name}`, gen: `${name}Gen`, genCall: `db.gen.${name}Gen` }));
const DB_NAMES = namesOfDb(DB_METHODS);
const STREAM_NAMES = namesOfDb(STREAM_METHODS);
const SYSTEM_NAMES = SYSTEM_METHODS.map(name => ({ name, call: `system.${name}` }));
const CACHE_NAMES = CACHE_METHODS.map(name => ({ name, call: `cache.${name}` }));
/** The functions which take rows, by the names the backend is given for them. */
const rowCallbacks = new Map();
let rowCallbackSequence = 0;

/** A method of `g.sys` by the name the backend knows its calls by. */
const methodOf = (context, name) => async (...args) => {
    // A lock is given back by its token : the lock getLock answered is sent as its token.
    if (name === 'system.releaseLock' && args[0] && typeof args[0] === 'object') args[0] = args[0].token;
    // What a mock which is a function gives is the answer, a promise as it is (`sgApiHit`). A call which asks for
    // the whole answer gets the mocked one whole : its data, or the errors of a mock which fails it.
    const answer = mockedOf(context, name, args);
    if (typeof answer !== 'undefined') return fullAskedOf(name, args) ? fullMockedAnswer(answer) : answer;
    return callBackend(context, name, args);
};

/** Inside a test case (or a custom API it runs) its mocks answer first. */
function mockedOf(context, name, args) {
    const testCase = context.req && context.req.testCase;
    if (!testCase) return undefined;
    const apiId = resolveMockMethod(name);
    return apiId ? mockedAnswer(apiId, mockArgsOf(name, args), testCase) : undefined;
}

/** A method which hands rows to a function : it stays here, the backend is told a name for it, and sends the rows for that name. */
const streamMethodOf = (context, name) => async (query, callback) => {
    const answer = await mockedOf(context, name, [query, callback]);
    if (typeof answer !== 'undefined') {
        if (Array.isArray(answer)) for (const item of answer) await callback(item);
        return;
    }
    const to = ++rowCallbackSequence;
    rowCallbacks.set(to, callback);
    try {
        await callBackend(context, name, [query, { $rows: to }]);
    } finally {
        rowCallbacks.delete(to);
    }
};

/**
 * An object whose methods are made when the code asks for them : `g.sys` has some dozens of them, most code calls one or two,
 * and making all of them was a sixth of the work of a small run. `names` : each with the name the code calls it by (`key`) and
 * what makes it (`make`, given the run). A method is the same function each time it is asked for. Whoever looks at the object
 * as a whole (copies it, lists its names, puts something in the place of a method) finds every one of them, in their order, as
 * if they had been made at once.
 */
function madeWhenAsked(names) {
    const makers = new Map(names.map(({ key, make }) => [key, make]));
    class Methods {
        #context;
        #isWhole = false;

        constructor(context) {
            this.#context = context;
        }

        /** The method of a name which was not asked for yet. */
        static one(methods, key) {
            const make = methods.#isWhole ? undefined : makers.get(key);
            return make === undefined ? undefined : (methods[key] = make(methods.#context));
        }

        /** The object with every method. */
        static whole(methods) {
            if (!methods.#isWhole) {
                for (const [key, make] of makers) {
                    const method = methods[key] === undefined ? make(methods.#context) : methods[key];
                    delete methods[key];
                    methods[key] = method;
                }
                methods.#isWhole = true;
            }
            return methods;
        }

        /** What prints an object (`console.log`) goes past `looks` to what is behind them : every method is there first. */
        [Symbol.for('nodejs.util.inspect.custom')]() {
            Reflect.ownKeys(this);
            return this;
        }
    }
    // Whoever asks what it is hears that it is a plain object, as it was when its methods were made at once.
    Object.defineProperty(Methods.prototype, 'constructor', { value: Object });
    const looks = {
        get(methods, key) {
            const method = methods[key];
            return method === undefined ? Methods.one(methods, key) : method;
        },
        has: (methods, key) => Reflect.has(Methods.whole(methods), key),
        ownKeys: methods => Reflect.ownKeys(Methods.whole(methods)),
        getOwnPropertyDescriptor: (methods, key) => Reflect.getOwnPropertyDescriptor(Methods.whole(methods), key),
        defineProperty: (methods, key, value) => Reflect.defineProperty(Methods.whole(methods), key, value),
        deleteProperty: (methods, key) => Reflect.deleteProperty(Methods.whole(methods), key),
        getPrototypeOf(methods) {
            const prototype = Reflect.getPrototypeOf(methods);
            return prototype === Methods.prototype ? Object.prototype : prototype;
        },
        // Nothing can be made in it any more, and it has to be in truth what it says it is (`Object.freeze`).
        preventExtensions(methods) {
            Methods.whole(methods);
            return Reflect.setPrototypeOf(methods, looks.getPrototypeOf(methods)) && Reflect.preventExtensions(methods);
        },
    };
    return context => new Proxy(new Methods(context), looks);
}

const genOf = madeWhenAsked([
    ...DB_NAMES.map(names => ({ key: names.gen, make: context => methodOf(context, names.genCall) })),
    ...STREAM_NAMES.map(names => ({ key: names.gen, make: context => streamMethodOf(context, names.genCall) })),
]);
const dbOf = madeWhenAsked([
    { key: 'gen', make: genOf },
    ...DB_NAMES.map(names => ({ key: names.name, make: context => methodOf(context, names.call) })),
    ...STREAM_NAMES.map(names => ({ key: names.name, make: context => streamMethodOf(context, names.call) })),
]);
const systemOf = madeWhenAsked(SYSTEM_NAMES.map(names => ({ key: names.name, make: context => methodOf(context, names.call) })));
const cacheOf = madeWhenAsked(CACHE_NAMES.map(names => ({ key: names.name, make: context => methodOf(context, names.call) })));
const testsOf = madeWhenAsked(Object.keys(testOf({}, '')).map(name => ({ key: name, make: context => testOf(context, context.admin)[name] })));

function sysOf(context) {
    return { db: dbOf(context), system: systemOf(context), cache: cacheOf(context), test: testsOf(context) };
}

function loggerOf(res) {
    const f = function() {
        const parts = [];
        for (const arg of arguments) {
            if (arg instanceof Error) {
                const err = JSON.parse(JSON.stringify(arg));
                if (err && err.stack) err.stack = err.stack.split('\n');
                parts.push(JSON.stringify(err, null, 4));
            } else if (typeof arg === 'object') parts.push(JSON.stringify(arg, null, 4));
            else parts.push(arg);
        }
        res.logs.push(parts.join(''));
    };
    return { debug: f, log: f, info: f, warn: f, error: f };
}

/**
 * `g.logger` of a run nobody keeps the logs of (`quiet`) : no request of the admin panel, and no entry in the logs of
 * the account. What the code logs is not written out then : a log nobody can read costs what it is written with.
 */
const logsNothing = () => {};
function quietLogger() {
    return { debug: logsNothing, log: logsNothing, info: logsNothing, warn: logsNothing, error: logsNothing };
}

function headerIsTrue(req, name) {
    return !!(req.headers && req.headers[name] && req.headers[name].toString().toLowerCase() === 'true');
}

function globalOf(context) {
    const { req, res } = context;
    // (A request which came in parts has them already : the ones which wait to be read are not read to see it.)
    if (!context.filled) {
        req.body = req.body || {};
        req.query = req.query || {};
        req.params = req.params || {};
        req.headers = req.headers || {};
    }
    // It stays what it is : the hooks which follow an API find what the API made there. (An output which came by
    // itself is at its place already, and is read when the code reads it.)
    if (!Object.prototype.hasOwnProperty.call(res, 'output')) res.output = undefined;
    res.shared = res.shared || {};
    res.headers = res.headers || {};
    res.errors = res.errors || [];
    res.warnings = res.warnings || [];
    res.logs = res.logs || []; // the logs of the hooks and of the code are one list.

    // An event which is tested gets what was sent as its data.
    if (req.params.tail === '/test--hook' && headerIsTrue(req, 'x-am-test-event')) {
        req.eventData = req.body;
        req.body = undefined;
    }
    // `g` is one plain object, the same kind for every run : the engine compiles the code of an account for the
    // objects it sees. (`g.sys` made only when the code reads it was tried, with functions which read and set it :
    // every run was slower, the ones which never read it too. What is made when it is read are its methods.)
    return { req, res, logger: context.quiet ? quietLogger() : loggerOf(res), sys: sysOf(context), shared: sharedSpace };
}

function lowerCaseKeys(object) {
    const lowered = {};
    for (const key of Object.keys(object)) lowered[key.toLowerCase()] = object[key];
    return lowered;
}

// ───────────────────────────────────────── a run ─────────────────────────────────────────

async function runCodes(context, admin, codes) {
    const { req, res } = context;
    context.admin = admin;
    const utilityClasses = utilityClassesOf.get(admin);
    const g = globalOf(context);
    // A covered request compiles its code with the profiler on, under the url the report knows it by : what was
    // compiled before is not used.
    const isCovered = !!(req.coverage && req.coverage.sessionId) && coverage.active;

    for (const codeToRun of codes) {
        const code = codeToRun.code;
        const cacheKey = codeToRun.codeHash && !isCovered ? `${admin}:${codeToRun.codeHash}` : undefined;
        let output;
        try {
            let main;
            if (cacheKey) {
                const compiled = compiledFunctions.get(cacheKey);
                if (compiled && compiled.code === code) main = compiled.main; // the hash is short : only for the same code.
            }
            if (!main) {
                const sourceFile = codeToRun.sourceFile || MAIN_SANDBOX_FILE;
                main = compile(admin, code, isCovered ? scriptUrlOf(codeToRun.apiCategory, code, sourceFile) : sourceFile);
                if (cacheKey) {
                    if (compiledFunctions.size >= COMPILED_FUNCTIONS_MAX && !compiledFunctions.has(cacheKey)) {
                        let drop = Math.ceil(COMPILED_FUNCTIONS_MAX / 10);
                        for (const key of compiledFunctions.keys()) {
                            compiledFunctions.delete(key);
                            if (--drop <= 0) break;
                        }
                    }
                    compiledFunctions.set(cacheKey, { admin, code, main });
                }
            }

            if (main instanceof Function) output = await main(g);
            else if (Array.isArray(main)) {
                if (codeToRun.apiCategory === 'AM_TEST_CASE') output = await runTestCaseFile(g, context, main, codeToRun, utilityClasses);
            } else {
                // What the code exports is the answer : its functions as their text.
                output = JSON.parse(JSON.stringify(main, (key, value) => {
                    if (value instanceof Function) {
                        const text = value.toString();
                        return { code: text, hash: hashCode(text) };
                    }
                    return value;
                }));
            }
        } catch (e) {
            throw withOriginalLines(e, codeToRun, utilityClasses, false);
        }

        if (typeof output !== 'undefined') {
            res.output = output;
            res.isReturnByUser = true;
            // What a hook returns is the answer : nothing else runs.
            if (req.stopExecutionOnReturn && !codeToRun.doNotReturnOnOutput) {
                res.returnEvenIfOutputIsGenerated = true;
                return;
            }
        }
        if (res.errors && res.errors.length) { // `g.res.errors = [e]`
            throw withOriginalLines(cloneError(res.errors, false), codeToRun, utilityClasses, false);
        }
        if (res.headers && typeof res.headers === 'object' && !Array.isArray(res.headers)) res.headers = lowerCaseKeys(res.headers);
    }
}

function hashCode(text) {
    let hash = 0;
    if (!text || text.length === 0) return hash.toString();
    for (let i = 0; i < text.length; i++) {
        hash = ((hash << 5) - hash) + text.charCodeAt(i);
        hash |= 0;
    }
    return hash.toString();
}

/** The code which was sent with a number (`ref`) : it is sent once, and named by its number from then on. */
const codesByNumber = new Map();
const CODES_BY_NUMBER_MAX = 20000;

/** The pieces of a run which come by their number get their code back. `false` when one of them is not here. */
function codesOf(peer, codes) {
    for (const codeToRun of codes) {
        if (codeToRun.ref === undefined) continue;
        const key = peer.local ? `a${codeToRun.ref}` : codeToRun.ref;
        if (codeToRun.code !== undefined) {
            if (codesByNumber.size >= CODES_BY_NUMBER_MAX) {
                let drop = CODES_BY_NUMBER_MAX / 10;
                for (const old of codesByNumber.keys()) {
                    codesByNumber.delete(old);
                    if (--drop <= 0) break;
                }
            }
            codesByNumber.set(key, { code: codeToRun.code, codeSourceMap: codeToRun.codeSourceMap });
            continue;
        }
        const kept = codesByNumber.get(key);
        if (!kept) return false;
        codeToRun.code = kept.code;
        if (kept.codeSourceMap !== undefined) codeToRun.codeSourceMap = kept.codeSourceMap;
    }
    return true;
}

/**
 * `output` of a `g.res` whose text came by itself : read when the code reads it for the first time. What it says of
 * itself afterwards : whether the code read or set it.
 */
function lazyOutputOf(res, text, plain) {
    const state = { touched: false, value: undefined };
    const read = () => {
        if (!state.touched) {
            state.touched = true;
            state.value = plain ? JSON.parse(text) : dec(JSON.parse(text));
        }
        return state.value;
    };
    state.get = read;
    // At the place the backend gave it among the names of `g.res`.
    Object.defineProperty(res, 'output', {
        enumerable: true,
        configurable: true,
        get: read,
        set(value) {
            // Through an object made after `g.res`, that object gets the value.
            if (this !== res) {
                Object.defineProperty(this, 'output', { value, writable: true, enumerable: true, configurable: true });
                return;
            }
            state.touched = true;
            state.value = value;
        },
    });
    return state;
}

// ── A request in parts : its long parts are read when the code reads them.

/** Where a request keeps what is known of its parts (`before` of its run) while some of them were not read yet. */
const PARTS = Symbol('am.parts');
/** The parts of a request the runner makes when they are missing (`globalOf`). */
const FILLED = ['body', 'query', 'params', 'headers'];
/** A part which is an object or a list of at least this many bytes is read when the code reads it. */
const LAZY_FROM = 64;
/** The parts the runner itself looks at for every run (`globalOf`) : they are read at once. */
const NEVER_LAZY = new Set(['params']);
/** A part nobody read or set yet. */
const UNREAD = Symbol('am.unread');
/** A part which has to be written out again to see whether the code changed it. */
const WRITTEN_OUT = Symbol('am.written-out');
/** What reads and sets a part of that name which was not read yet : the same for every request, by name. */
const lazyParts = new Map();

function lazyPartOf(name) {
    let described = lazyParts.get(name);
    if (described !== undefined) return described;
    // Where the part was among the parts of the last request which asked : requests of one kind have it at one place.
    let last = 0;
    const slotIn = before => {
        if (before.names[last] !== name) last = before.names.indexOf(name);
        return last;
    };
    described = {
        enumerable: true,
        configurable: true,
        get() {
            const before = this[PARTS];
            const slot = slotIn(before);
            let value = before.values[slot];
            if (value === UNREAD) {
                const text = textBefore(before, slot);
                value = before.values[slot] = before.plain ? JSON.parse(text) : dec(JSON.parse(text));
                before.unread -= 1;
            }
            return value;
        },
        set(value) {
            const before = this[PARTS];
            // Through an object made of the request, that object gets the value.
            if (this !== before.req) {
                Object.defineProperty(this, name, { value, writable: true, enumerable: true, configurable: true });
                return;
            }
            // A request the code froze takes no value, as any object which is frozen.
            if (Object.isFrozen(this)) throw new TypeError(`Cannot assign to read only property '${name}' of object '#<Object>'`);
            const slot = slotIn(before);
            if (before.values[slot] === UNREAD) before.unread -= 1;
            before.values[slot] = value;
        },
    };
    lazyParts.set(name, described);
    return described;
}

/** Where a part was among the parts its request came with : most are where they were among the names of the request. */
function slotBefore(before, key, at) {
    return before.names[at] === key ? at : before.names.indexOf(key);
}

/** The text a part of a request came as, in a run in parts. */
function textBefore(before, slot) {
    let text = before.texts[slot];
    if (text === undefined) text = before.texts[slot] = sliceOf(before, before.from[slot], before.to[slot]);
    return text;
}

/** A piece of the frame of a run in parts, by its place : of its text, else of its bytes ([`messageOf`]). */
function sliceOf(frame, from, to) {
    return frame.text === undefined ? frame.bytes.toString('utf8', from, to) : frame.text.slice(from, to);
}

/** What a part which is `true`, `false`, `null`, `{}` or `[]` is : most parts of most requests, and nothing has to be read. */
function plainly(text) {
    switch (text) {
        case 'true':
            return true;
        case 'false':
            return false;
        case 'null':
            return null;
        case '{}':
            return {};
        case '[]':
            return [];
        default:
            return undefined;
    }
}

/** Whether a part which was read when the run began is sure to be what it was, without writing it out again. */
function isAsItWas(value, was) {
    if (value !== was) return false;
    if (typeof value !== 'object' || value === null) return true;
    // One which says itself what it is as JSON (a date) can have become another one, with no key which tells.
    if (typeof value.toJSON === 'function') return false;
    // The very object, which was empty when it came, is empty still.
    for (const _ in value) return false;
    return !Array.isArray(value) || value.length === 0;
}

/**
 * Whether a part of a request is still what the backend gave, unread : the code neither read it, set it nor put
 * something else in its place (`Object.defineProperty`).
 */
function isUnread(req, before, key, slot) {
    if (slot < 0 || before.unread === 0 || before.values[slot] !== UNREAD) return false;
    const described = Object.getOwnPropertyDescriptor(req, key);
    const lazy = lazyParts.get(key);
    return described !== undefined && lazy !== undefined && described.get === lazy.get;
}

/** Whether `output` of `g.res` is still what the backend gave, unread : the code neither read it, set it nor replaced it. */
function untouchedOutput(res, lazyOutput) {
    if (lazyOutput === undefined || lazyOutput.touched) return false;
    const described = Object.getOwnPropertyDescriptor(res, 'output');
    return described !== undefined && described.get === lazyOutput.get;
}

/**
 * `g.res` as JSON, without its `output` : what `JSON.stringify` writes of an object without that key, key by key.
 */
function withoutOutput(res) {
    const members = [];
    for (const key of Object.keys(res)) {
        if (key === 'output') continue;
        const written = JSON.stringify(res[key]);
        if (written !== undefined) members.push(`${JSON.stringify(key)}:${written}`);
    }
    return `{${members.join(',')}}`;
}

async function run(message, peer) {
    const admin = String(message.admin);
    let req;
    let res;
    let before;
    let lazyOutput;
    try {
        // The code which comes with a number is kept under it whatever becomes of this run : it is not sent again.
        const complete = codesOf(peer, message.codes || []);
        if (message.classes) {
            forget(admin);
            const classes = new Map();
            for (const utilityClass of message.classes) classes.set(`${utilityClass.folderPath || ''}${utilityClass.name}`, utilityClass);
            utilityClassesOf.set(admin, classes);
            if (message.classesVersion !== undefined) utilityClassesVersionOf.set(admin, message.classesVersion);
        } else if (message.classesVersion !== undefined && utilityClassesVersionOf.get(admin) !== message.classesVersion) {
            // The classes of the account are not here as they are now : the backend sends them with the job.
            peer.send({ t: 'done', id: message.id, missing: 'classes' });
            return;
        }
        // A piece of code which was named by its number and is not kept here any more : the backend sends it again.
        if (!complete) {
            peer.send({ t: 'done', id: message.id, missing: 'code' });
            return;
        }
        // A plain run gets the request as JSON has it : a date is a text there.
        res = (message.plain ? message.res : dec(message.res)) || {};
        if (message.parts) {
            // A run in parts : each part of the request is read by itself, and its text is kept. When the code is
            // done a part is held against its own text : nothing is written twice, or read again, to find out what
            // the code changed.
            const { parts } = message;
            let at = message.at;
            req = {};
            const count = parts.length >> 1;
            // What is known of each part : its name, where its text is, and the text once it was read.
            before = { names: new Array(count), from: new Array(count), to: new Array(count), texts: new Array(count), values: new Array(count), came: new Array(count), text: message.text, bytes: message.bytes, plain: message.plain === true, unread: 0, req };
            for (let slot = 0; slot < count; slot++) {
                const name = parts[2 * slot];
                const end = at + parts[2 * slot + 1];
                before.names[slot] = name;
                before.from[slot] = at;
                before.to[slot] = end;
                // A long object or list is read when the code reads it : most code never looks at the headers of its
                // request, or at who calls. Anything else is read at once.
                const first = message.text === undefined ? message.bytes[at] : message.text.charCodeAt(at);
                if (end - at >= LAZY_FROM && (first === 0x7b || first === 0x5b) && !NEVER_LAZY.has(name)) {
                    Object.defineProperty(req, name, lazyPartOf(name));
                    before.values[slot] = UNREAD;
                    before.came[slot] = WRITTEN_OUT;
                    before.unread += 1;
                } else {
                    const text = sliceOf(message, at, end);
                    before.texts[slot] = text;
                    let value = end - at <= 5 ? plainly(text) : undefined;
                    if (value === undefined) value = before.plain ? JSON.parse(text) : dec(JSON.parse(text));
                    // What is empty or no object can be held against itself when the code is done : the others are written out.
                    before.came[slot] = isAsItWas(value, value) ? value : WRITTEN_OUT;
                    req[name] = value;
                }
                at = end;
            }
            if (before.unread !== 0) Object.defineProperty(req, PARTS, { value: before, writable: false, enumerable: false, configurable: false });
            // What `globalOf` fills when it is missing is filled here, without reading a part which is there to see
            // that it is : a part which waits to be read is an object or a list.
            before.filled = true;
            for (const name of FILLED) {
                const slot = before.names.indexOf(name);
                if (slot < 0 || before.values[slot] !== UNREAD) req[name] = req[name] || {};
            }
            // What the API made, for the hooks which follow it : read when the code reads it. A hook which leaves it
            // alone never reads it, and it is not written back.
            if (message.output !== undefined) lazyOutput = lazyOutputOf(res, sliceOf(message, at, at + message.output), message.plain);
        } else {
            req = (message.plain ? message.req : dec(message.req)) || {};
            // Only what the code changed of the request goes back. A plain request is written once as it came : most
            // code leaves it alone, and then it is the same text when the code is done.
            if (message.plain) before = JSON.stringify(req);
            else before = new Map(Object.keys(req).map(key => [key, JSON.stringify(enc(req[key]))]));
        }
        // The agent answers the calls of the code itself : of the runs it started, and of the ones of the backend
        // which say so (`category`, which only a backend whose agent started names).
        const native = peer.local || (attached && message.category !== undefined);
        const context = { id: message.id, req, res, peer, native, quiet: message.quiet === true, filled: !!(before && before.filled) };
        const coverageSessionId = req.coverage && req.coverage.sessionId;
        try {
            if (coverageSessionId) await startCoverageForRequest(coverageSessionId, res);
            await runCodes(context, admin, message.codes || []);
        } catch (e) {
            res.errors = handleSandboxError(e);
        } finally {
            if (coverageSessionId) await takeCoverageOfRequest(req, res);
        }
    } catch (e) {
        res = res || {};
        res.errors = handleSandboxError(e);
    }

    let changed = {};
    let answer;
    // A plain run is answered with the texts JSON writes : they are written once, not read and written again.
    let changedText;
    let answerText;
    try {
        // An output of the API the code never read is what it was : it is not read now to be written back.
        const sameOutput = untouchedOutput(res, lazyOutput) && typeof res.toJSON !== 'function';
        if (message.plain) {
            // As JSON writes it : what can not be written (it refers to itself, a BigInt) is found here.
            if (before && before.texts) {
                // A run in parts : a part goes back when it is not the text it came as. A text the backend wrote
                // another way than JSON writes the same value here is written again that way, once, to be sure.
                const parts = [];
                const keys = Object.keys(req || {});
                for (let i = 0; i < keys.length; i++) {
                    const key = keys[i];
                    const slot = slotBefore(before, key, i);
                    // A part nobody read is what it was.
                    if (slot >= 0 && isUnread(req, before, key, slot)) continue;
                    const value = req[key];
                    if (slot >= 0 && isAsItWas(value, before.came[slot])) continue;
                    const now = JSON.stringify(value);
                    if (now === undefined) continue;
                    const was = slot < 0 ? undefined : textBefore(before, slot);
                    if (was === now || (was !== undefined && JSON.stringify(JSON.parse(was)) === now)) continue;
                    parts.push(`${JSON.stringify(key)}:${now}`);
                }
                changedText = parts.length === 0 ? '{}' : `{${parts.join(',')}}`;
            } else if (typeof before === 'string' && JSON.stringify(req) === before) changedText = '{}';
            else {
                // The code changed the request : each part of it which is not what it was goes back.
                const was = typeof before === 'string' ? JSON.parse(before) : undefined;
                const parts = [];
                for (const key of Object.keys(req || {})) {
                    const now = JSON.stringify(req[key]);
                    if (now !== undefined && (!was || JSON.stringify(was[key]) !== now)) parts.push(`${JSON.stringify(key)}:${now}`);
                }
                changedText = `{${parts.join(',')}}`;
            }
            if (sameOutput) answerText = withoutOutput(res);
            // Bytes which are the output (a picture a proxy of files sends) are written as a run which is not plain
            // writes them : plain JSON has nothing which stands for them, and a `Buffer` writes itself as a list.
            else if (isBytes(res.output)) answerText = JSON.stringify(Object.assign({}, res, { output: enc(res.output) }));
            else answerText = JSON.stringify(res);
        } else {
            const inParts = !!(before && before.texts);
            const keys = Object.keys(req || {});
            for (let i = 0; i < keys.length; i++) {
                const key = keys[i];
                // A part nobody read is what it was.
                if (inParts) {
                    const slot = slotBefore(before, key, i);
                    if (isUnread(req, before, key, slot) || (slot >= 0 && isAsItWas(req[key], before.came[slot]))) continue;
                }
                const now = enc(req[key]);
                if (inParts) {
                    const written = JSON.stringify(now);
                    const slot = slotBefore(before, key, i);
                    const was = slot < 0 ? undefined : textBefore(before, slot);
                    if (was === written || (was !== undefined && JSON.stringify(enc(dec(JSON.parse(was)))) === written)) continue;
                    changed[key] = now;
                } else if (!before || before.get(key) !== JSON.stringify(now)) changed[key] = now;
            }
            // An output nobody made is no output : as JSON it would not be there either. Neither is one the code
            // never read : the backend has it.
            let left = res;
            if (sameOutput) {
                left = {};
                for (const key of Object.keys(res)) if (key !== 'output') left[key] = res[key];
            } else if (res && res.output === undefined) {
                left = { ...res };
                delete left.output;
            }
            answer = enc(left);
        }
    } catch (e) {
        // What the code left behind can not be written (it refers to itself) : that is its error.
        changed = {};
        changedText = '{}';
        const left = { errors: handleSandboxError(e), logs: Array.isArray(res.logs) ? res.logs.filter(log => typeof log === 'string') : [] };
        if (message.plain) answerText = JSON.stringify(left);
        else answer = enc(left);
    }
    if (message.plain) peer.sendText(`{"t":"done","id":${message.id},"req":${changedText},"res":${answerText},"plain":true}`);
    else peer.send({ t: 'done', id: message.id, req: changed, res: answer, plain: false });
}

// ───────────────────────────────────────── what the backend asks of the runner ─────────────────────────────────────────

/** Reads bytes as the text they are, and throws for bytes which are no text (UTF-8). */
const textOfBytes = new TextDecoder('utf-8', { fatal: true });

/**
 * The body of an answer, as it is handed over : the text it is, or the Base64 of its bytes when they are no text
 * (a picture, a PDF, a text of another character set). Nothing of it is lost on the way.
 */
function bodyOfAnswer(bytes) {
    try {
        return { body: textOfBytes.decode(bytes) };
    } catch (e) {
        return { body: '', bodyBase64: bytes.toString('base64') };
    }
}

/**
 * A request of HTTP, sent from here : the machines the code reaches are the ones of its sandbox. The body of the
 * request is a text, or the bytes its Base64 says (`bodyBase64`) ; the body of the answer comes back as it came
 * (`bodyOfAnswer`).
 */
async function httpRequest(of) {
    const { method, url, headers, timeout } = of;
    const body = typeof of.bodyBase64 === 'string' ? Buffer.from(of.bodyBase64, 'base64') : of.body;
    let undici;
    try {
        undici = requireInstalled('undici');
    } catch (e) {
        undici = undefined;
    }
    if (undici && typeof undici.request === 'function') {
        const answer = await undici.request(url, { method, headers, body, headersTimeout: timeout, bodyTimeout: timeout });
        return { statusCode: answer.statusCode, headers: answer.headers, trailers: answer.trailers || {}, ...bodyOfAnswer(Buffer.from(await answer.body.arrayBuffer())) };
    }
    // Without the package : what the runtime itself has. A request which reads takes no body there.
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), timeout);
    try {
        const reads = method === 'GET' || method === 'HEAD';
        const answer = await fetch(url, { method, headers, body: reads ? undefined : body, signal: controller.signal, redirect: 'manual' });
        const answerHeaders = {};
        for (const [name, value] of answer.headers) answerHeaders[name] = value;
        // `fetch` unpacks a body which came compressed, and leaves the header which says that it was : `unpacked`
        // says that nothing is left to undo.
        return { statusCode: answer.status, headers: answerHeaders, trailers: {}, ...bodyOfAnswer(Buffer.from(await answer.arrayBuffer())), unpacked: true };
    } finally {
        clearTimeout(timer);
    }
}

/** `require` of code which belongs to no file of an account : `types`, and what is installed. */
function plainRequire(moduleName) {
    if (moduleName === 'types' || moduleName === TYPES_OF_BEFORE) return require(typesPath);
    return requireInstalled(moduleName);
}

/** The functions of the schemas which were compiled : `file:hash` → { code, made }. */
const schemaFunctions = new Map();

/**
 * What the text of a function of a schema makes (`validatorFun`, `conversionFun`, `defaultFun`). A schema keeps its
 * functions as their text : nothing around them is there any more, they see `require` and what every script sees.
 */
function schemaFunctionOf(of) {
    const key = `${of.file}:${of.hash}`;
    const kept = schemaFunctions.get(key);
    if (kept && kept.code === of.code) return kept.made; // the hash is short : only for the same text.
    const module = { exports: {} };
    // eslint-disable-next-line no-new-func
    const make = new Function('require', 'module', 'exports', '__filename', '__dirname', `return ${of.code}\n//# sourceURL=${sourceUrlOf(of.file)}`);
    const made = make(plainRequire, module, module.exports, of.file, process.cwd());
    if (schemaFunctions.size >= COMPILED_FUNCTIONS_MAX && !schemaFunctions.has(key)) {
        let drop = Math.ceil(COMPILED_FUNCTIONS_MAX / 10);
        for (const old of schemaFunctions.keys()) {
            schemaFunctions.delete(old);
            if (--drop <= 0) break;
        }
    }
    schemaFunctions.set(key, { code: of.code, made });
    return made;
}

/** Whether a value is an object the code made with `{}` : a row, whose columns can be told apart. */
function isPlainObject(value) {
    if (value === null || typeof value !== 'object') return false;
    const prototype = Object.getPrototypeOf(value);
    return prototype === Object.prototype || prototype === null;
}

/**
 * Calls a function of a schema with a value of a row and the row (`lone` : with the row only). Answers what it
 * returned and what it did to the row : the columns it changed, and the ones it removed. What it threw is no error
 * of the runner : its message is the answer.
 */
async function callSchemaFunction(of) {
    const row = of.data;
    const columns = isPlainObject(row);
    // The row as it was, column by column : only what the function changed goes back.
    const before = columns ? new Map(Object.keys(row).map(key => [key, JSON.stringify(enc(row[key]))])) : undefined;
    let output;
    try {
        const made = schemaFunctionOf(of);
        if (typeof made !== 'function') throw new TypeError(`${of.name} is not a function`);
        output = await (of.lone ? made(row) : made(of.value, row));
    } catch (e) {
        // `e.message` of whatever was thrown, as it is : nothing for a text, and for what has no message.
        return { threw: true, message: e.message };
    }
    const answer = { output };
    if (!columns) return answer;
    let changed;
    for (const key of Object.keys(row)) {
        if (before.get(key) === JSON.stringify(enc(row[key]))) continue;
        changed = changed || {};
        changed[key] = row[key];
    }
    if (changed) answer.changed = changed;
    const removed = [...before.keys()].filter(key => !Object.prototype.hasOwnProperty.call(row, key));
    if (removed.length) answer.removed = removed;
    return answer;
}

/**
 * Calls of functions of schemas which came together (the rows of one request are converted side by side) : one
 * after the other, in their order. A call which fails as a whole says so in its place; the others are made.
 */
async function callSchemaFunctions(of) {
    const answers = [];
    for (const call of of.calls) {
        try {
            answers.push(await callSchemaFunction(call));
        } catch (e) {
            const failed = { message: (e && e.message !== undefined) ? String(e.message) : String(e) };
            if (e && typeof e.stack === 'string') failed.stack = e.stack;
            answers.push({ failed });
        }
    }
    return answers;
}

/** The folders of packages which never hold declarations the code editors need (`SFileUtils.skipDirs`). */
const SKIPPED_FOLDERS = new Set([
    'node_modules', '__tests__', '__mocks__', '__fixtures__', 'test', 'tests', 'testing', 'spec', 'specs', 'fixture',
    'fixtures', 'example', 'examples', 'demo', 'demos', 'doc', 'docs', 'documentation', 'website', 'site', 'script',
    'scripts', 'tool', 'tools', 'bin', 'coverage', '.nyc_output', '.git', '.github', '.gitlab', '.vscode', '.idea', 'bench',
    'benchmark', 'benchmarks', 'assets', 'images', 'img', 'media', 'ts3.1-typings', 'ts4.8',
]);

/** What was read for a list of packages : the packages of a sandbox do not change while it runs. */
const typesRead = new Map();

/** The name of a file for the code editors : `file:///node_modules/<what follows the first node_modules>`. */
function editorPathOf(filePath) {
    return 'file:///node_modules' + (filePath.split('node_modules')[1] || '').split(path.sep).join('/');
}

/** The files of a folder, and of the folders in it, whose names end with one of `extArr` (`_scanMonaco`). */
async function readTypesOfFolder(folder, extArr, files) {
    let entries;
    try {
        entries = await fs.promises.readdir(folder, { withFileTypes: true });
    } catch (e) {
        return;
    }
    const reading = [];
    const folders = [];
    for (const entry of entries) {
        if (entry.isDirectory()) {
            if (!SKIPPED_FOLDERS.has(entry.name)) folders.push(path.join(folder, entry.name));
        } else if (entry.isFile() && entry.name !== 'package.json' && extArr.some(ext => entry.name.endsWith(ext))) {
            const filePath = path.join(folder, entry.name);
            reading.push(fs.promises.readFile(filePath, { encoding: 'utf8' }).then(content => { files[editorPathOf(filePath)] = content; }));
        }
    }
    await Promise.all(reading);
    await Promise.all(folders.map(inner => readTypesOfFolder(inner, extArr, files)));
}

/**
 * The declarations of the packages of the account, for the code editors of the admin panel
 * (`getCommonTypesFromContainer`) : `of.directories` is `[{ path, extArr }]`, a package and the endings of its files
 * to read. A package is read from the folder its `package.json` names in `types` (or `typings`).
 */
async function readTypes(of) {
    const directories = (of && of.directories) || [];
    const key = JSON.stringify(directories);
    if (typesRead.has(key)) return typesRead.get(key);
    const files = {};
    for (const dir of directories) {
        const folder = path.join(process.cwd(), 'node_modules', dir.path);
        let scanRoot = folder;
        if (dir.extArr.includes('package.json')) {
            const packageJsonPath = path.join(folder, 'package.json');
            try {
                const raw = await fs.promises.readFile(packageJsonPath, { encoding: 'utf8' });
                files[editorPathOf(packageJsonPath)] = raw;
                const pkg = JSON.parse(raw);
                const typesEntry = pkg.types || pkg.typings;
                if (typesEntry) {
                    const resolved = path.resolve(folder, typesEntry);
                    try {
                        const stat = await fs.promises.stat(resolved);
                        scanRoot = stat.isDirectory() ? resolved : path.dirname(resolved);
                    } catch (e) { /* the declared path is missing : the whole package is read */ }
                }
            } catch (e) { /* no package.json, or one which is no JSON : the whole package is read */ }
        }
        await readTypesOfFolder(scanRoot, dir.extArr, files);
    }
    typesRead.set(key, files);
    return files;
}

async function ask(message, peer) {
    try {
        const of = dec(message.of);
        let value;
        if (message.what === 'http') value = await httpRequest(of);
        else if (message.what === 'function') value = await callSchemaFunction(of);
        else if (message.what === 'functions') value = await callSchemaFunctions(of);
        else if (message.what === 'types') value = await readTypes(of);
        else if (message.what === 'rows') {
            // Rows of a call which hands them over as they arrive : each goes to the function of the code, one
            // after the other.
            const callbackObjectSinkForStream = rowCallbacks.get(of.to);
            for (const row of of.rows) await callbackObjectSinkForStream(row);
        } else throw new Error(`This runner does not know how to do '${message.what}'.`);
        peer.send({ t: 'told', id: message.id, ok: true, value: enc(value) });
    } catch (e) {
        // What the code throws as a list of errors is that list, anything else an error of the language.
        if (Array.isArray(e)) peer.send({ t: 'told', id: message.id, ok: false, errors: enc(e) });
        else {
            const exception = { message: (e && e.message !== undefined) ? String(e.message) : String(e) };
            if (e && typeof e.stack === 'string') exception.stack = e.stack;
            peer.send({ t: 'told', id: message.id, ok: false, exception: enc(exception) });
        }
    }
}

/** What runs this runner and its version : `node v22.17.0`, `bun 1.4.2`, `deno 2.9.9`. */
function runtimeOf() {
    if (process.versions && process.versions.bun) return `bun ${process.versions.bun}`;
    if (process.versions && process.versions.deno) return `deno ${process.versions.deno}`;
    return `node ${process.version}`;
}

/** The agent of this runner (`agent.node` next to this file), when the image has it : Node.js, Bun and Deno load it. */
function loadAgent() {
    const file = process.env.AM_AGENT_ADDON || path.join(ASSETS, 'agent.node');
    if (!fs.existsSync(file)) return null;
    try {
        return require(file);
    } catch (e) {
        writeError(`[runner] the agent could not be loaded : ${e && e.message}\n`);
        return null;
    }
}

/**
 * Hands the input and the output over to the agent, before anything was read : the agent reads the frames of the
 * backend from now on, and hands this file the ones the code is to see. `false` for a runner without an agent, or
 * whose agent can not take them : it reads its input itself.
 */
function attachAgent() {
    if (!agent) return false;
    const fromBackend = text => receive(JSON.parse(text), toBackend);
    const fromAgent = text => receive(JSON.parse(text), toAgent);
    try {
        agent.attach(runtimeOf(), fromBackend, fromAgent, agentAnswered);
    } catch (e) {
        writeError(`[runner] the agent did not take the input : ${e && e.message}\n`);
        return false;
    }
    attached = true;
    return true;
}

/**
 * The message of a frame : JSON, or a run in parts (`=`, the length of its head as eight hex digits, the head, then
 * the texts of the parts). The parts of such a run are read where they are, when the run starts : in the text of the whole
 * frame (`text`, `at`), which is made once, when every letter of it is one byte ; else in its bytes (`bytes`, `at`), for the
 * lengths of the parts count bytes. A frame which is longer than the room (a large body) is read in its bytes too : its text
 * beside the ones of its parts would be most of what the run takes of the memory.
 */
function messageOf(bytes, from, to) {
    try {
        const isLong = to - from > ROOM_LENGTH;
        if (!isLong || bytes[from] !== 0x3d) {
            const text = bytes.toString('utf8', from, to);
            if (text.charCodeAt(0) !== 0x3d) return JSON.parse(text);
            if (text.length === to - from) {
                const headLength = parseInt(text.slice(1, 9), 16);
                const message = JSON.parse(text.slice(9, 9 + headLength));
                message.text = text;
                message.at = 9 + headLength;
                return message;
            }
        }
        // The room the frame was read into is read into again : it keeps bytes of its own. (A longer one never was in it.)
        const own = isLong ? bytes.subarray(from, to) : Buffer.from(bytes.subarray(from, to));
        const headLength = parseInt(own.toString('latin1', 1, 9), 16);
        const message = JSON.parse(own.toString('utf8', 9, 9 + headLength));
        message.bytes = own;
        message.at = 9 + headLength;
        return message;
    } catch (e) {
        writeError(`[runner] a frame which is no JSON : ${e.message}\n`);
        return undefined;
    }
}

function receive(message, peer) {
    switch (message.t) {
        case 'hello': {
            const hello = { t: 'hello', v: VERSION, runtime: runtimeOf(), refs: true, pid: process.pid };
            // The backend sends a runner which reads its own input every run in parts.
            if (!attached) hello.parts = true;
            // The backend starts the core of the agent of a runner which has one.
            if (!peer.local && attached) hello.agent = agent.build();
            peer.send(hello);
            break;
        }
        case 'run':
            run(message, peer).catch(e => {
                writeError(`[runner] ${e && e.stack}\n`);
                peer.send({ t: 'done', id: message.id, req: {}, res: enc({ errors: [{ code: 500, message: String(e && e.message) }] }) });
            });
            break;
        case 'result': {
            const pending = pendingCalls.get(message.id);
            if (!pending) break;
            pendingCalls.delete(message.id);
            if (Array.isArray(message.logs) && pending.res && Array.isArray(pending.res.logs)) pending.res.logs.push(...message.logs);
            if (message.ok) pending.resolve(dec(message.value));
            else pending.reject(errorsOfCall(dec(message.errors)));
            break;
        }
        case 'evict':
            forget(String(message.admin));
            break;
        case 'ask':
            ask(message, peer);
            break;
        default:
            writeError(`[runner] a message of an unknown kind : ${message.t}\n`);
    }
}

// What the code of an account leaves unhandled must not end the process of every account.
process.on('unhandledRejection', reason => writeError(`[runner] unhandled rejection : ${reason && reason.stack ? reason.stack : reason}\n`));
process.on('uncaughtException', error => writeError(`[runner] uncaught exception : ${error && error.stack ? error.stack : error}\n`));

// ───────────────────────────────────────── the input ─────────────────────────────────────────

agent = loadAgent();

/**
 * What reads the frames of the pipe as they arrive : `hear` is given each piece of the input, whose bytes are its own only
 * while it is called.
 */
function frameReader() {
    // What arrived and is not read yet : `buffered`, then the pieces which came after it. The pieces are joined to it
    // once the frame which waits is all there (`wanted` bytes, its length and itself) : a frame of hundreds of MiB (a
    // large body) arrives in thousands of pieces, and joining at each of them would copy what came so far each time.
    let buffered = null;
    let pieces = [];
    let arrived = 0;
    let wanted = 0;
    return chunk => {
        let bytes = chunk;
        if (arrived > 0) {
            pieces.push(Buffer.from(chunk));
            arrived += chunk.length;
            if (arrived < wanted) return;
            bytes = Buffer.concat(buffered === null ? pieces : [buffered, ...pieces], arrived);
            buffered = null;
            pieces = [];
        }
        wanted = 0;
        let at = 0;
        for (;;) {
            if (bytes.length - at < 4) break;
            const length = bytes.readUInt32BE(at);
            if (bytes.length - at < 4 + length) {
                wanted = 4 + length;
                break;
            }
            const message = messageOf(bytes, at + 4, at + 4 + length);
            at += 4 + length;
            if (message !== undefined) receive(message, toBackend);
        }
        arrived = bytes.length - at;
        if (arrived > 0) buffered = Buffer.from(bytes.subarray(at));
    };
}

/**
 * Reads the pipe with a socket of its own, into one room again and again : the stream of Node.js (`process.stdin`) makes a
 * buffer for each read, and its own work for a small frame is more than reading the frame. `false` for what is no socket and
 * no pipe, and for a runtime which has no such thing : the stream reads it then.
 */
function readsWithSocket(hear) {
    if (!WRITES_AT_ONCE) return false;
    try {
        const net = require('node:net');
        const room = Buffer.allocUnsafeSlow(ROOM_LENGTH);
        const input = new net.Socket({
            fd: INPUT,
            readable: true,
            writable: false,
            onread: {
                buffer: room,
                callback(size, buffer) {
                    hear(buffer.subarray(0, size));
                    return true;
                },
            },
        });
        // The backend is gone : nothing is left to do.
        input.on('end', () => process.exit(0));
        input.on('close', () => process.exit(0));
        input.on('error', () => process.exit(0));
        input.resume();
        return true;
    } catch (e) {
        return false;
    }
}

// A runner with an agent never reads its input : the agent does, from the first frame on.
if (!attachAgent()) {
    const hear = frameReader();
    if (!readsWithSocket(hear)) {
        process.stdin.on('data', hear);
        // The backend is gone : nothing is left to do.
        process.stdin.on('end', () => process.exit(0));
    }
}
