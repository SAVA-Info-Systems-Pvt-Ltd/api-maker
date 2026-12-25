// Lean code of an account, run in the process of the server by QuickJS (crates/am-jslib/src/lean.rs).
//
// Lean code is code which needs nothing but what it is handed (`am_tsc::lean` says which code that is). It is run
// here the way `runner.js` of a sandbox of JavaScript runs it, on the same request, and leaves what that runner
// leaves : the parts of `g.req` it changed and `g.res`, as the texts JSON writes. Whenever that can not be said for
// sure, the run is **given up** (`GiveUp`) : nothing of it is used, and the code runs in its sandbox as before.
//
// What makes it sure :
// - The context holds JavaScript itself and nothing else : no `Date`, no timers, no `console`, no `process`, no
//   module but `types`. What JavaScript itself has is cut down to what the oldest Node.js of a sandbox has
//   (`lean_builtins.json`), and what the engines answer differently gives the run up when it is called (the words
//   and the order of a place, the mathematics library of the machine, the text of a function, a comparison of `sort`
//   which is no number).
// - Nothing can be changed : everything the code reaches which outlives a run is frozen (JavaScript itself, the
//   module `types`, what the code declares at its top, and the parts of a request which are kept from one run to
//   the next : `closedOf`). Lean code is strict code, where a write which is refused throws, and what is thrown by
//   the engine gives the run up : lean code has no `try`, and a promise which hands what the engine threw to a
//   function of the code gives the run up as well.
// - What the code throws itself (a list of errors, an object) becomes the errors of the answer exactly as in the
//   runner : `isEmpty`, `cloneError`, `handleSandboxError`, `lowerCaseKeys` and `loggerOf` below are the ones of
//   `runner.js` (strict code, as this file is), and give the run up where those would make an error of the engine
//   (its stack is the engine's).
//
// An expression which gives a function : called once per context with what the host gives (`config`, and `part`,
// which reads a part of the request of the run which goes on), it gives `load`, `run`, `deliver` and `take`.
(function (config, part) {
    'use strict';

    // ─────────────────────── as in runner.js : these stay as they are there ───────────────────────

    /**
     * A run which is given up : `why` is for the log of the server. The run is given up from the moment one is made,
     * whatever becomes of it : a function of the code which takes what a promise was refused with does not undo it.
     */
    let givenUp;
    function GiveUp(why) {
        this.why = why;
        if (givenUp === undefined) givenUp = String(why);
    }
    const ErrorOfEngine = Error;

    function isEmpty(value) {
        if (value === null || value === undefined) return true;
        if (typeof value === 'string' || Array.isArray(value)) return value.length === 0;
        if (typeof value === 'object') return Object.keys(value).length === 0;
        return true;
    }

    function cloneError(e, isFromArrayRecursive) {
        if (Array.isArray(e)) return e.map(item => cloneError(item, true));
        // The runner makes an error of a text which was thrown : its stack is the engine's.
        if (typeof e === 'string') throw new GiveUp('a text was thrown');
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
                if (er instanceof GiveUp) throw er;
                if (typeof e === 'number' || typeof e === 'boolean') err = { message: e };
                else if (e === null || typeof e === 'undefined') err = { message: e };
                else throw new GiveUp('what was thrown can not be written');
            }
        }
        if (isEmpty(err) && e && e.message) throw new GiveUp('what was thrown is written as nothing');
        if (e && e.stack) err.stack = e.stack;
        if (e && e.code) err.code = e.code;
        if (e && e.systemMessage) err.systemMessage = e.systemMessage;
        if (e && e.field) err.field = e.field;
        return err;
    }

    function handleSandboxError(e) {
        if (Array.isArray(e)) return e;
        if (e && e.name === 'AssertionError') {
            if (e.stack && typeof e.stack === 'string') e.stack = e.stack.split('\n');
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
        if (err instanceof ErrorOfEngine && isEmpty(stack)) error.value = err;
        return [error];
    }

    function lowerCaseKeys(object) {
        const lowered = {};
        for (const key of Object.keys(object)) lowered[key.toLowerCase()] = object[key];
        return lowered;
    }

    function loggerOf(res) {
        const f = function() {
            const parts = [];
            for (const arg of arguments) {
                // The runner writes an error with its stack.
                if (arg instanceof ErrorOfEngine) throw new GiveUp('an error was logged');
                else if (typeof arg === 'object') parts.push(JSON.stringify(arg, null, 4));
                else parts.push(arg);
            }
            res.logs.push(parts.join(''));
        };
        return { debug: f, log: f, info: f, warn: f, error: f };
    }

    return (function () {
        const global = globalThis;
        const MakeFunction = Function;
        const ownKeys = Reflect.ownKeys;
        const { defineProperty, getOwnPropertyDescriptor, getPrototypeOf, freeze, keys, isExtensible } = Object;
        const { parse, stringify } = JSON;
        const DateOfEngine = Date;
        const PromiseOfEngine = Promise;
        const numberIsFinite = Number.isFinite;
        const numberIsNaN = Number.isNaN;
        const hasOwn = (object, key) => Object.prototype.hasOwnProperty.call(object, key);
        const refuse = why => {
            throw new GiveUp(why);
        };

        // ───────────────────────────── the module `types` ─────────────────────────────

        const typesModule = { exports: {} };
        new MakeFunction('exports', 'require', 'module', '__filename', '__dirname', config.types)(
            typesModule.exports, name => refuse(`the module types asks for '${name}'`), typesModule, 'types.js', '/',
        );
        const types = typesModule.exports;

        // ───────────────────────────── JavaScript itself, cut down ─────────────────────────────

        // Of every thing JavaScript is made of : only what the oldest Node.js of a sandbox has by the same name.
        const builtins = parse(config.builtins).things;
        const nameOf = key => (typeof key === 'symbol' ? `@@${String(key.description).replace(/^Symbol\./, '')}` : key);
        const things = config.intrinsics(config.globals);
        const reached = [];
        const left = [];
        for (const [name, reach] of things) {
            const thing = reach();
            if (thing === undefined || thing === null) continue;
            reached.push(thing);
            const known = new Set(builtins[name] || []);
            for (const key of ownKeys(thing)) {
                if (known.has(nameOf(key))) continue;
                // What can not be taken away is said to the host : a test holds that there is none.
                if (!delete thing[key]) left.push(`${name}.${nameOf(key)}`);
            }
        }

        // What the engines answer differently gives a run up when it is called.
        const gives_up = (object, names, of) => {
            for (const name of names) {
                if (!object || !hasOwn(object, name)) continue;
                const refused = function () {
                    refuse(`${of}.${name}`);
                };
                defineProperty(object, name, { value: refused, writable: false, enumerable: false, configurable: false });
            }
        };
        // The words and the order of a place : QuickJS has none.
        gives_up(String.prototype, ['localeCompare', 'normalize', 'toLocaleLowerCase', 'toLocaleUpperCase'], 'String.prototype');
        for (const [of, prototype] of [['Object', Object.prototype], ['Array', Array.prototype], ['Number', Number.prototype], ['BigInt', BigInt.prototype]]) {
            gives_up(prototype, ['toLocaleString'], `${of}.prototype`);
        }
        // The mathematics library of the machine : its last digit is its own. Rounding, the square root and what
        // compares are the same everywhere.
        gives_up(Math, ['sin', 'cos', 'tan', 'asin', 'acos', 'atan', 'atan2', 'sinh', 'cosh', 'tanh', 'asinh', 'acosh', 'atanh', 'exp', 'expm1', 'log', 'log1p', 'log2', 'log10', 'pow', 'cbrt', 'hypot'], 'Math');
        // The text of a function is written by the engine.
        gives_up(getPrototypeOf(function () {}), ['toString'], 'Function.prototype');
        // An error written as JSON holds its stack (`Error.prototype.toJSON` of the runner).
        defineProperty(ErrorOfEngine.prototype, 'toJSON', { value: () => refuse('an error was written'), writable: false, enumerable: false, configurable: false });
        // No code is made of text : what makes functions is not reached through a function.
        for (const kind of [function () {}, async function () {}, function* () {}, async function* () {}]) {
            defineProperty(getPrototypeOf(kind), 'constructor', { value: undefined, writable: false, enumerable: false, configurable: false });
        }
        // A comparison which gives no number sorts as the engine likes : with numbers every engine sorts alike.
        const sort = Array.prototype.sort;
        defineProperty(Array.prototype, 'sort', {
            value: function sort_(compare) {
                if (typeof compare !== 'function') return sort.call(this, compare);
                return sort.call(this, (a, b) => {
                    const order = compare(a, b);
                    if (typeof order !== 'number' || order !== order) refuse('a comparison of sort which is no number');
                    return order;
                });
            },
            writable: false,
            enumerable: false,
            configurable: false,
        });
        // What the engine threw itself is worded by the engine. Lean code has no `try` ; a promise is the other way to
        // take what was thrown (`then`, and `catch`, `finally`, `allSettled` and `any`, which all ask `then`) : the
        // run is given up when what is handed over that way is an error of the engine.
        const then = Promise.prototype.then;
        defineProperty(Promise.prototype, 'then', {
            value: function then_(fulfilled, refused) {
                if (typeof refused !== 'function') return then.call(this, fulfilled, refused);
                return then.call(this, fulfilled, reason => {
                    if (reason instanceof ErrorOfEngine && givenUp === undefined) givenUp = 'the engine threw';
                    return refused(reason);
                });
            },
            writable: false,
            enumerable: false,
            configurable: false,
        });
        // How a thing is made of is the engine's own : it holds less than the engine of a sandbox, and the parts of a
        // request are read and set by functions here.
        gives_up(Object, ['getOwnPropertyDescriptor', 'getOwnPropertyDescriptors', 'getOwnPropertyNames', 'getOwnPropertySymbols'], 'Object');
        gives_up(Object.prototype, ['__lookupGetter__', '__lookupSetter__', '__defineGetter__', '__defineSetter__'], 'Object.prototype');
        // What code declares at its top is frozen here, and is not in a sandbox : who asks is not told.
        gives_up(Object, ['isFrozen', 'isSealed', 'isExtensible'], 'Object');
        // The dates of what `g.sys` answers. What a date says in the time of a place is the machine's (its time zone,
        // and how the engine knows it) : that gives a run up. The moment itself and what it is in UTC are the same
        // everywhere. And what makes dates is not reached through one : it reads the clock.
        gives_up(DateOfEngine.prototype, ['getDate', 'getDay', 'getFullYear', 'getHours', 'getMilliseconds', 'getMinutes', 'getMonth', 'getSeconds', 'getTimezoneOffset', 'getYear',
            'setDate', 'setFullYear', 'setHours', 'setMilliseconds', 'setMinutes', 'setMonth', 'setSeconds', 'setYear',
            'toDateString', 'toGMTString', 'toLocaleDateString', 'toLocaleString', 'toLocaleTimeString', 'toString', 'toTimeString', 'toUTCString'], 'Date.prototype');
        defineProperty(DateOfEngine.prototype, 'constructor', { get: () => refuse('Date.prototype.constructor'), enumerable: false, configurable: false });
        // A run which asks `g.sys` is run again with what it was answered : chance would not come out the same.
        let replayed = false;
        const random = Math.random;
        defineProperty(Math, 'random', {
            value: () => {
                if (replayed) refuse('Math.random');
                // What the run leaves is no longer a matter of what it was handed : its host remembers it for no other.
                run.touched |= UNKNOWN;
                return random();
            },
            writable: false,
            enumerable: false,
            configurable: false,
        });

        // What lean code may name stays, everything else of the engine goes.
        for (const name of ownKeys(global)) {
            if (typeof name === 'string' && config.globals.includes(name)) continue;
            if (!delete global[name]) left.push(`globalThis.${nameOf(name)}`);
        }

        // ───────────────────────────── nothing can be changed ─────────────────────────────

        /** Freezes a thing and everything reached from it : what it holds, what it is made after, what reads and writes for it. */
        const frozen = new Set();
        function harden(root) {
            const waiting = [root];
            while (waiting.length) {
                const thing = waiting.pop();
                if ((typeof thing !== 'object' && typeof thing !== 'function') || thing === null || frozen.has(thing)) continue;
                frozen.add(thing);
                freeze(thing);
                waiting.push(getPrototypeOf(thing));
                for (const key of ownKeys(thing)) {
                    const held = getOwnPropertyDescriptor(thing, key);
                    if ('value' in held) waiting.push(held.value);
                    else waiting.push(held.get, held.set);
                }
            }
        }
        for (const thing of reached) harden(thing);
        harden(global);
        harden(types);
        // The parts of `types` are behind functions which read them.
        for (const name of keys(types)) harden(types[name]);

        // ───────────────────────────── the code ─────────────────────────────

        /** The code which was loaded : its id → what it gives, a function. */
        const codes = new Map();
        const requireOf = name => (name === 'types' || name === 'store-types' ? types : refuse(`the code asks require for '${name}'`));

        /**
         * Loads a piece of code : `source` is its JavaScript, `top` the names it declares at its top (what they hold
         * never changes once it is loaded). Throws for code which can not be loaded here : it is not lean.
         */
        function load(id, source, top) {
            const module = { exports: {} };
            // A line break before the end : the last line of the code can be a comment.
            const make = new MakeFunction('require', 'module', 'exports', '__filename', '__dirname', '__amTop', `${source}\n;__amTop([${top}]);\nreturn module.exports;`);
            const main = make(requireOf, module, module.exports, 'MainSandbox.ts', '/', values => values.forEach(harden));
            if (typeof main !== 'function') throw new ErrorOfEngine('what the code gives is no function');
            codes.set(id, main);
        }

        // The lines of the stack of an error as the account wrote them (`withOriginalLines` of the runner) : what was
        // thrown has no stack here, or the run is given up.
        function withOriginalLines(e, hasMap, isFromArrayRecursive) {
            if (!hasMap) return e;
            if (!e) return e;
            const err = cloneError(e, isFromArrayRecursive);
            if (Array.isArray(err)) return err.map(item => withOriginalLines(item, hasMap, true));
            if (!err.stack || typeof err.stack !== 'string') return err;
            return refuse('what was thrown has a stack');
        }

        const logsNothing = () => {};
        // Who logs when nobody keeps the logs : one for every run (`quietLogger` of the runner).
        const QUIET = freeze({ debug: logsNothing, log: logsNothing, info: logsNothing, warn: logsNothing, error: logsNothing });
        const define = (object, key, value) => defineProperty(object, key, { value, writable: true, enumerable: true, configurable: true });
        const create = Object.create;
        const ObjectPrototype = Object.prototype;

        // ───────────────────────────── a run ─────────────────────────────

        // A run follows `run` and `runCodes` of the runner step by step, without their functions : those are async
        // functions, and what an async function does between two waits is done here by a plain function, at the same
        // turn of the jobs of the promises. The turns are the same on purpose : code which starts something and
        // does not wait for it finds what it left at the very moment it would in a sandbox.
        //   runner                                  here
        //   run() … await runCodes()                `start`
        //     runCodes() … output = await main(g)   `advance` calls `main(g)` and waits a turn for what it gives
        //     … the rest of the loop                `given`, one turn later ; then the next piece
        //   run() goes on, one turn after runCodes  `finish`, one turn after the last piece
        //
        // Code which makes no promise (`am_tsc::lean::Lean::makes_no_promise` : nothing in it waits, and the function
        // it gives is loaded without its `async`) has nothing which could find one order of things or another : a
        // run of such code (`run.sync`) goes through the same steps without the turns, and is over when `start`
        // returns.

        /** The run which goes on : one at a time in an engine, and the same object for every one of them. */
        const run = { on: false, sync: false, req: null, res: null, g: null, values: null, texts: null, firsts: null, closed: 0, touched: 0, said: null, shape: null, bare: false, asks: false, ids: false, calls: null, marks: null, handedAt: -1, logged: null, answered: 0, quiet: false, logger: undefined, pieces: null, at: 0, untouched: 0, failure: undefined };
        const then0 = then;
        const resolved = Promise.resolve.bind(Promise);
        const TURN = resolved();
        const isArray = Array.isArray;

        // ───────────────────────────── the request, part by part ─────────────────────────────

        // `g.req` is an object whose parts are read and set by functions. A part which is an object or a list is read
        // from the host the first time the code reads it : most code reads a few parts of its request, and none of
        // the others is read, written or compared for it. What a run read and set is kept beside the object
        // (`run.values`), never in it : so one object serves every run of the requests of one form, and nothing is
        // made or looked through per part.
        //
        // The parts are there for good : none can be taken away or made a property of another kind (the engine
        // throws, and the run is given up : code which does that runs in its sandbox). A name the code adds is a
        // property of its own : it goes back as what the code changed, and is taken off before the next run.
        const shapes = new Map();
        // The forms and the runs the host names by a number (`shapeId`, `runId`) : it says each once, and its number
        // from then on. No text is made of them, handed over and looked up for every run.
        const shapeList = [];
        const runList = [];
        const MOST_NUMBERED_SHAPES = 256;
        const MOST_NUMBERED_RUNS = 1024;
        /** A part nothing read or set yet. */
        const HOLE = freeze(create(null));
        const FILLED = ['body', 'query', 'params', 'headers'];
        const NOTHING_SAID = freeze(create(null));
        // How a part came with its request : read from the host when the code reads it, said at once, or not at all
        // (one of the four the runner makes when they are missing).
        const LATER = 0;
        const SAID = 1;
        const MADE = 2;

        // The texts of the host which were found to be what `JSON.stringify` writes of what `JSON.parse` reads of
        // them. That is a matter of the text alone (the two are the engine's own, and nothing they look at can be
        // changed), so it is found once for a text, not for every run which changes the part it is. Short texts
        // only : a `Set` reads every letter of what it is asked for.
        const canon = new Set();
        const MOST_CANON = 256;
        const LONGEST_CANON = 512;

        /** A text of the host as JSON writes what it says. */
        function asWritten(text) {
            const short = text.length <= LONGEST_CANON;
            if (short && canon.has(text)) return text;
            const written = stringify(parse(text));
            if (short && written === text) {
                if (canon.size >= MOST_CANON) canon.clear();
                canon.add(text);
            }
            return written;
        }

        // ── The parts which are only read.
        //
        // Most code reads parts of its request which it never writes (who calls : `auth`). Such a part costs a read
        // of its text in every run, and a write of its value when the run ends, only to find that nothing changed.
        // A part the host takes for only read (`closed` of `start` : a bit for each place) is frozen all the way down
        // when it is read, and kept by its name and its text. A run which is handed the same text under the same
        // name is handed the same value : it is what a read of that text makes, and nothing can have changed it. A
        // part which is still that value when its run ends is what it was : it is neither written nor compared.
        //
        // Frozen, nothing of the value can be written, added, taken away or made another kind, by any way there is
        // to it : this is strict code, which throws then, and what the engine throws gives the run up. A run which
        // is given up after a part was frozen for it says so (`take` : 3), and its host makes it again at once with
        // nothing frozen. So what the host takes for only read is a guess : wrong, it costs a run, never an answer.
        // And who asks whether a thing is frozen is not told (`Object.isFrozen` gives a run up, and nothing else of
        // the engine which would tell is there for lean code).
        //
        // Kept by the name as well as by the text : two parts of a request which say the same are two things in a
        // sandbox, and are two here. What was used last stays : the two maps are the parts of late, and the ones
        // before them, which go when the first is full.
        const MOST_KEPT = 64;
        const LONGEST_KEPT = 4096;
        // (A bit of a number of 32 : the parts beyond are read as always.)
        const MOST_CLOSED = 30;
        let keptOfLate = new Map();
        let keptBefore = new Map();

        /** Freezes a value of JSON all the way down. (No function calls itself : a part may be nested deep.) */
        function closedDown(root) {
            const waiting = [root];
            while (waiting.length !== 0) {
                const value = waiting.pop();
                if (typeof value !== 'object' || value === null) continue;
                if (isArray(value)) for (let at = 0; at < value.length; at++) waiting.push(value[at]);
                else {
                    const names = keys(value);
                    for (let at = 0; at < names.length; at++) waiting.push(value[names[at]]);
                }
                freeze(value);
            }
            return root;
        }

        /** The frozen value of a part which is taken for only read : the one which is kept of its text, or a new one. */
        function closedOf(name, text) {
            // (The length of the name first : no name and text of one part make the key of another.)
            const key = `${name.length}:${name}${text}`;
            let value = keptOfLate.get(key);
            if (value !== undefined) return value;
            value = keptBefore.get(key);
            if (value === undefined) value = closedDown(parse(text));
            if (keptOfLate.size >= MOST_KEPT) {
                keptBefore = keptOfLate;
                keptOfLate = new Map();
            }
            keptOfLate.set(key, value);
            return value;
        }

        /** Reads a part from the host : what it is, and the text it came as (what it is at the end is held against it). */
        function loaded(slot, name) {
            const text = part(name);
            let value;
            if (slot < MOST_CLOSED && ((run.closed >> slot) & 1) === 1 && typeof text === 'string' && text.length <= LONGEST_KEPT) {
                value = closedOf(name, text);
                // What is no object and no list can not be changed, whoever holds it : nothing was frozen for it.
                if (typeof value === 'object' && value !== null) {
                    if (run.firsts === null) run.firsts = [];
                    run.firsts[slot] = value;
                }
            } else value = parse(text);
            if (run.texts === null) run.texts = [];
            run.texts[slot] = text;
            run.values[slot] = value;
            return value;
        }

        // ── What a run looked at.
        //
        // What a run leaves is a function of its code, of `g.res` and of the parts of its request it read or set :
        // there is no clock here, chance says that it was asked (`Math.random`), and nothing outlives a run. So the
        // host may give what a run left to the next run of the same code, when every part this one touched is the same
        // there (`Remembered` of lean.rs). `run.touched` says which : a bit for the place of each part. A part beyond
        // the bits there are, and chance, are UNKNOWN : what such a run left is given to no other.
        const UNKNOWN = 1 << MOST_CLOSED;
        const bitOf = slot => (slot < MOST_CLOSED ? 1 << slot : UNKNOWN);

        /** What reads and sets the part at a place of the requests of a form. */
        function accessorOf(slot, name) {
            const bit = bitOf(slot);
            return {
                enumerable: true,
                configurable: false,
                get: function () {
                    run.touched |= bit;
                    const value = run.values[slot];
                    return value === HOLE ? loaded(slot, name) : value;
                },
                set: function (value) {
                    // Through an object made after the request, that object gets the value.
                    if (this !== run.req) {
                        define(this, name, value);
                        return;
                    }
                    // A request the code closed (`Object.freeze`) takes no value in a sandbox : it would take it here.
                    if (!isExtensible(this)) refuse('a part of a request which was closed is set');
                    // (Whether it changed is a matter of what it was.)
                    run.touched |= bit;
                    run.values[slot] = value;
                },
            };
        }

        /**
         * What the requests of one form are made of. `form` says of each part whether it is read later ('1') or said
         * at once ('0'), then names the parts in their order (JSON) : `110["body","params","requestId"]`. Found once
         * per form.
         */
        function shapeOf(form) {
            const from = form.indexOf('[');
            const names = parse(form.slice(from));
            const kinds = [];
            const said = [];
            for (let at = 0; at < names.length; at++) {
                const later = form[at] === '1';
                kinds.push(later ? LATER : SAID);
                if (!later) said.push(at);
            }
            // The parts `globalOf` of the runner makes when they are not there (after the others, in this order), and
            // the ones it makes anew when they say nothing : not the ones which are objects.
            const filled = [];
            for (const name of FILLED) {
                let at = names.indexOf(name);
                if (at < 0) {
                    at = names.length;
                    names.push(name);
                    kinds.push(MADE);
                }
                if (kinds[at] !== LATER) filled.push(at);
            }
            const descriptors = create(null);
            const slots = create(null);
            const blank = [];
            for (let at = 0; at < names.length; at++) {
                descriptors[names[at]] = accessorOf(at, names[at]);
                slots[names[at]] = at;
                blank.push(HOLE);
            }
            harden(descriptors);
            // The ones of `filled` the engine itself looks at in every run (one which says nothing is made anew).
            let looked = 0;
            for (let at = 0; at < filled.length; at++) if (kinds[filled[at]] === SAID) looked |= bitOf(filled[at]);
            // Where each part stands among the ones which are said at once : -1 for the others.
            const saidIndex = [];
            for (let at = 0; at < names.length; at++) saidIndex.push(said.indexOf(at));
            // `spare` : the object of a request of this form which no run uses.
            const shape = { names, kinds, said, saidIndex, filled, looked, descriptors, slots, blank, spare: null };
            if (shapes.size >= 64) shapes.clear();
            shapes.set(form, shape);
            return shape;
        }

        /**
         * Hands the object of a request back for the next run of its form, unless something of this run stays on it.
         * `bare` : it is known to have no name of its own (it was looked at when the run ended, and nothing ran
         * since).
         */
        function release(shape, req, bare) {
            try {
                if (!isExtensible(req) || getPrototypeOf(req) !== ObjectPrototype) return;
                const own = bare ? null : ownKeys(req);
                if (own !== null && own.length !== shape.names.length) {
                    for (let at = 0; at < own.length; at++) {
                        const key = own[at];
                        if (typeof key === 'string' && hasOwn(shape.slots, key)) continue;
                        // What can not be taken off throws : this is strict code.
                        delete req[key];
                    }
                }
                shape.spare = req;
            } catch (e) {
                // It stays what the code made of it : the next run has a new one.
            }
        }

        // ───────────────────────────── what `g.sys` answers ─────────────────────────────

        // An id of MongoDB as the runner of a sandbox has it when its account has no class of its own for it
        // (`ObjectId` of `runner.js`, where the package `bson` is not installed). What makes ids is not reached
        // through one here.
        const ObjectId = class ObjectId {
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
        defineProperty(ObjectId.prototype, 'constructor', { get: () => refuse('ObjectId.prototype.constructor'), enumerable: false, configurable: false });
        harden(ObjectId);

        const MAX_DEPTH = 200;

        /**
         * `enc` of the runner : a value as JSON which says what it is. What the runner makes an error of its engine
         * of, or reads of an error, gives the run up.
         */
        function enc(value, depth) {
            if (value === undefined) return { $am: 'u' };
            if (value === null) return null;
            switch (typeof value) {
                case 'string':
                case 'boolean':
                    return value;
                case 'number':
                    return numberIsFinite(value) ? value : { $am: 'n', v: String(value) };
                case 'bigint':
                    return { $am: 'i', v: value.toString() };
                case 'function':
                case 'symbol':
                    return { $am: 'u' };
            }
            if (depth > MAX_DEPTH) refuse('what a call is given holds itself');
            if (value instanceof DateOfEngine) return { $am: 'd', v: numberIsNaN(value.getTime()) ? null : value.getTime() };
            if (value instanceof RegExp) return { $am: 'r', v: [value.source, value.flags] };
            // (Bytes : there are none here.)
            if (typeof value._bsontype === 'string') {
                if (value._bsontype === 'ObjectId' || value._bsontype === 'ObjectID') return { $am: 'o', v: value.toString() };
                return { $am: 'x', k: value._bsontype, v: String(value) };
            }
            if (isArray(value)) {
                const items = new Array(value.length);
                for (let i = 0; i < value.length; i++) items[i] = enc(value[i], depth + 1);
                return items;
            }
            if (value instanceof ErrorOfEngine) refuse('an error is given to a call');
            if (typeof value.toJSON === 'function') return enc(value.toJSON(), depth + 1);
            const object = {};
            let escape = false;
            for (const key of keys(value)) {
                if (key === '$am') escape = true;
                object[key] = enc(value[key], depth + 1);
            }
            return escape ? { $am: 'w', v: object } : object;
        }

        /**
         * `dec` of the runner : the value JSON of that form stands for. What only the engine of a sandbox makes (a
         * regular expression it may refuse, bytes), and an id where the account may have its own class of ids,
         * gives the run up.
         */
        function dec(value) {
            if (value === null || typeof value !== 'object') return value;
            if (isArray(value)) {
                for (let i = 0; i < value.length; i++) value[i] = dec(value[i]);
                return value;
            }
            if (typeof value.$am === 'string') {
                switch (value.$am) {
                    case 'u':
                        return undefined;
                    case 'd':
                        return new DateOfEngine(value.v === null ? NaN : value.v);
                    case 'r':
                        return refuse('a regular expression is answered');
                    case 'b':
                        return refuse('bytes are answered');
                    case 'n':
                        return Number(value.v);
                    case 'i':
                        return BigInt(value.v);
                    case 'o':
                        if (!run.ids) refuse('an id is answered to an account which may have its own class of ids');
                        return new ObjectId(value.v);
                    case 'x':
                        return value.v;
                    case 'w': {
                        const object = value.v;
                        for (const key of keys(object)) object[key] = dec(object[key]);
                        return object;
                    }
                }
            }
            for (const key of keys(value)) {
                const item = dec(value[key]);
                // A key whose value is `undefined` is still a key.
                value[key] = item;
            }
            return value;
        }

        // `g.sys` : the calls which only read (`config.reads`, `am_tsc::lean::ASKS`) are asked of the host ; every
        // other one gives the run up. A run does not wait for an answer : it ends without one, and is made again
        // from its start with the answers of what it asked (see `ask` and `deliver`). So what was asked before an
        // answer is asked again, the same way : code is a function of what it is called with and answered.
        const DB_METHODS = ['getAll', 'query', 'getById', 'saveSingleOrMultiple', 'masterSave', 'arrayOperations', 'updateById', 'updateMany',
            'replaceById', 'removeById', 'removeByQuery', 'aggregate', 'count', 'distinct', 'distinctQuery'];
        const SYSTEM_METHODS = ['encrypt', 'decrypt', 'hash', 'getSecret', 'callExternalApi', 'getToken', 'executeQuery', 'getTableMeta',
            'createIndexes', 'dropIndexes', 'getIndexes', 'applyRecordedChanges', 'getLock', 'releaseLock', 'emitEvent', 'emitEventWS',
            'isValidDataForTable', 'isValidDataForCustomAPI', 'isValidConnectionString'];
        const CACHE_METHODS = ['getKey', 'setKey', 'removeKey', 'resetCacheDB', 'resetCacheCustomApis', 'resetCacheSystemApis'];
        const STREAM_METHODS = ['getAllByStream', 'queryByStream'];
        const reads = new Set(config.reads);
        // (Functions of the kinds the runner makes : `async (...args) => …`, and `async (query, callback) => …` for
        // the calls which hand rows over as they arrive.)
        const method = name => (reads.has(name) ? async (...args) => ask(name, args) : async (...args) => refuse(`g.sys.${name}`));
        const streamMethod = name => async (query, callback) => refuse(`g.sys.${name}`);
        const SYS = (() => {
            const db = { gen: {} };
            for (const name of DB_METHODS) {
                db[name] = method(`db.${name}`);
                db.gen[`${name}Gen`] = method(`db.gen.${name}Gen`);
            }
            for (const name of STREAM_METHODS) {
                db[name] = streamMethod(`db.${name}`);
                db.gen[`${name}Gen`] = streamMethod(`db.gen.${name}Gen`);
            }
            const system = {};
            for (const name of SYSTEM_METHODS) system[name] = method(`system.${name}`);
            const cache = {};
            for (const name of CACHE_METHODS) cache[name] = method(`cache.${name}`);
            return {
                db,
                system,
                cache,
                // What a test case uses : a test case is no lean run.
                get test() {
                    return refuse('g.sys.test');
                },
            };
        })();
        harden(SYS);

        /** What stands for an answer the code hands back without looking at it : written, it gives the run up. */
        const MARK = freeze({
            toJSON() {
                return refuse('what was handed back is written by the code');
            },
        });

        /**
         * A call of `g.sys` (`callBackend` of the runner) : it is noted, with what it was given as the text the
         * host reads, and answered by `deliver` when the host has its answer : in this run, or in the next one of
         * the same code on the same request.
         */
        function ask(api, args) {
            // Inside a test case its mocks answer first : that is no lean run.
            if (run.req !== null && run.req.testCase) refuse('a call of a test case');
            return new PromiseOfEngine((resolve, reject) => {
                const text = stringify(enc(args, 0));
                if (run.calls === null) run.calls = [];
                run.calls.push({ api, text, resolve, reject });
            });
        }

        /**
         * Hands the answer of the call with a number over, as its own turn of the jobs : `text` is what the runner
         * of a sandbox is answered (`{"ok":true,"value":…,"logs":[…]}`, the value in the form which says what it
         * is), or `{"ok":true,"handed":true,"logs":[…]}` for an answer the code hands back without looking at it.
         */
        function deliver(number, text) {
            try {
                const call = run.calls === null ? undefined : run.calls[number];
                if (call === undefined) refuse('an answer to a call which was not made');
                // The run ended before what it asked was answered : in a sandbox the call would still be made.
                if (settled !== undefined || !run.on) refuse('the run ended before what it asked was answered');
                run.answered += 1;
                const answer = parse(text);
                const res = run.res;
                if (isArray(answer.logs) && answer.logs.length && res && isArray(res.logs)) res.logs.push(...answer.logs);
                if (answer.handed === true) {
                    const mark = create(MARK);
                    if (run.marks === null) run.marks = [];
                    run.marks.push(mark, number);
                    // What the code logs from here on comes after what the call logged.
                    run.handedAt = res && isArray(res.logs) ? res.logs.length : -1;
                    call.resolve(mark);
                } else if (answer.ok) call.resolve(dec(answer.value));
                else call.reject(dec(answer.errors));
            } catch (e) {
                giveUp(e);
            }
        }

        /**
         * How many calls a run which did not end waits for the answers of : -1 for a run which ended, or was given
         * up. The host asks before it takes what the run left : a run whose code hands back what its one call is
         * answered can be answered at once with what stands for that answer (`deliver`), and ends without it.
         */
        const waiting = () => (settled !== undefined || givenUp !== undefined || !run.on || run.calls === null ? -1 : run.calls.length - run.answered);

        /** The calls a run made, as the host reads them : `[[api, what it was given], …]`. */
        const callsOf = () => stringify(run.calls.map(call => [call.api, call.text]));

        /**
         * The logger of a run which asks `g.sys` : `loggerOf`, but a log which holds what stands for an answer the
         * code hands back unseen (`MARK`) is written by the host, which has that answer as JSON : what `loggerOf`
         * writes of it is that JSON with four spaces a level. Its place in `g.res.logs` holds '' meanwhile, and the
         * texts around the answer are noted (`run.logged`). Beside the answer such a log has nothing but what is
         * written as it is (`am_tsc::lean` lets nothing else be logged with it).
         */
        function markedLoggerOf(res) {
            const plain = loggerOf(res).log;
            const f = function () {
                const marks = run.marks;
                let marked = false;
                if (marks !== null) for (let at = 0; at < arguments.length; at++) if (arguments[at] === marks[0]) marked = true;
                if (!marked) return plain(...arguments);
                const texts = [];
                let parts = [];
                for (let at = 0; at < arguments.length; at++) {
                    const arg = arguments[at];
                    if (arg === marks[0]) {
                        texts.push(parts.join(''));
                        parts = [];
                    } else if (arg === null) parts.push('null');
                    else if (typeof arg === 'string' || typeof arg === 'number' || typeof arg === 'boolean' || arg === undefined) parts.push(arg);
                    else refuse('what was handed back is logged beside what is not written as it is');
                }
                texts.push(parts.join(''));
                res.logs.push('');
                if (run.logged === null) run.logged = [];
                run.logged.push([res.logs.length - 1, texts]);
            };
            return { debug: f, log: f, info: f, warn: f, error: f };
        }

        // `g` : `req` and `res` are its own, the rest is made when it is asked for (a logger nobody calls is none).
        const G = freeze({
            get logger() {
                if (run.logger === undefined) run.logger = run.quiet ? QUIET : run.asks ? markedLoggerOf(run.res) : loggerOf(run.res);
                return run.logger;
            },
            // Code which names no `g.sys` has none : what reaches for it all the same is not what it was taken for.
            get sys() {
                return run.asks ? SYS : refuse('g.sys');
            },
            get shared() {
                return refuse('g.shared');
            },
        });

        /** The pieces of the runs which were started : `ids` → `[{ main, keepsOn, hasMap }]`. */
        const runs = new Map();
        function piecesOf(ids) {
            const pieces = ids.split(',').map(named => {
                const [id, keepsOn, mapped] = named.split(':');
                const main = codes.get(id);
                if (!main) refuse('a piece of code which was not loaded');
                return { main, keepsOn: keepsOn === '1', hasMap: mapped === '1' };
            });
            if (runs.size >= 256) runs.clear();
            runs.set(ids, pieces);
            return pieces;
        }

        /** The number the host names a form by from now on : -1 when no more are numbered (it says the form itself). */
        function shapeId(form) {
            if (shapeList.length >= MOST_NUMBERED_SHAPES) return -1;
            shapeList.push(shapes.get(form) || shapeOf(form));
            return shapeList.length - 1;
        }

        /** The same for the pieces of a run (`ids` of `start`). */
        function runId(ids) {
            if (runList.length >= MOST_NUMBERED_RUNS) return -1;
            runList.push(runs.get(ids) || piecesOf(ids));
            return runList.length - 1;
        }

        // `g.res` as the runner makes it of the two answers nearly every run starts with, and the texts they were.
        const RES_WITH_ERRORS = '{"errors":[]}';
        const RES_EMPTY = '{}';

        /** Whether a list is an empty list as JSON writes one. */
        const noItems = list => isArray(list) && list.length === 0 && list.toJSON === undefined;
        /** Whether an object is one JSON writes as `{}`. */
        function noKeys(object) {
            return typeof object === 'object' && object !== null && !isArray(object) && object.toJSON === undefined && keys(object).length === 0;
        }
        // The names of `g.res` as the runner makes it of each of the two, in their order.
        const NAMES_WITH_ERRORS = freeze(['errors', 'output', 'shared', 'headers', 'warnings', 'logs']);
        const NAMES_EMPTY = freeze(['output', 'shared', 'headers', 'errors', 'warnings', 'logs']);

        /**
         * How much `g.res` holds besides what the runner makes of an answer nothing was left in : 1 for nothing ;
         * 2 for what a piece of code returned and nothing else (`output`, and `isReturnByUser` after everything) ;
         * 0 for anything else, a name out of its place included.
         */
        function leftIn(res, names) {
            // The names JSON writes : the ones of the object itself which are listed.
            const own = keys(res);
            const returned = own.length === 7;
            if (own.length !== 6 && !returned) return 0;
            for (let at = 0; at < 6; at++) if (own[at] !== names[at]) return 0;
            if ((returned && own[6] !== 'isReturnByUser') || res.toJSON !== undefined) return 0;
            if (!noItems(res.errors) || !noItems(res.warnings) || !noItems(res.logs) || !noKeys(res.shared) || !noKeys(res.headers)) return 0;
            if (!returned) return res.output === undefined ? 1 : 0;
            return res.isReturnByUser === true && res.output !== undefined ? 2 : 0;
        }

        /**
         * What a run left : nothing while it goes on ; `[1, why]` when it was given up (`[3, why]` when a part of its
         * request was frozen for it : see `closedOf`) ; `[0, changed, res, untouched]`
         * when it is done : the parts of `g.req` the code changed (JSON, empty for none), and `g.res` (JSON). When
         * `untouched` is not 0, `g.res` is what the runner makes of `{"errors":[]}` (1, 3) or of `{}` (2, 4), with
         * nothing more (1, 2 : `res` is empty) or with what a piece of code returned and nothing else (3, 4 : `res`
         * is the JSON of that `output`, empty for an output JSON has no text for).
         *
         * A run which asked `g.sys` says more : `[0, changed, res, untouched, calls, handed, logged]` : the calls it
         * made (`callsOf`), and, when its `output` is an answer it handed back without looking at it, the number of
         * that call (`output` is `null` in `res` then : the host puts the answer there) ; -1 otherwise. `logged` is
         * '' when that answer was not logged ; else the JSON of `[at, [[log, texts], …]]` (`markedLoggerOf`) : how
         * many logs `g.res.logs` held when the answer was handed to the code, and each log which holds the answer,
         * by its place in `g.res.logs` ('' there), with the texts around the answer. And a run which did not end
         * because it waits for answers it does not have says `[2, calls]`.
         *
         * The last thing a run which was not given up says (`take`) is which parts of its request it touched
         * (`run.touched`) : what it left is what any run of the same code leaves for which those parts are the same.
         */
        let settled;

        function giveUp(thrown) {
            run.on = false;
            settled = [1, thrown instanceof GiveUp ? String(thrown.why) : 'the engine threw'];
        }

        /**
         * Starts a run : `ids` names its pieces of code in their order (`id:keepsOn:hasMap`, with commas between :
         * whether the pieces after it run when it returned something, whether it has a source map), `flags` says how
         * (1 : nobody keeps what it logs ; 2 : it asks `g.sys` ; 4 : none of its pieces makes a promise ; 8 : an
         * id of MongoDB it is answered is the one of the runner, its account has no other). `form` is the form of its request (see `shapeOf`), `saidGiven` the parts which are said
         * at once (their values in their order, as a list ; or JSON, an object of them by their names ; or nothing),
         * `resText` its `g.res`. `ids` and `form` are the texts themselves, or the numbers the host was given for them
         * (`runId`, `shapeId`). `closed` says which parts are taken for only read : the bit of each place (see
         * `closedOf` ; 0 : none). What it leaves is taken with `take`, once the jobs of its promises ran ; a run
         * without promises gives it at once.
         */
        function start(ids, flags, form, saidGiven, resText, closed) {
            settled = undefined;
            givenUp = undefined;
            try {
                replayed = (flags & 2) !== 0;
                // The request : the object of its form, with nothing read or set yet. Its parts which are no object
                // are said at once, the others are read when the code reads them.
                const shape = typeof form === 'number' ? shapeList[form] : shapes.get(form) || shapeOf(form);
                let req = shape.spare;
                if (req === null) req = create(ObjectPrototype, shape.descriptors);
                else shape.spare = null;
                const values = shape.blank.slice();
                let said = NOTHING_SAID;
                const saidAt = shape.said;
                if (saidAt.length !== 0) {
                    if (typeof saidGiven === 'string') {
                        const read = parse(saidGiven);
                        const names = shape.names;
                        said = [];
                        for (let at = 0; at < saidAt.length; at++) said.push(read[names[saidAt[at]]]);
                    } else said = saidGiven;
                    for (let at = 0; at < saidAt.length; at++) values[saidAt[at]] = said[at];
                }
                // `globalOf` of the runner. A part which is an object stays what it is : it is not read for that.
                const filled = shape.filled;
                for (let at = 0; at < filled.length; at++) {
                    const slot = filled[at];
                    if (shape.kinds[slot] === MADE || !values[slot]) values[slot] = {};
                }
                let res;
                if (resText === RES_WITH_ERRORS) {
                    res = { errors: [], output: undefined, shared: {}, headers: {}, warnings: [], logs: [] };
                    run.untouched = 1;
                } else if (resText === RES_EMPTY) {
                    res = { output: undefined, shared: {}, headers: {}, errors: [], warnings: [], logs: [] };
                    run.untouched = 2;
                } else {
                    res = parse(resText) || {};
                    res.output = res.output;
                    res.shared = res.shared || {};
                    res.headers = res.headers || {};
                    res.errors = res.errors || [];
                    res.warnings = res.warnings || [];
                    res.logs = res.logs || [];
                    run.untouched = 0;
                }
                const g = create(G);
                g.req = req;
                g.res = res;
                run.on = true;
                run.req = req;
                run.res = res;
                run.g = g;
                run.values = values;
                run.texts = null;
                run.firsts = null;
                run.closed = closed | 0;
                run.touched = shape.looked;
                run.said = said;
                run.shape = shape;
                run.quiet = (flags & 1) !== 0;
                run.asks = (flags & 2) !== 0;
                run.sync = (flags & 4) !== 0;
                run.ids = (flags & 8) !== 0;
                run.calls = null;
                run.marks = null;
                run.handedAt = -1;
                run.logged = null;
                run.answered = 0;
                run.logger = undefined;
                run.pieces = typeof ids === 'number' ? runList[ids] : runs.get(ids) || piecesOf(ids);
                run.at = 0;
                run.failure = undefined;
                advance();
            } catch (e) {
                giveUp(e);
            }
            // A run without promises is over.
            if ((flags & 4) !== 0 && settled !== undefined) return take();
            return undefined;
        }

        /** Calls the piece whose turn it is, and waits a turn for what it gives ; after the last one, `finish`. */
        function advance() {
            if (run.at >= run.pieces.length) {
                if (run.sync) finish();
                else then0.call(TURN, finish);
                return;
            }
            let output;
            try {
                output = run.pieces[run.at].main(run.g);
            } catch (e) {
                thrown(e);
                return;
            }
            if (!run.sync) {
                then0.call(resolved(output), given, thrown);
                return;
            }
            // Without promises the piece gave what it gives itself. A thing which says how to wait for it (`then`)
            // is waited for by the runner : not here. (Looking for it is what the runner does as well, once.)
            let waits;
            try {
                waits = output !== null && (typeof output === 'object' || typeof output === 'function') && typeof output.then === 'function';
            } catch (e) {
                thrown(e);
                return;
            }
            if (waits) giveUp(new GiveUp('code which makes no promise gave a thing to wait for'));
            else given(output);
        }

        /** A piece gave something, or nothing : the rest of the loop of `runCodes`. */
        function given(output) {
            if (!run.on) return;
            try {
                const piece = run.pieces[run.at];
                const res = run.res;
                if (typeof output !== 'undefined') {
                    res.output = output;
                    res.isReturnByUser = true;
                    if (run.req.stopExecutionOnReturn && !piece.keepsOn) {
                        res.returnEvenIfOutputIsGenerated = true;
                        if (run.sync) finish();
                        else then0.call(TURN, finish);
                        return;
                    }
                }
                if (res.errors && res.errors.length) {
                    failing(withOriginalLines(cloneError(res.errors, false), piece.hasMap, false));
                    return;
                }
                const headers = res.headers;
                // `lowerCaseKeys` makes a new object. Headers without a name are left the object they are where
                // nothing can tell : in a run without promises, in which no piece has anything left running which
                // holds the old one.
                if (headers && typeof headers === 'object' && !isArray(headers) && !(run.sync && untouchedHeaders(headers))) res.headers = lowerCaseKeys(headers);
                run.at += 1;
                advance();
            } catch (e) {
                if (e instanceof GiveUp || e instanceof ErrorOfEngine) giveUp(e);
                else failing(e);
            }
        }

        /** Whether the headers of the answer are an object without a name : nothing to write in small letters. */
        function untouchedHeaders(headers) {
            return getPrototypeOf(headers) === ObjectPrototype && ownKeys(headers).length === 0;
        }

        /** A piece threw : what `runCodes` throws for it. */
        function thrown(e) {
            if (!run.on) return;
            try {
                if (e instanceof GiveUp) throw e;
                // What the engine threw itself is worded by the engine.
                if (e instanceof ErrorOfEngine) refuse('the engine threw');
                failing(withOriginalLines(e, run.pieces[run.at].hasMap, false));
            } catch (bad) {
                giveUp(bad);
            }
        }

        /** `runCodes` threw : one turn later `run` of the runner makes the errors of the answer of it, and goes on. */
        function failing(e) {
            run.failure = e;
            if (run.sync) failed();
            else then0.call(TURN, failed);
        }

        function failed() {
            if (!run.on) return;
            try {
                run.res.errors = handleSandboxError(run.failure);
            } catch (e) {
                giveUp(e);
                return;
            }
            finish();
        }

        /** What the code changed of the request, and what it left of the answer, as JSON writes them. */
        function finish() {
            if (!run.on) return;
            try {
                const { req, res, values, texts, firsts, said, shape } = run;
                const { names, kinds, saidIndex } = shape;
                let changed = '';
                for (let slot = 0; slot < values.length; slot++) {
                    const value = values[slot];
                    // A part nothing read or set : it is what it was.
                    if (value === HOLE) continue;
                    // A part which was frozen when it was read, and is still that value : nothing could change it.
                    if (firsts !== null && value !== undefined && value === firsts[slot]) continue;
                    const name = names[slot];
                    const kind = kinds[slot];
                    // A part which was said at once and is the very text, number or yes-or-no it was.
                    if (kind === SAID && value === said[saidIndex[slot]] && value !== undefined && (typeof value !== 'object' || value === null)) continue;
                    const now = stringify(value);
                    if (now === undefined) continue;
                    let was;
                    if (kind === SAID) was = stringify(said[saidIndex[slot]]);
                    else if (kind === LATER) {
                        // What the host wrote when the part was read ; a part which was set before it was read is
                        // read now.
                        const text = texts === null ? undefined : texts[slot];
                        const written = text === undefined ? part(name) : text;
                        // The very text JSON writes of the part now : it is what it was. (What JSON writes, read
                        // and written again, is the same text : so the text of the host is the one JSON would have
                        // written of it.) Any other text is written as JSON writes it, to be held against it.
                        if (written === now) continue;
                        if (typeof written === 'string') was = asWritten(written);
                    }
                    // (A part the runner made was not there.)
                    if (was !== now) changed += `${changed === '' ? '' : ','}${stringify(name)}:${now}`;
                }
                // The names the code added : properties of the object itself, after its parts.
                run.bare = ownKeys(req).length === names.length;
                if (!run.bare) {
                    const all = keys(req);
                    for (let at = 0; at < all.length; at++) {
                        const key = all[at];
                        if (hasOwn(shape.slots, key)) continue;
                        const now = stringify(req[key]);
                        if (now === undefined) continue;
                        // What the host has under a name which is no part of the request : nothing.
                        const text = part(key);
                        const was = typeof text === 'string' ? asWritten(text) : undefined;
                        if (was !== now) changed += `${changed === '' ? '' : ','}${stringify(key)}:${now}`;
                    }
                }
                // An answer the code handed back without looking at it : the mark of it is what the code returned,
                // and nothing else. `null` is written in its place : the host puts the answer there.
                let handed = -1;
                const marks = run.marks;
                if (marks !== null) {
                    if (marks.length !== 2 || res.output !== marks[0]) refuse('what was to be handed back is not what the code returned');
                    handed = marks[1];
                    res.output = null;
                }
                // `g.res` as the runner made it, with nothing more or with what a piece returned : it is not written
                // whole. (An output JSON has no text for is no part of what is written : a function.)
                const more = run.untouched === 0 || handed >= 0 ? 0 : leftIn(res, run.untouched === 1 ? NAMES_WITH_ERRORS : NAMES_EMPTY);
                const untouched = more === 0 ? 0 : run.untouched + 2 * (more - 1);
                let left = '';
                if (more === 0) left = stringify(res);
                else if (more === 2) {
                    // Written as the part of an object named `output`, which it is : `{"output":…}`.
                    const output = stringify({ output: res.output });
                    if (output !== '{}') left = output.slice(10, -1);
                }
                if (handed >= 0) res.output = marks[0];
                run.on = false;
                // Given up on the way, and gone on all the same : nothing of the run is used.
                if (givenUp !== undefined) settled = [1, givenUp];
                else if (run.calls === null) settled = [0, changed, left, untouched];
                // Every call was answered before the run ended : one which was not is still made in a sandbox.
                else if (run.calls.length !== run.answered) settled = [1, 'the run ended before what it asked was answered'];
                else settled = [0, changed, left, untouched, callsOf(), handed, run.logged === null ? '' : stringify([run.handedAt, run.logged])];
            } catch (e) {
                // What can not be written (it holds itself, a BigInt) is an error of the engine in the runner.
                giveUp(e instanceof GiveUp ? e : new GiveUp('what the code left can not be written'));
            }
        }

        function take() {
            let left = settled;
            settled = undefined;
            if (run.calls !== null) {
                // A run which waits for answers it does not have says what it asked. One which ended, and asked
                // something more afterwards (what it left running did), is not what it says it left.
                if (left === undefined && givenUp === undefined && run.calls.length > run.answered) left = [2, callsOf()];
                else if (left !== undefined && left[0] === 0 && run.calls.length !== run.answered) left = [1, 'the run asked something after it ended'];
                else if (left === undefined && givenUp !== undefined) left = [1, givenUp];
            }
            // A run which ended as it should leaves the object of its request to the next one. So does one which
            // waits for answers : it is not gone on with, the next one is made from its start.
            if (left !== undefined && (left[0] === 0 || left[0] === 2) && run.req !== null) release(run.shape, run.req, run.sync && run.bare && left[0] === 0);
            // Given up after a part of its request was frozen for it (`closedOf`) : whatever it was given up for, the
            // same run with nothing frozen may not be. Its host makes that one.
            if (left !== undefined && left[0] === 1 && run.firsts !== null) left = [3, left[1]];
            // (Said here, not when the run ended : what it left running may have looked at more since, and what that
            // asked decides whether the run is given up.)
            if (left !== undefined && (left[0] === 0 || left[0] === 2)) left.push(run.touched);
            run.on = false;
            run.req = run.res = run.g = run.values = run.texts = run.firsts = run.said = run.failure = run.calls = run.marks = run.logged = null;
            return left;
        }

        return freeze({ load, run: start, take, deliver, waiting, left, shapeId, runId });
    })();
})
