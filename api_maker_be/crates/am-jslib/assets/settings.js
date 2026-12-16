// The settings of an account in QuickJS (crates/am-jslib/src/settings.rs) : the code which describes something to
// API Maker and runs once, when it is saved. The Basic Info of a custom API or of a token generator, the settings of
// the APIs of a table or of a system API, a schema, a secret. What its module exports is what
// is kept : JSON, a function in it as its text (`{ code, hash }`). Run once in a new context, after `host.js`.
//
// Settings see what `host.js` gives (JavaScript itself, `require('types')`, `console`, the timers, `Buffer`,
// `process.env`, `crypto`) and the utility classes of their account which are written in TypeScript or JavaScript.
// The packages of npm, the other modules of Node.js, files, the network and `g.sys` are not here : settings describe,
// they do nothing. What is not here says so in words.
//
// The answer is the one `runner.js` of crates/am-sandbox gives for such code (`runCodes`, `handleSandboxError`,
// `withOriginalLines`) : the same value, and an error with the lines of the TypeScript it was thrown in.
(function () {
    'use strict';
    const g = globalThis;
    const { host, builtIn, inWordsOfV8 } = g.__amHost;
    delete g.__amHost;

    /** The name the settings are compiled under : the one the stack of an error names, as in a runner of JavaScript. */
    const MAIN_FILE = 'MainSandbox.ts';
    /** The lines the host puts before a piece of code it compiles (`settings.rs`, `module_of`). */
    const WRAPPER_LINES = 1;

    /** The source map of the settings which run, as JSON : empty for none. */
    let mainMap = '';

    // What marked code calls before every value it makes and before every statement (crates/am-tsc/src/marks.rs) :
    // it does nothing. The engine notes the place of a call, so what is thrown after a mark is said at the place of
    // that mark, where the engine alone would say the last call before it, lines away. Settings which threw are run
    // once more with such marks, only to say where.
    g.__amAt = function () {};

    // ───────────────────────────────────────── source maps ─────────────────────────────────────────

    const BASE64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
    const BASE64_VALUES = new Map([...BASE64].map((letter, index) => [letter, index]));

    // The mappings of a source map (version 3), by generated line : [generated column, original line, original column].
    function parseMappings(sourceMap) {
        const map = typeof sourceMap === 'string' ? JSON.parse(sourceMap) : sourceMap;
        const lines = [];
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

    const parsedSourceMaps = new Map(); // source map text → its mappings.
    /** Where a place of the compiled code is in the code as it was written : nothing for a place no mapping names. */
    function originalPositionFor(sourceMap, line, column) {
        const nothing = { line: null, column: null };
        if (!sourceMap) return nothing;
        let lines = parsedSourceMaps.get(sourceMap);
        if (!lines) {
            try {
                lines = parseMappings(sourceMap);
            } catch (e) {
                lines = [];
            }
            parsedSourceMaps.set(sourceMap, lines);
        }
        const segments = lines[line - 1];
        if (!segments || !segments.length) return nothing;
        let found;
        for (const segment of segments) {
            if (segment[0] > column) break;
            found = segment;
        }
        return found && found[1] !== null ? { line: found[1], column: found[2] } : nothing;
    }

    // ───────────────────────────────────────── utility classes ─────────────────────────────────────────

    /** The utility classes of the account which were asked for : name (`utils/Tax`) → its module. */
    const loaded = new Map();
    /** The source map of each utility class which ran, also of one which threw while it did : name → JSON. */
    const mapOf = new Map();

    /** The folder of a name : `utils/` of `utils/Tax`, nothing for a name without one. */
    function folderOf(name) {
        const at = name.lastIndexOf('/');
        return at < 0 ? '' : name.slice(0, at + 1);
    }

    /** What `require` names, as the name of a utility class : `./Round` asked from `utils/Tax` is `utils/Round`. */
    function nameOf(from, asked) {
        let name = asked;
        if (asked.startsWith('./') || asked.startsWith('../')) {
            const parts = folderOf(from).split('/').filter(Boolean);
            for (const part of asked.split('/')) {
                if (part === '.' || part === '') continue;
                if (part === '..') parts.pop();
                else parts.push(part);
            }
            name = parts.join('/');
        }
        return name.replace(/\.(js|ts)$/, '');
    }

    /**
     * `require` of the settings (`from` empty), or of the utility class `from` : `types`, a utility class of the
     * account written in TypeScript or JavaScript (run once, the first time it is asked for), and what of Node.js is
     * here. Anything else is said in words : settings have no packages of npm.
     */
    function requireFrom(from) {
        return function require(moduleName) {
            const asked = String(moduleName);
            if (asked === 'types' || asked === 'store-types') return builtIn(asked);
            const name = nameOf(from, asked);
            const kept = loaded.get(name);
            if (kept) return kept.exports;
            const given = host.module(name);
            if (given) {
                const module = { exports: {} };
                // Kept before it runs : two classes which ask for each other find what the other exported so far.
                loaded.set(name, module);
                mapOf.set(name, given.map || '');
                try {
                    given.make(requireFrom(name), module, module.exports, `${name}.js`, folderOf(name) || '/');
                } catch (e) {
                    loaded.delete(name);
                    throw e;
                }
                return module.exports;
            }
            const found = builtIn(asked);
            if (found !== undefined) return found;
            const error = new Error(
                `Cannot find module '${asked}' : settings are run by the server itself when they are saved, not in a sandbox. They have what JavaScript itself has, 'types', the utility classes of the account which are written in TypeScript or JavaScript, 'crypto', 'buffer' and 'util' : not the packages of npm, nor the other modules of Node.js.`
            );
            error.code = 'MODULE_NOT_FOUND';
            throw error;
        };
    }

    // ───────────────────────────────────────── errors ─────────────────────────────────────────

    /** A line of a stack of QuickJS : `    at name (file:line:column)`, and `    at file:line:column` of what does not compile. */
    const FRAME = /^\s*at (.*?) \((.*?):(\d+):(\d+)\)$/;
    const FRAME_OF_FILE = /^\s*at (.*?):(\d+):(\d+)$/;

    /**
     * The stack of an error as a runner of JavaScript answers it (`withOriginalLines`) : what the error says, then the
     * places of the code of the account it passed, each as the line of the TypeScript it was written in. The places of
     * what runs the settings are no business of the reader, nor anything below the last line of the settings
     * themselves.
     */
    function stackOf(e) {
        const said = typeof e.message === 'string' ? inWordsOfV8(e.message) : e.message;
        const head = said === undefined || said === '' ? String(e.name) : `${e.name}: ${said}`;
        const lines = [];
        let last = -1;
        for (const text of String(e.stack).split('\n')) {
            let found = FRAME.exec(text);
            let named = true;
            if (!found) {
                found = FRAME_OF_FILE.exec(text);
                named = false;
                if (!found) continue;
            }
            const file = named ? found[2] : found[1];
            const line = Number(named ? found[3] : found[2]);
            const column = Number(named ? found[4] : found[3]);
            let shown;
            let sourceMap;
            if (file === MAIN_FILE) {
                shown = MAIN_FILE;
                sourceMap = mainMap;
            } else if (file.endsWith('.js') && mapOf.has(file.slice(0, -3))) {
                shown = `${file.slice(0, -3)}.ts`;
                sourceMap = mapOf.get(file.slice(0, -3));
            } else continue;
            const written = Math.max(1, line - WRAPPER_LINES);
            const original = originalPositionFor(sourceMap, written, column);
            const at = original.line === null ? `${shown}:${written}:${column}` : `${shown}:${original.line}:${original.column}`;
            lines.push(named ? `    at ${found[1]} (${at})` : `    at ${at}`);
            if (file === MAIN_FILE) last = lines.length - 1;
        }
        return [head, ...(last >= 0 ? lines.slice(0, last + 1) : lines)].join('\n');
    }

    function isEmpty(value) {
        if (value === null || value === undefined) return true;
        if (typeof value === 'string' || Array.isArray(value)) return value.length === 0;
        if (typeof value === 'object') return Object.keys(value).length === 0;
        return true;
    }

    /**
     * Gives what is answered its stack. In V8 the stack of an error is a value of its own, which takes anything ; in
     * QuickJS it is read and set through `Error.prototype`, which takes a text only (anything else throws). So an error
     * gets a value of its own here, as it has one in V8 : not listed among its keys.
     */
    function setStack(target, stack) {
        if (target instanceof Error) Object.defineProperty(target, 'stack', { value: stack, writable: true, enumerable: false, configurable: true });
        else target.stack = stack;
    }

    /** `cloneError` of runner.js : what was thrown as an object which can be answered, an error with its stack ([`stackOf`]). */
    function cloneError(e, isFromArrayRecursive) {
        if (Array.isArray(e)) return e.map(item => cloneError(item, true));
        if (typeof e === 'string') {
            const error = new Error(e);
            setStack(error, undefined);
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
                    setStack(err, undefined);
                }
            }
        }
        if (isEmpty(err) && e && e.message) err = new Error(e.message);
        if (e instanceof Error) {
            // An error of the engine says what V8 says of the same, where the two say the same thing.
            if (err && typeof err.message === 'string') err.message = inWordsOfV8(err.message);
            if (typeof e.stack === 'string') setStack(err, stackOf(e));
        } else if (e && e.stack) setStack(err, e.stack);
        if (e && e.code) err.code = e.code;
        if (e && e.systemMessage) err.systemMessage = e.systemMessage;
        if (e && e.field) err.field = e.field;
        return err;
    }

    /** `handleSandboxError` of runner.js : what was thrown, as the errors of an answer. */
    function handleSandboxError(e) {
        if (Array.isArray(e)) return e;
        if (e && e.name === 'AssertionError') {
            if (e.stack && typeof e.stack === 'string') setStack(e, e.stack.split('\n'));
            return [{ code: 500, ...e }];
        }
        const text = (e && e.message) || (e !== null && e !== undefined ? e.toString() : undefined);
        const err = cloneError(e, false);
        let stack;
        if (err.stack && typeof err.stack === 'string') {
            stack = err.stack.split('\n');
            setStack(err, stack);
        }
        const error = {
            code: 500,
            message: typeof err.message !== 'undefined' ? err.message : (text || 'Error in code.'),
            stack,
        };
        if (err instanceof Error && isEmpty(stack)) error.value = err;
        return [error];
    }

    /** What settings threw, as the errors of the answer : the JSON of a list. */
    function errorsOf(e) {
        try {
            // An error is given its stack once, while it is one : what is answered is made of that.
            const text = JSON.stringify(handleSandboxError(e ? cloneError(e, false) : e));
            if (typeof text === 'string') return text;
        } catch (inner) {
            return JSON.stringify([{ code: 500, message: String(inner && inner.message !== undefined ? inner.message : inner) }]);
        }
        return JSON.stringify([{ code: 500, message: 'Error in code.' }]);
    }

    // ───────────────────────────────────────── the settings ─────────────────────────────────────────

    /** `String.prototype.hashCode` as API Maker has it : the name a function of a schema is compiled under. */
    function hashCode(text) {
        let hash = 0;
        if (!text || text.length === 0) return hash.toString();
        for (let i = 0; i < text.length; i++) {
            hash = ((hash << 5) - hash) + text.charCodeAt(i);
            hash |= 0;
        }
        return hash.toString();
    }

    /** `g.sys` of settings : it is there to be named, and says why it can not be called. */
    function noSys(path) {
        return new Proxy(function () {}, {
            get: (target, name) => (typeof name === 'symbol' || name === 'then' ? undefined : noSys(`${path}.${name}`)),
            apply: () => {
                throw new Error(`${path} can not be called from settings : settings describe an item, and the server runs them itself when they are saved, without a sandbox. They call no API.`);
            },
        });
    }

    /** `g` of settings which export a function : a request which asks nothing, and no API to call. */
    function globalOf() {
        const logs = [];
        const log = (...args) => {
            logs.push(args.map(arg => (typeof arg === 'object' ? JSON.stringify(arg, null, 4) : arg)).join(''));
        };
        return {
            req: { body: {}, params: {}, query: {}, headers: {} },
            res: { output: undefined, shared: {}, headers: {}, errors: [], warnings: [], logs },
            logger: { debug: log, log, info: log, warn: log, error: log },
            sys: noSys('g.sys'),
            shared: {},
        };
    }

    /**
     * Runs the settings and gives what they describe (`runCodes` of runner.js) : what their module exports, its
     * functions as their text. A module which exports a function is asked what that function returns.
     */
    async function describe(make) {
        // The place of the settings themselves in a stack reads `at fn (MainSandbox.ts:7:24)`, as in a runner of JavaScript.
        Object.defineProperty(make, 'name', { value: 'fn' });
        const module = { exports: {} };
        const main = make(requireFrom(''), module, module.exports, MAIN_FILE, '/');
        if (main instanceof Function) {
            const global = globalOf();
            const output = await main(global);
            if (global.res.errors && global.res.errors.length) throw global.res.errors; // `g.res.errors = [e]`
            return output;
        }
        // A list describes nothing (a file of test cases is one, and no settings).
        if (Array.isArray(main)) return undefined;
        return JSON.parse(JSON.stringify(main, (key, value) => {
            if (value instanceof Function) {
                const text = value.toString();
                return { code: text, hash: hashCode(text) };
            }
            return value;
        }));
    }

    /**
     * Runs the settings `make` holds (the code, compiled by the host under the name of its file) : `sourceMap` leads
     * back to the TypeScript. The host is told once they settled : what they describe as JSON (0), that they describe
     * nothing (3), or the errors of the answer as the JSON of a list (1).
     */
    g.__amDescribe = function (make, sourceMap) {
        mainMap = typeof sourceMap === 'string' ? sourceMap : '';
        let told = false;
        const tell = (kind, text) => {
            if (told) return;
            told = true;
            host.done(kind, text);
        };
        const failed = e => tell(1, errorsOf(e));
        describe(make).then(output => {
            let text;
            try {
                text = JSON.stringify(output);
            } catch (e) {
                // What can not be written as JSON (it holds itself) : that is its error.
                failed(e);
                return;
            }
            if (typeof text === 'string') tell(0, text);
            else tell(3, '');
        }, failed);
    };

    /** The settings did not compile : the host tells what the engine threw. */
    g.__amFailed = function (e, sourceMap) {
        mainMap = typeof sourceMap === 'string' ? sourceMap : '';
        host.done(1, errorsOf(e));
    };
})();
