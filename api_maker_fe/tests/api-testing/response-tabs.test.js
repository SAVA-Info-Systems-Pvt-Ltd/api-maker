/* eslint-disable */
// API Testing, the tabs of the response (src/app/modules/api-info/api-testing/api-list/response-tabs.ts) : Response
// first, then Logs, Docs and API Docs ; the code editor shows when the tab shows code. The template of the page
// (api-list.c.html) is read with the compiler of Angular.
//
//   node --test tests/api-testing/
//
// The file is the real one, its TypeScript transpiled here.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const PAGE = path.join(ROOT, 'src/app/modules/api-info/api-testing/api-list');

const loaded = new Map();

function load(file) {
    const source = `${file}.ts`;
    if (loaded.has(source)) return loaded.get(source).exports;
    const { outputText } = ts.transpileModule(fs.readFileSync(source, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
        fileName: source,
    });
    const module = { exports: {} };
    loaded.set(source, module);
    const ask = (id) => {
        const base = id.startsWith('.') ? path.resolve(path.dirname(source), id) : null;
        if (base && fs.existsSync(`${base}.ts`)) return load(base);
        throw new Error(`${path.relative(ROOT, source)} asks for ${id} : the test has no stand-in for it`);
    };
    new Function('module', 'exports', 'require', outputText)(module, module.exports, ask);
    return module.exports;
}

const { RESPONSE_TABS, showsCode } = load(path.join(PAGE, 'response-tabs'));
const { EAPICategory } = load(path.join(ROOT, 'src/app/enums/shared/EAPICategory'));

/** A tab of API Testing : an item of a kind chosen, a hook of it tried or not. */
const tabOf = (category, { api = { id: 'a1' }, testHook = false } = {}) => ({ api, apiCategory: { id: category }, testHook });

test('a tab shows code when its item holds code, or a hook of it is tried', () => {
    for (const category of [
        EAPICategory.CUSTOM_APIS, EAPICategory.EVENTS, EAPICategory.SCHEDULERS, EAPICategory.PROCESS_INITIALIZER,
        EAPICategory.WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE, EAPICategory.MIGRATION_SCRIPT, EAPICategory.INSTANCE_HOOKS,
        EAPICategory.DATABASE_HOOKS, EAPICategory.COLLECTION_HOOKS, EAPICategory.TOKEN_GENERATORS,
    ]) {
        assert.equal(showsCode(tabOf(category)), true, category);
        // Nothing chosen yet : no code.
        assert.equal(showsCode(tabOf(category, { api: null })), false, category);
    }
    // The APIs of a table and the system APIs : the code of a hook alone, while it is tried.
    for (const category of [EAPICategory.INSTANCES, EAPICategory.SYSTEM_APIS]) {
        assert.equal(showsCode(tabOf(category)), false, category);
        assert.equal(showsCode(tabOf(category, { testHook: true })), true, category);
    }
    assert.equal(showsCode(tabOf(EAPICategory.REDIS)), false);
    assert.equal(showsCode(null), false);
    assert.equal(showsCode({ api: { id: 'a1' } }), false);
});

test('Response is the first tab, the places of the tabs never move', () => {
    assert.deepEqual(RESPONSE_TABS, { response: 0, logs: 1, docs: 2, apiDocs: 3 });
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
const inputOf = (node, name) => source(node.inputs?.find(input => input.name === name)?.value);

test('the page shows the tab chosen, Response first', async () => {
    const file = path.join(PAGE, 'api-list.c.html');
    const nodes = await elementsOf(file);
    const views = nodes.filter(node => node.name === 'p-tabView');
    const response = views.find(node => inputOf(node, 'activeIndex') === 'respActiveIndex');
    assert.ok(response, 'the tabs of the response show the tab chosen');
    const changed = source(response.outputs.find(output => output.name === 'activeIndexChange')?.handler);
    assert.match(changed, /respActiveIndex = \$event/);
    assert.match(changed, /responseTabSelected\(\)/);

    // Response comes first : no tab of a debugger before it.
    const panels = response.children.filter(node => node.name === 'p-tabPanel' || node.tagName === 'p-tabPanel');
    const within = [];
    const walk = list => list.forEach(node => { within.push(node); walk(node.children || []); });
    walk(panels[0].children);
    assert.ok(within.some(node => node.attributes?.some(attr => attr.name === 'data-test' && attr.value === 'response-tab')), 'the first tab is the Response tab');
    const html = fs.readFileSync(file, 'utf8');
    assert.ok(!html.includes('debug-tab'), 'no Debug tab');

    // The code editor is there when the tab shows code.
    const ngIfs = nodes.filter(node => node.templateAttrs?.some(attr => attr.name === 'ngIf')).map(node => source(node.templateAttrs.find(attr => attr.name === 'ngIf').value));
    assert.ok(ngIfs.includes('showsCode(tab)'), 'the code editor');
});
