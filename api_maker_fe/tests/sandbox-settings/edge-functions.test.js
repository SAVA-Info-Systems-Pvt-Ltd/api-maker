/* eslint-disable */
// Deno on the Sandbox Settings page : what its code may do (src/app/modules/utility/sandbox-settings/deno-permissions-c,
// `permissions` beside the version of Deno), and what the Edge Functions of the Supabase project of the account run in
// (edge-functions-c, `settings.sandbox.edgeFunctions`) : a sandbox of their own or processes, their memory, their idle
// time, their permissions. `sandbox_permissions` and `sandbox_functions` of api_maker_be read both.
//
//   node --test tests/
//
// The components and the page are the real ones, their TypeScript transpiled here ; the services they are given are
// stand-ins which keep what they were sent. The templates are read with the compiler of Angular.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const PARTS = path.join(ROOT, 'src/app/modules/utility/sandbox-settings');
const PAGE = path.join(PARTS, 'sandbox-settings-c/sandbox-settings.c');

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
const model = run(transpiled(path.join(PARTS, 'sandbox-permissions')), () => ({}));
const resources = run(transpiled(path.join(PARTS, 'sandbox-resources')), () => ({}));
const models = run(transpiled(path.join(ROOT, 'src/app/interfaces/shared/models/ISandbox')), () => ({}));
const known = id => {
    if (id === '@angular/core') return core;
    if (id === 'lodash') return require('lodash');
    if (id.endsWith('/sandbox-permissions')) return model;
    if (id.endsWith('/sandbox-resources')) return resources;
    if (id.endsWith('/ISandbox')) return models;
    if (id.endsWith('/sandbox-capacity.c')) return { MOST_SANDBOXES: 50, MOST_IDLE_MINUTES: 525600 };
    if (id.endsWith('/edge-functions.c')) return functions;
    if (id.endsWith('/EQueryParam')) return { EQueryParam: { am_sandbox_tab: 'am_sandbox_tab' } };
    if (id.endsWith('/types/monaco/monaco')) return { editor: {} };
    if (id.endsWith('/InterfaceProps')) return { IModelBaseProps: { _id: '_id' } };
    return {};
};
const functions = run(transpiled(path.join(PARTS, 'edge-functions-c/edge-functions.c')), known);
const { DenoPermissionsC } = run(transpiled(path.join(PARTS, 'deno-permissions-c/deno-permissions.c')), known);
const { EdgeFunctionsC, functionsPayload, numberOf } = functions;
const { SandboxSettingsC } = run(transpiled(PAGE), known);

/** The permissions as the backend offers them (`sandbox_permissions::offered`). */
const OFFERED = [
    ['net', 'Network', true, true], ['read', 'Read files', true, false], ['write', 'Write files', true, false], ['env', 'Environment variables', true, true],
    ['run', 'Run other programs', true, false], ['ffi', 'Native libraries', true, false], ['sys', 'Details of the machine', true, true], ['import', 'Import code by its address', true, true],
].map(([name, label, code, functions]) => ({ name, label, example: 'an example', code, functions }));
const kind = name => OFFERED.find(o => o.name === name);

test('a permission is allowed whole, for a list or not at all ; the default is not said, so that it stays the default', () => {
    const { withState, stateOf, cleanPermissions, entriesOf } = model;
    assert.equal(stateOf({}, kind('run'), 'code'), 'all', 'custom code may do everything in its sandbox');
    assert.equal(stateOf({}, kind('run'), 'functions'), 'none', 'a function what it may on Supabase');
    assert.equal(stateOf({ run: null }, kind('run'), 'functions'), 'none');
    let said = withState({}, kind('run'), 'functions', 'some', ['ffmpeg']);
    assert.deepEqual([said, stateOf(said, kind('run'), 'functions')], [{ run: ['ffmpeg'] }, 'some']);
    said = withState(said, kind('net'), 'functions', 'none');
    assert.deepEqual(said, { run: ['ffmpeg'], net: false });
    // Back to the default : nothing is said of it any more.
    assert.deepEqual(withState(said, kind('net'), 'functions', 'all'), { run: ['ffmpeg'] });
    assert.deepEqual(withState(said, kind('run'), 'functions', 'none'), { net: false });
    assert.deepEqual(withState({}, kind('net'), 'code', 'all'), {});
    // What a person types : separated by commas or lines, each once.
    assert.deepEqual(entriesOf(' api.stripe.com, 10.0.0.5:8080,\n api.stripe.com ,'), ['api.stripe.com', '10.0.0.5:8080']);
    // As they are saved : by their names, an empty list allows nothing, nothing said is nothing.
    assert.equal(JSON.stringify(cleanPermissions({ run: [], net: true, env: null })), '{"net":true,"run":false}');
    assert.equal(cleanPermissions({}), undefined);
    assert.equal(cleanPermissions({ env: undefined }), undefined);
});

test('a row of the permissions keeps what is typed, says what its answer means, and gives everything back', () => {
    const part = new DenoPermissionsC();
    part.offered = OFFERED;
    part.permissions = { net: ['api.stripe.com'] };
    const sent = part.permissionsChange.sent;
    assert.equal(part.textOf(kind('net')), 'api.stripe.com');
    // A comma just typed stays where it is, though the list has no other entry yet.
    part.type(kind('net'), 'api.stripe.com, ');
    assert.equal(part.textOf(kind('net')), 'api.stripe.com, ');
    part.type(kind('net'), 'api.stripe.com, b.example');
    assert.deepEqual(sent.at(-1), { net: ['api.stripe.com', 'b.example'] });
    // Another answer and back : the list which was typed is there again.
    part.choose(kind('net'), 'none');
    assert.deepEqual([sent.at(-1), part.said(kind('net'))], [{ net: false }, 'No host : only 127.0.0.1']);
    part.choose(kind('net'), 'some');
    assert.deepEqual(sent.at(-1), { net: ['api.stripe.com', 'b.example'] });
    assert.equal(part.isSaid(kind('run')), false);
    assert.equal(part.said(kind('run')), 'Every program of the image');
    const times = sent.length;
    part.choose(kind('net'), 'some');
    assert.equal(sent.length, times, 'the same answer changes nothing');
    assert.equal(part.anySaid, true);
    part.reset();
    assert.deepEqual([sent.at(-1), part.anySaid, part.textOf(kind('net'))], [{}, false, '']);
    // Other settings were read : what they say, not what was typed before.
    part.type(kind('net'), 'x.example,');
    part.permissions = { net: ['y.example'] };
    assert.equal(part.textOf(kind('net')), 'y.example');
});

test('the card of the functions edits where they run and their limits, and saves only what is said', () => {
    const card = new EdgeFunctionsC();
    card.functions = {};
    card.info = { runIn: ['automatic', 'sandbox', 'process'], idleMinutes: 5, memoryMbOfSupabase: 256 };
    assert.deepEqual([card.way.key, card.isNever, card.hasSandbox, card.memoryOfSupabase], ['automatic', false, true, 256]);
    assert.deepEqual(functionsPayload(card.functions), {});
    card.chooseWay('sandbox');
    card.set('memoryMb', '256');
    card.set('sandboxProcessors', 1.5);
    card.set('sandboxMemoryMb', '');
    assert.deepEqual(functionsPayload(card.functions), { runIn: 'sandbox', memoryMb: 256, sandboxProcessors: 1.5 });
    card.toggleNever();
    assert.deepEqual([card.functions.idleMinutes, card.isNever], [0, true]);
    assert.equal(functionsPayload(card.functions).idleMinutes, 0, '0 is said : for ever');
    card.toggleNever();
    assert.equal(card.functions.idleMinutes, null);
    card.chooseWay('process');
    assert.equal(card.hasSandbox, false, 'no limits of a sandbox');
    card.chooseWay('automatic');
    assert.equal(functionsPayload(card.functions).runIn, undefined, 'the default is not said');
    assert.deepEqual([numberOf(''), numberOf('x'), numberOf(-1), numberOf('2.5')], [null, null, null, 2.5]);
    // The project says it over its account.
    card.overview = { project: 'shop', functions: ['hello', 'pay'], runIn: 'process', fromConfig: true, in: 'process' };
    assert.deepEqual([card.isFromConfig, card.names], [true, 'hello, pay']);
});

// ───────────────────────────────── the page ─────────────────────────────────

const runtime = (name, label, image, more = {}) => ({ name, label, defaultVersion: '1', versions: ['1'], registry: 'npm', image, dockerHub: {}, dockerfile: 'FROM {{AM_BASE_IMAGE}}', ...more });
const CATALOG = {
    families: [{
        family: 'javascript', label: 'JavaScript / TypeScript', language: 'typescript', editor: 'typescript', template: null, defaultRuntime: 'node',
        runtimes: [runtime('node', 'Node.js', 'node:{version}-slim'), runtime('deno', 'Deno', 'denoland/deno:debian-{version}', { defaultVersion: '2.9.9', permissions: OFFERED })],
    }],
    registries: [{ name: 'npm', label: 'npm', searches: true }],
    edgeFunctions: { runIn: ['automatic', 'sandbox', 'process'], idleMinutes: 5, memoryMbOfSupabase: 256 },
};
const PROJECT = { project: 'shop', functions: ['hello'], runIn: 'automatic', fromConfig: false, in: 'sandbox', sandbox: { name: 'AM____1', image: 'am/sandbox-rs:1' }, version: '2.9.9', why: null };
const environment = (runtime, more = {}) => ({ key: runtime, family: 'javascript', runtime, isDefault: runtime === 'node', needed: true, version: '1', baseImage: runtime, packages: 0, builds: {}, sandboxes: [], ...more });

function overview(edgeFunctions = PROJECT, more = {}) {
    return {
        server: 'mac:48246', servers: { 'mac:48246': { name: 'server1', live: true, cores: 10 } }, sandboxCount: 1, edgeFunctions,
        environments: [environment('node'), environment('deno'), environment('deno', { key: 'edge_functions', needed: true })], ...more,
    };
}

function pageWith(settings, answered = overview(), address = {}) {
    const sent = { puts: [], addresses: [] };
    let stored = JSON.parse(JSON.stringify(settings));
    const userS = {
        getAdminSettings: () => ({ toPromise: async () => ({ success: true, data: JSON.parse(JSON.stringify(stored)) }) }),
        put: (id, body) => {
            sent.puts.push(JSON.parse(JSON.stringify(body)));
            for (const [key, value] of Object.entries(sent.puts.at(-1))) if (key.startsWith('settings.sandbox.')) stored.sandbox = { ...stored.sandbox, [key.slice('settings.sandbox.'.length)]: value };
            return { toPromise: async () => ({ success: true }) };
        },
    };
    const sandboxS = { catalog: async () => ({ data: CATALOG }), overview: async () => ({ data: answered }), runtimeVersions: async () => ({ data: { versions: [] } }) };
    const notificationS = { showError: text => { throw new Error(text); }, showSuccess() {}, showErrorFromResponse: error => { throw error; }, showInfo() {} };
    const navigationCS = { getQueryParam: name => address[name] ?? null, setQueryParams: async params => { sent.addresses.push(params); } };
    const component = new SandboxSettingsC({ getUserId: () => 'admin-1' }, userS, sandboxS, notificationS, { addSaveCodeKeyBinding() {} }, { setNewTitle() {} }, navigationCS);
    return { component, sent };
}

test('the permissions of Deno are kept beside its version, whichever runtime is shown, and no other runtime has any', async () => {
    const { component, sent } = pageWith({ sandbox: { environments: { javascript: { runtime: 'node', version: '1', packages: [], runtimes: { deno: { version: '2.8.3', dockerfile: '', permissions: { net: ['api.stripe.com'] } } } } } }, allowedOrigins: [] }, overview(null));
    try {
        await component.ngOnInit();
        assert.equal(component.isDirty, false, 'read and written alike');
        const [node, deno] = CATALOG.families[0].runtimes;
        component.chooseRuntime(deno);
        assert.deepEqual([component.environment.version, component.environment.permissions], ['2.8.3', { net: ['api.stripe.com'] }]);
        assert.equal(component.dirtyTab('languages'), false, 'only shown');
        component.environment.permissions = { net: ['api.stripe.com'], run: false };
        assert.equal(component.dirtyTab('languages'), true);
        component.chooseRuntime(node);
        assert.deepEqual(component.environment.permissions, {});
        await component.save();
        assert.deepEqual(sent.puts[0]['settings.sandbox.environments'].javascript, {
            runtime: 'node', version: '1', packages: [], dockerfile: '',
            runtimes: { deno: { version: '2.8.3', dockerfile: '', permissions: { net: ['api.stripe.com'], run: false } } },
        });
        assert.ok(!('settings.sandbox.edgeFunctions' in sent.puts[0]), 'an account without functions is given no settings for them');
        assert.equal(component.isDirty, false);
        // Deno by default : what it may do is said beside the version of the family.
        component.chooseRuntime(deno);
        component.makeDefaultRuntime();
        await component.save();
        assert.deepEqual(sent.puts[1]['settings.sandbox.environments'].javascript, {
            runtime: 'deno', version: '2.8.3', packages: [], dockerfile: '', permissions: { net: ['api.stripe.com'], run: false }, runtimes: { node: { version: '1', dockerfile: '' } },
        });
        // Permissions a person left behind for a runtime which has none are not saved.
        component.chooseRuntime(node);
        component.environment.permissions = { net: false };
        assert.equal(component.dirtyTab('languages'), false);
    } finally {
        component.ngOnDestroy();
    }
});

test('the functions of the project of the account have a tab, a row among the images, and settings which are saved', async () => {
    const { component, sent } = pageWith({ sandbox: { edgeFunctions: { memoryMb: 128, permissions: { run: ['ffmpeg'] } } }, allowedOrigins: [] }, overview(), { am_sandbox_tab: 'functions' });
    try {
        await component.ngOnInit();
        assert.equal(component.tab, 'functions', 'a link opens it');
        assert.deepEqual(component.tabs.map(o => o.key), ['languages', 'functions', 'resources', 'images', 'origins']);
        assert.match(component.docsUrl, /#edge-functions$/);
        assert.equal(component.isDirty, false);
        assert.deepEqual([component.functions.memoryMb, component.functionsPermissions], [128, { run: ['ffmpeg'] }]);
        assert.equal(component.functionsPermissionsOffered, OFFERED);
        component.functions.idleMinutes = 30;
        component.functionsPermissions = { run: ['ffmpeg'], net: [] };
        assert.deepEqual(['languages', 'functions', 'images'].map(tab => component.dirtyTab(tab)), [false, true, false]);
        await component.save();
        assert.deepEqual(sent.puts[0]['settings.sandbox.edgeFunctions'], { memoryMb: 128, idleMinutes: 30, permissions: { net: false, run: ['ffmpeg'] } });
        assert.equal(component.isDirty, false);

        // Their row says what it is, and is no row of the code on Deno.
        const [node, deno, theirs] = component.imageRows;
        assert.deepEqual([deno.key, theirs.key], ['javascript:deno@mac:48246', 'edge_functions@mac:48246']);
        assert.deepEqual([theirs.label, theirs.runtimeLabel, theirs.language], ['Edge Functions', 'Deno', 'Edge Functions Deno']);
        assert.match(component.runtimeTitle(theirs), /in a sandbox of their own/);
        assert.match(component.runtimeTitle(deno), /Code which names Deno runs on it/);
        assert.match(component.runtimeTitle(node), /names no runtime runs on Node\.js/);
        component.showDeno();
        assert.deepEqual([component.tab, component.environment.runtime], ['languages', 'deno']);
        assert.deepEqual(component.imageRows.filter(row => component.isShown(row.environment)).map(row => row.key), ['javascript:deno@mac:48246']);
        assert.equal(component.overviewOf('javascript').key, 'deno');
        // The image of Deno the page edits is the one of the functions.
        assert.equal(component.denoImage, 'denoland/deno:debian-2.9.9');
        component.environment.version = '2.8.3';
        assert.equal(component.denoImage, 'denoland/deno:debian-2.8.3');
        component.chooseRuntime(CATALOG.families[0].runtimes[0]);
        assert.equal(component.denoImage, 'denoland/deno:debian-2.8.3', 'whichever runtime is shown');
    } finally {
        component.ngOnDestroy();
    }
});

test('the templates read : a card of permissions for a runtime which asks, a pane for the functions', async () => {
    const { parseTemplate } = await import('@angular/compiler');
    for (const file of [PAGE, path.join(PARTS, 'edge-functions-c/edge-functions.c'), path.join(PARTS, 'deno-permissions-c/deno-permissions.c')]) {
        const parsed = parseTemplate(fs.readFileSync(`${file}.html`, 'utf8'), `${file}.html`);
        assert.deepEqual(parsed.errors || [], [], file);
    }
    const page = fs.readFileSync(`${PAGE}.html`, 'utf8');
    const languages = page.slice(page.indexOf('id="sb-pane-languages"'), page.indexOf('id="sb-pane-functions"'));
    assert.match(languages, /\*ngIf="runtime\.permissions\?\.length" data-test="sb-permissions"/);
    assert.match(languages, /<app-deno-permissions-c \[offered\]="runtime\.permissions" of="code" \[\(permissions\)\]="environment\.permissions">/);
    const pane = page.slice(page.indexOf('id="sb-pane-functions"'), page.indexOf('id="sb-pane-resources"'));
    assert.match(pane, /\[hidden\]="tab !== 'functions'"/);
    assert.match(pane, /<app-edge-functions-c \[functions\]="functions"/);
    assert.match(pane, /of="functions" \[\(permissions\)\]="functionsPermissions"/);
    const module = fs.readFileSync(path.join(PARTS, 'sandbox-settings.m.ts'), 'utf8');
    assert.match(module, /DenoPermissionsC, EdgeFunctionsC, SandboxResourcesC\]/);
});
