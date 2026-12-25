/* eslint-disable */
// What a sandbox may take of its server, on the Sandbox Settings page (the tab Resources :
// src/app/modules/utility/sandbox-settings/sandbox-resources-c, and sandbox-resources.ts) : the memory and the processors of a
// sandbox, how many runners it opens and what each of them may take, for every runtime (`settings.sandbox.resources`) and for
// some of them alone (`resources` beside their version). The backend reads them and works the runners out : the numbers of the
// tests here are the ones of its tests.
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
const PARTS = path.join(ROOT, 'src/app/modules/utility/sandbox-settings');
const PAGE = path.join(PARTS, 'sandbox-settings-c/sandbox-settings.c');
const PART = path.join(PARTS, 'sandbox-resources-c/sandbox-resources.c');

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
const model = run(transpiled(path.join(PARTS, 'sandbox-resources')), () => ({}));
const permissions = run(transpiled(path.join(PARTS, 'sandbox-permissions')), () => ({}));
const functions = run(transpiled(path.join(PARTS, 'edge-functions-c/edge-functions.c')), id => (id === '@angular/core' ? core : {}));
const models = run(transpiled(path.join(ROOT, 'src/app/interfaces/shared/models/ISandbox')), () => ({}));
const known = id => {
    if (id === '@angular/core') return core;
    if (id === 'lodash') return require('lodash');
    if (id.endsWith('/sandbox-permissions')) return permissions;
    if (id.endsWith('/sandbox-resources')) return model;
    if (id.endsWith('/ISandbox')) return models;
    if (id.endsWith('/sandbox-capacity.c')) return { MOST_SANDBOXES: 50, MOST_IDLE_MINUTES: 525600 };
    if (id.endsWith('/edge-functions.c')) return functions;
    if (id.endsWith('/EQueryParam')) return { EQueryParam: { am_sandbox_tab: 'am_sandbox_tab' } };
    if (id.endsWith('/types/monaco/monaco')) return { editor: {} };
    if (id.endsWith('/InterfaceProps')) return { IModelBaseProps: { _id: '_id' } };
    return {};
};
const { SandboxResourcesC } = run(transpiled(PART), known);
const { SandboxSettingsC, SANDBOX_TABS } = run(transpiled(PAGE), known);
const { cleanResources, effectiveOf, mbText, memoryText, mostRunners, processorsText, refusedResources, resourceOf, resourcesText, sameResources, SIZES } = model;

/** What the runtimes need, as the backend says it (`Runtime::needs`). */
const V8 = { memoryMb: 128, runnerMemoryMb: 96, eachMb: 256 };
const HEAVY = { memoryMb: 512, runnerMemoryMb: 448, eachMb: 768 };
const runtime = (name, label, needs, image = `${name}:{version}`) => ({ name, label, defaultVersion: '1', versions: ['1'], registry: 'npm', image, dockerHub: {}, dockerfile: 'FROM {{AM_BASE_IMAGE}}', needs });
const CATALOG = {
    families: [
        // (Deno needs more here than it does : a runtime which needs more than every one was given.)
        { family: 'javascript', label: 'JavaScript / TypeScript', language: 'typescript', editor: 'typescript', template: null, defaultRuntime: 'node', runtimes: [runtime('node', 'Node.js', V8), runtime('bun', 'Bun', V8), runtime('deno', 'Deno', HEAVY)] },
    ],
    registries: [{ name: 'npm', label: 'npm', searches: true }],
};
const sandbox = (more = {}) => ({ name: 'AM____1', port: 41234, runners: 2, running: 0, ageSeconds: 60, idleSeconds: 5, image: 'am/sandbox-rs:1', ...more });
const environment = (name, more = {}) => ({ key: name, family: 'javascript', runtime: name, isDefault: name === 'node', needed: true, version: '1', baseImage: name, packages: 0, builds: {}, sandboxes: [], ...more });

/** A server with 10 cores and 16 GB, as it answers for itself. */
function overview(environments = [], more = {}) {
    return { server: 'mac:48246', servers: { 'mac:48246': { name: 'server1', live: true, cores: 10, memoryMb: 16384 } }, sandboxCount: 1, cores: 10, environments, ...more };
}

function part(every = {}, own = {}, answered = overview(), sandboxCount = 1) {
    const component = new SandboxResourcesC();
    Object.assign(component, { every, own, overview: answered, catalog: CATALOG, sandboxCount });
    return component;
}
const rowOf = (component, name) => component.rows.find(row => row.runtime === name);

test('a sandbox opens as many runners as it has room for, as the backend counts them', () => {
    const count = resources => mostRunners(resources, V8, 10);
    assert.deepEqual([128, 256, 511, 512, 1024, 8192].map(memoryMb => count({ memoryMb })), [1, 1, 1, 2, 4, 10]);
    assert.deepEqual([0.25, 1, 1.5, 3, 8].map(processors => count({ processors })), [2, 2, 4, 6, 10]);
    assert.equal(mostRunners({ processors: 4 }, V8, 2), 2, 'never more than the server has cores');
    assert.equal(count({ memoryMb: 2048, runnerMemoryMb: 512 }), 4);
    assert.equal(count({ runnerMemoryMb: 512 }), 10);
    assert.equal(count({ runners: 24, processors: 1, memoryMb: 512 }), 24, 'what is said wins');
    assert.equal(count({}), 10);
    assert.equal(mostRunners({}, undefined, 0), 1);
});

test('a runtime has what it says over what every one has, and no less than it needs', () => {
    const every = { memoryMb: 256, processors: 2, runnerMemoryMb: 64 };
    assert.deepEqual(effectiveOf(every, null, V8), { memoryMb: 256, processors: 2, runners: null, runnerMemoryMb: 96, sharedMemoryMb: null });
    // One which needs more than every runtime has ; no runner has more than its sandbox.
    assert.deepEqual(effectiveOf(every, null, HEAVY), { memoryMb: 512, processors: 2, runners: null, runnerMemoryMb: 448, sharedMemoryMb: null });
    assert.equal(effectiveOf({ memoryMb: 512, runnerMemoryMb: 2048 }, null, V8).runnerMemoryMb, 512);
    // An empty field is what every runtime has, 0 is no limit whatever that is.
    assert.deepEqual(effectiveOf(every, { memoryMb: 0, processors: null, runners: 3 }, V8), { memoryMb: null, processors: 2, runners: 3, runnerMemoryMb: 96, sharedMemoryMb: null });
    assert.deepEqual(effectiveOf({}, null, undefined), { memoryMb: null, processors: null, runners: null, runnerMemoryMb: null, sharedMemoryMb: null });
});

test('numbers are said as a person reads them, and what is typed is read as a number or as nothing', () => {
    assert.deepEqual([64, 512, 1024, 1536, 1300, 16384].map(mbText), ['64 MB', '512 MB', '1 GB', '1.5 GB', '1.3 GB', '16 GB']);
    assert.deepEqual([null, undefined, NaN].map(mbText), ['', '', '']);
    assert.deepEqual([1, 1.5, 0.254, 2].map(processorsText), ['1 processor', '1.5 processors', '0.25 processors', '2 processors']);
    assert.deepEqual(['', null, undefined, 'x', '-1', '512', 0, 1.5].map(resourceOf), [null, null, null, null, null, 512, 0, 1.5]);
    assert.equal(resourcesText({ memoryMb: 1024, processors: 2, runners: 1, runnerMemoryMb: 256 }), '1 GB · 2 processors · 1 runner · 256 MB a runner');
    assert.equal(resourcesText({}), '');
    assert.deepEqual([memoryText({ memoryMb: 312 }, { memoryMb: 1024 }), memoryText({ memoryMb: 312 }, {}), memoryText({}, {}), memoryText(null, null)], ['312 MB of 1 GB', '312 MB', '', '']);
    // As they are saved : only what is said, in one order ; 0 is something said.
    assert.equal(JSON.stringify(cleanResources({ runners: 2, memoryMb: 0, processors: null })), '{"memoryMb":0,"runners":2}');
    assert.deepEqual([cleanResources({}), cleanResources(null), cleanResources({ memoryMb: null })], [undefined, undefined, undefined]);
    assert.ok(sameResources({ memoryMb: 512, processors: null }, { memoryMb: 512 }) && !sameResources({ memoryMb: 512 }, {}));
});

test('what no sandbox can have is refused in words before anything is sent', () => {
    for (const fine of [{}, null, { memoryMb: 0, processors: 0 }, { memoryMb: 512, processors: 0.5, runners: 8, runnerMemoryMb: 256, sharedMemoryMb: 1024 }]) assert.equal(refusedResources(fine, 'Node.js', V8), '');
    const refused = [
        [{ memoryMb: 64 }, /^The memory of a sandbox is a whole number of MB from 128/],
        [{ memoryMb: 512.5 }, /whole number/],
        [{ processors: 0.01 }, /from 0\.1/],
        [{ runners: 1000 }, /from 1 to 256/],
        [{ runnerMemoryMb: 32 }, /from 64/],
        [{ sharedMemoryMb: 8 }, /from 16/],
        [{ memoryMb: 512, runnerMemoryMb: 1024 }, /^A runner can not have more memory \(1 GB\) than its sandbox \(512 MB\)/],
    ];
    for (const [resources, said] of refused) assert.match(refusedResources(resources), said);
    assert.equal(refusedResources({ memoryMb: 256 }, 'Deno', HEAVY), 'Deno : a sandbox needs 512 MB of memory at the least.');
    assert.equal(refusedResources({ runnerMemoryMb: 64 }, 'Node.js', V8), 'Node.js : a runner needs 96 MB of memory at the least.');
    assert.equal(refusedResources({ memoryMb: 256 }), '', 'every runtime : the ones which need more get more');
});

test('every runtime starts from a size, and from numbers of their own', () => {
    assert.deepEqual(SIZES.map(o => o.key), ['none', 'small', 'medium', 'large']);
    const component = part();
    assert.equal(component.size.key, 'none', 'nothing said is no limit');
    assert.equal(component.runnersHint, 'Up to 10 on this server : its CPU cores');
    component.every.runners = 3;
    component.chooseSize(SIZES[2]);
    assert.deepEqual(component.every, { runners: 3, memoryMb: 1024, processors: 2 }, 'the runners stay');
    assert.equal(component.size.key, 'medium');
    component.set('runners', '');
    assert.equal(component.runnersHint, 'Up to 4 on this server : what the sandbox has room for');
    component.set('memoryMb', '768');
    assert.equal(component.size, undefined, 'numbers of their own');
    component.set('memoryMb', '');
    component.set('processors', null);
    assert.equal(component.size.key, 'none', 'an emptied field is no limit');
    component.stepRunners(component.every, 1);
    component.stepRunners(component.every, 1);
    assert.equal(component.runnersHint, 'Up to 2 runners in each sandbox');
    component.stepRunners(component.every, -5);
    assert.equal(component.every.runners, 0);
    assert.match(part({}, {}, null).runnersHint, /^As many as the server has CPU cores/, 'while the servers are asked');
});

test('each runtime is a row : what it has, where that comes from, and what it takes on this server now', () => {
    const resources = { memoryMb: 512, processors: 1 };
    const component = part({ memoryMb: 256 }, { bun: { memoryMb: 1024 } }, overview([
        environment('node', {
            resources: { memoryMb: 256 }, outOfMemory: { 'mac:48246': { times: 2, at: 1000, why: 'before' }, 'db-box:48246': { times: 1, at: 5000, why: 'The code ran out of memory' } },
            sandboxes: [sandbox({ resources, taken: { memoryMb: 128, peakMb: 300, processors: 0.25 } }), sandbox({ resources: { memoryMb: 256 }, taken: { memoryMb: 250, peakMb: 256, processors: 1 } })],
        }),
        environment('bun', { needed: false }),
        // The sandbox of the Edge Functions is none of the code on Deno, nor of any other runtime.
        environment('node', { key: 'edge_functions', sandboxes: [sandbox({ taken: { memoryMb: 9999 } })] }),
    ]));
    assert.deepEqual(component.rows.map(row => [row.runtime, row.effective.memoryMb, row.runners, row.isRaised, row.isUsed]), [
        ['node', 256, 1, false, true], ['bun', 1024, 4, false, false], ['deno', 512, 1, true, false],
    ]);
    const node = rowOf(component, 'node');
    // The fullest of its sandboxes ; the processors of all of them ; one runs with the limits of before.
    assert.deepEqual(node.use, { sandboxes: 2, memoryMb: 250, mostMb: 256, peakMb: 256, percent: 98, processors: 1.25, isOld: true });
    assert.equal(component.useTitle(node), '2 sandboxes on this server\nthe fullest one holds 250 MB of 256 MB\n256 MB at the most since it started\n1.25 processors in use\nnew limits hold from its next request on');
    assert.deepEqual(node.outOfMemory, { times: 3, at: 5000, why: 'The code ran out of memory' }, 'on every server');
    assert.match(component.outOfMemoryTitle(node.outOfMemory), /^Ran out of memory 3 times in the last 7 days, last on .*\nThe code ran out of memory$/);
    assert.equal(rowOf(component, 'bun').use, null);
    assert.equal(component.useTitle(rowOf(component, 'bun')), 'No sandbox of it runs on this server');
    // Where a number comes from.
    assert.equal(component.title(node, 'memoryMb'), '256 MB (the setting of every runtime)');
    assert.equal(component.title(rowOf(component, 'bun'), 'memoryMb'), '1 GB (its own setting)');
    assert.equal(component.title(rowOf(component, 'deno'), 'memoryMb'), '512 MB : the least Deno runs in. Every runtime has 256 MB');
    assert.match(component.title(node, 'runners'), /^Up to 1 runner on this server : automatic/);
    assert.equal(component.title(node, 'sharedMemoryMb'), 'The 64 MB of Docker');
    // The same rows while nothing changed : the table keeps the field a person types in.
    assert.equal(component.rows, component.rows);
    component.own.bun.memoryMb = 2048;
    assert.equal(rowOf(component, 'bun').effective.memoryMb, 2048);
    // A server of before says neither what a sandbox takes nor what a runtime needs.
    const older = part({ memoryMb: 256 }, {}, overview([environment('node', { sandboxes: [sandbox()] })]));
    assert.deepEqual(rowOf(older, 'node').use, { sandboxes: 1, memoryMb: null, mostMb: null, peakMb: null, percent: null, processors: null, isOld: false });
});

test('a runtime gets numbers of its own, which start as the ones of every runtime, and gives them back', () => {
    const component = part({ memoryMb: 1024, processors: 2 });
    component.setOwn(rowOf(component, 'node'), true);
    assert.deepEqual(component.own, { node: {} });
    assert.equal(rowOf(component, 'node').effective.memoryMb, 1024, 'nothing typed yet');
    const node = () => rowOf(component, 'node');
    assert.deepEqual(['memoryMb', 'processors', 'runners', 'runnerMemoryMb', 'sharedMemoryMb'].map(name => component.placeholder(node(), name)), ['1024', '2', 'Auto', 'As its sandbox', '64']);
    component.setOf(node(), 'memoryMb', '4096');
    component.setOf(node(), 'processors', '0');
    assert.deepEqual([node().effective.memoryMb, node().effective.processors], [4096, null]);
    component.setOf(node(), 'memoryMb', '');
    assert.equal(node().effective.memoryMb, 1024, 'emptied : the one of every runtime');
    assert.equal(component.hasOwn, true);
    component.setOwn(node(), false);
    assert.deepEqual([component.own.node, component.hasOwn], [null, false]);
});

/** A group of separate sandboxes, as the backend tells it. */
const group = (name, runtime, more = {}) => ({ name, key: `group:${name}`, family: 'javascript', runtime, sandboxCount: 1, own: {}, resources: {}, mostRunners: 1, outOfMemory: {}, sandboxes: [], ...more });

test('a group of separate sandboxes is a row below the runtimes : what its custom APIs say comes first, then its runtime', () => {
    const answered = overview([environment('node')], {
        groups: [
            group('browser', 'node', { own: { memoryMb: 2048, sharedMemoryMb: 1024 }, resources: { memoryMb: 2048 }, outOfMemory: { 'mac:48246': { times: 1, at: 1000, why: 'full' } }, sandboxes: [sandbox({ resources: { memoryMb: 2048 }, taken: { memoryMb: 512, processors: 0.5 } })] }),
            group('reports', 'deno', { sandboxCount: 3 }),
        ],
    });
    const component = part({ memoryMb: 256, processors: 2 }, { node: { processors: 1, runners: 3 } }, answered);
    assert.deepEqual(component.rows.map(row => [row.key, row.label, !!row.group]), [['node', 'Node.js', false], ['bun', 'Bun', false], ['deno', 'Deno', false], ['group:browser', 'browser', true], ['group:reports', 'reports', true]]);
    const [browser, reports] = component.rows.slice(3);
    assert.deepEqual(browser.effective, { memoryMb: 2048, processors: 1, runners: 3, runnerMemoryMb: null, sharedMemoryMb: 1024 });
    assert.deepEqual([browser.runners, browser.isRaised, browser.use.percent, browser.outOfMemory.times], [3, false, 25, 1]);
    assert.deepEqual([reports.effective.memoryMb, reports.isRaised, reports.sandboxCount, reports.use], [512, true, 3, null], 'the least of Deno');
    // Where each number comes from, in words.
    assert.deepEqual(['memoryMb', 'processors'].map(name => component.title(browser, name)), ['2 GB (set in its custom APIs)', '1 processor (the setting of Node.js)']);
    assert.equal(component.title(reports, 'processors'), '2 processors (the setting of every runtime)');
    assert.equal(component.title(reports, 'memoryMb'), '512 MB : the least Deno runs in. Every runtime has 256 MB');
    assert.match(component.nameTitle(browser), /^The group 'browser' of separate sandboxes, on Node\.js/);
    assert.equal(component.nameTitle(rowOf(component, 'bun')), 'JavaScript / TypeScript');
    // The numbers typed for its runtime are the ones of the group at once.
    component.setOf(rowOf(component, 'node'), 'processors', '4');
    assert.equal(component.rows[3].effective.processors, 4);
    assert.deepEqual(part({}, {}, overview([], { groups: undefined })).rows.length, 3, 'a server of before says no groups');
});

test('what the sandboxes can take together is held against the memory of the server', () => {
    const used = overview([environment('node'), environment('deno'), environment('bun', { needed: false })]);
    assert.deepEqual(part({ memoryMb: 1024 }, {}, used, 2).budget, { mostMb: 4096, sandboxes: 4, of: '2 runtimes', unlimited: [], percent: 25, isOver: false });
    assert.deepEqual(part({ memoryMb: 4096 }, { deno: { memoryMb: 0 } }, used, 5).budget, { mostMb: 20480, sandboxes: 5, of: '1 runtime', unlimited: ['Deno'], percent: 100, isOver: true });
    assert.deepEqual(part({}, {}, used).budget, { mostMb: 0, sandboxes: 0, of: '', unlimited: ['Node.js', 'Deno'], percent: 0, isOver: false });
    assert.equal(part({ memoryMb: 1024 }, {}, overview([environment('bun', { needed: false })])).budget, null, 'no code, no sandbox');
    // A group runs in sandboxes of its own, as many as its custom APIs say.
    const grouped = overview([environment('node')], { groups: [group('browser', 'node', { sandboxCount: 3, own: { memoryMb: 2048 } })] });
    assert.deepEqual(part({ memoryMb: 1024 }, {}, grouped, 2).budget, { mostMb: 8192, sandboxes: 5, of: '1 runtime and 1 group', unlimited: [], percent: 50, isOver: false });
});

// ───────────────────────────────── the page ─────────────────────────────────

function pageWith(settings, answered = overview([environment('node'), environment('bun', { needed: false }), environment('deno')])) {
    const sent = { puts: [], errors: [], overviews: 0 };
    let stored = JSON.parse(JSON.stringify(settings));
    const userS = {
        getAdminSettings: () => ({ toPromise: async () => ({ success: true, data: JSON.parse(JSON.stringify(stored)) }) }),
        put: (id, body) => {
            sent.puts.push(JSON.parse(JSON.stringify(body)));
            for (const [key, value] of Object.entries(sent.puts.at(-1))) if (key.startsWith('settings.sandbox.')) stored.sandbox = { ...stored.sandbox, [key.slice('settings.sandbox.'.length)]: value };
            return { toPromise: async () => ({ success: true }) };
        },
    };
    const sandboxS = { catalog: async () => ({ data: CATALOG }), overview: async () => { sent.overviews += 1; return { data: answered }; }, runtimeVersions: async () => ({ data: { versions: [] } }) };
    const notificationS = { showError: text => sent.errors.push(text), showSuccess() {}, showErrorFromResponse: error => { throw error; }, showInfo() {} };
    const navigationCS = { getQueryParam: () => null, setQueryParams: async () => {} };
    const component = new SandboxSettingsC({ getUserId: () => 'admin-1' }, userS, sandboxS, notificationS, { addSaveCodeKeyBinding() {} }, { setNewTitle() {} }, navigationCS);
    return { component, sent };
}

test('the page reads the resources of every runtime and of each one, and saves them where the backend reads them', async () => {
    const { component, sent } = pageWith({
        sandbox: {
            resources: { memoryMb: 512, processors: 1 },
            environments: { javascript: { runtime: 'node', version: '1', packages: [], resources: { memoryMb: 2048 }, runtimes: { bun: { version: '', dockerfile: '', resources: { runners: 2 } } } } },
        },
        allowedOrigins: [],
    });
    try {
        await component.ngOnInit();
        assert.deepEqual([component.resources, component.ownResources], [{ memoryMb: 512, processors: 1 }, { node: { memoryMb: 2048 }, bun: { runners: 2 } }]);
        assert.equal(component.isDirty, false, 'read and written alike');
        assert.equal(component.shownResources, '2 GB · 1 processor');
        // A number typed in the tab Resources : its tab alone says that it is not saved.
        component.ownResources.deno = { memoryMb: 1024 };
        component.resources.memoryMb = 1024;
        assert.deepEqual(SANDBOX_TABS.filter(o => component.dirtyTab(o.key)).map(o => o.key), ['resources']);
        await component.save();
        assert.deepEqual(sent.errors, []);
        const body = sent.puts[0];
        assert.deepEqual(body['settings.sandbox.resources'], { memoryMb: 1024, processors: 1 });
        assert.deepEqual(body['settings.sandbox.environments'].javascript, {
            runtime: 'node', version: '1', packages: [], dockerfile: '', resources: { memoryMb: 2048 },
            runtimes: { bun: { version: '', dockerfile: '', resources: { runners: 2 } }, deno: { version: '', dockerfile: '', resources: { memoryMb: 1024 } } },
        });
        assert.equal(component.isDirty, false);
        // Bun by default : its resources go beside the version of the family, the ones of Node.js under its name.
        component.chooseRuntime(CATALOG.families[0].runtimes[1]);
        component.makeDefaultRuntime();
        component.ownResources.deno = null;
        await component.save();
        assert.deepEqual(sent.puts[1]['settings.sandbox.environments'].javascript, {
            runtime: 'bun', version: '', packages: [], dockerfile: '', resources: { runners: 2 }, runtimes: { node: { version: '1', dockerfile: '', resources: { memoryMb: 2048 } } },
        });
        assert.equal(sent.puts[1]['settings.sandbox.environments'].javascript.runtimes.deno, undefined, 'given back');
        assert.equal(component.isDirty, false);
    } finally {
        component.ngOnDestroy();
    }
});

test('an account which says nothing saves no resources of a runtime, and what no sandbox can have is not sent', async () => {
    const { component, sent } = pageWith({ sandbox: {}, allowedOrigins: [] });
    try {
        await component.ngOnInit();
        assert.deepEqual([component.resources, component.ownResources, component.shownResources], [{}, {}, '']);
        // An own switched on with nothing typed, and no limit for every runtime : nothing changed.
        component.ownResources.node = {};
        component.resources.memoryMb = 0;
        assert.equal(component.isDirty, false);
        await component.save();
        assert.deepEqual(sent.puts[0]['settings.sandbox.resources'], { memoryMb: 0 });
        assert.ok(!('resources' in sent.puts[0]['settings.sandbox.environments'].javascript));
        component.ownResources.deno = { memoryMb: 256 };
        await component.save();
        assert.deepEqual([sent.errors, sent.puts.length], [['Deno : a sandbox needs 512 MB of memory at the least.'], 1]);
        component.ownResources.deno = null;
        component.resources.runners = 999;
        await component.save();
        assert.match(sent.errors[1], /^The runners of a sandbox are a whole number from 1 to 256/);
        assert.equal(sent.puts.length, 1);
    } finally {
        component.ngOnDestroy();
    }
});

test('the images tell what their sandboxes take, and the tab Resources asks the servers as it is shown', async () => {
    const running = [sandbox({ resources: { memoryMb: 1024 }, taken: { memoryMb: 312, processors: 0.4 } }), sandbox({ port: 41235, resources: { memoryMb: 1024 }, taken: { memoryMb: 700, processors: 0.5 } })];
    const { component, sent } = pageWith({ sandbox: {}, allowedOrigins: [] }, overview([environment('node', { sandboxes: running, sandboxesOn: { 'mac:48246': running } }), environment('bun')]));
    try {
        await component.ngOnInit();
        const [node, bun] = component.imageRows;
        assert.deepEqual([node.memory, node.processors, bun.memory, bun.processors], ['700 MB of 1 GB', 0.9, '', null]);
        assert.match(component.sandboxesTitle(node), /^Port 41234 : 2 runners, 0 running, up 1m, idle 5s, 312 MB of 1 GB, 0\.4 processors\n/);
        assert.equal(sent.overviews, 1);
        component.chooseTab('resources');
        await new Promise(done => setTimeout(done, 10));
        assert.equal(sent.overviews, 2);
        assert.match(component.docsUrl, /#resources$/);
    } finally {
        component.ngOnDestroy();
    }
});

// ───────────────────────────────── the templates ─────────────────────────────────

function elements(nodes, found = []) {
    for (const node of nodes || []) {
        if (node.name !== undefined && node.attributes) found.push(node);
        elements(node.children, found);
    }
    return found;
}

test('the tab reads, with a help for each setting, and its table is a grid of the app', async () => {
    const { parseTemplate } = await import('@angular/compiler');
    const parsed = parseTemplate(fs.readFileSync(`${PART}.html`, 'utf8'), `${PART}.html`);
    assert.deepEqual(parsed.errors || [], []);
    const all = elements(parsed.nodes);
    const named = (element, name) => element.attributes.find(a => a.name === name)?.value;
    assert.deepEqual(all.flatMap(o => o.attributes.filter(a => a.name === 'id').map(a => a.value)), ['srMemory', 'srProcessors', 'srRunners', 'srRunnerMemory', 'srShared']);
    const helps = all.filter(o => o.name === 'app-help-tip-c').map(o => named(o, 'label'));
    assert.deepEqual(helps, ['resources of a sandbox', 'size', 'memory of a sandbox', 'processors of a sandbox', 'runners in a sandbox', 'memory of a runner', 'shared memory', 'each runtime'].map(o => `Help : ${o}`));
    const table = all.filter(o => o.name === 'p-table');
    assert.equal(table.length, 1);
    assert.match(named(table[0], 'styleClass'), /p-datatable-striped g-table g-table--fixed/);
    // Every field of a row is named for who does not see its column.
    const unnamed = all.filter(o => o.name === 'input' && !named(o, 'id') && !o.inputs.some(a => a.name === 'aria-label'));
    assert.equal(unnamed.length, 0);
    const page = fs.readFileSync(`${PAGE}.html`, 'utf8');
    assert.deepEqual(parseTemplate(page, `${PAGE}.html`).errors || [], []);
    const pane = page.slice(page.indexOf('id="sb-pane-resources"'), page.indexOf('id="sb-pane-images"'));
    assert.match(pane, /role="tabpanel" aria-labelledby="sb-tab-resources"\s+\[hidden\]="tab !== 'resources'"/);
    assert.match(pane, /<app-sandbox-resources-c \[every\]="resources" \[own\]="ownResources" \[catalog\]="catalog"/);
    assert.match(page, /data-test="sb-to-resources"/, 'the runtimes lead there');
    assert.ok(!fs.readFileSync(`${PART}.scss`, 'utf8').includes('--surface-inset'));
});
