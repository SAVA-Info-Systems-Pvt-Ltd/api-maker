/* eslint-disable */
// A utility class saved : every editor of code of the panel takes its new types (common/app/services/editor-types-c.s.ts).
// A save of a page of this tab says so through FEStoreCS (the server tells the other tabs only), the saves the server
// tells of come with their files (another tab, the local client, an IDE) ; every editor which was given types asks its
// page for them again (REFRESH_TYPES of MonacoEditorC), not only the one of the page which saved. What the page then
// asks the server is in tests/editor/editor-types.test.js.
//
//   node --test tests/
//
// The services and the component are the real ones, their TypeScript transpiled here.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');
const rxjs = require('rxjs');
const operators = require('rxjs/operators');

const ROOT = path.join(__dirname, '../..');

class EventEmitter {
    constructor() { this.runs = []; }
    subscribe(run) { this.runs.push(run); return { unsubscribe: () => this.runs.splice(this.runs.indexOf(run), 1) }; }
    emit(value) { this.runs.slice().forEach(run => run(value)); }
}
const decorator = () => () => undefined;
const STAND_INS = {
    '@angular/core': {
        Component: () => target => target, Injectable: () => target => target, Input: decorator, Output: decorator,
        ViewChild: decorator, HostListener: decorator, ChangeDetectionStrategy: { OnPush: 0, Default: 1 }, EventEmitter,
    },
    'common/app/services/monaco-frame-c.s': { MonacoFrameCS: { PAGE_URL: '/assets/public/monaco-editor/index.html' } },
    '../../../../src/environments/environment': { environment: { BE_HOST_PORT: 'http://be.test:48246' } },
    '../../../src/environments/environment': { environment: { BE_HOST_PORT: 'http://be.test:48246', BE_HOST_PORT_SITES: 'http://be.test:48246/api/sites' } },
    '../../../../src/types/monaco/monaco': { editor: {} },
    '../../assets/schema-types/types': { EApiPaths: { API: '/api', SITES: '/sites' } },
    '../enums/shared/EAPIId': { EModelApiPaths: { UTILITY_CLASSES: '/utility-classes', USERS: '/users' } },
    rxjs,
    'rxjs/operators': operators,
};

const panelWindow = {
    listeners: new Set(),
    addEventListener(type, run) { if (type === 'message') this.listeners.add(run); },
    removeEventListener(type, run) { this.listeners.delete(run); },
};
const GLOBALS = {
    window: panelWindow,
    $: () => ({ modal() {} }),
    localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    document: { body: { style: {} }, getElementById: () => null, querySelector: () => null },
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
        const base = id.startsWith('.') ? path.resolve(path.dirname(source), id) : /^(common|src)\//.test(id) ? path.join(ROOT, id) : null;
        if (base && fs.existsSync(`${base}.ts`)) return load(base);
        throw new Error(`${path.relative(ROOT, source)} asks for ${id} : the test has no stand-in for it`);
    };
    new Function('module', 'exports', 'require', ...Object.keys(GLOBALS), outputText)(module, module.exports, ask, ...Object.values(GLOBALS));
    return module.exports;
}

const { EditorTypesCS, touchesUtilityClasses } = load(path.join(ROOT, 'common/app/services/editor-types-c.s'));
const { FEStoreCS } = load(path.join(ROOT, 'common/app/services/fe-store-c.s'));
const { MonacoEditorC } = load(path.join(ROOT, 'common/app/components/monaco-editor/monaco-editor.c'));

/** The service, with the files the server sends the tabs, and the changes it tells. */
function editorTypes() {
    const live = new rxjs.Subject();
    const service = new EditorTypesCS({ dataChangedInDatabase: live }, { run: run => run() });
    const changes = [];
    service.changed$.subscribe(change => changes.push(change));
    return { service, live, changes };
}

test('the files of a utility class the server sends : every editor is told, other files tell nothing', () => {
    assert.equal(touchesUtilityClasses({ '/repo/src/utility_classes/utils---Tax/Tax.ts': {} }), true);
    assert.equal(touchesUtilityClasses({ 'src/utility_classes/utils---Round/Round.py': {} }), true);
    assert.equal(touchesUtilityClasses({ '/repo/src/custom_apis/Cart/Cart.ts': {} }), false);
    assert.equal(touchesUtilityClasses(null), false);
    const { live, changes } = editorTypes();
    const before = Date.now();
    live.next({ '/repo/src/custom_apis/Cart/Cart.ts': { content: '' } });
    assert.equal(changes.length, 0);
    live.next({ '/repo/src/utility_classes/utils---Tax/Tax.py': { content: '' }, '/repo/src/utility_classes/utils---Tax/Tax.yaml': { content: '' } });
    assert.equal(changes.length, 1, 'once for the files of one save');
    assert.deepEqual([changes[0].from, changes[0].sources], ['live', ['utility']]);
    assert.ok(changes[0].at >= before);
});

test('a utility class saved, made or removed by a page of this tab : every editor is told, once the server took it', async () => {
    const { service, changes } = editorTypes();
    let refuse = false;
    const answered = (value) => {
        if (refuse) return rxjs.throwError(() => ({ error: { errors: [{ message: 'refused' }] } }));
        return rxjs.of({ success: true, data: value });
    };
    const asked = [];
    const http = {
        post: (url, body) => { asked.push(['POST', url]); return answered(body); },
        put: (url, body) => { asked.push(['PUT', url]); return answered(body); },
        delete: (url) => { asked.push(['DELETE', url]); return answered({}); },
        get: (url) => { asked.push(['GET', url]); return answered({}); },
    };
    const store = new FEStoreCS(http, {}, service);
    await store.putUtilityClasses('http://be', 'u1', { utilityClassCode: 'export class Tax {}' }).toPromise();
    await store.postUtilityClasses('http://be', { name: 'Round' }).toPromise();
    await store.permanentDeleteUtilityClasses('http://be', 'u2').toPromise();
    assert.deepEqual(changes.map(change => change.from), ['panel', 'panel', 'panel']);
    assert.deepEqual(asked.map(([method, url]) => `${method} ${url}`), [
        'PUT http://be/api/sites/utility-classes/u1', 'POST http://be/api/sites/utility-classes', 'DELETE http://be/api/sites/utility-classes/u2',
    ]);
    // Read, or refused : nothing changed.
    await store.queryUtilityClasses('http://be', { find: {} }).toPromise();
    await store.getByIdUtilityClasses('http://be', 'u1').toPromise();
    refuse = true;
    await assert.rejects(store.putUtilityClasses('http://be', 'u1', {}).toPromise());
    assert.equal(changes.length, 3);
});

/** An editor of code as a page makes it, its page, and what the page was sent. */
function codeEditor(editorTypesCS) {
    const sent = [];
    const page = { postMessage: message => sent.push(message) };
    const iframe = { contentWindow: page, src: '', setAttribute() {}, addEventListener() {} };
    const editor = new MonacoEditorC(
        { unsubscribe(list) { (list || []).forEach(item => item && item.unsubscribe && item.unsubscribe()); } },
        { run: run => run(), runOutsideAngular: run => run() },
        { theme: { value: 'dark', subscribe: () => ({ unsubscribe() {} }) } },
        { registerIframeTypescriptChannel() {}, clearIframeTypescriptChannel() {}, addToggleZoomKeyBinding() {}, getSchemaCompilerOptions: () => ({}), getSchemaDiagnosticsOptions: () => ({}), typesURL: '/assets/schema-types/types.ts' },
        { getFrameUrl: () => '/assets/public/monaco-editor/index.html', isPackedCopy: () => false, whenFrameUrl: () => new Promise(() => {}) },
        { getAccessToken: () => 'token', getUserId: () => 'admin' },
        { markForCheck() {}, detectChanges() {} },
        editorTypesCS,
    );
    editor.idMonacoIframe = { nativeElement: iframe };
    editor.ngOnInit();
    const says = data => [...panelWindow.listeners].forEach(run => run({ source: page, data }));
    return { editor, sent, says, refreshes: () => sent.filter(message => message.type === 'REFRESH_TYPES') };
}

test('every editor which was given types asks its page for them again : the one of another page too', () => {
    const { service } = editorTypes();
    const code = codeEditor(service);
    const other = codeEditor(service);
    const tool = codeEditor(service);
    for (const editor of [code, other, tool]) editor.says({ type: 'EDITOR_READY' });
    // The pages of code asked for their types (MonacoCS, or an editor of settings by itself) ; the tool never did.
    code.editor.sendToIframe({ type: 'LOAD_TYPES', payload: { hostAndPort: 'http://be', adminId: 'admin' } });
    other.editor.sendToIframe({ type: 'LOAD_TYPES', payload: { hostAndPort: 'http://be', adminId: 'admin' } });
    service.utilityClassesChanged('panel');
    for (const editor of [code, other]) {
        const [refresh] = editor.refreshes();
        assert.ok(refresh, 'asked again');
        assert.deepEqual(refresh.payload.sources, ['utility']);
        assert.ok(refresh.payload.since > 0);
    }
    assert.deepEqual(tool.refreshes(), [], 'an editor which was never given types has none to refresh');
    // An editor whose page is not ready yet (made again) : its next types are fresh anyway.
    code.editor.iframeReady = false;
    service.utilityClassesChanged('live');
    assert.equal(code.refreshes().length, 1);
    assert.equal(other.refreshes().length, 2);
    // An editor which went hears nothing more.
    other.editor.ngOnDestroy();
    service.utilityClassesChanged('live');
    assert.equal(other.refreshes().length, 2);
    code.editor.ngOnDestroy();
    tool.editor.ngOnDestroy();
});
