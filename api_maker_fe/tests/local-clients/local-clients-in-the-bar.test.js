/* eslint-disable */
// The local clients which sync the account (every developer who runs the local client with its sync token) : the server
// lists them to every tab (`BROWSER_LOCAL_CLIENTS`), the socket service hands them to the event center, and the bar shows
// them while one is connected, as a team when several are.
//
//   node --test tests/
//
// The TypeScript of the panel is transpiled and run as it is : Angular and the other services are stand-ins.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');
const { BehaviorSubject } = require('rxjs');

const ROOT = path.join(__dirname, '../..');

const decorator = () => () => undefined;
/** Whatever is asked of it : a module only named in types, or only used on paths these tests do not take. */
const anything = () => new Proxy(function () {}, { get: (target, key) => (key === '__esModule' ? false : anything()), apply: () => anything(), construct: () => anything() });
const STAND_INS = {
    '@angular/core': { Component: () => target => target, Injectable: () => target => target, ViewChild: decorator, HostListener: decorator, ElementRef: class {}, EventEmitter: class {} },
    rxjs: require('rxjs'),
};
const GLOBALS = { navigator: { platform: 'MacIntel' } };

const loaded = new Map();

function load(file) {
    const source = file.endsWith('.ts') ? file : `${file}.ts`;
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
        // The enums of the messages are the real ones ; components and services are stand-ins.
        if (base && fs.existsSync(`${base}.ts`) && (/schema-types|local-clients$/.test(base) || !/\.c$|\.s$|-c\.s$|monaco/.test(base))) return load(base);
        return anything();
    };
    new Function('module', 'exports', 'require', ...Object.keys(GLOBALS), outputText)(module, module.exports, ask, ...Object.values(GLOBALS));
    return module.exports;
}

const lc = load(path.join(ROOT, 'common/app/services/local-clients'));
const { WebSocketClientCS } = load(path.join(ROOT, 'common/app/services/web-socket-client-c.s'));
const { HeaderC } = load(path.join(ROOT, 'src/app/shared/c/header/header.c'));

const alice = { id: 'a', name: 'Alice', host: 'Alices-MacBook.local', user: 'alice', folder: 'shop-api', platform: 'darwin', mode: 'sync', address: '203.0.113.5', encrypted: true, since: 1_000 };
const jane = { id: 'j', host: 'ThinkPad', user: 'jane', folder: 'api', platform: 'linux', mode: 'test', address: '198.51.100.7', encrypted: false, since: 2_000 };

test('a client which runs once says its command : the test cases, the security scan', () => {
    assert.equal(lc.runOfClient(alice), '');
    assert.equal(lc.runOfClient(jane), 'npm run test');
    assert.equal(lc.runOfClient({ ...jane, mode: 'security' }), 'npm run security');
    assert.equal(lc.runOfClient({ id: 'x' }), '');
});

test('a local client is named by its name, else by its user and machine ; its letters, its details, its time', () => {
    assert.equal(lc.nameOf(alice), 'Alice');
    assert.equal(lc.nameOf(jane), 'jane@ThinkPad');
    assert.equal(lc.nameOf({ id: 'x' }), 'A local client');
    assert.equal(lc.machineOf(alice), 'alice@Alices-MacBook', 'the .local of macOS is no part of the name of a machine');
    assert.equal(lc.initialsOf(alice), 'A');
    assert.equal(lc.initialsOf({ id: 'x', name: 'Mayur Patel' }), 'MP');
    assert.equal(lc.initialsOf(jane), 'J');
    assert.equal(lc.initialsOf({ id: 'x' }), '?');
    assert.equal(lc.detailOf(alice), 'alice@Alices-MacBook · shop-api · macOS');
    assert.equal(lc.detailOf(jane), 'api · Linux', 'without a name, the machine is the name already');
    assert.equal(lc.platformOf('win32'), 'Windows');
    assert.equal(lc.platformOf('freebsd'), 'freebsd');
    assert.equal(lc.sinceOf(alice, 1_000 + 20_000), 'connected just now');
    assert.equal(lc.sinceOf(alice, 1_000 + 5 * 60_000), 'connected 5 min ago');
    assert.equal(lc.sinceOf(alice, 1_000 + 3 * 3_600_000), 'connected 3 h ago');
    assert.equal(lc.sinceOf(alice, 1_000 + 3 * 86_400_000), 'connected 3 days ago');
    assert.equal(lc.sinceOf({ id: 'x' }, 5), '');
    assert.equal(lc.summaryOf([alice, jane]), '2 local clients are connected : Alice, jane@ThinkPad');
    assert.equal(lc.summaryOf([alice]), '1 local client is connected : Alice');
    assert.equal(lc.summaryOf([]), 'No local client is connected');
    assert.deepEqual(lc.newcomers([alice], [alice, jane]).map(client => client.id), ['j']);
    // What the server sends : the local clients it lists, nothing else.
    assert.deepEqual(lc.localClientsOf({ clients: [alice, null, 5, { id: '' }, { host: 'no id' }, jane] }).map(client => client.id), ['a', 'j']);
    assert.deepEqual(lc.localClientsOf(undefined), []);
});

test('the socket of the panel hands the local clients the server lists to the event center', async () => {
    const localClients = new BehaviorSubject([]);
    const service = new WebSocketClientCS({}, {}, { localClients }, {});
    await service.processReceivedEvent({ type: 'BROWSER_DATA_REQ_RES', response: { eventType: 'BROWSER_LOCAL_CLIENTS', eventData: { clients: [alice, jane] } } });
    assert.deepEqual(localClients.value.map(client => client.id), ['a', 'j']);
    await service.processReceivedEvent({ type: 'BROWSER_DATA_REQ_RES', response: { eventType: 'BROWSER_LOCAL_CLIENTS', eventData: { clients: [] } } });
    assert.deepEqual(localClients.value, []);
});

/** The bar, with the event center it reads the local clients from. */
function bar() {
    const eventCenterCS = { localClients: new BehaviorSubject([]), localClientSyncToken: { next: (opened) => opened } };
    const header = new HeaderC({ gUser: { userType: 'ADMIN', name: 'Admin' } }, {}, { url: '/', events: { subscribe: () => ({ unsubscribe() {} }) } }, {}, eventCenterCS, {}, {}, { theme: { value: 'LIGHT' } }, {}, {}, {}, {}, {}, { nativeElement: { querySelector: () => null, querySelectorAll: () => [] } }, {});
    header.localClientsSub = eventCenterCS.localClients.subscribe((clients) => header.onLocalClients(clients));
    return { header, eventCenterCS };
}

test('the bar shows who syncs the account, rings when one more comes, and closes its menu when nobody is left', async () => {
    const { header, eventCenterCS } = bar();
    assert.deepEqual(header.localClients, []);
    eventCenterCS.localClients.next([alice]);
    assert.equal(header.localClients.length, 1);
    assert.equal(header.localClientsTip, '1 local client is connected : Alice');
    await new Promise(resolve => setTimeout(resolve, 5));
    assert.equal(header.localClientsRing, false, 'the first one makes no ring');
    eventCenterCS.localClients.next([alice, jane]);
    await new Promise(resolve => setTimeout(resolve, 5));
    assert.equal(header.localClientsRing, true, 'one more came');
    assert.equal(header.localClientsTip, '2 local clients are connected : Alice, jane@ThinkPad');
    assert.equal(header.nameOfClient(jane), 'jane@ThinkPad');
    // Its menu : the times counted from when it opened.
    header.toggleLocalClients();
    assert.equal(header.openKey, 'clients');
    assert.equal(header.sinceOfClient({ id: 'n', since: header.localClientsNow - 120_000 }), 'connected 2 min ago');
    eventCenterCS.localClients.next([]);
    assert.equal(header.openKey, null, 'nobody is left : the menu closes');
    header.ngOnDestroy();
});

test('the template shows the indicator to the people of the account, and says how each local client came', () => {
    const html = fs.readFileSync(path.join(ROOT, 'src/app/shared/c/header/header.c.html'), 'utf8');
    const dock = html.slice(html.indexOf('<div class="hdr-dock"'), html.indexOf('<!-- User -->'));
    assert.ok(dock.indexOf('*ngIf="isAdmin"') < dock.indexOf('data-test="hdr-local-clients"'), 'for admins and developers');
    for (const piece of ['*ngIf="localClients.length"', "[class.is-team]=\"localClients.length > 1\"", 'toggleLocalClients()', "openKey === 'clients'", 'openLocalClientSyncTokenModal()', "client.encrypted ? 'fas fa-lock' : 'fas fa-lock-open'"]) {
        assert.ok(dock.includes(piece), piece);
    }
    const scss = fs.readFileSync(path.join(ROOT, 'src/app/shared/c/header/header.c.scss'), 'utf8');
    for (const piece of ['.hdr-peers {', '&.is-team', '&.is-ring::after', '.hdr-peer {', '&--peers', '--h-warn:']) assert.ok(scss.includes(piece), piece);
});
