/* eslint-disable */
// The five columns of the welcome dashboard (src/app/modules/dashboard/am-welcome/dash-bands.ts) : the sections of the
// website, Development, Testing, Deployment, Security and Maintenance. The menus of the top bar are the same five columns
// (src/app/shared/c/header/header-menus.ts) ; the ⌘K palette keeps the sections of the registry (page-registry.ts).
//
//   node --test tests/
//
// The registry and the columns are the real ones, their TypeScript transpiled here.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const FOLDER = path.join(ROOT, 'src/app/modules/dashboard/am-welcome');
const USER = { ADMIN: 'ADMIN', ROOT: 'ROOT', DEVELOPER: 'DEVELOPER' };

const loaded = {};
function load(file) {
    if (loaded[file]) return loaded[file];
    const source = `${file}.ts`;
    const { outputText } = ts.transpileModule(fs.readFileSync(source, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
        fileName: source,
    });
    const module = { exports: {} };
    loaded[file] = module.exports;
    const ask = (id) => {
        if (id.endsWith('/EUserType')) return { EUserType: USER };
        if (id.startsWith('.')) return load(path.resolve(path.dirname(file), id));
        throw new Error(`unexpected import ${id}`);
    };
    new Function('module', 'exports', 'require', outputText)(module, module.exports, ask);
    Object.assign(loaded[file], module.exports);
    return loaded[file];
}

const registry = load(path.join(FOLDER, 'page-registry'));
const { DASH_BANDS, MIN_FEATURED, dashBands, dashBandOf, dashBandNameOf } = load(path.join(FOLDER, 'dash-bands'));
const { bandMenus, LIST_ROWS, ROOT_MENUS } = load(path.join(ROOT, 'src/app/shared/c/header/header-menus'));
const { DASH_PAGES, EDashSection, dashSectionOf, visiblePages } = registry;

/** The pages of the columns : not the docs links next to the search, not the deprecated row. */
const inColumns = (pages) => pages.filter((page) => ![EDashSection.RESOURCES, EDashSection.DEPRECATED].includes(dashSectionOf(page)));
const labels = (pages) => pages.map((page) => page.label);
const named = DASH_BANDS.flatMap((band) => [...band.featured, ...band.pages]);

test('the five columns are the sections of the website, in its order', () => {
    assert.deepEqual(DASH_BANDS.map((band) => band.name), ['Development', 'Testing', 'Deployment', 'Security', 'Maintenance']);
    for (const band of DASH_BANDS) {
        assert.ok(band.short.length <= 8, `${band.name} : a tab of a phone holds 8 letters`);
        assert.match(band.faIcon, /^fas fa-[a-z-]+$/, band.name);
    }
});

test('every page of the columns is placed on purpose, once', () => {
    const placed = new Set(named);
    assert.equal(placed.size, named.length, `named twice : ${named.filter((label, at) => named.indexOf(label) !== at)}`);
    assert.deepEqual(named.filter((label) => !DASH_PAGES.some((page) => page.label === label)), [], 'a column names a page the registry does not have');
    assert.deepEqual(labels(inColumns(DASH_PAGES)).filter((label) => !placed.has(label)), [], 'a page of the registry no column names');
});

test('an administrator sees every page once, each column opening with its large pages', () => {
    const pages = visiblePages({ extensions: true, userType: USER.ADMIN });
    const bands = dashBands(pages);
    assert.deepEqual(bands.map((band) => band.key), ['development', 'testing', 'deployment', 'security', 'maintenance']);
    const shown = bands.flatMap((band) => [...band.tiles, ...band.more]);
    assert.deepEqual(labels(shown).sort(), labels(inColumns(pages)).sort());
    for (const band of bands) {
        assert.deepEqual(labels(band.tiles), DASH_BANDS.find((def) => def.key === band.key).featured, band.name);
        assert.equal(band.count, band.tiles.length + band.more.length, band.name);
    }
});

test('a developer without the extensions : what is hidden leaves, the columns still open with large pages', () => {
    const pages = visiblePages({ extensions: false, userType: USER.DEVELOPER });
    const bands = dashBands(pages);
    const shown = bands.flatMap((band) => [...band.tiles, ...band.more]);
    assert.deepEqual(labels(shown).sort(), labels(inColumns(pages)).sort());
    for (const band of bands) assert.ok(band.tiles.length >= Math.min(MIN_FEATURED, band.count), `${band.name} : ${labels(band.tiles)}`);
    // A large page hidden : the first of the list moves up.
    const admin = visiblePages({ extensions: true, userType: USER.ADMIN });
    const testing = dashBands(admin.filter((page) => page.label !== 'Test Cases')).find((band) => band.key === 'testing');
    assert.deepEqual(labels(testing.tiles), ['API Testing', 'Dev Account'], 'the first of the list move up');
});

test('a new page no column names still shows : at the end of the list of the column of its section', () => {
    const fresh = { label: 'Brand New Page', section: EDashSection.OPERATIONS, route: '/new/page' };
    const pages = [...visiblePages({ extensions: true, userType: USER.ADMIN }), fresh];
    assert.equal(dashBandOf(fresh), 'maintenance');
    const maintenance = dashBands(pages).find((band) => band.key === 'maintenance');
    assert.equal(maintenance.more[maintenance.more.length - 1], fresh);
    assert.equal(dashBandOf({ ...fresh, section: EDashSection.DATABASE }), 'development');
    assert.equal(dashBandOf({ ...fresh, section: EDashSection.RESOURCES }), undefined, 'docs links stay next to the search');
    assert.equal(dashBandOf({ ...fresh, badgeType: 'deprecated' }), undefined, 'deprecated pages stay in the bottom row');
});

test('the pages the specs and the video flows open as large ones stay large', () => {
    // a.dash-tile with "Instance API (DB API)" : video flow 10_deep_populate/02-schema-links ; "API Testing" : 10_deep_populate/01-one-db
    const featured = DASH_BANDS.flatMap((band) => band.featured);
    for (const label of ['Instance API (DB API)', 'API Testing']) assert.ok(featured.includes(label), label);
});

test('the menus of the top bar are the columns : same names, icons, colours, pages and order', () => {
    for (const [userType, extensions] of [[USER.ADMIN, true], [USER.DEVELOPER, false]]) {
        const pages = visiblePages({ extensions, userType });
        const bands = dashBands(pages);
        const menus = bandMenus(pages);
        assert.deepEqual(menus.map((menu) => menu.key), bands.map((band) => band.name), userType);
        menus.forEach((menu, at) => {
            const band = bands[at];
            assert.equal(menu.accent, band.key, menu.key);
            assert.equal(menu.short, band.short, menu.key);
            assert.equal(menu.faIcon, band.faIcon, menu.key);
            assert.deepEqual(labels(menu.tiles), labels(band.tiles), `${menu.key} : the large pages`);
            assert.deepEqual(labels(menu.more), labels(band.more), `${menu.key} : the list`);
            assert.equal(menu.tileCols, 1, menu.key);
            assert.equal(menu.listCols, band.more.length > LIST_ROWS ? 2 : 1, menu.key);
        });
    }
    // An administrator : the long list of Development reads in two columns, the short lists say what each page is for.
    const admin = bandMenus(visiblePages({ extensions: true, userType: USER.ADMIN }));
    assert.deepEqual(admin.map((menu) => menu.listCols), [2, 1, 1, 1, 1]);
    // The root user keeps its own menus, in the brand colours.
    assert.deepEqual(ROOT_MENUS.map((menu) => menu.key), ['Accounts', 'Settings']);
    assert.ok(ROOT_MENUS.every((menu) => menu.accent === 'brand'));
});

test('the ⌘K palette keeps the sections of the registry', () => {
    assert.deepEqual(registry.DASH_SECTIONS.map((section) => section.key),
        ['APIs & Logic', 'Security', 'Database', 'Operations', 'Docs & Learning', 'Deprecated Features']);
});

test('the column of a page names its menu of the top bar', () => {
    const named = (label) => dashBandNameOf(DASH_PAGES.find((page) => page.label === label));
    assert.equal(named('Custom API'), 'Development');
    assert.equal(named('API Testing'), 'Testing');
    assert.equal(named('Git Integration'), 'Deployment');
    assert.equal(named('Secret Management'), 'Security');
    assert.equal(named('Log Explorer'), 'Maintenance');
    assert.equal(dashBandNameOf({ label: 'Docs', section: EDashSection.RESOURCES }), undefined, 'the docs links have no menu');
});

test('the account of a project moved from Supabase, and it only, has the tile Supabase first in its Development list', () => {
    const { supabaseShown } = registry;
    assert.equal(supabaseShown({ supabase: { project: 'teamboard', adminPath: 'team' } }, 'team'), true);
    assert.equal(supabaseShown({ supabase: { project: 'teamboard', adminPath: 'team' } }, 'other'), false, 'another account of the server');
    assert.equal(supabaseShown({}, 'team'), false, 'a server which runs no project');
    assert.equal(supabaseShown(undefined, undefined), false);
    const others = visiblePages({ extensions: true, userType: USER.ADMIN });
    assert.ok(!labels(others).includes('Supabase'));
    const project = dashBands(visiblePages({ extensions: true, userType: USER.ADMIN, supabase: true }));
    const development = project.find((band) => band.key === 'development');
    assert.equal(development.more[0].label, 'Supabase');
    assert.equal(development.more[0].route, '/supabase/home');
    assert.equal(dashBandNameOf(development.more[0]), 'Development');
    assert.ok(DASH_PAGES.find((page) => page.label === 'Supabase').keywords.includes('mailpit'), 'the palette finds it by its pages');
});
