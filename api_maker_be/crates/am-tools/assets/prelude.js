// What the libraries of crates/am-jslib find in a browser or in Node.js and QuickJS has not : run before them.
(function () {
    const g = globalThis;
    // The name Node.js gives globalThis, which libraries built for it use.
    if (typeof g.global === 'undefined') g.global = g;

    // UTF-8 only, as the WHATWG URL parser and the encoders of the libraries ask for.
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

    // Random values for the ids postman-collection gives what it makes (uuid) : never secrets.
    if (typeof g.crypto === 'undefined') {
        g.crypto = {
            getRandomValues(array) {
                for (let at = 0; at < array.length; at++) array[at] = Math.floor(Math.random() * 256);
                return array;
            },
        };
    }

    // Timers run in the order they were set, once the jobs of the promises are done (crates/am-jslib : `__amTick`).
    const timers = [];
    let nextTimer = 1;
    g.setTimeout = function (run, delay, ...args) {
        const id = nextTimer++;
        timers.push({ id, run: () => run(...args) });
        return id;
    };
    g.setImmediate = (run, ...args) => g.setTimeout(run, 0, ...args);
    g.clearTimeout = g.clearImmediate = function (id) {
        const at = timers.findIndex(timer => timer.id === id);
        if (at >= 0) timers.splice(at, 1);
    };
    // An interval would never end : run once.
    g.setInterval = g.setTimeout;
    g.clearInterval = g.clearTimeout;
    g.__amTick = function () {
        const due = timers.splice(0, timers.length);
        for (const timer of due) timer.run();
        return due.length;
    };

    // No library reaches the network here : what it fetches fails.
    g.fetch = function () {
        return Promise.reject(new TypeError('fetch failed'));
    };
    if (typeof g.AbortSignal === 'undefined') g.AbortSignal = { timeout: () => undefined };

    // What the libraries print is not kept.
    const quiet = () => {};
    g.console = { log: quiet, info: quiet, warn: quiet, error: quiet, debug: quiet, trace: quiet };

    // A call of a function of `__amLibrary` : its value (or what it threw) is kept as JSON in `__amState` once its
    // promise settles.
    g.__amRun = function (name, argsJson) {
        const state = { done: false };
        g.__amState = state;
        const args = JSON.parse(argsJson);
        Promise.resolve()
            .then(() => g.__amLibrary[name](...args))
            .then(
                value => {
                    state.value = JSON.stringify(value === undefined ? null : value);
                    state.done = true;
                },
                error => {
                    state.error = error && error.message !== undefined ? String(error.message) : String(error);
                    state.done = true;
                },
            );
    };
    // '' while the call runs, then 'V' and its value as JSON, or 'E' and the message of what it threw.
    g.__amResult = function () {
        const state = g.__amState;
        if (!state || !state.done) return '';
        return state.error !== undefined ? 'E' + state.error : 'V' + state.value;
    };
})();
