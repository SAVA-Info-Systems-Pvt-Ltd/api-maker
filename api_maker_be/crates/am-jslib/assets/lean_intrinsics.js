// What JavaScript itself is made of, as far as lean code reaches it (crates/am-jslib/src/lean.rs) : each thing by a
// name, and how it is reached. An expression which gives a list of `[name, () => thing]`.
//
// Two readers. The engine of the server (`lean.js`) walks the list when it makes a context : of each thing it keeps
// only what `lean_builtins.json` names for it, so that lean code finds in the server nothing a sandbox would not
// have. And who writes `lean_builtins.json` runs the same list in the oldest Node.js a sandbox runs (see that file).
//
// `globals` is what lean code may name (`am_tsc::lean::GLOBALS_OF_LEAN`) : the things themselves, their prototypes,
// and what is reached through them without a name (the kinds of functions, the iterators).
(function (globals) {
    const things = [];
    const add = (name, reach) => things.push([name, reach]);
    for (const name of globals) {
        if (name === 'undefined' || name === 'NaN' || name === 'Infinity') continue;
        add(name, () => globalThis[name]);
        add(`${name}.prototype`, () => {
            const thing = globalThis[name];
            return (typeof thing === 'function' || (typeof thing === 'object' && thing !== null)) ? thing.prototype : undefined;
        });
    }
    const prototypeOf = Object.getPrototypeOf;
    add('Function.prototype', () => prototypeOf(function () {}));
    add('AsyncFunction.prototype', () => prototypeOf(async function () {}));
    add('GeneratorFunction.prototype', () => prototypeOf(function* () {}));
    add('Generator.prototype', () => prototypeOf(function* () {}).prototype);
    add('AsyncGeneratorFunction.prototype', () => prototypeOf(async function* () {}));
    add('AsyncGenerator.prototype', () => prototypeOf(async function* () {}).prototype);
    add('ArrayIterator.prototype', () => prototypeOf([][Symbol.iterator]()));
    add('Iterator.prototype', () => prototypeOf(prototypeOf([][Symbol.iterator]())));
    add('AsyncIterator.prototype', () => prototypeOf(prototypeOf(async function* () {}).prototype));
    add('MapIterator.prototype', () => prototypeOf(new Map()[Symbol.iterator]()));
    add('SetIterator.prototype', () => prototypeOf(new Set()[Symbol.iterator]()));
    add('StringIterator.prototype', () => prototypeOf(''[Symbol.iterator]()));
    add('RegExpStringIterator.prototype', () => prototypeOf(''.matchAll(/a/g)));
    // The errors the engine throws itself : lean code never holds one (it catches nothing), they are here so that
    // nothing of them is left unseen.
    for (const name of ['Error', 'TypeError', 'RangeError', 'SyntaxError', 'ReferenceError', 'EvalError', 'URIError']) {
        add(name, () => globalThis[name]);
        add(`${name}.prototype`, () => (globalThis[name] ? globalThis[name].prototype : undefined));
    }
    // The dates of what `g.sys` answers : lean code can not name `Date` (the clock and the time zone are the
    // machine's), it is handed dates, and reads of them what is the same everywhere.
    add('Date', () => globalThis.Date);
    add('Date.prototype', () => (globalThis.Date ? globalThis.Date.prototype : undefined));
    return things;
})
