/* eslint-disable */
// API Testing, the listeners of an event : the list the page shows is the one of the event chosen last, whatever order
// the answers of the backend come in. Opening the page loads the listeners of its first event, and a person (or a
// test) who picks another event at once has two lists on their way.
//
//   node --test tests/
//
// The TypeScript of the panel is transpiled and run as it is : Angular and the services the component uses are
// stand-ins.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const PANEL = path.join(ROOT, 'src/app/modules/api-info/api-testing/api-list/filter-section-in-panel/filter-section-in-panel.c');

class EventEmitter {
    constructor() { this.runs = []; }
    subscribe(run) { this.runs.push(run); return { unsubscribe: () => this.runs.splice(this.runs.indexOf(run), 1) }; }
    emit(value) { this.runs.slice().forEach(run => run(value)); }
}
const decorator = () => () => undefined;
const STAND_INS = {
    '@angular/core': { Component: () => target => target, Input: decorator, Output: decorator, EventEmitter },
    lodash: require('lodash'),
};

const loaded = new Map();

function load(file) {
    const source = `${file}.ts`;
    if (loaded.has(source)) return loaded.get(source).exports;
    const { outputText } = ts.transpileModule(fs.readFileSync(source, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, experimentalDecorators: true, useDefineForClassFields: false },
        fileName: source,
    });
    const module = { exports: {} };
    loaded.set(source, module);
    const ask = (id) => {
        if (STAND_INS[id]) return STAND_INS[id];
        const base = id.startsWith('.') ? path.resolve(path.dirname(source), id) : null;
        if (base && fs.existsSync(`${base}.ts`)) return load(base);
        throw new Error(`${path.relative(ROOT, source)} asks for ${id} : the test has no stand-in for it`);
    };
    new Function('module', 'exports', 'require', outputText)(module, module.exports, ask);
    return module.exports;
}

const { FilterSectionInPanelC } = load(PANEL);

/** The filters of the page, with a backend whose answers come when the test says, event by event. */
function panelWithLateAnswers() {
    const answers = new Map();
    const amEventS = {
        getEventsAsAPI: event => ({
            toPromise: () => new Promise(resolve => answers.set(event._id, () => resolve({ data: [{ name: `a listener of ${event.name}` }] }))),
        }),
    };
    const generalS = { resetUrlParams: async () => undefined };
    const navigationCS = { setQueryParam: async () => undefined, getQueryParam: () => null };
    const apiS = { loadInstanceApisSubject: { next() {} } };
    const notificationS = { showErrorMessageFromErrorObject() {} };
    const panel = new FilterSectionInPanelC(generalS, {}, {}, {}, amEventS, {}, {}, {}, {}, notificationS, {}, apiS, {}, {}, navigationCS, { detectChanges() {} });
    panel.tab = { apiList: [] };
    return { panel, answers };
}

/** Until each event named has asked for its list. */
async function asked(answers, ids) {
    for (let turn = 0; turn < 100 && !ids.every(id => answers.has(id)); turn++) await new Promise(resolve => setImmediate(resolve));
    assert.ok(ids.every(id => answers.has(id)), `the lists of ${ids.join(', ')} were asked for`);
}

test('the listeners shown are the ones of the event chosen last, when the list of the one before answers late', async () => {
    const { panel, answers } = panelWithLateAnswers();
    const first = { _id: 'e1', name: 'No Emit' };
    const chosen = { _id: 'e2', name: 'ui/stock-alert' };
    panel.tab.amEvent = first;
    const loadingFirst = panel.loadEventsApis(false);
    // The list of the first event is on its way when the other one is chosen.
    await asked(answers, ['e1']);
    panel.tab.amEvent = chosen;
    const loadingChosen = panel.loadEventsApis(true);
    await asked(answers, ['e2']);
    answers.get('e2')();
    await loadingChosen;
    answers.get('e1')();
    await loadingFirst;
    assert.deepEqual(panel.tab.apiList.map(api => api.name), ['a listener of ui/stock-alert']);
    assert.equal(panel.loading.dropdown, false);
});

test('the listeners of the event chosen are shown when the answers come in order', async () => {
    const { panel, answers } = panelWithLateAnswers();
    panel.tab.amEvent = { _id: 'e1', name: 'No Emit' };
    const loadingFirst = panel.loadEventsApis(false);
    await asked(answers, ['e1']);
    panel.tab.amEvent = { _id: 'e2', name: 'ui/stock-alert' };
    const loadingChosen = panel.loadEventsApis(true);
    await asked(answers, ['e2']);
    answers.get('e1')();
    await loadingFirst;
    answers.get('e2')();
    await loadingChosen;
    assert.deepEqual(panel.tab.apiList.map(api => api.name), ['a listener of ui/stock-alert']);
    assert.equal(panel.loading.dropdown, false);
});
