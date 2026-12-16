/* eslint-disable */
// Events, the listeners of an event : the form of a listener hands what it saved to the form of the event, which saves
// the event. A listener added or changed reaches the backend inside the event chosen ; a row of the grid of the events
// is saved as that event.
//
//   node --test tests/
//
// The TypeScript of the panel is transpiled and run as it is : Angular and the services the component uses are
// stand-ins. A module the test has no stand-in for answers each name it is asked for with that name, as the props of
// the schema types and the enums of the panel do.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const FORM = path.join(ROOT, 'src/app/modules/api-info/am-events/event-man-form/event-man-form.c');

class EventEmitter {
    constructor() { this.runs = []; }
    subscribe(run) { this.runs.push(run); return { unsubscribe: () => this.runs.splice(this.runs.indexOf(run), 1) }; }
    emit(value) { this.runs.slice().forEach(run => run(value)); }
}
const decorator = () => () => undefined;
const STAND_INS = {
    '@angular/core': { Component: () => target => target, Input: decorator, Output: decorator, ViewChild: decorator, EventEmitter },
    lodash: require('lodash'),
};
/** Every name asked of it is that name : `IAmEventProps.name` is 'name', `EFormMode.ADD` is 'ADD'. */
const NAMES = new Proxy({}, { get: (_, key) => (key === '__esModule' ? false : String(key)) });

function load(file) {
    const source = `${file}.ts`;
    const { outputText } = ts.transpileModule(fs.readFileSync(source, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, experimentalDecorators: true, useDefineForClassFields: false },
        fileName: source,
    });
    const module = { exports: {} };
    new Function('module', 'exports', 'require', outputText)(module, module.exports, id => STAND_INS[id] || NAMES);
    return module.exports;
}

const { EventManFormC } = load(FORM);

/** The form of the events, the event `chosen` open in the panels, and what each PUT of the backend was sent. */
function formWith(chosen, stored = {}) {
    const sent = [];
    const amEventS = {
        put: (id, body) => ({ toPromise: async () => { sent.push({ id, body: JSON.parse(JSON.stringify(body)) }); return { success: true, data: { _id: id } }; } }),
        getById: id => ({ toPromise: async () => ({ data: stored[id] ? JSON.parse(JSON.stringify(stored[id])) : null }) }),
    };
    const ns = { showSuccess: () => undefined, showError: message => { throw new Error(message); } };
    const eventCenterS = { amEvents: { selectedEvents: { value: [chosen] } } };
    const authCS = { getUserId: () => 'u1' };
    const form = new EventManFormC({}, ns, amEventS, {}, { amEvents: { editSuccess: 'saved' } }, eventCenterS, authCS, {}, { detectChanges: () => undefined });
    form.data = { mode: 'EDIT', eventChannel: new EventEmitter() };
    return { form, sent };
}

test('a listener added by its form reaches the backend inside the event chosen', async () => {
    // What the server has : the event without the new listener. The panel holds the event chosen, the form of the
    // listener pushed the new one into its list.
    const stored = { e1: { _id: 'e1', name: 'ui/stock-alert', eventListeners: [] } };
    const chosen = { _id: 'e1', name: 'ui/stock-alert', active: true, eventListeners: [] };
    const listener = { name: 'writeStockAlert', apiCodeStr: 'module.exports = async () => 1;', codeLanguage: 'TYPESCRIPT', codeRuntime: null };
    chosen.eventListeners.push(listener);
    const { form, sent } = formWith(chosen, stored);

    await form.save(listener);

    assert.equal(sent.length, 1);
    assert.equal(sent[0].id, 'e1', 'the event is saved, not something of the id of the listener');
    assert.deepEqual(sent[0].body.eventListeners.map(item => item.name), ['writeStockAlert']);
    assert.equal(sent[0].body.name, 'ui/stock-alert');
    assert.equal(sent[0].body.apiCodeStr, undefined, 'the code of the listener stays in the listener');
});

test('a listener changed by its form is saved with its change, in the event chosen', async () => {
    const chosen = { _id: 'e1', name: 'ui/order-placed', eventListeners: [{ _id: 'l1', name: 'audit', apiCodeStr: 'old' }] };
    const changed = chosen.eventListeners[0];
    changed.apiCodeStr = 'new';
    const { form, sent } = formWith(chosen, { e1: { _id: 'e1', name: 'ui/order-placed', eventListeners: [{ _id: 'l1', name: 'audit', apiCodeStr: 'old' }] } });

    await form.save(changed);

    assert.equal(sent[0].id, 'e1');
    assert.deepEqual(sent[0].body.eventListeners, [{ _id: 'l1', name: 'audit', apiCodeStr: 'new' }]);
});

test('a row of the grid is saved as its event : the one chosen, or another one read in full', async () => {
    const chosen = { _id: 'e1', name: 'first', eventListeners: [{ _id: 'l1', name: 'a' }] };
    const stored = { e2: { _id: 'e2', name: 'second', eventListeners: [{ _id: 'l2', name: 'b' }] } };
    const { form, sent } = formWith(chosen, stored);

    await form.save({ _id: 'e1', name: 'first' });
    await form.save({ _id: 'e2', name: 'second' });

    assert.deepEqual(sent.map(put => [put.id, put.body.eventListeners.map(item => item.name)]), [['e1', ['a']], ['e2', ['b']]]);
});
