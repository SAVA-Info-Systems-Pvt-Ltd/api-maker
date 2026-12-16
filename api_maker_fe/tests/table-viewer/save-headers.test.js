/* eslint-disable */
// The Table view of an answer in API Testing (src/assets/public/table-viewer) saves an edited cell with Update by id of
// the table, with the headers of the request the rows came from. API Testing sends a content-type with every request :
// the viewer added its own next to it, the two were joined ("application/json, application/json") and the server
// answered 415 Unsupported Media Type to every Save.
//
//   node --test tests/
//
// The viewer is the real script, run here with a stand-in of the page, of AG Grid and of the fetch of the panel.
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
    const listeners = {};
    const node = {
        listeners,
        style: {},
        dataset: {},
        value: '',
        textContent: '',
        innerHTML: '',
        classList: { add() {}, remove() {}, toggle() {}, contains: () => false },
        addEventListener: (type, fn) => (listeners[type] = listeners[type] || []).push(fn),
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
    return node;
}

/** The viewer in a page of its own : the requests it sends through the panel. */
function openViewer() {
    const byId = {};
    const documentListeners = {};
    const document = {
        getElementById: id => (byId[id] = byId[id] || element()),
        addEventListener: (type, fn) => (documentListeners[type] = documentListeners[type] || []).push(fn),
        createElement: () => element(),
        querySelector: () => element(),
        querySelectorAll: () => [],
        body: element(),
        documentElement: element(),
    };
    const sent = [];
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
    window.parent = {
        postMessage() {},
        __amSecureFetch: (url, init) => {
            sent.push({ url, init });
            return Promise.resolve({ ok: true, status: 200, text: () => Promise.resolve('{"success":true}'), json: () => Promise.resolve({ success: true }) });
        },
    };
    // The page's window is its global object : the script names agGrid and document without window.
    Object.assign(window, { window, document, navigator: { clipboard: { writeText: () => Promise.resolve() } }, setTimeout, clearTimeout, setInterval, clearInterval, console, Headers });
    vm.runInContext(fs.readFileSync(VIEWER, 'utf8'), vm.createContext(window), { filename: VIEWER });
    for (const fn of documentListeners.DOMContentLoaded || []) fn();
    return {
        sent,
        byId,
        get gridOptions() {
            return gridOptions;
        },
        post: data => (windowListeners.message || []).forEach(fn => fn({ data })),
    };
}

const tick = () => new Promise(resolve => setTimeout(resolve, 20));

test('a Save sends one content-type, JSON, and keeps the other headers of the request', async () => {
    const viewer = openViewer();
    await tick();
    const row = { id: 10, code: 'WELCOME5', max_uses: 10000 };
    viewer.post({
        type: 'TV_INIT',
        payload: {
            data: [row],
            isEditable: true,
            updateUrl: 'http://localhost:48266/api/schema/calmhome/mariadb/marketing/coupons/update-by-id/{id}',
            updateMethod: 'PUT',
            // What API Testing sent the Get all with
            headers: { 'content-type': 'application/json', 'x-am-authorization': 'a-token', 'x-am-meta': 'false' },
            keyField: 'id',
        },
    });
    await tick();
    assert.ok(viewer.gridOptions, 'the grid was made');
    viewer.gridOptions.onCellValueChanged({ data: { ...row, max_uses: 12000 }, colDef: { field: 'max_uses' }, newValue: 12000, oldValue: 10000, node: { rowIndex: 0 } });
    for (const fn of viewer.byId.btnSaveEdits.listeners.click || []) fn();
    await tick();

    assert.equal(viewer.sent.length, 1);
    const { url, init } = viewer.sent[0];
    assert.equal(url, 'http://localhost:48266/api/schema/calmhome/mariadb/marketing/coupons/update-by-id/10');
    assert.equal(init.method, 'PUT');
    const headers = new Headers(init.headers);
    assert.equal(headers.get('content-type'), 'application/json');
    assert.equal(headers.get('x-am-authorization'), 'a-token');
    assert.equal(headers.get('x-am-meta'), 'false');
    assert.deepEqual(JSON.parse(init.body), { max_uses: 12000 });
});
