/* eslint-disable */
// API Testing, the tabs "Pre Hooks" and "Post Hooks" of an API of a table : the hooks of its instance, its database and
// its table run for it too (backend : `levelHooks` of the list of the APIs of a table). The tabs show them with the
// hooks of the API, in the order they all run, and count them; only the hooks of the API are edited, ordered and
// switched there.
//
//   node --test tests/
//
// The TypeScript of the panel is transpiled and run as it is : Angular and the services the component uses are
// stand-ins. The templates are read with the compiler of Angular.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const HOOKS = path.join(ROOT, 'src/app/modules/api-info/api-testing/api-list/hooks/hooks.c');
const LEVELS = path.join(ROOT, 'src/app/modules/api-info/api-testing/api-list/hooks/level-hooks');

const decorator = () => () => undefined;
const STAND_INS = {
    '@angular/core': {
        Component: () => target => target,
        Injectable: () => target => target,
        Input: decorator,
        Output: decorator,
        EventEmitter: class {},
        ChangeDetectionStrategy: { OnPush: 1 },
    },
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
        // The types of the schemas are a big generated file : what the component takes of it.
        if (id.endsWith('/schema-types/types')) return { ERequestMethod: { GET: 'GET' } };
        const base = id.startsWith('.') ? path.resolve(path.dirname(source), id) : path.join(ROOT, id);
        if (fs.existsSync(`${base}.ts`)) return load(base);
        throw new Error(`${path.relative(ROOT, source)} asks for ${id} : the test has no stand-in for it`);
    };
    new Function('module', 'exports', 'require', outputText)(module, module.exports, ask);
    return module.exports;
}

const { HooksC } = load(HOOKS);
const { hookRowsInRunOrder, hooksCount, levelHookTooltip } = load(LEVELS);
const { MoveS } = load(path.join(ROOT, 'src/app/services/utils/move.s'));
const PRE = 'PRE_REQUEST';
const POST = 'POST_REQUEST';

/** A hook of another level, as the list of the APIs of a table says it. */
const of = (level, name, isActive = true) => ({ level, _id: `id of ${name}`, name, isActive, documentId: `row of ${level}`, guid: `guid of ${level}` });
const LEVEL_HOOKS = {
    preHooks: [of('INSTANCE', 'instance before'), of('DATABASE', 'database before', false), of('COLLECTION', 'table before')],
    postHooks: [of('COLLECTION', 'table after'), of('INSTANCE', 'instance after')],
};
const own = name => ({ _id: `own ${name}`, name, isActive: true, hookType: 'pre-hooks' });

test('before an API the hooks of its instance, database and table come first, after it its own come first', () => {
    const before = hookRowsInRunOrder([own('mine')], LEVEL_HOOKS, PRE);
    assert.deepEqual(before.map(row => row.name), ['instance before', 'database before', 'table before', 'mine']);
    assert.deepEqual(before.map(row => row.levelHook?.level || 'API'), ['INSTANCE', 'DATABASE', 'COLLECTION', 'API']);
    assert.equal(before[1].isActive, false, 'a hook which is switched off is shown so');
    const after = hookRowsInRunOrder([own('mine after')], LEVEL_HOOKS, POST);
    assert.deepEqual(after.map(row => row.name), ['mine after', 'table after', 'instance after']);
    // The rows of the other levels are rows of their own : the hooks of the API are the very objects of the API.
    const mine = own('mine');
    assert.equal(hookRowsInRunOrder([mine], LEVEL_HOOKS, PRE)[3], mine);
    assert.notEqual(before[0]._id, LEVEL_HOOKS.preHooks[0]._id, 'no id of a hook of the API can be one of another level');
    // An API without other levels (a custom API, a system API) : its own hooks.
    assert.deepEqual(hookRowsInRunOrder([mine], undefined, PRE), [mine]);
    assert.deepEqual(hookRowsInRunOrder(undefined, undefined, POST), []);
    assert.equal(hooksCount([mine], LEVEL_HOOKS, PRE), 4);
    assert.equal(hooksCount(undefined, LEVEL_HOOKS, POST), 2);
    assert.equal(hooksCount([], undefined, PRE), 0);
    assert.match(levelHookTooltip(LEVEL_HOOKS.preHooks[2]), /hook of the table : it runs for every API of the table\. Change it in API Testing › Collection Hooks\./);
    assert.match(levelHookTooltip(LEVEL_HOOKS.preHooks[1]), /when it is switched on/);
});

/** The list of the pre hooks (or post hooks) of an API with two hooks of its own. */
function listOf(hookType) {
    const hooks = new HooksC({}, {}, {}, new MoveS(), { detectChanges() {} }, {});
    hooks.hookType = hookType;
    const version = { version: '-1', name: 'Original', isActive: true, preHooks: [own('first'), own('second')], postHooks: [own('after')] };
    hooks.tab = { api: { codeVersions: [version], selectedVersion: version, selectedVersionPreHook: version, selectedVersionPostHook: version, levelHooks: LEVEL_HOOKS } };
    hooks.loadGridData();
    return hooks;
}

test('the tab of the pre hooks of an API shows the hooks of the other levels before its own, and orders its own only', () => {
    const hooks = listOf(PRE);
    assert.deepEqual(hooks.shownRows.map(row => row.name), ['instance before', 'database before', 'table before', 'first', 'second']);
    assert.deepEqual(hooks.rows.map(row => row.name), ['first', 'second'], 'what is saved : the hooks of the API');
    assert.equal(hooks.ownIndex(hooks.shownRows[3]), 0);
    assert.equal(hooks.ownIndex(hooks.shownRows[0]), -1);
    // Moved down : the hooks of the API change places, the other levels stay where they run.
    const event = { stopImmediatePropagation() {} };
    hooks.moveDown(event, hooks.shownRows[3]);
    assert.deepEqual(hooks.tab.api.selectedVersion.preHooks.map(hook => hook.name), ['second', 'first']);
    assert.deepEqual(hooks.shownRows.map(row => row.name), ['instance before', 'database before', 'table before', 'second', 'first']);
    hooks.moveUp(event, hooks.shownRows[4]);
    assert.deepEqual(hooks.rows.map(row => row.name), ['first', 'second']);
    // The post hooks : its own, then the ones of the table and the instance.
    assert.deepEqual(listOf(POST).shownRows.map(row => row.name), ['after', 'table after', 'instance after']);
});

/** The elements of a template, walked. */
async function elementsOf(file) {
    const { parseTemplate } = await import('@angular/compiler');
    const parsed = parseTemplate(fs.readFileSync(file, 'utf8'), file, { preserveWhitespaces: false });
    assert.deepEqual(parsed.errors || [], [], `${file} parses`);
    const out = [];
    const walk = nodes => {
        for (const node of nodes || []) {
            out.push(node);
            walk(node.children);
        }
    };
    walk(parsed.nodes);
    return out;
}

const source = ast => ast?.source || '';

test('a row of another level is shown, never picked, switched or moved', async () => {
    const nodes = await elementsOf(`${HOOKS}.html`);
    const table = nodes.find(node => node.name === 'p-table');
    assert.equal(source(table.inputs.find(input => input.name === 'value').value), 'shownRows');
    // The rows of the body : a row of another level can not be selected (to be edited or removed).
    const row = nodes.find(node => node.name === 'tr' && node.inputs?.some(input => input.name === 'pSelectableRow'));
    assert.ok(row, 'the row of a hook');
    assert.equal(source(row.inputs.find(input => input.name === 'pSelectableRowDisabled')?.value), '!!dataItem.levelHook');
    // Its switch and its arrows are the ones of the hooks of the API only.
    const ngIfs = nodes.filter(node => node.templateAttrs?.some(attr => attr.name === 'ngIf')).map(node => [node.tagName || node.name, source(node.templateAttrs.find(attr => attr.name === 'ngIf').value)]);
    assert.ok(ngIfs.some(([tag, condition]) => tag === 'p-checkbox' && condition === '!dataItem.levelHook'), JSON.stringify(ngIfs));
    assert.ok(ngIfs.some(([tag, condition]) => tag === 'ng-container' && condition === '!dataItem.levelHook'), JSON.stringify(ngIfs));
    // Its level is said.
    assert.ok(ngIfs.some(([tag, condition]) => tag === 'span' && condition === 'dataItem.levelHook'), JSON.stringify(ngIfs));
});

test('the tabs of an API count the hooks of the other levels too', async () => {
    const file = path.join(ROOT, 'src/app/modules/api-info/api-testing/api-list/api-list.c.html');
    const html = fs.readFileSync(file, 'utf8');
    assert.ok(!/selectedVersion\??\.(pre|post)Hooks\??\.length/.test(html), 'no counter counts the hooks of the API alone');
    assert.match(html, /hooksCountOf\(tab, EHookType\.PRE_REQUEST, reqActiveIndex === tabIndexReq\?\.hooksPre\)/);
    assert.match(html, /hooksCountOf\(tab, EHookType\.POST_REQUEST, reqActiveIndex === tabIndexReq\?\.hooksPost\)/);
    await elementsOf(file);
});
