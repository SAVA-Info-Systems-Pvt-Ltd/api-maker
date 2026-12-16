/* eslint-disable */
// What the TypeScript of a code editor is given, by what the editor holds (src/assets/public/monaco-editor/index.js).
//
//   node --test tests/
//
// An editor of code (a custom API, a hook, a utility class…) is given the declarations of Node.js and of the packages
// of the account : its code runs in a sandbox which has them. An editor of settings (the Basic Info of a custom API,
// the settings of APIs, a schema, a secret) is given what settings find when API Maker runs
// them itself : no package of npm, and of Node.js a few names only. It then offers what is there, and marks what is
// not.
//
// The first part runs the editor page itself (index.js) with a window, a Monaco and a server which
// are just enough for it, and looks at what it asks the server for and what it hands TypeScript. The second part hands
// the very same files to the TypeScript of this project, and asks it what the editor would ask : what is offered,
// what is marked. `settings-types.json` is what the backend answers an editor of settings, and
// `settings-defaults.json` the code a new item of every kind of settings starts with : the server writes both
// (`tools/js/copy_types.sh`), the first from the declarations its own tests compare with what settings find.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const PAGE = path.join(ROOT, 'src/assets/public/monaco-editor');
const INDEX_JS = fs.readFileSync(path.join(PAGE, 'index.js'), 'utf8');
// The palette of the page (root-styles.css) : the themes of its editors read their colours from it.
const PALETTE = require('../../scripts/brand-icons').readPalette();
const TYPES_TS = fs.readFileSync(path.join(ROOT, 'src/assets/schema-types/types.ts'), 'utf8');
const SETTINGS_TYPES = require('./settings-types.json');
const SETTINGS_DEFAULTS = require('./settings-defaults.json');
const LANGUAGE_TYPES = require('./language-types.json');

const SETTINGS_FILE = 'file:///node_modules/@types/api-maker-settings/index.d.ts';
const BE = 'http://be.test:48246';
const ADMIN = '608ea15e890e0c4d20101a4d';
const TYPES_URL = '/assets/schema-types/types.ts';

// ── A server ──────────────────────────────────────────────────────────────────────────────────────────────────────

/** What a sandbox of JavaScript has, as the backend would read it for an editor of code : a little of `@types/node`, and a package of the account. */
const OF_NODE = {
    'file:///node_modules/@types/node/package.json': '{"name":"@types/node","types":"index.d.ts"}',
    'file:///node_modules/@types/node/index.d.ts': [
        "declare module 'fs' { export function readFileSync(path: string, encoding?: string): string; }",
        "declare module 'path' { export function join(...parts: string[]): string; }",
        "declare module 'crypto' { export function randomUUID(): string; export function pbkdf2Sync(password: string, salt: string, iterations: number, keylen: number, digest: string): Uint8Array; }",
        'declare var process: { env: { [name: string]: string | undefined }; argv: string[]; exit(code?: number): never; };',
        'declare var console: { log(...values: any[]): void; time(label?: string): void; };',
        'declare var module: { exports: any };',
        'declare function require(name: string): any;',
        'declare function setTimeout(run: (...args: any[]) => void, delay?: number): number;',
        'declare function fetch(url: string): Promise<{ status: number }>;',
        'declare class URL { constructor(url: string); host: string; }',
        '',
    ].join('\n'),
    'file:///node_modules/lodash/package.json': '{"name":"lodash","types":"index.d.ts"}',
    'file:///node_modules/lodash/index.d.ts': 'export function chunk<T>(list: T[], size: number): T[][];\n',
};

/** The utility classes of the account which are written in TypeScript, as the backend declares them. */
const UTILITY_CLASSES = {
    'file:///node_modules/@types/utils/Tax.d.ts': "declare module 'utils/Tax' { export class Tax { static rate: number; static of(amount: number): number; } }",
};

const DB_INTERFACES = { 'file:///node_modules/@types/db-interfaces.d.ts': 'export namespace db {}' };

/** The pages of the backend an editor asks for its types, and the file of the panel : what each answers. */
function server(over = {}) {
    const api = `${BE}/api/sites/types/${ADMIN}/`;
    const answers = {
        [TYPES_URL]: TYPES_TS,
        [`${api}get-common-types-from-be`]: JSON.stringify({ success: true, data: OF_NODE }),
        [`${api}utility-class-types`]: JSON.stringify({ success: true, data: UTILITY_CLASSES }),
        [`${api}db-interfaces`]: JSON.stringify(DB_INTERFACES),
        [`${api}language-types`]: JSON.stringify({ success: true, data: LANGUAGE_TYPES }),
        [`${api}settings-types`]: JSON.stringify({ success: true, data: SETTINGS_TYPES }),
        ...over,
    };
    const asked = [];
    const fetch = async (url, init) => {
        asked.push({ url, method: (init && init.method) || 'GET', body: init && init.body, token: init && init.headers && init.headers.authorization });
        const body = answers[url];
        return body === undefined ? { ok: false, status: 404, text: async () => '' } : { ok: true, status: 200, text: async () => body };
    };
    /** The last part of each address asked, in the order they were asked. */
    const names = () => asked.map(request => request.url.split('/').pop());
    return { fetch, asked, names };
}

// ── A panel, and the editor pages it opens ────────────────────────────────────────────────────────────────────────

/** A database of the browser which keeps what it is given, as long as the panel lives. */
function fakeIndexedDB() {
    const stores = new Map();
    const later = run => setImmediate(run);
    return {
        open(name) {
            const request = {};
            later(() => {
                const fresh = !stores.has(name);
                if (fresh) stores.set(name, new Map());
                const kept = stores.get(name);
                request.result = {
                    createObjectStore() {},
                    close() {},
                    transaction() {
                        const transaction = {};
                        const answer = (work) => {
                            const asked = {};
                            later(() => {
                                asked.result = work();
                                if (asked.onsuccess) asked.onsuccess();
                            });
                            return asked;
                        };
                        transaction.objectStore = () => ({
                            get: key => answer(() => kept.get(key)),
                            put: (value, key) => answer(() => { kept.set(key, value); }),
                            clear: () => answer(() => { kept.clear(); }),
                        });
                        // Complete once what was asked in this turn has answered.
                        later(() => later(() => transaction.oncomplete && transaction.oncomplete()));
                        return transaction;
                    },
                };
                if (fresh && request.onupgradeneeded) request.onupgradeneeded();
                if (request.onsuccess) request.onsuccess();
            });
            return request;
        },
    };
}

/** What the browser keeps for the panel : what all its editor pages share. */
function panel() {
    const kept = {};
    const localStorage = Object.create({
        getItem: key => (Object.prototype.hasOwnProperty.call(kept, key) ? kept[key] : null),
        setItem: (key, value) => { kept[key] = String(value); localStorage[key] = String(value); },
        removeItem: (key) => { delete kept[key]; delete localStorage[key]; },
    });
    return {
        localStorage,
        // The window of the admin panel : the one copy of the type files of a page load is kept there.
        window: { document: {}, JSON, indexedDB: fakeIndexedDB(), __amMonacoTypes: { files: {}, asked: {}, asking: {} } },
    };
}

/**
 * An editor page of a panel : index.js as the browser would run it. `kind` is what MonacoEditorC writes on the iframe
 * of the editor : `null` for an editor without types, `''` for an editor of code, `'settings'` for one of settings.
 */
function editorPage(of, { kind = '', fetch, recordedChanges = null }) {
    const messages = [];
    const listeners = {};
    /** What TypeScript has now : file → content, as `addExtraLib` and its disposables left it. */
    const libs = new Map();
    /** Every file TypeScript was ever handed, in order : a file handed twice costs TypeScript a second read. */
    const handed = [];
    let handle = 0;
    const defaults = {
        addExtraLib(content, filePath) {
            const mine = ++handle;
            libs.set(filePath, { content, mine });
            if (!filePath.includes('am-recheck-')) handed.push(filePath);
            return { dispose() { if (libs.get(filePath) && libs.get(filePath).mine === mine) libs.delete(filePath); } };
        },
        setExtraLibs(list) {
            libs.clear();
            list.forEach(lib => libs.set(lib.filePath, { content: lib.content, mine: ++handle }));
        },
        options: {},
        diagnostics: {},
        getCompilerOptions() { return this.options; },
        setCompilerOptions(options) { this.options = options; },
        getDiagnosticsOptions() { return this.diagnostics; },
        setDiagnosticsOptions(options) { this.diagnostics = options; },
    };
    const nothing = () => ({ dispose() {} });
    /** The models of the page by their addresses, the one its editor shows, and the marks on them by who wrote them. */
    const models = new Map();
    let shown = null;
    const marks = new Map();
    const marksChanged = [];
    /** How often each owner wrote marks : a listener which answers its own marks without end shows here. */
    const written = {};
    const editor = {
        onDidChangeModelContent: nothing, onDidBlurEditorText: nothing, onDidChangeConfiguration: nothing, onDidChangeCursorPosition: nothing, onDidChangeCursorSelection: nothing,
        addCommand() {}, dispose() {}, getValue: () => '', updateOptions() {}, getModel: () => shown, setModel(model) { shown = model; }, trigger() {}, focus() {},
    };
    const monaco = {
        KeyMod: { Shift: 1024 }, KeyCode: { Delete: 20, Backspace: 1 },
        MarkerSeverity: { Hint: 1, Info: 2, Warning: 4, Error: 8 },
        Range: class Range {}, Uri: { parse: text => ({ toString: () => text }) },
        editor: {
            defineTheme() {}, setTheme() {}, remeasureFonts() {},
            onDidChangeMarkers(run) { marksChanged.push(run); },
            getModels: () => [...models.values()],
            getModel: uri => models.get(uri.toString()) || null,
            getModelMarkers: ({ resource, owner }) => (marks.get(`${owner}|${resource.toString()}`) || []).map(mark => ({ ...mark, owner })),
            setModelMarkers(model, owner, list) {
                assert.ok((written[owner] = (written[owner] || 0) + 1) < 200, `${owner} writes its marks without end`);
                marks.set(`${owner}|${model.uri.toString()}`, list);
                marksChanged.forEach(run => run([model.uri]));
            },
            create: () => editor,
            createModel(value, language, uri) {
                const model = { uri, getLanguageId: () => language };
                models.set(uri.toString(), model);
                return model;
            },
            setModelLanguage() {}, EditorOption: { fontSize: 1 },
        },
        languages: {
            CompletionItemKind: { Method: 0, Property: 9, Class: 5, Module: 8, Field: 3, EnumMember: 16, Function: 1, Text: 18 },
            registerCompletionItemProvider: nothing, registerHoverProvider: nothing, registerSignatureHelpProvider: nothing,
            typescript: { typescriptDefaults: defaults, getTypeScriptWorker: () => Promise.reject(new Error('no worker in a test')) },
        },
    };
    const sandbox = {
        monaco,
        localStorage: of.localStorage,
        fetch,
        console: { error() {}, log() {}, warn() {} },
        // The waits which only guard against what never answers must not keep the tests waiting for them.
        setTimeout: (run, delay, ...args) => {
            const timer = setTimeout(run, delay, ...args);
            if (delay >= 1000) timer.unref();
            return timer;
        },
        clearTimeout, setInterval, clearInterval,
        getComputedStyle: () => ({ getPropertyValue: name => PALETTE[name] || '' }),
        document: {
            getElementById: () => ({ innerHTML: '' }),
            documentElement: { classList: { toggle() {} } },
            fonts: { forEach() {}, load: () => Promise.resolve() },
        },
    };
    const context = vm.createContext(sandbox);
    vm.runInContext('globalThis.window = globalThis; globalThis.self = globalThis;', context);
    // The window of the panel, as this page reaches it : one for all the pages, but for what each page says to it.
    const parent = Object.create(of.window);
    parent.postMessage = message => messages.push(message);
    sandbox.parent = parent;
    sandbox.frameElement = kind === null ? null : {
        hasAttribute: name => name === 'data-am-monaco-types',
        getAttribute: name => (name === 'data-am-monaco-types' ? kind : null),
    };
    sandbox.addEventListener = (type, run) => {
        (listeners[type] = listeners[type] || []).push(run);
    };
    // recorded-changes.js, as the page finds it (a stand-in : tests/editor/recorded-changes.test.js runs the real one).
    if (recordedChanges) sandbox.AmRecordedChanges = recordedChanges;
    vm.runInContext(INDEX_JS, context, { filename: 'index.js' });

    const page = {
        messages,
        handed,
        /** The files TypeScript has now. */
        files: () => [...libs.keys()].sort(),
        content: file => (libs.get(file) || {}).content,
        libs: () => Object.fromEntries([...libs].map(([file, lib]) => [file, lib.content])),
        said: type => messages.filter(message => message.type === type).length,
        /** What MonacoEditorC sends the page. */
        send(type, payload) {
            (listeners.message || []).forEach(run => run({ data: { type, payload } }));
        },
        /** Until the page said something `count` times : a second, then it never did. */
        async until(type, count = 1) {
            for (let waited = 0; page.said(type) < count; waited += 5) {
                assert.ok(waited < 2000, `the page says ${type} (${JSON.stringify(messages.map(message => message.type))})`);
                await new Promise(done => setTimeout(done, 5));
            }
        },
        /** Asks for types as an editor of the kind does, and waits for them. */
        async loadTypes(more = {}) {
            const before = page.said('TYPES_LOADED');
            page.send('LOAD_TYPES', { hostAndPort: BE, adminId: ADMIN, typesRequestBody: {}, typesUrl: TYPES_URL, token: 'token-of-the-panel', ...more });
            await page.until('TYPES_LOADED', before + 1);
        },
        /** The "Types" button of the editor (MonacoEditorC sends RELOAD_TYPES) : everything is asked again. */
        async reload() {
            const before = page.said('TYPES_LOADED');
            page.send('RELOAD_TYPES');
            await page.until('TYPES_LOADED', before + 1);
        },
        /** Lets the page finish what it started by itself (reading what the browser kept). */
        settle: () => new Promise(done => setTimeout(done, 30)),
        /** The code of the editor becomes a file of TypeScript, as MonacoEditorC makes it once the page is ready. */
        async open(language = 'typescript') {
            page.send('SET_OPTIONS', { language, _modelUri: 'file:///123_Main.ts' });
            await page.settle();
        },
        /** What the TypeScript of the editor marks in the code now. */
        typescriptSays(list) {
            monaco.editor.setModelMarkers(shown, 'typescript', list);
        },
        /** The marks an owner left on the code. */
        marksOf: owner => Array.from(monaco.editor.getModelMarkers({ resource: shown.uri, owner })),
        written,
    };
    return page;
}

const OF_SETTINGS = [
    'file:///node_modules/@types/api-maker-settings/index.d.ts',
    'file:///node_modules/@types/db-interfaces.d.ts',
    'file:///node_modules/@types/store-types/index.d.ts',
    'file:///node_modules/@types/types/index.d.ts',
    'file:///node_modules/@types/utils/Tax.d.ts',
];
const OF_CODE = [...new Set([...OF_SETTINGS.filter(file => file !== SETTINGS_FILE), ...Object.keys(OF_NODE)])].sort();

// ── What an editor asks for, and what its TypeScript is handed ────────────────────────────────────────────────────

test('an editor of settings asks for what settings find, and for no package', async () => {
    const be = server();
    const page = editorPage(panel(), { kind: 'settings', fetch: be.fetch });
    assert.equal(page.said('EDITOR_READY'), 1);
    await page.loadTypes({ typesFor: 'settings' });
    // The file of the panel, then the pages of the backend : the declarations of settings where an editor of code
    // asks for the ones of the packages, and not the tables with their columns.
    assert.deepEqual(be.names().sort(), ['db-interfaces', 'settings-types', 'types.ts', 'utility-class-types']);
    assert.ok(!be.names().includes('get-common-types-from-be') && !be.names().includes('language-types'));
    for (const request of be.asked.filter(request => request.url.startsWith(BE))) {
        assert.equal(request.method, 'POST', request.url);
        assert.equal(request.token, 'token-of-the-panel', request.url);
        assert.equal(request.body, '{}', request.url);
        assert.ok(request.url.startsWith(`${BE}/api/sites/types/${ADMIN}/`), request.url);
    }
    // TypeScript has `types`, what settings find, the utility classes and the tables : nothing of Node.js, no package.
    assert.deepEqual(page.files(), OF_SETTINGS);
    assert.equal(page.content(SETTINGS_FILE), SETTINGS_TYPES[SETTINGS_FILE]);
    assert.equal(page.content('file:///node_modules/@types/types/index.d.ts'), TYPES_TS);
    assert.equal(page.content('file:///node_modules/@types/store-types/index.d.ts'), "export * from 'types';\n");
    for (const file of page.files()) assert.ok(!file.includes('@types/node') && !file.includes('lodash'), file);
    // Each file was handed once.
    assert.deepEqual([...page.handed].sort(), OF_SETTINGS);
    assert.equal(page.said('TYPES_LOADING'), 1);
});

test('an editor of code asks for the packages and the tables, as before', async () => {
    const be = server();
    const page = editorPage(panel(), { kind: '', fetch: be.fetch });
    await page.loadTypes();
    assert.deepEqual(be.names().sort(), ['db-interfaces', 'get-common-types-from-be', 'language-types', 'types.ts', 'utility-class-types']);
    assert.ok(!be.names().includes('settings-types'));
    assert.deepEqual(page.files(), OF_CODE);
    // The tables of the account are no file of TypeScript : they are kept for the recorded changes.
    for (const file of page.files()) assert.ok(typeof page.content(file) === 'string' && !page.content(file).includes('"languages"'), file);
    // A request which does not say what it is for is the one of an editor of code : a panel of before says nothing.
    const again = editorPage(panel(), { kind: '', fetch: server().fetch });
    await again.loadTypes({ typesFor: undefined });
    assert.deepEqual(again.files(), OF_CODE);
});

test('the page hands the recorded changes their Monaco, the tables of the account, and what became of them here', async () => {
    const registered = [];
    const told = [];
    const recordedChanges = {
        register: (monaco, options) => registered.push({ monaco, options }),
        setStates: (editor, states) => told.push({ editor, states }),
    };
    const page = editorPage(panel(), { kind: '', fetch: server().fetch, recordedChanges });
    // Before the editor exists : its grammar of TypeScript is the one the editor starts with.
    assert.equal(registered.length, 1);
    assert.equal(typeof registered[0].monaco.editor.create, 'function');
    assert.equal(registered[0].options.tables(), null, 'no table before the types');
    await page.loadTypes();
    assert.deepEqual(Object.keys(registered[0].options.tables()).sort(), ['mongodb', 'mysql_8']);
    await page.open();
    page.send('SET_RECORDED_CHANGES', { states: { a: { tone: 'on', label: 'Made here' } } });
    page.send('SET_RECORDED_CHANGES', null);
    assert.equal(told.length, 2);
    assert.equal(told[0].editor.getModel().uri.toString(), 'file:///123_Main.ts');
    assert.equal(JSON.stringify(told[0].states), '{"a":{"tone":"on","label":"Made here"}}');
    assert.equal(told[1].states, null);
    // A panel of before, whose page has no recorded-changes.js : the editor works as it did.
    const before = editorPage(panel(), { kind: '', fetch: server().fetch });
    before.send('SET_RECORDED_CHANGES', { states: {} });
    await before.loadTypes();
});

test('the packages of a group of sandboxes are asked for an editor of code, never for one of settings', async () => {
    const group = { enableSeparateSandboxForThis: 'reports', allowAllPackagesOfAdmin: true };
    const forCode = server();
    await editorPage(panel(), { kind: '', fetch: forCode.fetch }).loadTypes({ typesRequestBody: group });
    const bodies = be => Object.fromEntries(be.asked.filter(request => request.url.startsWith(BE)).map(request => [request.url.split('/').pop(), request.body]));
    assert.equal(bodies(forCode)['get-common-types-from-be'], JSON.stringify(group));
    assert.equal(bodies(forCode)['utility-class-types'], JSON.stringify(group));
    // Settings have no sandbox : whatever a request names, theirs asks for the same.
    const forSettings = server();
    await editorPage(panel(), { kind: 'settings', fetch: forSettings.fetch }).loadTypes({ typesFor: 'settings', typesRequestBody: group });
    assert.deepEqual(Object.values(bodies(forSettings)), ['{}', '{}', '{}']);
});

test('an editor of settings which was handed the files of code lets go of them', async () => {
    const be = server();
    const page = editorPage(panel(), { kind: 'settings', fetch: be.fetch });
    // A form of before sends its editors the types of code.
    await page.loadTypes();
    assert.deepEqual(page.files(), OF_CODE);
    await page.loadTypes({ typesFor: 'settings' });
    assert.deepEqual(page.files(), OF_SETTINGS);
    // And the other way : an editor is given what its last request is for.
    await page.loadTypes();
    assert.deepEqual(page.files(), OF_CODE);
});

test('each kind of editor starts with the types its own kind asked last', async () => {
    const of = panel();
    const be = server();
    // A first editor of each kind : nothing is known yet, each asks the server.
    const code = editorPage(of, { kind: '', fetch: be.fetch });
    await code.settle();
    assert.deepEqual(code.files(), []);
    await code.loadTypes();
    const settings = editorPage(of, { kind: 'settings', fetch: be.fetch });
    await settings.settle();
    assert.deepEqual(settings.files(), [], 'an editor of settings does not start with the files of code');
    await settings.loadTypes({ typesFor: 'settings' });
    // What each kind asked last is kept apart.
    const last = JSON.parse(of.localStorage.getItem('MONACO_TYPES_LAST'));
    const lastOfSettings = JSON.parse(of.localStorage.getItem('MONACO_TYPES_LAST_SETTINGS'));
    assert.deepEqual(last, { hostAndPort: BE, adminId: ADMIN, typesRequestBody: {}, typesUrl: TYPES_URL });
    assert.deepEqual(lastOfSettings, { hostAndPort: BE, adminId: ADMIN, typesRequestBody: {}, typesUrl: TYPES_URL, typesFor: 'settings' });

    // The next editor of each kind has its types before its page asks for any : the ones of its kind, from the panel.
    const before = be.asked.length;
    const nextSettings = editorPage(of, { kind: 'settings', fetch: be.fetch });
    await nextSettings.settle();
    assert.deepEqual(nextSettings.files(), OF_SETTINGS);
    const nextCode = editorPage(of, { kind: '', fetch: be.fetch });
    await nextCode.settle();
    assert.deepEqual(nextCode.files(), OF_CODE);
    assert.equal(be.asked.length, before, 'nothing was asked of the server for that');
    // An editor without types (a log viewer) is handed none.
    const plain = editorPage(of, { kind: null, fetch: be.fetch });
    await plain.settle();
    assert.deepEqual(plain.files(), []);

    // Its request then asks only for what can have changed : the utility classes and the tables, not the file of
    // the panel nor what settings find (both change with an upgrade : once per page load).
    await nextSettings.loadTypes({ typesFor: 'settings' });
    assert.deepEqual(be.names().slice(before).sort(), ['db-interfaces', 'utility-class-types']);
    assert.deepEqual(nextSettings.files(), OF_SETTINGS);
    // No file was handed to TypeScript a second time : it would read it again.
    assert.deepEqual([...nextSettings.handed].sort(), OF_SETTINGS);
    assert.equal(nextSettings.said('TYPES_LOADING'), 0, 'the editor waited for nothing');
});

test('a browser which kept the types of the session gives them to the first editor after a reload', async () => {
    const of = panel();
    const be = server();
    await editorPage(of, { kind: 'settings', fetch: be.fetch }).loadTypes({ typesFor: 'settings' });
    await new Promise(done => setTimeout(done, 30));
    // The panel is loaded again : the copy of the page is gone, the one of the browser is there.
    of.window.__amMonacoTypes = { files: {}, asked: {}, asking: {} };
    const before = be.asked.length;
    const page = editorPage(of, { kind: 'settings', fetch: be.fetch });
    await page.settle();
    assert.deepEqual(page.files(), OF_SETTINGS);
    assert.equal(be.asked.length, before);
    // After a page load everything which can change with an upgrade is asked once more.
    await page.loadTypes({ typesFor: 'settings' });
    assert.deepEqual(be.names().slice(before).sort(), ['db-interfaces', 'settings-types', 'types.ts', 'utility-class-types']);
});

test('a server which does not know the page of settings leaves the editor with the rest', async () => {
    // An older server : the page is not there. The editor keeps `types`, the utility classes and the tables.
    const be = server({ [`${BE}/api/sites/types/${ADMIN}/settings-types`]: undefined });
    const page = editorPage(panel(), { kind: 'settings', fetch: be.fetch });
    await page.loadTypes({ typesFor: 'settings' });
    assert.deepEqual(page.files(), OF_SETTINGS.filter(file => file !== SETTINGS_FILE));
    assert.equal(page.said('TYPES_LOADED'), 1);
    // An answer which says it failed gives no file either.
    const refused = server({ [`${BE}/api/sites/types/${ADMIN}/settings-types`]: JSON.stringify({ success: false, errors: [{ message: 'no' }] }) });
    const other = editorPage(panel(), { kind: 'settings', fetch: refused.fetch });
    await other.loadTypes({ typesFor: 'settings' });
    assert.ok(!other.files().includes(SETTINGS_FILE));
});

test('the Types button of an editor of settings asks again for the types of settings', async () => {
    const be = server();
    const page = editorPage(panel(), { kind: 'settings', fetch: be.fetch });
    await page.loadTypes({ typesFor: 'settings' });
    const before = be.asked.length;
    await page.reload();
    assert.deepEqual(be.names().slice(before).sort(), ['db-interfaces', 'settings-types', 'types.ts', 'utility-class-types']);
    assert.deepEqual(page.files(), OF_SETTINGS);
});

test('an editor of settings says why a module is not there, next to what TypeScript says', async () => {
    const notFound = (name, line) => ({ code: '2307', severity: 8, message: `Cannot find module '${name}' or its corresponding type declarations.`, startLineNumber: line, startColumn: 18, endLineNumber: line, endColumn: 20 + name.length });
    const noName = { code: '2304', severity: 8, message: "Cannot find name 'fetch'.", startLineNumber: 3, startColumn: 1, endLineNumber: 3, endColumn: 6 };
    const page = editorPage(panel(), { kind: 'settings', fetch: server().fetch });
    await page.open();
    await page.loadTypes({ typesFor: 'settings' });
    await page.settle();
    assert.deepEqual(page.marksOf('am-settings'), []);

    // A package of npm and a module of Node.js : each gets the reason, on the very letters TypeScript marks.
    page.typescriptSays([notFound('lodash', 1), notFound('fs', 2), noName]);
    const said = page.marksOf('am-settings');
    assert.equal(said.length, 2);
    assert.deepEqual(said.map(mark => [mark.startLineNumber, mark.startColumn, mark.endLineNumber, mark.endColumn]), [[1, 18, 1, 26], [2, 18, 2, 22]]);
    for (const mark of said) {
        // Told, not marked as one more error : what TypeScript says stays the error.
        assert.equal(mark.severity, 2);
        assert.ok(mark.message.startsWith('Settings are run by the server itself when they are saved, not in a sandbox.'), mark.message);
        assert.ok(mark.message.endsWith("'crypto', 'buffer' and 'util' : not the packages of npm, nor the other modules of Node.js."), mark.message);
    }
    assert.equal(page.marksOf('typescript').length, 3, 'what TypeScript says is left as it is');

    // What TypeScript says again, unchanged, is not written again ; what changes is.
    const before = page.written['am-settings'];
    page.typescriptSays([notFound('lodash', 1), notFound('fs', 2), noName]);
    assert.equal(page.written['am-settings'], before);
    page.typescriptSays([notFound('fs', 2)]);
    assert.equal(page.marksOf('am-settings').length, 1);
    assert.equal(page.marksOf('am-settings')[0].startLineNumber, 2);
    // The code is fine again : nothing is left.
    page.typescriptSays([]);
    assert.deepEqual(page.marksOf('am-settings'), []);
    assert.ok(page.written['am-settings'] <= before + 2, 'each change was written once');

    // An editor of code says nothing of the kind : there a module which is not found is a package to add.
    const code = editorPage(panel(), { kind: '', fetch: server().fetch });
    await code.open();
    await code.loadTypes();
    await code.settle();
    code.typescriptSays([notFound('lodash', 1)]);
    assert.deepEqual(code.marksOf('am-settings'), []);
    assert.equal(code.written['am-settings'], undefined);
});

test('an editor which shows code and settings in turn is given the types of what it shows', async () => {
    const notFound = { code: '2307', severity: 8, message: "Cannot find module 'lodash' or its corresponding type declarations.", startLineNumber: 1, startColumn: 18, endLineNumber: 1, endColumn: 26 };
    const be = server();
    // One editor whose code is code, then settings, then code again : its iframe says nothing of settings, each request
    // says what the code shown is (the IDE of an editor of settings asks for the types of code, and back).
    const page = editorPage(panel(), { kind: '', fetch: be.fetch });
    await page.open();
    await page.loadTypes();
    assert.deepEqual(page.files(), OF_CODE);
    page.typescriptSays([notFound]);
    assert.deepEqual(page.marksOf('am-settings'), [], 'code : a module which is not found is a package to add');

    // A result which is settings. In the very turn of the request what the packages and Node.js have is gone : the
    // editor never offers them for settings, also while the declarations of settings are on their way.
    const asked = be.asked.length;
    const handed = page.handed.length;
    page.send('LOAD_TYPES', { hostAndPort: BE, adminId: ADMIN, typesRequestBody: null, typesUrl: TYPES_URL, token: 'token-of-the-panel', typesFor: 'settings' });
    assert.deepEqual(page.files(), OF_SETTINGS.filter(file => file !== SETTINGS_FILE));
    await page.until('TYPES_LOADED', 2);
    assert.deepEqual(page.files(), OF_SETTINGS);
    // The page of settings is asked, and what can have changed : not the megabytes of the packages.
    assert.deepEqual(be.names().slice(asked).sort(), ['db-interfaces', 'settings-types', 'utility-class-types']);
    // What both kinds have was not handed to TypeScript a second time.
    assert.deepEqual(page.handed.slice(handed), [SETTINGS_FILE]);
    // The editor now says why a module is not there, as an editor of settings does.
    page.typescriptSays([notFound]);
    assert.equal(page.marksOf('am-settings').length, 1);
    assert.ok(page.marksOf('am-settings')[0].message.startsWith('Settings are run by the server itself'));
    // Its "Types" button asks again for what it shows.
    const again = be.asked.length;
    await page.reload();
    assert.deepEqual(be.names().slice(again).sort(), ['db-interfaces', 'settings-types', 'types.ts', 'utility-class-types']);
    assert.deepEqual(page.files(), OF_SETTINGS);

    // A result which is code again : the declarations of settings go at once, the packages are back, and what was
    // explained is taken away with the next word of TypeScript.
    const back = be.asked.length;
    page.send('LOAD_TYPES', { hostAndPort: BE, adminId: ADMIN, typesRequestBody: null, typesUrl: TYPES_URL, token: 'token-of-the-panel' });
    assert.ok(!page.files().includes(SETTINGS_FILE));
    await page.until('TYPES_LOADED', 4);
    assert.deepEqual(page.files(), OF_CODE);
    assert.ok(!be.names().slice(back).includes('settings-types'));
    assert.equal(page.marksOf('am-settings').length, 1, 'until TypeScript checks the code again');
    page.typescriptSays([notFound]);
    assert.deepEqual(page.marksOf('am-settings'), []);
    // The same request twice changes nothing, and hands TypeScript nothing.
    const sameHanded = page.handed.length;
    await page.loadTypes({ typesRequestBody: null });
    assert.deepEqual(page.files(), OF_CODE);
    assert.equal(page.handed.length, sameHanded);
});

test('the editors which hold settings say so in their forms : nine forms, one editor each', () => {
    const FORMS = [
        'src/app/modules/api-info/db-cell/create-schema-form/create-schema-form.c.html',
        'src/app/modules/api-info/db-cell/instance-api-settings/instance-api-settings.c.html',
        // The review of a schema which follows its table : the code of a schema, as in create-schema-form
        'src/app/modules/api-info/db-cell/schema-sync-dialog/schema-sync-dialog.c.html',
        'src/app/modules/api-info/db-cell/table-designer/table-designer.c.html',
        'src/app/modules/api-info/function-man/fun-man-form/fun-man-form.c.html',
        'src/app/modules/api-info/system-api/system-api-w/system-api-form/system-api-form.c.html',
        'src/app/modules/permissions/db-token-generator/custom-token-generator-form/custom-token-generator-form.c.html',
        'src/app/modules/permissions/db-token-generator/db-token-generator-form/db-token-generator-form.c.html',
        'src/app/shared/c/sec-man-form/sec-man-form.c.html',
    ];
    // Every template of the panel : the ones which name `typesFor` are these, and no other.
    const templates = [];
    (function walk(folder) {
        for (const entry of fs.readdirSync(folder, { withFileTypes: true })) {
            const file = path.join(folder, entry.name);
            // `common/assets` and the `shared` folders of `common/app` are links into `src` : each file is read once.
            if (entry.isSymbolicLink()) continue;
            if (entry.isDirectory()) walk(file);
            else if (entry.name.endsWith('.html')) templates.push(file);
        }
    }(path.join(ROOT, 'src/app')));
    (function walk(folder) {
        for (const entry of fs.readdirSync(folder, { withFileTypes: true })) {
            const file = path.join(folder, entry.name);
            if (entry.isSymbolicLink()) continue;
            if (entry.isDirectory()) walk(file);
            else if (entry.name.endsWith('.html')) templates.push(file);
        }
    }(path.join(ROOT, 'common/app')));
    assert.ok(templates.length > 100, `the templates of the panel are read (${templates.length})`);
    const naming = templates.filter(file => fs.readFileSync(file, 'utf8').includes('typesFor')).map(file => path.relative(ROOT, file)).sort();
    assert.deepEqual(naming, FORMS);
    for (const form of FORMS) {
        const template = fs.readFileSync(path.join(ROOT, form), 'utf8');
        const editors = template.match(/<app-monaco-editor\b[^>]*>/g) || [];
        const ofSettings = editors.filter(editor => editor.includes('typesFor'));
        assert.equal(ofSettings.length, 1, form);
        // An editor with types, which says what they are for : the plain attribute, the word the page of the editor reads.
        assert.ok(ofSettings[0].includes('[isSchemaEditor]="true"') && ofSettings[0].includes(' typesFor="settings"'), `${form} : ${ofSettings[0]}`);
        // Its form asks for no types for it : the lines which did are gone, the reason is said where they were.
        const component = fs.readFileSync(path.join(ROOT, form.replace(/\.html$/, '.ts')), 'utf8');
        assert.ok(component.includes('The editor holds settings (`typesFor="settings"`) : it asks for its own types'), form);
        // The editors of code of the same form (the tabs of a token generator, the code of a custom API) still ask.
        const ofCode = editors.filter(editor => editor.includes('[isSchemaEditor]="true"')).length - 1;
        if (ofCode > 0) assert.ok(component.includes('loadSchemaEditorSettings('), `${form} : its ${ofCode} editors of code ask for their types`);
        else assert.ok(!component.includes('loadSchemaEditorSettings('), `${form} : nothing is asked for an editor of code which is not there`);
    }
    // What MonacoEditorC does with the word : the attribute of its iframe, no channel of the forms, its own request.
    const editor = fs.readFileSync(path.join(ROOT, 'common/app/components/monaco-editor/monaco-editor.c.ts'), 'utf8');
    assert.ok(editor.includes("@Input() typesFor: EMonacoTypesFor = 'code';"));
    assert.ok(editor.includes("iframe.setAttribute(MonacoEditorC.TYPES_FRAME_ATTRIBUTE, this.isSettingsEditor ? 'settings' : '');"));
    assert.ok(editor.includes('if (this.isSchemaEditor && !this.isSettingsEditor) {'));
    assert.ok(editor.includes('if (this.isSettingsEditor) this.loadSettingsTypes();'));
    assert.ok(/private loadSettingsTypes\(\) \{[\s\S]{0,400}typesFor: 'settings',/.test(editor));
});

test('the requests of the editors go through the encrypted channel of the panel when it offers one', async () => {
    const of = panel();
    const be = server();
    const through = [];
    of.window.__amSecureFetch = (url, init) => {
        through.push(url);
        return be.fetch(url, init);
    };
    const page = editorPage(of, { kind: 'settings', fetch: async () => assert.fail('asked outside the channel') });
    await page.loadTypes({ typesFor: 'settings' });
    assert.equal(through.length, 4);
    assert.deepEqual(page.files(), OF_SETTINGS);
});

// ── What TypeScript then offers, and what it marks ────────────────────────────────────────────────────────────────

const LIB_FOLDER = path.dirname(require.resolve('typescript/lib/lib.es2021.d.ts'));

/**
 * The TypeScript of an editor which was handed these files : the options are the ones the panel sends its editors
 * (`getSchemaCompilerOptions` of common/app/services/monaco-c.s.ts), the code is the file the editor edits.
 */
function typescriptOf(libs) {
    const files = {};
    for (const [file, content] of Object.entries(libs)) files[file.replace(/^file:\/\//, '')] = content;
    const versions = {};
    const options = {
        target: ts.ScriptTarget.ES2020,
        allowNonTsExtensions: true,
        moduleResolution: ts.ModuleResolutionKind.NodeJs,
        module: ts.ModuleKind.CommonJS,
        noEmit: true,
        typeRoots: ['.'],
        lib: ['lib.es2021.d.ts'],
        moduleDetection: ts.ModuleDetectionKind.Force,
    };
    const ofLibrary = name => name.startsWith(LIB_FOLDER) && fs.existsSync(name);
    const service = ts.createLanguageService({
        getCompilationSettings: () => options,
        getScriptFileNames: () => Object.keys(files),
        getScriptVersion: name => String(versions[name] || 0),
        getScriptSnapshot: name => (files[name] !== undefined ? ts.ScriptSnapshot.fromString(files[name]) : ofLibrary(name) ? ts.ScriptSnapshot.fromString(fs.readFileSync(name, 'utf8')) : undefined),
        getCurrentDirectory: () => '/',
        getDefaultLibFileName: () => path.join(LIB_FOLDER, 'lib.d.ts'),
        fileExists: name => files[name] !== undefined || ofLibrary(name),
        readFile: name => (files[name] !== undefined ? files[name] : ofLibrary(name) ? fs.readFileSync(name, 'utf8') : undefined),
        directoryExists: name => name === LIB_FOLDER || Object.keys(files).some(file => file.startsWith(name.replace(/\/?$/, '/'))),
        getDirectories: () => [],
    }, ts.createDocumentRegistry());
    const MAIN = '/1_Main.ts';
    const write = (code) => {
        files[MAIN] = code;
        versions[MAIN] = (versions[MAIN] || 0) + 1;
    };
    const said = diagnostic => `TS${diagnostic.code} ${ts.flattenDiagnosticMessageText(diagnostic.messageText, ' ')}`;
    return {
        /** What the editor marks in the code : `TS2307 Cannot find module 'fs' …`. */
        marks(code) {
            write(code);
            return [...service.getSyntacticDiagnostics(MAIN), ...service.getSemanticDiagnostics(MAIN)].map(said);
        },
        /** What the editor marks in one of its own files : none, when the file is well written. */
        marksOf(file) {
            return [...service.getSyntacticDiagnostics(file), ...service.getSemanticDiagnostics(file)].map(said);
        },
        /** The names the editor offers at `¶`. */
        offered(code) {
            const at = code.indexOf('¶');
            assert.ok(at >= 0, 'the code marks one place with ¶');
            write(code.replace('¶', ''));
            const found = service.getCompletionsAtPosition(MAIN, at, { includeCompletionsForModuleExports: true });
            return found ? found.entries.map(entry => entry.name) : [];
        },
    };
}

function has(names, ...wanted) {
    for (const name of wanted) assert.ok(names.includes(name), `${name} is offered among ${JSON.stringify(names.slice(0, 60))}`);
}

function hasNot(names, ...unwanted) {
    for (const name of unwanted) assert.ok(!names.includes(name), `${name} is not offered`);
}

/** The TypeScript of an editor of a kind, once its page asked for its types. */
async function typescriptOfEditor(kind) {
    const page = editorPage(panel(), { kind, fetch: server().fetch });
    await page.loadTypes(kind === 'settings' ? { typesFor: 'settings' } : {});
    return typescriptOf(page.libs());
}

test('the compiler options of the editors are the ones these tests give TypeScript', () => {
    const service = fs.readFileSync(path.join(ROOT, 'common/app/services/monaco-c.s.ts'), 'utf8');
    const options = service.slice(service.indexOf('getSchemaCompilerOptions() {'), service.indexOf('getSchemaDiagnosticsOptions() {'));
    for (const said of ['target: EMonacoScriptTarget.ES2020', 'moduleResolution: EMonacoModuleResolutionKind.NodeJs', 'module: EMonacoModuleKind.CommonJS', "typeRoots: ['.']", "lib: ['es2021']", 'moduleDetection: EMonacoModuleDetectionKind.Force']) {
        assert.ok(options.includes(said), `${said} : ${options}`);
    }
    // No library of a browser : `fetch`, `URL` and `window` come to an editor of code with the declarations of Node.js only.
    assert.ok(!options.includes('dom'));
});

test('the declarations of settings are well written', async () => {
    const editor = await typescriptOfEditor('settings');
    assert.deepEqual(editor.marksOf(SETTINGS_FILE.replace('file://', '')), []);
    assert.deepEqual(editor.marksOf('/node_modules/@types/types/index.d.ts'), []);
});

test('the default code of every kind of settings has no mark in an editor of settings', async () => {
    const editor = await typescriptOfEditor('settings');
    const kinds = Object.keys(SETTINGS_DEFAULTS);
    // The Basic Info of a custom API and of every token generator, the settings of the APIs of a table, of a database
    // and of a system API, a secret, a schema.
    for (const kind of ['CUSTOM_API_JSON', 'TOKEN_GENERATOR_JSON', 'CUSTOM_TOKEN_GENERATOR_BASIC_INFO_JSON', 'INSTANCE_API_SETTINGS_JSON', 'COLLECTION_SETTINGS_JSON', 'DATABASE_SETTINGS_JSON', 'SYSTEM_APIS', 'SECRET_JSON', 'SCHEMA']) {
        assert.ok(kinds.includes(kind), `${kind} among ${kinds}`);
    }
    for (const kind of kinds) {
        const code = SETTINGS_DEFAULTS[kind];
        assert.ok(code.includes('module.exports = '), kind);
        assert.deepEqual(editor.marks(code), [], kind);
    }
    // What `types` declares is offered in them as before : the settings of a custom API, the enums.
    const basicInfo = SETTINGS_DEFAULTS.CUSTOM_API_JSON;
    assert.ok(basicInfo.includes('requestMethod: T.ERequestMethod.POST,'), basicInfo);
    has(editor.offered(basicInfo.replace('requestMethod: T.ERequestMethod.POST,', 'requestMethod: T.ERequestMethod.POST,\n    ¶')), 'customApiTimeoutInSeconds', 'authProviders', 'reqBodySchema');
    has(editor.offered(basicInfo.replace('T.ERequestMethod.POST', 'T.ERequestMethod.¶')), 'GET', 'POST', 'PUT', 'DELETE');
    // The same code has no mark in an editor of code either : nothing of it needs what settings alone have.
    const code = await typescriptOfEditor('');
    for (const kind of kinds) assert.deepEqual(code.marks(SETTINGS_DEFAULTS[kind]), [], kind);
});

test('an editor of settings offers what settings find, and nothing else of Node.js', async () => {
    const editor = await typescriptOfEditor('settings');
    // Everything settings find, used as it is declared : not one mark.
    const uses = [
        "import { createHash, createHmac, randomBytes, randomInt, randomUUID } from 'crypto';",
        "import * as util from 'node:util';",
        "import { Tax } from 'utils/Tax';",
        "import * as T from 'types';",
        "const id: string = randomUUID();",
        "const sha: string = createHash('sha256').update('a').update(Buffer.from('b')).digest('hex');",
        "const raw: Buffer = createHmac('sha512', 'key').update('x').digest();",
        "const bytes: Buffer = randomBytes(4);",
        "const n: number = randomInt(1, 6) + randomInt(6);",
        "const text: string = util.format('%s has %d', 'a', 2) + util.inspect({ a: 1 });",
        "const b64: string = Buffer.from('hi').toString('base64');",
        "const same: boolean = Buffer.isBuffer(bytes) && bytes instanceof Buffer && bytes.equals(Buffer.alloc(4));",
        "const joined: Buffer = Buffer.concat([bytes, new Uint8Array(2)]);",
        "const stage: string | undefined = process.env.STAGE;",
        "console.log(id, sha, text, b64, n, stage, process.versions.quickjs, process.cwd(), global === globalThis, __filename, __dirname);",
        "const timer: number = setTimeout(() => {}, 5); clearTimeout(timer); setImmediate(() => {}); queueMicrotask(() => {}); process.nextTick(() => {});",
        "const encoded: Uint8Array = new TextEncoder().encode('a'); const decoded: string = new TextDecoder().decode(encoded);",
        "const uuid: string = crypto.randomUUID(); crypto.getRandomValues(new Uint8Array(4));",
        "const again = require('crypto'); const other: string = again.randomUUID(); const types: typeof T = require('types');",
        "const tax: number = Tax.of(2) * Tax.rate;",
        "exports.name = 'a';",
        "module.exports = { id, sha, raw, same, joined, encoded, decoded, uuid, other, types, tax };",
    ].join('\n');
    assert.deepEqual(editor.marks(uses), []);

    // After a dot : what is there, all of it, and nothing more.
    assert.deepEqual(editor.offered("import * as c from 'crypto';\nc.¶").sort(), ['createHash', 'createHmac', 'getRandomValues', 'randomBytes', 'randomInt', 'randomUUID', 'webcrypto']);
    assert.deepEqual(editor.offered("import * as u from 'util';\nu.¶").sort(), ['TextDecoder', 'TextEncoder', 'format', 'inspect']);
    assert.deepEqual(editor.offered('process.¶').sort(), ['cwd', 'env', 'nextTick', 'platform', 'version', 'versions']);
    assert.deepEqual(editor.offered('console.¶').sort(), ['debug', 'dir', 'error', 'info', 'log', 'table', 'trace', 'warn']);
    has(editor.offered('Buffer.¶'), 'from', 'alloc', 'isBuffer', 'byteLength', 'concat');
    hasNot(editor.offered('Buffer.¶'), 'allocUnsafe', 'compare', 'poolSize');
    has(editor.offered("Buffer.from('a').¶"), 'toString', 'equals', 'toJSON', 'length', 'subarray');
    hasNot(editor.offered("Buffer.from('a').¶"), 'readUInt8', 'write', 'readInt32LE');
    assert.deepEqual(editor.offered("import { createHash } from 'crypto';\ncreateHash('¶');").sort(), ['md5', 'sha1', 'sha256', 'sha384', 'sha512']);
    has(editor.offered("Buffer.from('a').toString('¶');"), 'utf8', 'hex', 'base64', 'base64url');

    // By themselves : what settings have, and neither what Node.js has more nor what a browser has.
    const names = editor.offered('¶');
    has(names, 'Buffer', 'console', 'process', 'crypto', 'setTimeout', 'setInterval', 'setImmediate', 'clearTimeout', 'queueMicrotask', 'TextEncoder', 'TextDecoder', 'require', 'module', 'exports', 'global', '__filename', '__dirname');
    has(names, 'JSON', 'Math', 'Date', 'Promise', 'Map', 'Set', 'BigInt', 'RegExp', 'parseInt');
    hasNot(names, 'fetch', 'URL', 'URLSearchParams', 'structuredClone', 'atob', 'btoa', 'AbortController', 'WebAssembly', 'window', 'document', 'navigator', 'localStorage', 'NodeJS', 'Deno', 'Bun');
    // Names of the modules settings have are offered where a name is typed, with what brings them in.
    has(editor.offered('createHa¶'), 'createHash');
    has(editor.offered('Ta¶'), 'Tax');
    // The modules which can be asked for : the ones settings have, and the utility classes of the account.
    const modules = editor.offered("import x from '¶';");
    has(modules, 'crypto', 'node:crypto', 'buffer', 'node:buffer', 'util', 'node:util', 'utils/Tax');
    hasNot(modules, 'fs', 'path', 'http', 'lodash', 'node:fs', 'child_process');
    hasNot(editor.offered("const x = require('¶');"), 'fs', 'path', 'lodash');
});

test('an editor of settings marks what settings do not have', async () => {
    const editor = await typescriptOfEditor('settings');
    const marked = (code, ...wanted) => {
        const marks = editor.marks(code);
        for (const want of wanted) assert.ok(marks.some(mark => mark.includes(want)), `${want} among ${JSON.stringify(marks)} for ${code}`);
        assert.equal(marks.length, wanted.length, `${JSON.stringify(marks)} for ${code}`);
    };
    // A package of npm, another module of Node.js : what a save would answer « Cannot find module », the editor says first.
    marked("import _ from 'lodash';\nmodule.exports = _;", "TS2307 Cannot find module 'lodash'");
    marked("import * as fs from 'fs';\nmodule.exports = fs;", "TS2307 Cannot find module 'fs'");
    marked("import { join } from 'node:path';\nmodule.exports = join;", "TS2307 Cannot find module 'node:path'");
    marked("import * as http from 'http';\nmodule.exports = http;", "TS2307 Cannot find module 'http'");
    // What a browser or Node.js has besides JavaScript itself.
    marked("module.exports = async () => (await fetch('http://x')).status;", "TS2304 Cannot find name 'fetch'");
    marked("module.exports = { host: new URL('http://x').host };", "TS2304 Cannot find name 'URL'");
    marked('module.exports = { copy: structuredClone({}) };', "TS2304 Cannot find name 'structuredClone'");
    marked("module.exports = { text: atob('eA==') };", "TS2304 Cannot find name 'atob'");
    // What Node.js has more of a name which is there.
    marked('module.exports = process.argv;', "Property 'argv' does not exist");
    marked('process.exit(1);', "Property 'exit' does not exist");
    marked("console.time('x');\nmodule.exports = {};", "Property 'time' does not exist");
    marked("import * as c from 'crypto';\nmodule.exports = c.pbkdf2Sync;", "Property 'pbkdf2Sync' does not exist");
    marked("import * as u from 'util';\nmodule.exports = u.promisify;", "Property 'promisify' does not exist");
    marked("module.exports = Buffer.from('a').readUInt8(0);", "Property 'readUInt8' does not exist");
    // A hash which is not here, an encoding which is none.
    marked("import { createHash } from 'crypto';\nmodule.exports = createHash('sha3-256');", 'is not assignable to parameter of type');
    marked("module.exports = Buffer.from('a').toString('utf16le');", 'is not assignable to parameter of type');
    // A package asked for by `require` is no mark : a function of a schema, which is called later in a sandbox,
    // may ask for one of its sandbox. The names settings have keep their types all the same.
    assert.deepEqual(editor.marks("module.exports = { validate: (value: string) => require('lodash').isEmpty(value) };"), []);
    marked("module.exports = require('crypto').pbkdf2Sync;", "Property 'pbkdf2Sync' does not exist");
});

test('an editor of code offers Node.js and the packages of the account, which an editor of settings does not', async () => {
    const code = await typescriptOfEditor('');
    const settings = await typescriptOfEditor('settings');
    const uses = "import * as fs from 'fs';\nimport { join } from 'path';\nimport { chunk } from 'lodash';\nmodule.exports = async () => ({ file: fs.readFileSync(join('a', 'b')), parts: chunk([1, 2], 1), status: (await fetch('http://x')).status, host: new URL('http://x').host, args: process.argv });\n";
    // The same code : fine where it runs in a sandbox, marked where API Maker runs it itself.
    assert.deepEqual(code.marks(uses), []);
    const marks = settings.marks(uses);
    for (const want of ["Cannot find module 'fs'", "Cannot find module 'path'", "Cannot find module 'lodash'", "Cannot find name 'fetch'", "Cannot find name 'URL'", "Property 'argv' does not exist"]) {
        assert.ok(marks.some(mark => mark.includes(want)), `${want} among ${JSON.stringify(marks)}`);
    }
    assert.equal(marks.length, 6, JSON.stringify(marks));
    // What an editor of code offers of Node.js, an editor of settings does not.
    const offeredByCode = code.offered("import x from '¶';");
    const offeredBySettings = settings.offered("import x from '¶';");
    has(offeredByCode, 'fs', 'path');
    hasNot(offeredBySettings, 'fs', 'path');
    has(code.offered('process.¶'), 'argv', 'exit');
    hasNot(settings.offered('process.¶'), 'argv', 'exit');
    has(code.offered('¶'), 'fetch', 'URL');
    hasNot(settings.offered('¶'), 'fetch', 'URL');
    // What both have : `types`, the utility classes of the account.
    for (const editor of [code, settings]) {
        assert.deepEqual(editor.marks("import * as T from 'types';\nimport { Tax } from 'utils/Tax';\nmodule.exports = { method: T.ERequestMethod.GET, tax: Tax.of(1) };\n"), []);
    }
});

// ── A utility class saved : the editors take its new declarations ─────────────────────────────────────────────────

/** A server whose utility classes change, as they are saved : `utility` is what it answers now. */
function savingServer() {
    const be = server();
    const state = { utility: { ...UTILITY_CLASSES } };
    const fetch = async (url, init) => {
        if (!url.endsWith('/utility-class-types')) return be.fetch(url, init);
        be.asked.push({ url, method: (init && init.method) || 'GET', body: init && init.body });
        const body = JSON.stringify({ success: true, data: state.utility });
        // The answer takes a moment : the other editors which ask meanwhile wait for it.
        await new Promise(done => setTimeout(done, 20));
        return { ok: true, status: 200, text: async () => body };
    };
    const count = name => be.names().filter(asked => asked === name).length;
    return { be, state, fetch, count };
}

const TAX_FILE = 'file:///node_modules/@types/utils/Tax.d.ts';
const HALF = "declare module 'utils/Tax' { export class Tax { static rate: number; static of(amount: number): number; static half(amount: number): number; } }";

test('a utility class saved : every editor of the panel takes its new declarations, the server asked once for all', async () => {
    const saving = savingServer();
    const of = panel();
    const pages = [editorPage(of, { fetch: saving.fetch }), editorPage(of, { fetch: saving.fetch }), editorPage(of, { kind: 'settings', fetch: saving.fetch })];
    await pages[0].loadTypes();
    await pages[1].loadTypes();
    await pages[2].loadTypes({ typesFor: 'settings' });
    const asked = saving.be.names().length;
    const utility = saving.count('utility-class-types');
    // The class gets one more function : the panel tells every editor (MonacoEditorC sends REFRESH_TYPES).
    saving.state.utility = { [TAX_FILE]: HALF };
    await new Promise(done => setTimeout(done, 5));
    const since = Date.now();
    const loaded = pages.map(page => page.said('TYPES_LOADED'));
    const spinners = pages.map(page => page.said('TYPES_LOADING'));
    pages.forEach(page => page.send('REFRESH_TYPES', { since, sources: ['utility'] }));
    await Promise.all(pages.map((page, i) => page.until('TYPES_LOADED', loaded[i] + 1)));
    for (const page of pages) assert.equal(page.content(TAX_FILE), HALF, 'the new function is declared');
    assert.equal(saving.count('utility-class-types'), utility + 1, 'one answer for every editor of the panel');
    assert.equal(saving.be.names().length, asked + 1, 'nothing else is asked again : the packages, the tables');
    assert.deepEqual(pages.map(page => page.said('TYPES_LOADING')), spinners, 'no spinner : the editor keeps what it has meanwhile');
});

test('files asked before the save are not taken for the new ones ; a class removed goes from TypeScript', async () => {
    const saving = savingServer();
    const of = panel();
    const page = editorPage(of, { fetch: saving.fetch });
    await page.loadTypes();
    const spinners = page.said('TYPES_LOADING');
    assert.ok(page.files().includes(TAX_FILE));
    saving.state.utility = {};
    await new Promise(done => setTimeout(done, 5));
    const before = page.said('TYPES_LOADED');
    page.send('REFRESH_TYPES', { since: Date.now(), sources: ['utility'] });
    await page.until('TYPES_LOADED', before + 1);
    assert.ok(!page.files().includes(TAX_FILE), 'the declarations of a class which is no more');
    assert.equal(page.said('TYPES_LOADING'), spinners, 'no spinner for a refresh');
    // The same change told twice (the tab saved, then the server told it) : the answer asked after it is taken.
    const asked = saving.count('utility-class-types');
    const since = Date.now() - 1000;
    page.send('REFRESH_TYPES', { since, sources: ['utility'] });
    await page.until('TYPES_LOADED', before + 2);
    assert.equal(saving.count('utility-class-types'), asked);
});

test('an editor which was never given types refreshes none', async () => {
    const saving = savingServer();
    const page = editorPage(panel(), { fetch: saving.fetch });
    page.send('REFRESH_TYPES', { since: Date.now(), sources: ['utility'] });
    await page.settle();
    assert.deepEqual(saving.be.asked, []);
    assert.equal(page.said('TYPES_LOADED'), 0);
});
