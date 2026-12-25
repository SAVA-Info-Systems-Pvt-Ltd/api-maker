/* eslint-disable */
// The sandboxes on the servers, on the Sandbox Settings page (src/app/modules/utility/sandbox-settings/sandbox-capacity-c,
// in the card between "Images and sandboxes" and "Allowed Origins", and the page which saves what it edits) : how many
// sandboxes of each language every server runs (0 : automatic, from the cores of each server), how long an idle one
// stays (empty : the default of each server, 0 : never), when they restart, and what some servers have of their own
// (`settings.sandbox.sandboxCount`, `removeSandboxInactiveSinceMinutes`, `servers` of the admin user : `sandbox_env` of
// the server reads them the same way).
//
//   node --test tests/
//
// The component and the page are the real ones, their TypeScript transpiled here ; the services they are given are
// stand-ins which keep what they were sent. The templates are read with the compiler of Angular.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const PART = path.join(ROOT, 'src/app/modules/utility/sandbox-settings/sandbox-capacity-c/sandbox-capacity.c');
const PAGE = path.join(ROOT, 'src/app/modules/utility/sandbox-settings/sandbox-settings-c/sandbox-settings.c');

function transpiled(file) {
    const source = `${file}.ts`;
    return ts.transpileModule(fs.readFileSync(source, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, experimentalDecorators: true, useDefineForClassFields: false },
        fileName: source,
    }).outputText;
}

function run(code, ask) {
    const module = { exports: {} };
    new Function('module', 'exports', 'require', code)(module, module.exports, ask);
    return module.exports;
}

class EventEmitter {
    constructor() { this.sent = []; }
    emit(value) { this.sent.push(value); }
}

const decorator = () => target => target;
const core = { Component: decorator, Input: () => () => undefined, Output: () => () => undefined, ViewChild: () => () => undefined, EventEmitter };
const PARTS = path.join(ROOT, 'src/app/modules/utility/sandbox-settings');
const resourcesModule = run(transpiled(path.join(PARTS, 'sandbox-resources')), () => ({}));
const capacityModule = run(transpiled(PART), id => (id === '@angular/core' ? core : id.endsWith('/sandbox-resources') ? resourcesModule : {}));
const { SandboxCapacityC, AUTOMATIC_COUNT, idleText, countOf, minutesOf, MOST_SANDBOXES, MOST_IDLE_MINUTES } = capacityModule;
const functionsModule = run(transpiled(path.join(PARTS, 'edge-functions-c/edge-functions.c')), id => (id === '@angular/core' ? core : {}));
const permissionsModule = run(transpiled(path.join(PARTS, 'sandbox-permissions')), () => ({}));
const models = run(transpiled(path.join(ROOT, 'src/app/interfaces/shared/models/ISandbox')), () => ({}));
const queryParams = run(transpiled(path.join(ROOT, 'common/app/enums/EQueryParam')), () => ({}));
const { SandboxSettingsC, SANDBOX_TABS, tabOf } = run(transpiled(PAGE), id => {
    if (id === '@angular/core') return core;
    if (id === 'lodash') return require('lodash');
    if (id.endsWith('/sandbox-capacity.c')) return capacityModule;
    if (id.endsWith('/edge-functions.c')) return functionsModule;
    if (id.endsWith('/sandbox-permissions')) return permissionsModule;
    if (id.endsWith('/sandbox-resources')) return resourcesModule;
    if (id.endsWith('/ISandbox')) return models;
    if (id.endsWith('/EQueryParam')) return queryParams;
    if (id.endsWith('/types/monaco/monaco')) return { editor: {} };
    if (id.endsWith('/InterfaceProps')) return { IModelBaseProps: { _id: '_id' } };
    return {};
});

/** Three servers which are there (this one has 10 cores), as the overview of the server answers. */
function overview(more = {}) {
    return {
        server: 'mac:48246',
        servers: {
            'mac:48246': { name: 'server1', address: 'http://10.0.0.5:48246', version: '4.0.0', live: true, cores: 10, automaticCount: 1, defaultIdleMinutes: 5 },
            'db-box:48246': { name: 'server2', address: 'http://10.0.0.6:48246', version: '4.0.0', live: true, cores: 32, automaticCount: 1, defaultIdleMinutes: 5 },
            'web-box:48246': { name: 'server4', address: 'http://10.0.0.7:48246', version: '4.0.0', live: true, cores: 4, automaticCount: 1, defaultIdleMinutes: 0.5 },
        },
        sandboxCount: 3,
        automaticCount: 1,
        cores: 10,
        idleMinutes: 5,
        defaultIdleMinutes: 5,
        environments: [],
        ...more,
    };
}

/** The card with what the page edits. */
function part(capacity, answered = overview()) {
    const component = new SandboxCapacityC();
    component.capacity = capacity;
    component.overview = answered;
    component.restartChange = new EventEmitter();
    return component;
}

const KEPT = () => [
    { server: 'db-box:48246', name: 'server2', sandboxCount: 6, removeSandboxInactiveSinceMinutes: 0 },
    { server: 'old-box:48246', name: 'server3', sandboxCount: 1, removeSandboxInactiveSinceMinutes: 2 },
];

test('an automatic count is one sandbox, whose runners grow to the cores of the server, as the backend counts it', () => {
    assert.equal(AUTOMATIC_COUNT, 1);
    assert.equal(MOST_SANDBOXES, 50);
    assert.equal(MOST_IDLE_MINUTES, 525600);
});

test('minutes are said as a person reads them, and what is typed is read as a count or as minutes', () => {
    const said = [[0, 'never'], [0.25, '30 s'], [0.5, '30 s'], [1.5, '1.5 min'], [5, '5 min'], [60, '1 h'], [90, '1 h 30 min'], [1440, '1 d'], [2000, '1 d 9 h'], [null, ''], [-1, ''], [NaN, '']];
    for (const [minutes, text] of said) assert.equal(idleText(minutes), text, String(minutes));
    // A count : a whole number from 0 (automatic) to 50 ; nothing, or what is no number, is automatic.
    for (const [typed, count] of [['', 0], [null, 0], ['x', 0], ['3', 3], [' 4 ', 4], [2.6, 3], [-4, 0], [99, 50]]) {
        assert.equal(countOf(typed), count, JSON.stringify(typed));
    }
    // Minutes : nothing is the default (null), 0 never, a year at the most.
    for (const [typed, minutes] of [['', null], [null, null], ['x', null], ['0', 0], [0, 0], [2.5, 2.5], ['90', 90], [-1, 0], [1e9, 525600]]) {
        assert.equal(minutesOf(typed), minutes, JSON.stringify(typed));
    }
});

test('every server is a row : this one first, then the ones which are there, then the ones kept which are away', () => {
    const component = part({ sandboxCount: 0, idleMinutes: null, servers: KEPT() });
    const rows = component.rows;
    assert.deepEqual(rows.map(o => [o.name, o.isThis, o.live]), [
        ['server1', true, true], ['server2', false, true], ['server4', false, true], ['server3', false, false],
    ]);
    const [here, big, small, away] = rows;
    // This server : automatic, one sandbox whose runners grow to its 10 cores ; the default idle minutes of the server.
    assert.deepEqual([here.count, here.isAutomatic, here.cores, here.idle, here.idleFrom, here.own], [1, true, 10, 5, 'default', null]);
    // Its own settings : 6 sandboxes, idle ones kept.
    assert.deepEqual([big.count, big.isAutomatic, big.idle, big.idleFrom, big.cores], [6, false, 0, 'server', 32]);
    assert.equal(big.own, component.capacity.servers[0], 'the row edits what the page saves');
    // Each server its own default : half a minute on that one.
    assert.deepEqual([small.count, small.idle, small.idleFrom], [1, 0.5, 'default']);
    // A server which is away : known by the name it had, its cores unknown ; automatic would be one sandbox there too.
    assert.deepEqual([away.id, away.name, away.cores, away.automatic, away.count, away.idle], ['old-box:48246', 'server3', null, 1, 1, 2]);
    assert.equal(component.here, here);
    // A server the overview knows only from the images it built once, and which is away : no row, unless the account
    // keeps settings for it.
    const gone = overview();
    gone.servers['gone:48246'] = { name: 'old', address: '', version: '', live: false, cores: null, automaticCount: null, defaultIdleMinutes: null };
    assert.deepEqual(part({ sandboxCount: 0, idleMinutes: null, servers: [] }, gone).rows.map(o => o.name), ['server1', 'server2', 'server4']);
    const keptGone = part({ sandboxCount: 0, idleMinutes: null, servers: [{ server: 'gone:48246', name: 'old', sandboxCount: 3, removeSandboxInactiveSinceMinutes: null }] }, gone);
    assert.deepEqual(keptGone.rows.map(o => [o.name, o.live, o.count]), [['server1', true, 1], ['server2', true, 1], ['server4', true, 1], ['old', false, 3]]);
    // The rows are made again only when what they are made of changed.
    assert.equal(component.rows, rows);
    component.capacity.sandboxCount = 4;
    assert.notEqual(component.rows, rows);
});

test('the settings of every server reach the servers without settings of their own', () => {
    const kept = KEPT();
    kept.push({ server: 'web-box:48246', name: 'server4', sandboxCount: null, removeSandboxInactiveSinceMinutes: null });
    const component = part({ sandboxCount: 4, idleMinutes: 30, servers: kept });
    const of = name => component.rows.find(o => o.name === name);
    assert.deepEqual([of('server1').count, of('server1').isAutomatic, of('server1').idle, of('server1').idleFrom], [4, false, 30, 'every']);
    assert.deepEqual([of('server2').count, of('server2').idle], [6, 0], 'its own win');
    // Settings of its own which say nothing of a value : the one of every server.
    assert.deepEqual([of('server4').count, of('server4').idle, of('server4').idleFrom], [4, 30, 'every']);
    // 0 of every server : automatic on each, one sandbox whose runners grow to its cores.
    component.capacity.sandboxCount = 0;
    assert.deepEqual([of('server1').count, of('server4').count, of('server4').isAutomatic, of('server4').cores], [1, 1, true, 4]);
    component.capacity.idleMinutes = 0;
    assert.deepEqual([of('server1').idle, of('server1').idleFrom], [0, 'every']);
});

test('a server gets settings of its own, starting as what it runs with, and gives them back', () => {
    const component = part({ sandboxCount: 5, idleMinutes: null, servers: KEPT() });
    const here = component.rows[0];
    component.setOwn(here, true);
    assert.deepEqual(component.capacity.servers[2], { server: 'mac:48246', name: 'server1', sandboxCount: 5, removeSandboxInactiveSinceMinutes: null });
    component.setOwn(component.rows[0], true);
    assert.equal(component.capacity.servers.length, 3, 'once');
    const own = component.rows[0].own;
    component.stepServer(own, 1);
    component.setServerIdle(own, '15');
    assert.deepEqual([own.sandboxCount, own.removeSandboxInactiveSinceMinutes], [6, 15]);
    assert.deepEqual([component.rows[0].count, component.rows[0].idle, component.rows[0].idleFrom], [6, 15, 'server']);
    component.toggleServerNever(own);
    assert.equal(own.removeSandboxInactiveSinceMinutes, 0);
    component.toggleServerNever(own);
    assert.equal(own.removeSandboxInactiveSinceMinutes, null, 'back to every server');
    component.setServerCount(own, '');
    assert.equal(own.sandboxCount, 0, 'automatic');
    component.setOwn(component.rows[0], false);
    assert.deepEqual(component.capacity.servers.map(o => o.server), ['db-box:48246', 'old-box:48246']);
    // A server which is away, switched off, is forgotten.
    component.setOwn(component.rows.find(o => o.name === 'server3'), false);
    assert.deepEqual(component.rows.map(o => o.name), ['server1', 'server2', 'server4']);
});

test('the count, the idle minutes and the restart of every server are edited in their bounds', () => {
    const component = part({ sandboxCount: 0, idleMinutes: null, servers: [] });
    component.stepEvery(-1);
    assert.equal(component.capacity.sandboxCount, 0, 'automatic is the fewest');
    component.stepEvery(1);
    component.stepEvery(1);
    assert.equal(component.capacity.sandboxCount, 2);
    component.setEvery('70');
    assert.equal(component.capacity.sandboxCount, 50);
    component.stepEvery(1);
    assert.equal(component.capacity.sandboxCount, 50);
    component.setEvery('');
    assert.equal(component.capacity.sandboxCount, 0);
    component.setEveryIdle('12.5');
    assert.equal(component.capacity.idleMinutes, 12.5);
    component.setEveryIdle('');
    assert.equal(component.capacity.idleMinutes, null, 'the default of each server');
    component.toggleEveryNever();
    assert.equal(component.capacity.idleMinutes, 0);
    component.toggleEveryNever();
    assert.equal(component.capacity.idleMinutes, null);
    for (const [typed, emitted] of [['3600', 3600], ['', null], ['0', null], [null, null], ['-5', null]]) component.setRestart(typed);
    assert.deepEqual(component.restartChange.sent, [3600, null, null, null, null]);
    assert.equal(component.defaultIdle, 5);
});

test('each value says where it comes from', () => {
    const component = part({ sandboxCount: 0, idleMinutes: null, servers: KEPT() });
    const [here, big, , away] = component.rows;
    assert.equal(component.countTitle(here), '1 sandbox at most, its runners growing to the 10 cores of the server (automatic)');
    assert.equal(component.countTitle(big), '6 sandboxes at most, each with its runners growing to the 32 cores of the server (its own setting)');
    assert.equal(component.countTitle(away), '1 sandbox at most (its own setting)', 'its cores are not known while it is away');
    // A sandbox which may take less opens fewer runners, whatever the cores of its server.
    component.resources = { memoryMb: 1024, processors: 3 };
    assert.deepEqual([component.runnersOn(10), component.runnersFrom(10), component.runnersOn(2), component.runnersFrom(2)], [4, 'the limits of the tab Resources', 2, 'its cores']);
    assert.equal(component.countTitle(here), '1 sandbox at most, its runners growing to 4, as the tab Resources says (automatic)');
    component.resources = {};
    assert.equal(component.idleTitle(here), 'An idle sandbox goes after 5 min (the default of the server)');
    assert.equal(component.idleTitle(big), 'Idle sandboxes stay (its own setting)');
    assert.equal(component.serverIdlePlaceholder(away, { removeSandboxInactiveSinceMinutes: null }), 'As every server · 5 min');
    assert.equal(component.serverIdlePlaceholder(away, { removeSandboxInactiveSinceMinutes: 0 }), 'Never');
    component.capacity.idleMinutes = 0;
    assert.equal(component.serverIdlePlaceholder(away, { removeSandboxInactiveSinceMinutes: null }), 'As every server · never');
    // Before the servers answered : the servers the account keeps, nothing known of them.
    const early = part({ sandboxCount: 0, idleMinutes: null, servers: KEPT() }, null);
    assert.deepEqual(early.rows.map(o => [o.name, o.live, o.count]), [['server2', false, 6], ['server3', false, 1]]);
    assert.equal(early.here, null);
    assert.equal(early.defaultIdle, 0, 'never : the installation keeps idle sandboxes unless it says otherwise');
});

test('Never is the choice shown while idle sandboxes stay : said so, or nothing said where the default of the server is never', () => {
    // A server which keeps idle sandboxes by default, as API Maker does : the account says nothing, Never is shown.
    const keeps = overview({ defaultIdleMinutes: 0, idleMinutes: 0 });
    for (const server of Object.values(keeps.servers)) server.defaultIdleMinutes = 0;
    const component = part({ sandboxCount: 0, idleMinutes: null, servers: [] }, keeps);
    assert.equal(component.defaultIdle, 0);
    assert.equal(component.everyNever, true);
    const [here] = component.rows;
    assert.deepEqual([here.idle, here.idleFrom], [0, 'default']);
    assert.equal(component.idleTitle(here), 'Idle sandboxes stay (the default of the server)');
    // Minutes typed : no more Never ; emptied : the default again, Never.
    component.setEveryIdle('15');
    assert.equal(component.everyNever, false);
    component.setEveryIdle('');
    assert.equal(component.everyNever, true);
    // Said so : Never whatever the default of the server.
    component.toggleEveryNever();
    assert.equal(component.capacity.idleMinutes, 0);
    assert.equal(component.everyNever, true);
    // A server whose default is minutes : nothing said is those minutes, not Never.
    const minutes = part({ sandboxCount: 0, idleMinutes: null, servers: [] });
    assert.equal(minutes.everyNever, false);
    minutes.toggleEveryNever();
    assert.equal(minutes.everyNever, true);
    // A server of its own : its minutes, else the ones of every server, else its default.
    const own = { server: 'db-box:48246', name: 'server2', sandboxCount: 0, removeSandboxInactiveSinceMinutes: null };
    const mixed = part({ sandboxCount: 0, idleMinutes: null, servers: [own] });
    const row = mixed.rows.find(o => o.id === 'db-box:48246');
    assert.equal(mixed.serverNever(row, own), false, 'its default : 5 minutes');
    assert.equal(mixed.serverIdlePlaceholder(row, own), 'As every server · 5 min');
    mixed.capacity.idleMinutes = 0;
    assert.equal(mixed.serverNever(row, own), true, 'every server : never');
    assert.equal(mixed.serverIdlePlaceholder(row, own), 'As every server · never');
    own.removeSandboxInactiveSinceMinutes = 20;
    assert.equal(mixed.serverNever(row, own), false, 'its own minutes');
});

// ───────────────────────────────── the page ─────────────────────────────────

const CATALOG = {
    families: [
        {
            family: 'javascript', label: 'JavaScript / TypeScript', language: 'typescript', editor: 'typescript', template: null, defaultRuntime: 'node',
            runtimes: [{ name: 'node', label: 'Node.js', defaultVersion: '24', oldestVersion: '20', versions: ['24'], registry: 'npm', image: 'node:{version}-slim', dockerHub: {}, dockerfile: 'FROM {{AM_BASE_IMAGE}}' }],
        },
    ],
    registries: [{ name: 'npm', label: 'npm', searches: true }],
};

/**
 * The page with stand-ins for its services, the account's settings `settings` (as getAdminSettings answers them), what
 * the servers say of the sandboxes `answered`, and the languages `catalog`.
 */
function pageWith(settings, answered = overview(), catalog = CATALOG, address = {}) {
    const sent = { puts: [], errors: [], success: [], addresses: [] };
    const userS = {
        getAdminSettings: () => ({ toPromise: async () => ({ success: true, data: JSON.parse(JSON.stringify(settings)) }) }),
        put: (id, body) => {
            sent.puts.push({ id, body: JSON.parse(JSON.stringify(body)) });
            return { toPromise: async () => ({ success: true }) };
        },
    };
    const sandboxS = {
        catalog: async () => ({ success: true, data: catalog }),
        overview: async () => ({ success: true, data: answered }),
        runtimeVersions: async () => ({ success: true, data: { versions: [] } }),
    };
    const notificationS = {
        showError: text => sent.errors.push(text),
        showSuccess: text => sent.success.push(text),
        showErrorFromResponse: (error, text) => { sent.errors.push(text); sent.thrown = error; },
        showInfo() {},
    };
    // The address of the page : what it names, and what the page writes in it.
    const navigationCS = {
        getQueryParam: name => address[name] ?? null,
        setQueryParams: async (params, replaceUrl) => { sent.addresses.push({ ...params, replaceUrl }); },
    };
    const component = new SandboxSettingsC({ getUserId: () => 'admin-1' }, userS, sandboxS, notificationS, { addSaveCodeKeyBinding() {} }, { setNewTitle() {} }, navigationCS);
    return { component, sent };
}

test('the page reads the sandboxes of the account', async () => {
    const fresh = pageWith({ sandbox: { automaticSandboxRestartInSeconds: 3600 }, allowedOrigins: [] });
    await fresh.component.ngOnInit();
    assert.deepEqual(fresh.component.capacity, { sandboxCount: 0, idleMinutes: null, servers: [] });
    assert.equal(fresh.component.autoRestartSeconds, 3600);
    assert.equal(fresh.component.isDirty, false);
    const saved = pageWith({
        sandbox: {
            sandboxCount: 0, removeSandboxInactiveSinceMinutes: 0,
            servers: [...KEPT(), { name: 'no id' }, { server: 'web-box:48246', sandboxCount: 'x', removeSandboxInactiveSinceMinutes: -1 }],
        },
        allowedOrigins: [],
    });
    await saved.component.ngOnInit();
    assert.deepEqual(saved.component.capacity, {
        sandboxCount: 0,
        idleMinutes: 0,
        servers: [...KEPT(), { server: 'web-box:48246', name: '', sandboxCount: null, removeSandboxInactiveSinceMinutes: null }],
    });
    assert.equal(saved.component.overview.sandboxCount, 3);
});

test('the page saves how many sandboxes, how long an idle one stays and what each server has of its own', async () => {
    const { component, sent } = pageWith({ sandbox: { sandboxCount: 2, servers: KEPT() }, allowedOrigins: [] });
    await component.ngOnInit();
    // What the page asks after a save comes later : not in this test.
    component.loadOverview = async () => {};
    const card = part(component.capacity, component.overview);
    card.setEvery(0);
    card.setEveryIdle('30');
    card.setOwn(card.rows[0], true);
    card.stepServer(card.rows[0].own, 1);
    component.autoRestartSeconds = 7200;
    assert.equal(component.isDirty, true);
    await component.save();
    assert.deepEqual(sent.errors, [], String(sent.thrown?.stack || sent.thrown));
    const body = sent.puts[0].body;
    assert.equal(sent.puts[0].id, 'admin-1');
    assert.equal(body['settings.sandbox.sandboxCount'], 0);
    assert.equal(body['settings.sandbox.removeSandboxInactiveSinceMinutes'], 30);
    assert.deepEqual(body['settings.sandbox.servers'], [...KEPT(), { server: 'mac:48246', name: 'server1', sandboxCount: 1, removeSandboxInactiveSinceMinutes: null }]);
    assert.equal(body['settings.sandbox.automaticSandboxRestartInSeconds'], 7200);
    assert.ok('settings.sandbox.environments' in body && 'settings.allowedOrigins' in body);
    assert.equal(sent.success.length, 1);
});

test('the page refuses a count or minutes out of their bounds before anything is sent', async () => {
    const { component, sent } = pageWith({ sandbox: { servers: KEPT() }, allowedOrigins: [] });
    await component.ngOnInit();
    component.loadOverview = async () => {};
    component.capacity.sandboxCount = 51;
    await component.save();
    assert.deepEqual(sent.errors, ['The sandboxes are 0 (auto) to 50.']);
    component.capacity.sandboxCount = 2;
    component.capacity.idleMinutes = -1;
    await component.save();
    assert.equal(sent.errors[1], 'Idle sandboxes are removed after 0 (never) to 525600 minutes.');
    component.capacity.idleMinutes = null;
    component.capacity.servers[1].sandboxCount = 2.5;
    await component.save();
    assert.equal(sent.errors[2], 'server3 : its sandboxes are 0 (auto) to 50.');
    component.capacity.servers[1].sandboxCount = 1;
    component.capacity.servers[1].removeSandboxInactiveSinceMinutes = 600000;
    await component.save();
    assert.equal(sent.errors[3], 'server3 : idle sandboxes are removed after 0 (never) to 525600 minutes.');
    assert.equal(sent.puts.length, 0);
});

test('the images and sandboxes of every runtime are shown, whichever runtime is chosen', async () => {
    const runtime = (name, label, registry, image) => ({ name, label, defaultVersion: '1', versions: ['1'], registry, image, dockerHub: {}, dockerfile: 'FROM {{AM_BASE_IMAGE}}' });
    const catalog = {
        families: [{ ...CATALOG.families[0], runtimes: [...CATALOG.families[0].runtimes, runtime('bun', 'Bun', 'npm', 'oven/bun:{version}-slim')] }],
        registries: CATALOG.registries,
    };
    const ready = { state: 'ready', image: 'am/sandbox-rs:1', runtime: '', finishedAt: 1 };
    // As the server lists them : the default runtime, then the other runtimes in use.
    const answered = overview({
        environments: [
            {
                family: 'javascript', runtime: 'node', isDefault: true, version: '24', baseImage: 'node:24-slim', packages: 0,
                builds: { 'web-box:48246': { ...ready, state: 'building', startedAt: 1 }, 'mac:48246': ready },
                sandboxes: [{ name: 'AM____48246____user____41234____admin-1', port: 41234, runners: 2, running: 0, ageSeconds: 60, idleSeconds: 5, image: 'am/sandbox-rs:1' }],
            },
            {
                family: 'javascript', runtime: 'bun', isDefault: false, version: '1', baseImage: 'oven/bun:1-slim', packages: 0,
                builds: { 'mac:48246': { ...ready, log: 'built' }, 'db-box:48246': { ...ready, state: 'failed', error: 'bun install failed', log: 'ERROR' } },
                sandboxes: [],
            },
        ],
    });
    const { component } = pageWith({ sandbox: {}, allowedOrigins: [] }, answered, catalog);
    try {
        await component.ngOnInit();
        // A row for each runtime on each server which built its image or is there : this server first, then the others by
        // name. The runtime is named.
        const rows = () => component.imageRows.map(row => [row.key, row.serverName, row.state]);
        assert.deepEqual(rows(), [
            ['javascript:node@mac:48246', 'server1', 'ready'],
            ['javascript:node@db-box:48246', 'server2', 'none'],
            ['javascript:node@web-box:48246', 'server4', 'building'],
            ['javascript:bun@mac:48246', 'server1', 'ready'],
            ['javascript:bun@db-box:48246', 'server2', 'failed'],
            ['javascript:bun@web-box:48246', 'server4', 'none'],
        ]);
        assert.deepEqual([...new Set(component.imageRows.map(row => [row.label, row.runtimeLabel, row.language].join('|')))], [
            'JavaScript / TypeScript|Node.js|JavaScript / TypeScript Node.js',
            'JavaScript / TypeScript|Bun|JavaScript / TypeScript Bun',
        ]);
        assert.deepEqual(component.imageRows.map(row => row.isThisServer), [true, false, false, true, false, false]);
        // The filters of the table : the server which answered, which the person changes ; the servers in the order of the rows.
        assert.equal(component.imageFilters.serverId.value, 'mac:48246');
        assert.deepEqual(component.imageFilters.serverId.matchMode, 'equals');
        assert.deepEqual(component.imageFilters.language, { value: null, matchMode: 'contains' });
        assert.deepEqual(component.imageServerChoices.map(o => [o.label, o.value, o.isThis, o.live]), [
            ['server1', 'mac:48246', true, true],
            ['server2', 'db-box:48246', false, true],
            ['server4', 'web-box:48246', false, true],
        ]);
        assert.deepEqual(component.imageStateChoices.map(o => o.value), ['ready', 'building', 'failed', 'none', 'unneeded']);
        // When the image was built, or began to be.
        assert.match(component.builtText(component.imageRows[2]), /^began \d+d \d+h ago$/);
        assert.match(component.builtText(component.imageRows[0]), /ago$/);
        assert.equal(component.builtText(component.imageRows[1]), '');
        assert.equal(component.stateDot('failed'), 'g-dot--danger');
        assert.equal(component.stateDot('none'), 'g-dot--off');
        // A backend which says the sandboxes of the server which answered only : the others are not known.
        assert.deepEqual(component.imageRows[0].sandboxes.map(o => o.port), [41234]);
        assert.deepEqual(component.imageRows.slice(1).map(row => row.sandboxes), [null, null, [], null, null]);
        // The runtime the page shows marks its rows : the rows stay.
        const shown = () => component.imageRows.filter(row => component.isShown(row.environment)).map(row => row.key);
        assert.deepEqual(shown(), ['javascript:node@mac:48246', 'javascript:node@db-box:48246', 'javascript:node@web-box:48246']);
        component.chooseRuntime(catalog.families[0].runtimes[1]);
        assert.equal(shown()[0], 'javascript:bun@mac:48246');
        assert.equal(component.imageRows.length, 6);
        // The log of a build says whose it is, whichever runtime is chosen.
        component.showBuildLog(component.imageRows[4]);
        assert.equal(component.reader.title, 'Build of JavaScript / TypeScript (Bun) on server2');
        assert.equal(component.reader.note, 'bun install failed');
        component.showBuildLog(component.imageRows[3]);
        assert.equal(component.reader.title, 'Build of JavaScript / TypeScript (Bun) on server1');
        component.closeReader();
        component.showBuildLog(component.imageRows[1]);
        assert.equal(component.reader, null, 'no build : no log');

        // The sandboxes of every server (`sandboxesOn`) : of all of them, the runners, the runs, the oldest and the last used.
        const sandbox = (port, runners, running, ageSeconds, idleSeconds) => ({ name: `AM____${port}`, port, runners, running, ageSeconds, idleSeconds, image: 'am/sandbox-rs:1' });
        answered.environments[0].sandboxesOn = {
            'mac:48246': [sandbox(41234, 10, 2, 3600, 30), sandbox(41235, 4, 1, 60, 5)],
            'db-box:48246': [],
        };
        // The same servers : the dropdown keeps its list (one handed a new list while it is open closes).
        const choices = component.imageServerChoices;
        await component.loadOverview();
        assert.equal(component.imageServerChoices, choices);
        // The server the person chose stays chosen while it has rows ; servers which did not answer change nothing.
        component.imageFilters.serverId.value = 'web-box:48246';
        await component.loadOverview();
        assert.equal(component.imageFilters.serverId.value, 'web-box:48246');
        component.imageFilters.serverId.value = 'gone-box:48246';
        component.sandboxS.overview = async () => { throw new Error('no answer'); };
        await component.loadOverview();
        assert.equal(component.imageFilters.serverId.value, 'gone-box:48246');
        component.sandboxS.overview = async () => ({ success: true, data: answered });
        // A server chosen which has no row any more gives way to every server, which the next answers keep.
        await component.loadOverview();
        assert.equal(component.imageFilters.serverId.value, null);
        await component.loadOverview();
        assert.equal(component.imageFilters.serverId.value, null);
        const [here, other, silentOne] = component.imageRows;
        assert.deepEqual([here.runners, here.running, here.upSeconds, here.idleSeconds], [14, 3, 3600, 5]);
        assert.deepEqual(other.sandboxes, [], 'it runs none');
        assert.equal(silentOne.sandboxes, null, 'it did not say');
        assert.deepEqual([other.runners, other.upSeconds, other.idleSeconds], [0, 0, 0]);
        assert.equal(component.sandboxesTitle(here), 'Port 41234 : 10 runners, 2 running, up 1h 0m, idle 30s\nPort 41235 : 4 runners, 1 running, up 1m, idle 5s');
    } finally {
        // An image is being built : the page asks again in a while, which ends with the page.
        component.ngOnDestroy();
    }

    // A server which is not there now keeps the rows of the images it built, after the ones which are there.
    const away = overview({
        environments: [{ family: 'javascript', runtime: 'bun', isDefault: false, version: '1', baseImage: 'oven/bun:1-slim', packages: 0, builds: { 'old-box:48246': ready }, sandboxes: [] }],
    });
    away.servers['old-box:48246'] = { name: 'server0', address: '', live: false };
    const gone = pageWith({ sandbox: {}, allowedOrigins: [] }, away, catalog);
    await gone.component.ngOnInit();
    gone.component.ngOnDestroy();
    assert.deepEqual(gone.component.imageRows.map(row => [row.serverName, row.live]), [['server1', true], ['server2', true], ['server4', true], ['server0', false]]);
    assert.deepEqual(gone.component.imageServerChoices.map(o => [o.label, o.live]), [['server1', true], ['server2', true], ['server4', true], ['server0', false]]);

    // The servers did not answer : no rows, the settings are edited all the same.
    const silent = pageWith({ sandbox: {}, allowedOrigins: [] }, null, catalog);
    await silent.component.ngOnInit();
    assert.deepEqual(silent.component.imageRows, []);
    assert.equal(silent.component.imageFilters.serverId.value, null, 'no server to show : every server');
});

test('a runtime no code runs on says so : its image is downloaded and built when code of it is saved, or runs', async () => {
    const runtime = (name, label, registry, image) => ({ name, label, defaultVersion: '1', versions: ['1'], registry, image, dockerHub: {}, dockerfile: 'FROM {{AM_BASE_IMAGE}}' });
    const catalog = {
        families: [{ ...CATALOG.families[0], runtimes: [...CATALOG.families[0].runtimes, runtime('bun', 'Bun', 'npm', 'oven/bun:{version}-slim')] }],
        registries: CATALOG.registries,
    };
    const ready = { state: 'ready', image: 'am/sandbox-rs:1', runtime: '', finishedAt: 1 };
    const answered = overview({
        environments: [
            { family: 'javascript', runtime: 'node', isDefault: true, needed: false, version: '24', baseImage: 'node:24-slim', packages: 0, builds: {}, sandboxes: [] },
            // Built once, when its code was there : the image stays shown as it is.
            { family: 'javascript', runtime: 'bun', isDefault: false, needed: false, version: '1', baseImage: 'oven/bun:1-slim', packages: 0, builds: { 'mac:48246': ready }, sandboxes: [] },
        ],
    });
    // The server which answered alone.
    delete answered.servers['db-box:48246'];
    delete answered.servers['web-box:48246'];
    const { component } = pageWith({ sandbox: {}, allowedOrigins: [] }, answered, catalog);
    await component.ngOnInit();
    component.ngOnDestroy();
    assert.deepEqual(component.imageRows.map(row => [row.key, row.state, component.stateLabel(row.state)]), [
        ['javascript:node@mac:48246', 'unneeded', 'No code yet'],
        ['javascript:bun@mac:48246', 'ready', 'Ready'],
    ]);
    const node = component.imageRows[0];
    assert.equal(component.builtText(node), '');
    assert.match(component.builtTitle(node), /^No code is written in this language yet : its image is downloaded and built when code of it is saved, or first runs$/);
    assert.equal(component.stateDot(node.state), 'g-dot--off');
    // The list of the languages says it too, for the runtime shown ; Bun, built once, is ready.
    assert.equal(component.stateOf('javascript'), 'unneeded');
    component.chooseRuntime(catalog.families[0].runtimes[1]);
    assert.equal(component.stateOf('javascript'), 'ready');
    component.chooseRuntime(catalog.families[0].runtimes[0]);
    // The filter of the states offers it.
    assert.deepEqual(component.imageStateChoices.find(o => o.value === 'unneeded'), { label: 'No code yet', value: 'unneeded' });
    // A server of before which does not say what is needed : not built yet.
    delete answered.environments[0].needed;
    await component.loadOverview();
    component.ngOnDestroy();
    assert.deepEqual([component.imageRows[0].state, component.stateOf('javascript')], ['none', 'none']);
    assert.equal(component.builtTitle(component.imageRows[0]), 'It is built when the settings are saved, or when its code first runs');
});

test('saving says the images the code needs are being built', async () => {
    const { component, sent } = pageWith({ sandbox: {}, allowedOrigins: [] });
    await component.ngOnInit();
    await component.save();
    component.ngOnDestroy();
    assert.deepEqual(sent.success, ['The settings of the sandboxes are saved. The images your code needs are being built.']);
});

// ───────────────────────────────── the tabs ─────────────────────────────────

test('the page has four tabs, the runtime and its packages first, and one of the Edge Functions of a Supabase project ; the address says the tab shown, and opens it again', async () => {
    assert.deepEqual(SANDBOX_TABS.map(o => [o.key, o.label]), [
        ['languages', 'Runtime & packages'], ['functions', 'Edge Functions'], ['resources', 'Resources'], ['images', 'Images and sandboxes'], ['origins', 'Allowed Origins'],
    ]);
    const plain = pageWith({ sandbox: {}, allowedOrigins: [] }, overview(), CATALOG, { am_sandbox_tab: 'functions' });
    await plain.component.ngOnInit();
    assert.deepEqual(plain.component.tabs.map(o => o.key), ['languages', 'resources', 'images', 'origins'], 'no project, no functions');
    assert.equal(plain.component.tab, 'languages', 'a link to a tab which is not there');
    assert.deepEqual(['resources', 'images', 'origins', 'languages', 'tools', 'nothing', null, undefined].map(tabOf), ['resources', 'images', 'origins', 'languages', 'languages', 'languages', 'languages', 'languages']);
    const { component, sent } = pageWith({ sandbox: {}, allowedOrigins: [] });
    await component.ngOnInit();
    assert.equal(component.tab, 'languages');
    assert.match(component.docsUrl, /sandboxSettings\.html#languages$/);
    component.chooseTab('images');
    assert.equal(component.tab, 'images');
    assert.match(component.docsUrl, /#images-and-sandboxes$/, 'the documentation of the tab shown');
    component.chooseTab('images');
    component.chooseTab('languages');
    // Once per change, in place (no entry in the history of the browser) ; the languages leave the address bare.
    assert.deepEqual(sent.addresses, [{ am_sandbox_tab: 'images', replaceUrl: true }, { am_sandbox_tab: null, replaceUrl: true }]);
    // A link to a tab opens on it.
    const linked = pageWith({ sandbox: {}, allowedOrigins: [] }, overview(), CATALOG, { am_sandbox_tab: 'origins' });
    await linked.component.ngOnInit();
    assert.equal(linked.component.tab, 'origins');
    assert.match(linked.component.docsUrl, /#allowed-origins$/);
});

test('a tab says what it holds which is not saved, a build which failed or runs, and how many origins are allowed', async () => {
    const { component } = pageWith({ sandbox: { sandboxCount: 0 }, allowedOrigins: ['https://b.example', 'https://a.example'] });
    await component.ngOnInit();
    assert.deepEqual(SANDBOX_TABS.map(o => component.dirtyTab(o.key)), [false, false, false, false, false]);
    assert.equal(component.isDirty, false);
    assert.equal(component.originCount, 2);
    // A package of the languages : the tab of the languages, not the one of the sandboxes.
    component.environments.javascript.packages = [{ name: 'dayjs', version: '', active: true }];
    assert.deepEqual(SANDBOX_TABS.map(o => component.dirtyTab(o.key)), [true, false, false, false, false]);
    assert.equal(component.isDirty, true);
    component.environments.javascript.packages = [];
    assert.equal(component.isDirty, false, 'back as it was saved');
    // The count of the sandboxes : the tab of the images and sandboxes.
    component.capacity.sandboxCount = 3;
    assert.deepEqual(SANDBOX_TABS.map(o => component.dirtyTab(o.key)), [false, false, false, true, false]);
    assert.equal(component.isDirty, true);
    component.capacity.sandboxCount = 0;
    component.autoRestartSeconds = 3600;
    assert.equal(component.dirtyTab('images'), true, 'the restart too');
    // The images : nothing to say while every one is ready, a build which runs, one which failed.
    const row = state => ({ state });
    component.imageRows = [row('ready'), row('none')];
    assert.equal(component.imagesState, '');
    component.imageRows = [row('ready'), row('building')];
    assert.equal(component.imagesState, 'building');
    component.imageRows = [row('building'), row('failed')];
    assert.equal(component.imagesState, 'failed');
});

// ───────────────────────────────── the templates ─────────────────────────────────

function elements(nodes, found = []) {
    for (const node of nodes || []) {
        if (node.name !== undefined && node.attributes) found.push(node);
        elements(node.children, found);
    }
    return found;
}

test('the card reads, with a help for each setting, and sits below the images in their tab, the width of the page', async () => {
    const { parseTemplate } = await import('@angular/compiler');
    const file = `${PART}.html`;
    const parsed = parseTemplate(fs.readFileSync(file, 'utf8'), file);
    assert.deepEqual(parsed.errors || [], []);
    const all = elements(parsed.nodes);
    const ids = all.flatMap(o => o.attributes.filter(a => a.name === 'id').map(a => a.value));
    assert.deepEqual(ids, ['sbCount', 'sbIdle', 'sbRestart'], 'the ids the UI tests find');
    const helps = all.filter(o => o.name === 'app-help-tip-c').map(o => o.attributes.find(a => a.name === 'label')?.value);
    assert.deepEqual(helps, ['Help : sandbox count', 'Help : idle sandboxes', 'Help : restart', 'Help : each server']);
    const switches = all.filter(o => o.name === 'p-inputSwitch');
    assert.equal(switches.length, 1);
    assert.equal(switches[0].outputs[0].handler.ast.receiver?.name || switches[0].outputs[0].handler.ast.name, 'setOwn');

    const page = fs.readFileSync(`${PAGE}.html`, 'utf8');
    const parsedPage = parseTemplate(page, `${PAGE}.html`);
    assert.deepEqual(parsedPage.errors || [], []);
    // The tabs in the bar, the kit's (the one shown on the brand gradient) ; each pane is kept made while another is
    // shown ([hidden], not *ngIf) : what it holds stays, unsaved or not.
    const bar = page.slice(page.indexOf('<div class="sb-bar"'), page.indexOf('<div class="sb-empty"'));
    assert.match(bar, /class="dlg-seg dlg-seg--tabs sb-tabs" role="tablist"/);
    assert.match(bar, /\*ngFor="let item of tabs"/);
    // (The ones of the Edge Functions and of the resources stand between the first two : edge-functions.test.js,
    // sandbox-resources.test.js.)
    const panes = ['languages', 'images', 'origins'].map(tab => page.indexOf(`id="sb-pane-${tab}"`));
    assert.ok(panes.every((at, i) => at > 0 && (i === 0 || at > panes[i - 1])), `${panes}`);
    const paneOf = i => page.slice(panes[i], i + 1 < panes.length ? panes[i + 1] : page.indexOf('<div class="sb-reader-backdrop"'));
    for (const [i, tab] of ['languages', 'images', 'origins'].entries()) {
        assert.match(paneOf(i).slice(0, 300), new RegExp(`\\[hidden\\]="tab !== '${tab}'"`), tab);
        assert.match(paneOf(i).slice(0, 300), new RegExp(`role="tabpanel" aria-labelledby="sb-tab-${tab}"`), tab);
    }
    // Runtime & packages : the cards of the one language, the width of the page (no list of languages). Images and
    // sandboxes : the images of each runtime, then the sandboxes on the servers. Then the allowed origins : each the
    // width of the page.
    assert.ok(!page.includes('sb-side') && !page.includes('sb-families'), 'no list of languages');
    assert.ok(paneOf(0).includes('<div class="sb-main">'));
    const imagesTitle = 'fa-network-wired"></i> Images and sandboxes</span>';
    for (const part of [imagesTitle, '<app-sandbox-capacity-c', '<allowed-origin-c']) assert.ok(!paneOf(0).includes(part), `${part} : not with the languages`);
    const images = paneOf(1).indexOf(imagesTitle);
    const card = paneOf(1).indexOf('<app-sandbox-capacity-c');
    assert.ok(images > 0 && card > images, `${images} ${card}`);
    assert.ok(paneOf(2).includes('<allowed-origin-c #allowedOriginC'));
    assert.ok(page.includes('[(restart)]="autoRestartSeconds"') && page.includes('[capacity]="capacity"'));
    assert.ok(!page.includes('sb-aside') && !page.includes('sb-wide'), 'two columns, and tabs');

    // Every table is a grid of the app (p-table, striped, .g-table) : no table of rows of its own.
    const cardHtml = fs.readFileSync(file, 'utf8');
    for (const [name, html] of [['the card', cardHtml], ['the page', page]]) assert.ok(!/sb-table|sc-row|role="table"/.test(html), name);
    const pageElements = elements(parsedPage.nodes);
    const tables = [...pageElements, ...all].filter(o => o.name === 'p-table');
    assert.equal(tables.length, 3, 'the packages, the images, the servers');
    for (const table of tables) {
        const style = table.attributes.find(a => a.name === 'styleClass')?.value || '';
        assert.ok(style.includes('p-datatable-striped') && style.includes('g-table'), style);
    }
    // The images are filtered by their language, their image, their server (a dropdown) and their state.
    const filters = pageElements.filter(o => o.name === 'p-columnFilter');
    assert.deepEqual(filters.map(o => o.attributes.find(a => a.name === 'field')?.value), ['language', 'baseImage', 'serverId', 'state']);
    const serverFilter = elements(filters[2].children).find(o => o.name === 'p-dropdown');
    assert.equal(serverFilter.attributes.find(a => a.name === 'placeholder')?.value, 'All servers');
    assert.equal(serverFilter.inputs.find(a => a.name === 'options')?.value.source, 'imageServerChoices');
    // The colours are the ones of the app : no well of the inputs behind a row, a chip or a tile.
    for (const styles of ['sandbox-settings-c/sandbox-settings.c.scss', 'sandbox-capacity-c/sandbox-capacity.c.scss', 'native-languages-c/native-languages.c.scss']) {
        assert.ok(!fs.readFileSync(path.join(ROOT, 'src/app/modules/utility/sandbox-settings', styles), 'utf8').includes('--surface-inset'), styles);
    }
});
