/* eslint-disable */
// The search of pages : the ⌘K palette (src/app/shared/c/global-search) and the search of the welcome dashboard
// (src/app/modules/dashboard/am-welcome) find pages in the registry (page-registry.ts). The best answers come first :
// a page named as typed before one found through its keywords.
//
//   node --test tests/
//
// The registry and the palette are the real ones, their TypeScript transpiled here ; what they import is a stand-in.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const REGISTRY = path.join(ROOT, 'src/app/modules/dashboard/am-welcome/page-registry');
const BANDS = path.join(ROOT, 'src/app/modules/dashboard/am-welcome/dash-bands');
const PALETTE = path.join(ROOT, 'src/app/shared/c/global-search/global-search.c');

/** Whatever a module of the panel asks for and the test does not care about : any property, any call, any class. */
const anything = new Proxy(function () {}, {
    get: (target, name) => (name === Symbol.toPrimitive ? () => '' : name === 'prototype' ? {} : anything),
    apply: () => anything,
    construct: () => anything,
});
const decorator = () => target => target;
const STAND_INS = {
    '@angular/core': { Component: decorator, ViewChild: () => () => undefined, HostListener: () => () => undefined, ChangeDetectionStrategy: {} },
};

const loaded = {};
function load(file) {
    if (loaded[file]) return loaded[file];
    const source = `${file}.ts`;
    const { outputText } = ts.transpileModule(fs.readFileSync(source, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, experimentalDecorators: true, useDefineForClassFields: false },
        fileName: source,
    });
    const module = { exports: {} };
    loaded[file] = module.exports;
    const ask = id => {
        if (STAND_INS[id]) return STAND_INS[id];
        // The registry itself, wherever it is asked from
        if (id.endsWith('/page-registry')) return load(REGISTRY);
        // The columns of the dashboard : the palette groups its results as they do
        if (id.endsWith('/dash-bands')) return load(BANDS);
        if (id.endsWith('/EUserType')) return { EUserType: { ADMIN: 'ADMIN', ROOT: 'ROOT', DEVELOPER: 'DEVELOPER' } };
        if (id.endsWith('/EThemeType')) return { EThemeType: { LIGHT: 'light', DARK: 'dark' } };
        return anything;
    };
    new Function('module', 'exports', 'require', outputText)(module, module.exports, ask);
    Object.assign(loaded[file], module.exports);
    return loaded[file];
}

const registry = load(REGISTRY);
const { DASH_PAGES, queryRank, rankedMatches, matchesQuery } = registry;
const page = label => DASH_PAGES.find(p => p.label === label);

test('the rank of a page : its label as typed, its start, its words, then its keywords', () => {
    const migration = page('Database Migration');
    const providers = page('Auth Providers');
    assert.ok(migration && providers, 'both pages are in the registry');
    assert.equal(queryRank(migration, 'database migration'), 0, 'the label as typed');
    assert.equal(queryRank(migration, '  Database   Migration '), 0, 'case and spaces do not count');
    assert.equal(queryRank(migration, 'database mi'), 1, 'the start of the label');
    assert.equal(queryRank(migration, 'migration database'), 2, 'every word in the label');
    assert.equal(queryRank(providers, 'security'), 3, 'found through its keywords and its section');
    assert.equal(queryRank(providers, 'nothing like it'), -1, 'no match');
    assert.equal(queryRank(providers, ''), 0, 'no query : every page');
});

test('the ranked matches : the page named as typed first, the others in their order', () => {
    // The pages an admin sees with the extensions on
    const visible = registry.visiblePages({ extensions: true, userType: 'ADMIN' });
    const found = rankedMatches(visible, 'database migration');
    assert.equal(found[0].label, 'Database Migration');
    const secure = rankedMatches(visible, 'security');
    assert.equal(secure[0].label, 'APIs Security Report & Actions', 'the word in the label first');
    assert.ok(secure.some(p => p.label === 'Auth Providers'), 'a page of the section still matches');
    // Without a query : every page, in the order of the registry
    assert.deepEqual(rankedMatches(visible, '').map(p => p.label), visible.map(p => p.label));
    // The same pages as the matcher finds
    for (const query of ['log', 'schema', 'security', 'test', 'api']) {
        assert.deepEqual(new Set(rankedMatches(visible, query)), new Set(visible.filter(p => matchesQuery(p, query))), query);
    }
});

test('the ranked matches : a deprecated page comes after the others, even named as typed', () => {
    const current = { label: 'Logs', section: 'Operations', keywords: [] };
    const old = { label: 'Old Logs', section: 'Operations', keywords: ['logs'], badgeType: 'deprecated' };
    const named = { label: 'logs', section: 'Operations', keywords: [], badgeType: 'deprecated' };
    assert.deepEqual(rankedMatches([named, old, current], 'logs').map(p => p.label), ['Logs', 'logs', 'Old Logs']);
});

test('the ⌘K palette : Enter opens the page named as typed', () => {
    const { GlobalSearchC } = load(PALETTE);
    const palette = new GlobalSearchC({ url: '/api-info' }, { markForCheck() {} }, { gUser: { userType: 'ADMIN' }, getUserPath: () => 'admin' }, { backendSettings: { extensions: true } }, {}, { theme: { value: 'dark' } });
    palette.query = 'database migration';
    palette.compute();
    assert.equal(palette.flat[0].label, 'Database Migration', 'the first row, the one Enter opens');
    assert.equal(palette.grouped[0].pages[0], palette.flat[0], 'its section comes first');
    // Without a query the groups are the columns of the dashboard, in its order, then the docs links
    palette.query = '';
    palette.compute();
    assert.deepEqual(palette.grouped.map(g => g.title), ['Development', 'Testing', 'Deployment', 'Security', 'Maintenance', 'Docs & Learning']);
    assert.deepEqual(palette.grouped.map(g => g.band), ['development', 'testing', 'deployment', 'security', 'maintenance', undefined]);
    const { dashBands } = load(BANDS);
    const testing = dashBands(registry.visiblePages({ extensions: true, userType: 'ADMIN' })).find(b => b.key === 'testing');
    assert.deepEqual(palette.grouped[1].pages.map(p => p.label), testing.tiles.concat(testing.more).map(p => p.label), 'the pages in the order of the column');
});

test('the ⌘K palette : the name of a column lists its pages', () => {
    const { GlobalSearchC } = load(PALETTE);
    const palette = new GlobalSearchC({ url: '/api-info' }, { markForCheck() {} }, { gUser: { userType: 'ADMIN' }, getUserPath: () => 'admin' }, { backendSettings: { extensions: true } }, {}, { theme: { value: 'dark' } });
    palette.query = 'testing';
    palette.compute();
    const testing = palette.grouped.find(g => g.title === 'Testing');
    assert.ok(testing, 'the Testing group');
    for (const label of ['API Testing', 'Test Cases', 'Dev Account']) assert.ok(testing.pages.some(p => p.label === label), label);
    palette.query = 'maintenance';
    palette.compute();
    assert.deepEqual(palette.grouped.map(g => g.title), ['Maintenance']);
    // the search of the dashboard keeps the sections of the registry
    assert.equal(matchesQuery(page('Auth Providers'), 'security'), true);
});
