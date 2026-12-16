// What code of an account finds when QuickJS runs it in the process of API Maker (crates/am-jslib/src/host.rs). Run
// once in a new context, before the file of who runs code there : `settings.js` (the settings of an account, in the
// server).
//
// Code sees what JavaScript itself has, `require('types')`, and the few things of Node.js such code uses : `console`,
// the timers, `Buffer`, `process.env`, `crypto` (random values, UUIDs, the usual hashes). The packages of npm and the
// other modules of Node.js are not here : who runs the code says so in its own words (`builtIn` answers nothing for
// them).
//
// What the next file needs of this one is left in `__amHost`, which that file takes away.
(function () {
    'use strict';
    const g = globalThis;
    if (typeof g.global === 'undefined') g.global = g;
    // What the engine has besides JavaScript itself, and the code is not told of : `Buffer` reads and writes base64
    // here, as the declarations of the editors say.
    for (const name of ['atob', 'btoa']) delete g[name];

    // What the host gives : taken here, and not left for the code to call.
    const host = { done: g.__amDone, print: g.__amPrint, random: g.__amRandom, hash: g.__amHash, types: g.__amTypes, env: g.__amEnv, module: g.__amModule };
    for (const name of ['__amDone', '__amPrint', '__amRandom', '__amHash', '__amTypes', '__amEnv', '__amModule']) delete g[name];

    const MAX_DEPTH = 200;

    // ───────────────────────────────────────── texts and bytes ─────────────────────────────────────────

    // UTF-8 only.
    if (typeof g.TextEncoder === 'undefined') {
        g.TextEncoder = class TextEncoder {
            get encoding() { return 'utf-8'; }
            encode(text = '') {
                const bytes = [];
                for (const char of String(text)) {
                    let code = char.codePointAt(0);
                    if (code >= 0xd800 && code <= 0xdfff) code = 0xfffd; // a lone surrogate
                    if (code < 0x80) bytes.push(code);
                    else if (code < 0x800) bytes.push(0xc0 | (code >> 6), 0x80 | (code & 63));
                    else if (code < 0x10000) bytes.push(0xe0 | (code >> 12), 0x80 | ((code >> 6) & 63), 0x80 | (code & 63));
                    else bytes.push(0xf0 | (code >> 18), 0x80 | ((code >> 12) & 63), 0x80 | ((code >> 6) & 63), 0x80 | (code & 63));
                }
                return new Uint8Array(bytes);
            }
        };
    }
    if (typeof g.TextDecoder === 'undefined') {
        g.TextDecoder = class TextDecoder {
            get encoding() { return 'utf-8'; }
            decode(input) {
                if (input === undefined) return '';
                const bytes = input instanceof Uint8Array ? input : new Uint8Array(input.buffer || input);
                let text = '';
                for (let at = 0; at < bytes.length;) {
                    const first = bytes[at];
                    const size = first < 0x80 ? 1 : first >= 0xf0 ? 4 : first >= 0xe0 ? 3 : first >= 0xc0 ? 2 : 0;
                    let code = size === 1 ? first : size === 2 ? first & 31 : size === 3 ? first & 15 : first & 7;
                    let ok = size > 0 && at + size <= bytes.length;
                    for (let next = 1; ok && next < size; next++) {
                        const byte = bytes[at + next];
                        if ((byte & 0xc0) !== 0x80) ok = false;
                        else code = (code << 6) | (byte & 63);
                    }
                    if (!ok) {
                        text += '�';
                        at += 1;
                        continue;
                    }
                    text += String.fromCodePoint(code);
                    at += size;
                }
                return text;
            }
        };
    }
    const utf8 = new g.TextEncoder();
    const fromUtf8 = new g.TextDecoder();

    const HEX = '0123456789abcdef';
    function toHex(bytes) {
        let text = '';
        for (let at = 0; at < bytes.length; at++) text += HEX[bytes[at] >> 4] + HEX[bytes[at] & 15];
        return text;
    }
    function ofHex(text) {
        // As Node.js : up to the first pair which is no pair of hexadecimal digits.
        const bytes = [];
        for (let at = 0; at + 1 < text.length; at += 2) {
            const byte = Number.parseInt(text.slice(at, at + 2), 16);
            if (Number.isNaN(byte) || !/^[0-9a-fA-F]{2}$/.test(text.slice(at, at + 2))) break;
            bytes.push(byte);
        }
        return bytes;
    }
    const BASE64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
    function toBase64(bytes, forUrl) {
        let text = '';
        for (let at = 0; at < bytes.length; at += 3) {
            const [a, b, c] = [bytes[at], bytes[at + 1], bytes[at + 2]];
            text += BASE64[a >> 2] + BASE64[((a & 3) << 4) | ((b || 0) >> 4)];
            text += at + 1 < bytes.length ? BASE64[((b & 15) << 2) | ((c || 0) >> 6)] : '=';
            text += at + 2 < bytes.length ? BASE64[c & 63] : '=';
        }
        return forUrl ? text.replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '') : text;
    }
    function ofBase64(text) {
        const bytes = [];
        let bits = 0;
        let held = 0;
        for (const char of String(text)) {
            const value = char === '-' ? 62 : char === '_' ? 63 : BASE64.indexOf(char);
            if (char === '=') break;
            if (value < 0) continue; // spaces and line breaks
            held = (held << 6) | value;
            bits += 6;
            if (bits >= 8) {
                bits -= 8;
                bytes.push((held >> bits) & 255);
            }
        }
        return bytes;
    }

    /** `Buffer` of Node.js, as far as such code needs it : bytes with their texts. */
    class Buffer extends Uint8Array {
        static from(value, encoding) {
            if (typeof value === 'string') {
                const named = String(encoding || 'utf8').toLowerCase();
                if (named === 'hex') return new Buffer(ofHex(value));
                if (named === 'base64' || named === 'base64url') return new Buffer(ofBase64(value));
                if (named === 'latin1' || named === 'binary' || named === 'ascii') return new Buffer(Array.from(value, char => char.charCodeAt(0) & 255));
                return new Buffer(utf8.encode(value));
            }
            if (value instanceof ArrayBuffer) return new Buffer(value);
            if (ArrayBuffer.isView(value)) return new Buffer(Array.from(new Uint8Array(value.buffer, value.byteOffset, value.byteLength)));
            if (value && typeof value.length === 'number') return new Buffer(Array.from(value, item => item & 255));
            throw new TypeError('The first argument must be of type string or an instance of Buffer, ArrayBuffer, or Array or an Array-like Object.');
        }

        static alloc(size, fill) {
            const made = new Buffer(size);
            if (fill !== undefined) made.fill(typeof fill === 'string' ? fill.charCodeAt(0) : fill);
            return made;
        }

        static isBuffer(value) {
            return value instanceof Buffer;
        }

        static byteLength(value, encoding) {
            return typeof value === 'string' ? Buffer.from(value, encoding).length : value.byteLength;
        }

        static concat(list) {
            const all = [];
            for (const part of list) for (let at = 0; at < part.length; at++) all.push(part[at]);
            return new Buffer(all);
        }

        toString(encoding, start, end) {
            const bytes = start === undefined && end === undefined ? this : this.subarray(start || 0, end === undefined ? this.length : end);
            const named = String(encoding || 'utf8').toLowerCase();
            if (named === 'hex') return toHex(bytes);
            if (named === 'base64') return toBase64(bytes, false);
            if (named === 'base64url') return toBase64(bytes, true);
            if (named === 'latin1' || named === 'binary') return Array.from(bytes, byte => String.fromCharCode(byte)).join('');
            if (named === 'ascii') return Array.from(bytes, byte => String.fromCharCode(byte & 127)).join('');
            return fromUtf8.decode(bytes);
        }

        equals(other) {
            if (!(other instanceof Uint8Array) || other.length !== this.length) return false;
            for (let at = 0; at < this.length; at++) if (this[at] !== other[at]) return false;
            return true;
        }

        toJSON() {
            return { type: 'Buffer', data: Array.from(this) };
        }
    }
    g.Buffer = Buffer;

    // ───────────────────────────────────────── values ─────────────────────────────────────────

    /** The id of a document of MongoDB, as the runner of JavaScript has it without the package `bson`. */
    class ObjectId {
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
    }

    // A value as JSON which says what it is (`enc` / `dec` of runner.js, crates/am-sandbox/src/value.rs) : `undefined`,
    // dates, regular expressions, bytes, numbers JSON has no text for and the ids of MongoDB are objects with the one
    // key `$am`.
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
        if (value instanceof Uint8Array) return { $am: 'b', v: toBase64(value, false) };
        if (typeof value._bsontype === 'string') {
            if (value._bsontype === 'ObjectId' || value._bsontype === 'ObjectID') return { $am: 'o', v: value.toString() };
            return { $am: 'x', k: value._bsontype, v: String(value) };
        }
        if (Array.isArray(value)) {
            const items = new Array(value.length);
            for (let i = 0; i < value.length; i++) items[i] = enc(value[i], depth + 1);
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
        for (const key of Object.keys(value)) {
            if (key === '$am') escape = true;
            object[key] = enc(value[key], depth + 1);
        }
        return escape ? { $am: 'w', v: object } : object;
    }

    function dec(value) {
        if (value === null || typeof value !== 'object') return value;
        if (Array.isArray(value)) {
            for (let i = 0; i < value.length; i++) value[i] = dec(value[i]);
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
                case 'w': {
                    const object = value.v;
                    for (const key of Object.keys(object)) object[key] = dec(object[key]);
                    return object;
                }
            }
        }
        for (const key of Object.keys(value)) value[key] = dec(value[key]);
        return value;
    }

    // Errors are written with what they hold (`stack`, `message`, what the code added), not as `{}` : as in the runner
    // of JavaScript.
    Object.defineProperty(Error.prototype, 'toJSON', {
        value: function () {
            const alt = {};
            for (const key of Object.getOwnPropertyNames(this)) alt[key] = this[key];
            return alt;
        },
        configurable: true,
        writable: true,
    });

    // ───────────────────────────────────────── what is printed ─────────────────────────────────────────

    /** A value as a person reads it, the way `console.log` of Node.js shows it (near enough to read a log). */
    function inspect(value, depth = 0, seen = []) {
        if (typeof value === 'string') return depth === 0 ? value : `'${value.replace(/\\/g, '\\\\').replace(/'/g, "\\'")}'`;
        if (typeof value === 'bigint') return `${value}n`;
        if (typeof value === 'function') return `[Function: ${value.name || '(anonymous)'}]`;
        if (typeof value === 'symbol') return value.toString();
        if (value === null || typeof value !== 'object') return String(value);
        if (value instanceof Error) return typeof value.stack === 'string' && value.stack ? `${value.name}: ${value.message}\n${value.stack}`.trimEnd() : `${value.name}: ${value.message}`;
        if (value instanceof Date) return Number.isNaN(value.getTime()) ? 'Invalid Date' : value.toISOString();
        if (value instanceof RegExp) return String(value);
        if (seen.includes(value)) return '[Circular *1]';
        if (depth > 3) return Array.isArray(value) ? '[Array]' : '[Object]';
        const inner = seen.concat([value]);
        if (value instanceof Uint8Array) return `<Buffer ${Array.from(value.subarray(0, 50), byte => HEX[byte >> 4] + HEX[byte & 15]).join(' ')}${value.length > 50 ? ' ...' : ''}>`;
        if (Array.isArray(value)) return value.length ? `[ ${value.map(item => inspect(item, depth + 1, inner)).join(', ')} ]` : '[]';
        if (value instanceof Map) return `Map(${value.size}) {${[...value].map(([key, item]) => ` ${inspect(key, depth + 1, inner)} => ${inspect(item, depth + 1, inner)}`).join(',')} }`;
        if (value instanceof Set) return `Set(${value.size}) {${[...value].map(item => ` ${inspect(item, depth + 1, inner)}`).join(',')} }`;
        const keys = Object.keys(value);
        if (!keys.length) return '{}';
        const named = key => (/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(key) ? key : inspect(key, 1));
        return `{ ${keys.map(key => `${named(key)}: ${inspect(value[key], depth + 1, inner)}`).join(', ')} }`;
    }

    /** `util.format` : the marks of a first text (`%s`, `%d`, `%j`, `%o`), then every other value. */
    function format(...args) {
        let rest = args;
        let text = '';
        if (typeof args[0] === 'string' && args.length > 1 && args[0].includes('%')) {
            let next = 1;
            text = args[0].replace(/%[sdifjoO%]/g, mark => {
                if (mark === '%%') return '%';
                if (next >= args.length) return mark;
                const value = args[next++];
                if (mark === '%s') return typeof value === 'string' ? value : inspect(value, 1);
                if (mark === '%d' || mark === '%i') return String(mark === '%i' ? Math.trunc(Number(value)) : Number(value));
                if (mark === '%f') return String(Number(value));
                if (mark === '%j') {
                    try {
                        return JSON.stringify(value);
                    } catch (e) {
                        return '[Circular]';
                    }
                }
                return inspect(value, 1);
            });
            rest = args.slice(next);
            if (!rest.length) return text;
            text += ' ';
        }
        return text + rest.map(value => inspect(value)).join(' ');
    }

    const print = (...args) => host.print(`${format(...args)}\n`);
    g.console = {
        log: print,
        info: print,
        warn: print,
        error: print,
        debug: print,
        trace: (...args) => {
            const trace = new Error(format(...args));
            trace.name = 'Trace';
            host.print(`${trace.name}: ${trace.message}\n${trace.stack || ''}\n`);
        },
        dir: value => host.print(`${inspect(value)}\n`),
        table: print,
    };

    // ───────────────────────────────────────── timers ─────────────────────────────────────────

    // The host runs what is due between the jobs of the promises (`__amTick`), and waits for the next one.
    const timers = new Map();
    let nextTimer = 1;
    const delayOf = delay => {
        const wanted = Number(delay);
        return Number.isFinite(wanted) && wanted > 0 ? wanted : 0;
    };
    g.setTimeout = function (run, delay, ...args) {
        const id = nextTimer++;
        timers.set(id, { at: Date.now() + delayOf(delay), run, args, every: 0 });
        return id;
    };
    g.setInterval = function (run, delay, ...args) {
        const id = nextTimer++;
        const every = Math.max(1, delayOf(delay));
        timers.set(id, { at: Date.now() + every, run, args, every });
        return id;
    };
    g.setImmediate = (run, ...args) => g.setTimeout(run, 0, ...args);
    g.clearTimeout = g.clearInterval = g.clearImmediate = id => {
        timers.delete(id);
    };
    if (typeof g.queueMicrotask === 'undefined') g.queueMicrotask = run => Promise.resolve().then(run);
    /** Runs the timers which are due : how many milliseconds until the next one, -1 when none waits. */
    g.__amTick = function () {
        const now = Date.now();
        const due = [];
        for (const [id, timer] of timers) if (timer.at <= now) due.push([id, timer]);
        due.sort((a, b) => a[1].at - b[1].at || a[0] - b[0]);
        for (const [id, timer] of due) {
            if (!timers.has(id)) continue; // cleared by a timer which ran before it
            if (timer.every) timer.at = now + timer.every;
            else timers.delete(id);
            try {
                if (typeof timer.run === 'function') timer.run(...timer.args);
            } catch (e) {
                host.print(`Uncaught ${inspect(e)}\n`);
            }
        }
        let wait = -1;
        const after = Date.now();
        for (const timer of timers.values()) {
            const left = Math.max(0, timer.at - after);
            if (wait < 0 || left < wait) wait = left;
        }
        return wait;
    };

    // ───────────────────────────────────────── what `require` gives ─────────────────────────────────────────

    function randomBytes(size) {
        const count = Math.trunc(Number(size));
        if (!(count >= 0) || count > 65536 * 16) throw new RangeError(`The value of "size" is out of range. Received ${size}`);
        const made = Buffer.from(host.random(count), 'hex');
        if (made.length !== count) throw new Error('The system gave no random bytes.');
        return made;
    }
    function getRandomValues(array) {
        if (!ArrayBuffer.isView(array) || array instanceof Float32Array || array instanceof Float64Array) throw new TypeError('The data argument must be an integer-type TypedArray');
        const bytes = new Uint8Array(array.buffer, array.byteOffset, array.byteLength);
        bytes.set(randomBytes(bytes.length));
        return array;
    }
    function randomUUID() {
        const bytes = randomBytes(16);
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        const hex = toHex(bytes);
        return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
    }
    function randomInt(min, max) {
        if (max === undefined) [min, max] = [0, min];
        const range = max - min;
        if (!Number.isSafeInteger(min) || !Number.isSafeInteger(max) || !(range > 0)) throw new RangeError('The value of "max" is out of range.');
        // Six bytes : a whole number below 2^48, without the lean of a remainder.
        const limit = 2 ** 48 - (2 ** 48 % range);
        for (;;) {
            const bytes = randomBytes(6);
            let value = 0;
            for (const byte of bytes) value = value * 256 + byte;
            if (value < limit) return min + (value % range);
        }
    }
    const bytesOf = (data, encoding) => (typeof data === 'string' ? Buffer.from(data, encoding) : Buffer.from(data));
    /** `crypto.createHash` / `crypto.createHmac` : what is given is kept, and hashed by the host at the end. */
    class Hash {
        constructor(algorithm, key) {
            this.algorithm = String(algorithm).toLowerCase().replace(/-/g, '');
            this.key = key;
            this.parts = [];
            // An algorithm the host does not have is said at once, as Node.js does.
            if (host.hash(this.algorithm, '', '', false) === '') throw new Error('Digest method not supported');
        }

        update(data, encoding) {
            this.parts.push(bytesOf(data, encoding));
            return this;
        }

        digest(encoding) {
            const keyed = this.key !== undefined;
            const made = Buffer.from(host.hash(this.algorithm, toHex(Buffer.concat(this.parts)), keyed ? toHex(this.key) : '', keyed), 'hex');
            return encoding && encoding !== 'buffer' ? made.toString(encoding) : made;
        }
    }
    const cryptoModule = {
        randomBytes,
        randomUUID,
        randomInt,
        getRandomValues,
        createHash: algorithm => new Hash(algorithm),
        createHmac: (algorithm, key) => new Hash(algorithm, bytesOf(key)),
    };
    g.crypto = { getRandomValues, randomUUID };
    cryptoModule.webcrypto = g.crypto;

    let env = {};
    try {
        env = JSON.parse(host.env || '{}');
    } catch (e) {
        env = {};
    }
    g.process = {
        env,
        platform: 'linux',
        version: 'quickjs',
        versions: { quickjs: '1' },
        cwd: () => '/',
        nextTick: (run, ...args) => g.queueMicrotask(() => run(...args)),
    };

    const utilModule = { format, inspect: value => inspect(value, 1), TextEncoder: g.TextEncoder, TextDecoder: g.TextDecoder };
    const bufferModule = { Buffer };

    let typesModule;
    /** The module `types` : the declarations of API Maker compiled, its enums (`types.js` of the runner of JavaScript). */
    function typesOf() {
        if (typesModule) return typesModule;
        const module = { exports: {} };
        // eslint-disable-next-line no-new-func
        new Function('exports', 'require', 'module', '__filename', '__dirname', host.types)(module.exports, builtIn, module, 'types.js', '/');
        typesModule = module.exports;
        return typesModule;
    }

    /**
     * What `require` gives here, whoever asks : `types` (and `store-types`, its name in code saved before), and what of
     * Node.js is here (`crypto`, `buffer`, `util`, with or without `node:`). Nothing (`undefined`) for any other name :
     * who runs the code says what is missing in its own words.
     */
    function builtIn(moduleName) {
        const name = String(moduleName);
        const plain = name.startsWith('node:') ? name.slice(5) : name;
        switch (plain) {
            case 'types':
            case 'store-types':
                return typesOf();
            case 'crypto':
                return cryptoModule;
            case 'buffer':
                return bufferModule;
            case 'util':
                return utilModule;
            default:
                return undefined;
        }
    }

    // ───────────────────────────────────────── the words of errors ─────────────────────────────────────────

    /** What QuickJS says of an error it throws itself, and what V8 says of the same : the ones which say the same thing. */
    const WORDS_OF_V8 = [
        [/^cannot read property '(.*)' of (undefined|null)$/, found => `Cannot read properties of ${found[2]} (reading '${found[1]}')`],
        [/^cannot set property '(.*)' of (undefined|null)$/, found => `Cannot set properties of ${found[2]} (setting '${found[1]}')`],
        [/^invalid array length$/, () => 'Invalid array length'],
        [/^Date value is NaN$/, () => 'Invalid time value'],
        [/^cannot convert symbol to string$/, () => 'Cannot convert a Symbol value to a string'],
    ];

    /**
     * The message of an error of the engine in the words of V8, which the answers of API Maker have in a runner of
     * JavaScript : reading a column of nothing is the one code meets most. Any other message is the one of QuickJS.
     */
    function inWordsOfV8(message) {
        if (typeof message !== 'string') return message;
        for (const [words, said] of WORDS_OF_V8) {
            const found = words.exec(message);
            if (found) return said(found);
        }
        return message;
    }

    /** The message of what was thrown, as a text : in the words of V8 for an error of the engine. */
    function messageOf(e) {
        if (!(e && e.message !== undefined)) return String(e);
        return String(e instanceof Error ? inWordsOfV8(e.message) : e.message);
    }

    g.__amHost = { host, enc, dec, inspect, builtIn, inWordsOfV8, messageOf };
})();
