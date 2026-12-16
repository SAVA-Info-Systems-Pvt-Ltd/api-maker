/* eslint-disable */
// The Mocks tab of a test case (common/app/components/am-test-cases/test-case-mocks-editor) : a mock answers with a
// value or fails the call with an error, as many times as it says, and a condition which is an object matches an
// argument which has what it has, inside objects too (as the sandboxes match it : `containsValue` of the runner of
// JavaScript, `contains` of the server).
//
//   node --test tests/
//
// The component and its helpers are the real ones, their TypeScript transpiled here with what they import ; Angular
// and the services are stand-ins.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const EDITOR = path.join(ROOT, 'common/app/components/am-test-cases/test-case-mocks-editor/test-case-mocks-editor.c.ts');
const TEXT = path.join(ROOT, 'common/app/components/am-test-cases/test-case-mocks-editor/test-case-mock-text.ts');

const decorator = () => target => target;
const STAND_INS = {
    '@angular/core': { Component: decorator, ChangeDetectionStrategy: { OnPush: 0 } },
};

/** A module of the panel, transpiled ; what it imports by a relative path too, anything else a stand-in. */
const loaded = new Map();
function load(file) {
    if (loaded.has(file)) return loaded.get(file).exports;
    const module = { exports: {} };
    loaded.set(file, module);
    const { outputText } = ts.transpileModule(fs.readFileSync(file, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, experimentalDecorators: true, useDefineForClassFields: false },
        fileName: file,
    });
    const ask = id => {
        if (STAND_INS[id]) return STAND_INS[id];
        if (!id.startsWith('.')) return {};
        const resolved = path.resolve(path.dirname(file), id);
        if (/test-case-mocks-editor\.styles$|\/services\//.test(resolved)) return {};
        return load(fs.existsSync(`${resolved}.ts`) ? `${resolved}.ts` : path.join(resolved, 'index.ts'));
    };
    new Function('module', 'exports', 'require', outputText)(module, module.exports, ask);
    return module.exports;
}

const text = load(TEXT);
const { TestCaseMocksEditorC } = load(EDITOR);

function editor() {
    const element = { querySelector: () => null, querySelectorAll: () => [] };
    return new TestCaseMocksEditorC({ markForCheck() {} }, { nativeElement: element }, {}, {});
}

test('an object asks for what it has, inside objects too', () => {
    assert.ok(text.containsValue({ find: { status: 'paid' } }, { find: { status: 'paid', customer: 7 }, limit: 5 }));
    assert.ok(!text.containsValue({ find: { status: 'paid' } }, { find: { status: 'open' } }));
    assert.ok(!text.containsValue({ ids: [1, 2] }, { ids: [1, 2, 3] }), 'a list asks for as many items');
    assert.ok(text.containsValue({ ids: [{ a: 1 }] }, { ids: [{ a: 1, b: 2 }] }));
    assert.ok(text.containsValue({ shipping_id: null }, { id: 1 }), 'null asks for null or no key');
    assert.ok(!text.containsValue({ shipping_id: null }, { shipping_id: 4 }));
    // A condition which asks for less covers one which asks for more : the mock before hides the one after.
    const parsed = value => text.parseMockText(JSON.stringify(value));
    assert.ok(text.conditionCovers(parsed({ collection: 'orders' }), parsed({ collection: 'orders', find: { status: 'paid' } })));
    assert.ok(text.conditionCovers(parsed({ find: { status: 'paid' } }), parsed({ find: { status: 'paid', total: 3 } })));
    assert.ok(!text.conditionCovers(parsed({ find: { status: 'paid' } }), parsed({ find: { status: 'open' } })));
});

test('the code of a mock says its error and how many calls it answers', () => {
    const query = text.parseMockText('{ "collection": "orders" }');
    const error = text.parseMockText('{ "message": "The database is down.", "code": 503 }');
    assert.equal(
        text.codeMockText('db.getAll', [query], error, true, 2),
        "{ method: 'db.getAll', when: [{ collection: 'orders' }], error: { message: 'The database is down.', code: 503 }, times: 2 }",
    );
    assert.equal(text.codeMockText('system.hash', [], text.parseMockText('Hashing is off.'), true), "{ method: 'system.hash', error: 'Hashing is off.' }");
    assert.equal(text.codeMockText('system.hash', [], text.parseMockText(''), true), "{ method: 'system.hash', error: true }");
    assert.equal(text.codeMockText('db.count', [], text.parseMockText('2')), "{ method: 'db.count', return: 2 }");
    assert.deepEqual(text.timesOf(''), {});
    assert.deepEqual(text.timesOf(' 3 '), { times: 3 });
    assert.ok(text.timesOf('0').error && text.timesOf('1.5').error && text.timesOf('x').error);
});

test('a mock which fails the call, and its count, are saved and read again', () => {
    const tab = editor();
    tab.setMocks([
        { method: 'SCHEMA_GET_ALL', conditionArr: [{ type: 'object', value: '{"collection":"orders","find":{"status":"paid"}}' }], mockReturnType: 'error', mockReturnValue: '{ "message": "The database is down.", "code": 503 }', times: 2 },
        { method: 'SCHEMA_GET_ALL', conditionArr: [], mockReturnType: 'object', mockReturnValue: '[{"id":1}]' },
    ]);
    const first = tab.views[0];
    assert.equal(first.fails, true);
    assert.equal(first.times, 2);
    assert.equal(first.warning, undefined, 'an object inside a condition matches : nothing is said of it');
    assert.equal(first.returnLine, "fails : { message: 'The database is down.', c… · 2 calls", 'the value in a few characters');
    // On the card the label says "fails" and the count stands beside the value, which alone gives way to a narrow card
    assert.equal(first.answerLine, "{ message: 'The database is down.', c…");
    const card = fs.readFileSync(path.join(path.dirname(EDITOR), 'test-case-mocks-editor.c.html'), 'utf8');
    assert.match(card, /<span class="mk-card-value">\{\{ view\.answerLine \}\}<\/span><span class="mk-card-times" \*ngIf="view\.times">/);
    // The mock which answers every call is below one which answers two calls only : it is not hidden.
    assert.equal(tab.views[1].hiddenBy, null);
    const { mocks, error } = tab.collect();
    assert.equal(error, undefined);
    assert.deepEqual(mocks, [
        { method: 'SCHEMA_GET_ALL', conditionArr: [{ type: 'object', value: '{"collection":"orders","find":{"status":"paid"}}' }], mockReturnType: 'error', mockReturnValue: '{ "message": "The database is down.", "code": 503 }', times: 2 },
        { method: 'SCHEMA_GET_ALL', conditionArr: [], mockReturnType: 'object', mockReturnValue: '[{"id":1}]' },
    ]);
});

test('a mock is switched to an error, and a count which is no count stops the save', () => {
    const tab = editor();
    tab.addBlank();
    const draft = tab.drafts[0];
    tab.setMethod(draft, 'HASH_DATA');
    tab.setFails(draft, true);
    assert.equal(draft.answer, '{ "message": "The database is down.", "code": 503 }', 'an empty answer starts as an error');
    draft.answer = 'Hashing is off.';
    draft.times = '0';
    tab.changed();
    assert.equal(tab.collect().error, 'Mock 1 : How many calls : A whole number above 0, or nothing for every call.');
    draft.times = '';
    tab.changed();
    assert.deepEqual(tab.collect().mocks, [{ method: 'HASH_DATA', conditionArr: [], mockReturnType: 'error', mockReturnValue: 'Hashing is off.' }]);
    // A mock which answers every call before another of the same call hides it.
    tab.addBlank();
    tab.setMethod(tab.drafts[1], 'HASH_DATA');
    tab.setFails(tab.drafts[0], false);
    assert.equal(tab.views[1].hiddenBy, 0);
    // The template of a call which fails.
    const failing = text.MOCK_TEMPLATES.find(template => template.fails);
    tab.addFromTemplate(failing);
    assert.equal(tab.views[2].fails, true);
    assert.equal(tab.views[2].code, "{ method: 'db.getAll', error: { message: 'The database is down.', code: 503 } }");
});
