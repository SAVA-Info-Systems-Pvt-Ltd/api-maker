/* eslint-disable */
// The Table view of an answer in API Testing (src/assets/public/table-viewer) gives AG Grid an id for each row. A row
// without a key field (the answer of a custom API : { customer, city, orders }) got the id of its index, but AG Grid
// passes getRowId no node : every such row was "-1", and on the next Send the rows of the answer before stayed in the
// grid, mixed with the new ones ("5 rows" loaded, 8 shown, the new first row not first).
//
//   node --test tests/
//
// The viewer is the real script, run here with a stand-in of the page and of AG Grid.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const VIEWER = path.join(__dirname, '../../src/assets/public/table-viewer/index.js');

/** Any property, any call : what the test does not look at. */
const anything = new Proxy(function () {}, {
    get: (target, name) => (name === Symbol.toPrimitive ? () => 0 : name === 'length' ? 0 : name === Symbol.iterator ? function* () {} : anything),
    apply: () => anything,
});

function element() {
    return {
        style: {},
        dataset: {},
        classList: { add() {}, remove() {}, toggle() {}, contains: () => false },
        addEventListener() {},
        removeEventListener() {},
        querySelector: () => element(),
        querySelectorAll: () => [],
        appendChild: child => child,
        removeChild() {},
        setAttribute() {},
        removeAttribute() {},
        focus() {},
        select() {},
    };
}

/** The viewer in a page of its own : the options it made its grid with. */
function openViewer() {
    const documentListeners = {};
    const document = {
        getElementById: () => element(),
        addEventListener: (type, fn) => (documentListeners[type] = documentListeners[type] || []).push(fn),
        createElement: () => element(),
        querySelector: () => element(),
        querySelectorAll: () => [],
        body: element(),
        documentElement: element(),
    };
    let gridOptions;
    const windowListeners = {};
    const window = {
        addEventListener: (type, fn) => (windowListeners[type] = windowListeners[type] || []).push(fn),
        removeEventListener() {},
        agGrid: {
            createGrid(div, options) {
                gridOptions = options;
                options.onGridReady({ api: anything });
            },
        },
    };
    window.parent = { postMessage() {} };
    Object.assign(window, { window, document, navigator: { clipboard: { writeText: () => Promise.resolve() } }, setTimeout, clearTimeout, setInterval, clearInterval, console, Headers });
    vm.runInContext(fs.readFileSync(VIEWER, 'utf8'), vm.createContext(window), { filename: VIEWER });
    for (const fn of documentListeners.DOMContentLoaded || []) fn();
    return {
        get gridOptions() {
            return gridOptions;
        },
        post: data => (windowListeners.message || []).forEach(fn => fn({ data })),
    };
}

const tick = () => new Promise(resolve => setTimeout(resolve, 20));

test('rows without a key field get ids of their own, the same for the same row', async () => {
    const viewer = openViewer();
    await tick();
    const first = [
        { customer: 'Priya Sharma', city: 'Mumbai', orders: 4 },
        { customer: 'Oliver Taylor', city: 'London', orders: 5 },
    ];
    viewer.post({ type: 'TV_INIT', payload: { data: first } });
    await tick();
    const rowId = data => viewer.gridOptions.getRowId({ data });
    const ids = first.map(rowId);
    assert.equal(new Set(ids).size, ids.length, `every row has an id of its own : ${ids}`);
    assert.deepEqual(first.map(rowId), ids, 'asked again, a row keeps its id');

    // The next answer : new rows, never taken for the rows of the answer before
    const next = [{ customer: 'Hugo Bernard', city: 'Marseille', orders: 5 }];
    assert.ok(!ids.includes(rowId(next[0])), 'a row of the next answer has a new id');
});

test('rows with a key field keep the key as their id', async () => {
    const viewer = openViewer();
    await tick();
    viewer.post({ type: 'TV_INIT', payload: { data: [{ id: 10, code: 'WELCOME5' }], keyField: 'id' } });
    await tick();
    assert.equal(viewer.gridOptions.getRowId({ data: { id: 10, code: 'WELCOME5' } }), '10');

    // No key field named : the first of _id, id, … the row has (a MongoDB document)
    const mongo = openViewer();
    await tick();
    mongo.post({ type: 'TV_INIT', payload: { data: [{ _id: 'a1', name: 'Wool rug' }] } });
    await tick();
    assert.equal(mongo.gridOptions.getRowId({ data: { _id: 'a1', name: 'Wool rug' } }), 'a1');
});
