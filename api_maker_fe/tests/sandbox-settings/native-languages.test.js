/* eslint-disable */
// The part "Native process" of the card of a language on the Sandbox Settings page
// (src/app/modules/utility/sandbox-settings/native-languages-c) : the versions of the language the account installs on
// every server for its native code (runOnNativeProcess), where each server stands with each of them, and the one the
// native code runs on (`settings.nativeLanguages` of the admin user, `native_languages` of the server).
//
//   node --test tests/
//
// The component is the real one, its TypeScript transpiled here ; the services it is given are stand-ins which keep
// what they were sent. The template is read with the compiler of Angular.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const PART = path.join(ROOT, 'src/app/modules/utility/sandbox-settings/native-languages-c/native-languages.c');
const PAGE = path.join(ROOT, 'src/app/modules/utility/sandbox-settings/sandbox-settings-c/sandbox-settings.c');
const MESSAGES = path.join(ROOT, 'common/app/utils/confirm-message');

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

const messages = run(transpiled(MESSAGES), () => ({}));

class EventEmitter {
    constructor() { this.sent = []; }
    emit(value) { this.sent.push(value); }
}

const decorator = () => target => target;
const { NativeLanguagesC } = run(transpiled(PART), id => {
    if (id === '@angular/core') return { Component: decorator, Input: () => () => undefined, Output: () => () => undefined, EventEmitter };
    if (id.endsWith('/confirm-message')) return messages;
    if (id.endsWith('/InterfaceProps')) return { IModelBaseProps: { _id: '_id' } };
    return {};
});

/** Where a server stands : the builds it has, its installs, and the programs of its PATH. */
function board(server, name, { installed = [], jobs = [], system = [] } = {}) {
    return { server, name, platform: 'linux-x64', folder: `/srv/${server}/__native_languages_installed`, freeMb: 51200, installed, jobs, system, shell: '', updatedAt: 1 };
}

function build(id, version, bytes = 190 * 1048576) {
    return { id, version, platform: 'linux-x64', from: 'nodejs.org', urls: [], checked: true, baseline: false, bytes, installedAt: 1, said: `v${version}` };
}

function overview(chosen, servers) {
    return {
        server: 'one',
        platform: 'linux-x64',
        folder: '/srv/one/__native_languages_installed',
        languages: [
            { id: 'node', name: 'Node.js', family: 'javascript', what: 'runtime', program: 'node', oldest: '20', recommended: '24', needs: null, from: 'nodejs.org', homepage: '', packages: 'npm installs…', builds: false, notes: [] },
            { id: 'bun', name: 'Bun', family: 'javascript', what: 'runtime', program: 'bun', oldest: '1.0', recommended: '', needs: null, from: 'github.com/oven-sh/bun', homepage: '', packages: 'bun add…', builds: false, notes: [] },
        ],
        chosen,
        servers,
        mostVersions: 8,
    };
}

/** The part with stand-ins for its services, showing `runtime`, the servers answering `answers` one after the other. */
function part(answers, runtime = 'node') {
    const sent = { puts: [], retries: [], messages: [], confirms: [] };
    let next = 0;
    const sandboxS = {
        async nativeLanguages() {
            const answer = answers[Math.min(next, answers.length - 1)];
            next += 1;
            return { success: true, data: JSON.parse(JSON.stringify(answer)) };
        },
        async nativeReleases(language) {
            return { success: true, data: { language, platform: 'linux-x64', releases: [
                { id: language, version: '26.1.0', line: '26', date: '2026-10-20', tags: ['current'], assets: [{ name: 'a', url: 'u', format: 'tarGz' }], from: 'nodejs.org', note: '', recommended: false, downloadBytes: 54525952, diskBytes: 196083507, estimated: true },
                { id: language, version: '24.11.1', line: '24', date: '2026-10-14', tags: ['LTS'], assets: [{ name: 'b', url: 'u', format: 'tarGz', sha256: 'a'.repeat(64) }], from: 'nodejs.org', note: 'Long term support (Krypton)', recommended: true, downloadBytes: 54525952, diskBytes: 196083507, estimated: true },
            ] } };
        },
        async retryNativeLanguage(language, version) {
            sent.retries.push({ language, version });
            return { success: true };
        },
    };
    const userS = {
        put(id, body, query) {
            sent.puts.push({ id, body: JSON.parse(JSON.stringify(body)), query });
            return { toPromise: async () => ({ success: true }) };
        },
    };
    const notificationS = {
        showSuccess: text => sent.messages.push(['success', text]),
        showInfo: text => sent.messages.push(['info', text]),
        showErrorFromResponse: (error, text) => sent.messages.push(['error', text]),
    };
    const confirmationService = { confirm: options => sent.confirms.push(options) };
    const component = new NativeLanguagesC(sandboxS, userS, notificationS, confirmationService);
    component.runtime = runtime;
    component.adminUserId = 'admin-1';
    return { component, sent };
}

const TWO_SERVERS = {
    one: board('one', 'video1', {
        installed: [build('node', '24.11.1'), build('node', '22.21.0')],
        system: [{ id: 'node', said: 'v22.17.0', program: '/usr/bin/node' }],
    }),
    two: board('two', 'video2', {
        installed: [build('node', '24.11.1')],
        jobs: [
            { id: 'node', version: '22.21.0', state: 'installing', progress: { stage: 'download', done: 45, total: 100 }, error: '', at: 1 },
            { id: 'node', version: '20.19.5', state: 'failed', error: 'No space left on device', at: 1 },
        ],
    }),
};

test('each version of the account says where every server stands with it', async (t) => {
    const chosen = { node: { versions: ['24.11.1', '22.21.0', '20.19.5', '25.0.0'], use: '24.11.1' }, bun: { versions: ['1.3.2'], use: '' } };
    const { component } = part([overview(chosen, TWO_SERVERS)]);
    t.after(() => component.ngOnDestroy());
    await component.load();
    const [ready, installing, failed, waiting] = component.rows;
    assert.deepEqual(ready.servers.map(o => o.state), ['ready', 'ready']);
    assert.ok(ready.ready && ready.readyHere && !ready.installing);
    // Ready on this server, still downloading on the other : chosen here, said installing.
    assert.deepEqual(installing.servers.map(o => [o.serverName, o.state, o.percent]), [['video1', 'ready', 100], ['video2', 'installing', 45]]);
    assert.ok(!installing.ready && installing.readyHere && installing.installing);
    assert.equal(installing.percent, 45);
    assert.equal(component.stageLabel(installing.servers[1]), 'Downloading 45 %');
    // Failed on a server : what it said is kept for that server.
    assert.ok(failed.failed && !failed.readyHere);
    assert.equal(failed.servers[1].error, 'No space left on device');
    // No server has a word yet.
    assert.deepEqual(waiting.servers.map(o => o.state), ['waiting', 'waiting']);
    assert.equal(component.stageLabel(waiting.servers[0]), 'Waiting');
    assert.equal(component.stageLabel(ready.servers[0]), '190 MB');
    // The server's own program, on each server, this one first.
    assert.deepEqual(component.systemRows.map(o => [o.serverName, o.isThisServer, o.said]), [['video1', true, 'v22.17.0'], ['video2', false, '']]);
    assert.equal(component.usingLabel, 'Node.js 24.11.1');
    assert.equal(component.folderHere.folder, '/srv/one/__native_languages_installed');
    assert.equal(component.folderHere.short, '/srv/one/__native_languages_installed');
});

test('the native code runs on a version once it is ready on this server, or on the server\'s own program', async (t) => {
    const chosen = { node: { versions: ['24.11.1', '20.19.5'], use: '' }, bun: { versions: ['1.3.2'], use: '1.3.2' } };
    const { component, sent } = part([overview(chosen, TWO_SERVERS)]);
    t.after(() => component.ngOnDestroy());
    await component.load();
    assert.equal(component.usingLabel, "the server's own Node.js");
    // Not installed on this server : nothing is saved, the person is told why.
    await component.use('20.19.5');
    assert.equal(sent.puts.length, 0);
    assert.match(sent.messages.at(-1)[1], /not installed on this server yet/);
    // Ready : saved with the admin user, with what was chosen for Bun.
    await component.use('24.11.1');
    assert.deepEqual(sent.puts.at(-1), {
        id: 'admin-1',
        body: { 'settings.nativeLanguages': { node: { versions: ['24.11.1', '20.19.5'], use: '24.11.1' }, bun: { versions: ['1.3.2'], use: '1.3.2' } } },
        query: { select: '_id' },
    });
    assert.equal(component.usingLabel, 'Node.js 24.11.1');
    assert.match(sent.messages.at(-1)[1], /runs on Node\.js 24\.11\.1 now/);
    // Back to the program of the servers.
    await component.use('');
    assert.equal(sent.puts.at(-1).body['settings.nativeLanguages'].node.use, '');
});

test('a version is installed without changing what the code runs on, and removed after a confirmation', async (t) => {
    const chosen = { node: { versions: ['24.11.1'], use: '24.11.1' } };
    const { component, sent } = part([overview(chosen, TWO_SERVERS)]);
    t.after(() => component.ngOnDestroy());
    await component.load();
    await component.loadReleases();
    // The recommended release which is not installed is picked ; 24.11.1 is, so none.
    assert.equal(component.pick, null);
    assert.deepEqual(component.releaseChoices.map(o => [o.value, o.installed]), [['26.1.0', false], ['24.11.1', true]]);
    component.pick = '24.11.1';
    await component.install();
    assert.equal(sent.puts.length, 0, 'installed already');
    component.pick = '26.1.0';
    assert.equal(component.pickedRelease.version, '26.1.0');
    await component.install();
    assert.deepEqual(sent.puts.at(-1).body, { 'settings.nativeLanguages': { node: { versions: ['26.1.0', '24.11.1'], use: '24.11.1' } } });
    assert.equal(component.pick, null);
    assert.match(sent.messages.at(-1)[1], /being installed on every server\. Your native code keeps running on Node\.js 24\.11\.1/);
    // Removing the version the code runs on asks first, then puts the code back on the server's own program.
    component.remove('24.11.1');
    assert.equal(sent.puts.length, 1, 'nothing before the confirmation');
    const asked = sent.confirms.at(-1);
    assert.match(asked.message, /Remove/);
    assert.match(asked.message, /the server&#39;s own Node\.js/);
    await asked.accept();
    assert.deepEqual(sent.puts.at(-1).body, { 'settings.nativeLanguages': { node: { versions: ['26.1.0'], use: '' } } });
    // The last version of a language removed : the language goes from the settings.
    component.remove('26.1.0');
    await sent.confirms.at(-1).accept();
    assert.deepEqual(sent.puts.at(-1).body, { 'settings.nativeLanguages': {} });
});

test('a failed install is tried again, and a version which became ready is said once', async (t) => {
    const installing = overview({ node: { versions: ['22.21.0'], use: '' } }, {
        one: board('one', 'video1', { jobs: [{ id: 'node', version: '22.21.0', state: 'installing', progress: { stage: 'unpack', done: 0, total: 0 }, error: '', at: 1 }] }),
    });
    const ready = overview({ node: { versions: ['22.21.0'], use: '' } }, { one: board('one', 'video1', { installed: [build('node', '22.21.0')] }) });
    const { component, sent } = part([installing, ready, ready]);
    t.after(() => component.ngOnDestroy());
    await component.load();
    assert.equal(component.rows[0].percent, -1, 'unpacking : no percent');
    assert.equal(component.stageLabel(component.rows[0].servers[0]), 'Unpacking');
    await component.load();
    assert.deepEqual(sent.messages.filter(o => o[0] === 'success').map(o => o[1]), ['Node.js 22.21.0 is installed on every server. Choose it to run your native code on it.']);
    await component.load();
    assert.equal(sent.messages.filter(o => o[0] === 'success').length, 1, 'said once');
    await component.retry('22.21.0');
    assert.deepEqual(sent.retries, [{ language: 'node', version: '22.21.0' }]);
});

test('at most eight versions are kept', async (t) => {
    const many = Array.from({ length: 8 }, (_, minor) => `24.${minor}.0`);
    const full = part([overview({ node: { versions: many, use: '' } }, { one: board('one', 'video1') })]);
    t.after(() => full.component.ngOnDestroy());
    await full.component.load();
    assert.ok(full.component.atMost);
});

function* elements(nodes) {
    for (const node of nodes || []) {
        if (node.name !== undefined && node.children !== undefined) yield node;
        yield* elements(node.children);
        if (node.branches) for (const branch of node.branches) yield* elements(branch.children);
    }
}

test('the template reads, and the part is in the first card of the language', async () => {
    const { parseTemplate } = await import('@angular/compiler');
    const file = `${PART}.html`;
    const parsed = parseTemplate(fs.readFileSync(file, 'utf8'), file);
    assert.deepEqual(parsed.errors || [], []);
    const all = [...elements(parsed.nodes)];
    const choices = all.filter(element => (element.attributes || []).some(attribute => attribute.name === 'role' && attribute.value === 'radio'));
    assert.equal(choices.length, 2, "the server's own program, and each version");
    assert.ok(all.some(element => element.name === 'p-dropdown' && element.outputs.some(output => output.name === 'onShow')));
    // On the page : inside the card of the language, after its version, for the runtime the card shows.
    const page = fs.readFileSync(`${PAGE}.html`, 'utf8');
    const at = page.indexOf('<app-native-languages-c');
    assert.ok(at > page.indexOf('The released versions of its image') && at < page.indexOf('<!-- Packages -->'));
    assert.match(page, /<app-native-languages-c \[runtime\]="environment\.runtime" \[adminUserId\]="adminUserId"><\/app-native-languages-c>/);
    const parsedPage = parseTemplate(page, `${PAGE}.html`);
    assert.deepEqual(parsedPage.errors || [], []);
});
