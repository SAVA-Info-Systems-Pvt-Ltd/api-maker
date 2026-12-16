/* eslint-disable */
// The review of a schema of API Maker which follows its table, without a browser : the dialog of a table and its schema
// which differ (src/app/modules/api-info/db-cell/schema-sync-dialog), "Review the schema", and the same review in the
// designer once a table changed (table-designer.c.ts). Each shows the schema as it is and as it will be in the editor
// of two codes of MonacoEditorC (common/app/components/monaco-editor), which the person may change on the right before
// it is saved.
//
//   node --test tests/
//
// The components are the real ones, their TypeScript transpiled here : the dialog, the designer, MonacoEditorC and its
// MonacoEditorProxy. Angular, jQuery and the services are stand-ins, and the page of the editor (its iframe) is a window
// which keeps what it is sent : tests/editor/diff-editor.test.js runs that page itself. The templates are read with the
// compiler of Angular : they hand the review its editor, the component, as these tests do.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const CELL = path.join(ROOT, 'src/app/modules/api-info/db-cell');
const DIALOG = path.join(CELL, 'schema-sync-dialog/schema-sync-dialog.c');
const DESIGNER = path.join(CELL, 'table-designer/table-designer.c');
const EDITOR = path.join(ROOT, 'common/app/components/monaco-editor/monaco-editor.c');

// ── Angular, jQuery and a window, as much as the components use of them ────────────────────────────────────────────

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
    // What MonacoEditorC reads of these : the address of its page, and the one of the backend.
    'common/app/services/monaco-frame-c.s': { MonacoFrameCS: { PAGE_URL: '/assets/public/monaco-editor/index.html' } },
    '../../../../src/environments/environment': { environment: { BE_HOST_PORT: 'http://be.test:48246' } },
    '../../../../src/types/monaco/monaco': { editor: {} },
    // The IDE of the editor (common/app/components/monaco-editor/ide) : the real one.
    rxjs: require('rxjs'),
};

/** The window of the panel : the editors listen there to what their pages say. */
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

// ── The TypeScript of the panel, transpiled ─────────────────────────────────────────────────────────────────────────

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

const { SchemaSyncDialogC } = load(DIALOG);
const { TableDesignerC } = load(DESIGNER);
const { MonacoEditorC } = load(EDITOR);

const wait = ms => new Promise(done => setTimeout(done, ms));

/**
 * The editor of a review, as Angular makes it once the answer of the server is there :
 * `<app-monaco-editor #reviewEditor (editorGenerated)="editorReady(reviewEditor)">`. Its page answers later, when it
 * says EDITOR_READY.
 */
function reviewEditor(ready) {
    const sent = [];
    const page = { postMessage: message => sent.push(message) };
    const iframe = { contentWindow: page, src: '', setAttribute() {}, addEventListener() {} };
    const editor = new MonacoEditorC(
        { unsubscribe() {} },
        { run: run => run(), runOutsideAngular: run => run() },
        { theme: { value: 'dark', subscribe: () => ({ unsubscribe() {} }) } },
        { registerIframeTypescriptChannel() {}, clearIframeTypescriptChannel() {}, addToggleZoomKeyBinding() {} },
        { getFrameUrl: () => '/assets/public/monaco-editor/index.html', isPackedCopy: () => false, whenFrameUrl: () => new Promise(() => {}) },
        { getAccessToken: () => 'token', getUserId: () => 'admin' },
        { markForCheck() {}, detectChanges() {} },
    );
    editor.idMonacoIframe = { nativeElement: iframe };
    editor.editorOptions = { language: 'typescript', minimap: { enabled: false }, scrollBeyondLastLine: false };
    editor.editorGenerated.subscribe(() => ready(editor));
    editor.ngOnInit();
    const says = data => [...panelWindow.listeners].forEach(run => run({ source: page, data }));
    return {
        editor,
        /** The diffs the page was asked to show. */
        diffs: () => sent.filter(message => message.type === 'INIT_DIFF').map(message => message.payload),
        /** The page has started : Monaco is there. */
        ready: () => says({ type: 'EDITOR_READY' }),
        /** The person changed the right side to this code. */
        changed: value => says({ type: 'CONTENT_CHANGED', payload: { value } }),
        gone: () => editor.ngOnDestroy(),
    };
}

// ── The table of the picture : persons, its column is_active which its schema does not know ─────────────────────────

const BEFORE = [
    'let schema: any = {',
    '    id: { type: EType.number, isAutoIncrementByAM: true },',
    '    name: { type: EType.string },',
    '};',
    'module.exports = schema;',
].join('\n');
const AFTER = BEFORE.replace('    name: { type: EType.string },\n', '    name: { type: EType.string },\n    is_active: { type: EType.number },\n');
const EDITED = AFTER.replace('is_active: { type: EType.number }', 'is_active: { type: EType.number, required: true }');
const STATUS = {
    table: 'persons',
    schemaId: '650000000000000000000001',
    schemaName: 'persons',
    state: 'differs',
    differences: [{ field: 'is_active', what: 'missingInSchema', table: 'number', schema: null, message: 'is_active is a column of persons which its schema does not know.' }],
    columns: {},
};
const ANSWER = {
    schemaId: STATUS.schemaId,
    schemaName: 'persons',
    collectionName: 'persons',
    before: BEFORE,
    after: AFTER,
    changed: ['is_active added'],
    differences: STATUS.differences,
};
const SHOWN = { text: BEFORE, editedText: AFTER, language: 'typescript', isEditable: false, isReadOnly: false, renderSideBySide: true };

/** The server, as the review uses it : the code of the schema changed, and the code saved. */
function server() {
    const asked = [];
    const saved = [];
    const errors = [];
    const said = [];
    return {
        asked,
        saved,
        errors,
        said,
        // What the server writes : ANSWER, unless a test hands another one
        instanceS: { answer: ANSWER, syncSchema: async function (instanceName, body) { asked.push({ instanceName, ...body }); return { data: this.answer }; } },
        schemaSyncS: { choice: 'ask', save: async (instanceName, database, answer, code) => { saved.push({ instanceName, database, schemaId: answer.schemaId, code }); return {}; } },
        notificationS: { showSuccess: text => said.push(text), showWarning() {}, showErrorFromResponse: (error, text) => errors.push(text) },
    };
}

function syncDialog(be) {
    const dialog = new SchemaSyncDialogC(be.instanceS, be.schemaSyncS, be.notificationS, { detectChanges() {} });
    dialog.show({ instanceName: 'ui_mysql', database: 'am_ui_shop', status: STATUS, mongo: false });
    return dialog;
}

// ── The dialog of a table and its schema which differ ──────────────────────────────────────────────────────────────

test('Review the schema : once its editor is ready, the schema as it is is on the left and as it will be on the right', async () => {
    const be = server();
    const dialog = syncDialog(be);
    assert.deepEqual(dialog.fields, ['is_active']);
    assert.ok(dialog.selected.has('is_active'));
    assert.equal(dialog.tableCanFollow, false, 'the schema asks for no column : Edit the table is off');

    await dialog.schemaFollows();
    assert.deepEqual(be.asked, [{ instanceName: 'ui_mysql', database: 'am_ui_shop', table: 'persons', only: ['is_active'] }]);
    assert.equal(dialog.answer, ANSWER);

    // The editor comes with the answer, and its page takes its time (a packed copy, Monaco) : nothing is shown before
    // it is ready, nothing is lost while it starts.
    const review = reviewEditor(editor => dialog.editorReady(editor));
    await wait(200);
    assert.deepEqual(review.diffs(), []);
    review.ready();
    assert.deepEqual(review.diffs(), [SHOWN]);
    assert.equal(dialog.editor, review.editor, 'the review keeps the editor itself, which reads its right side');
    assert.equal(review.editor.editorDiff.getModel().original.getValue(), BEFORE);
    assert.equal(review.editor.editorDiff.getModel().modified.getValue(), AFTER);

    // Saved as the server wrote it.
    await dialog.saveSchema();
    assert.deepEqual(be.saved.map(save => save.code), [AFTER]);
    assert.equal(be.saved[0].schemaId, STATUS.schemaId);
    assert.deepEqual(be.errors, []);
    review.gone();
});

test('Review the schema : what the person changed on the right side is the code saved', async () => {
    const be = server();
    const dialog = syncDialog(be);
    await dialog.schemaFollows();
    const review = reviewEditor(editor => dialog.editorReady(editor));
    review.ready();
    assert.deepEqual(review.diffs(), [SHOWN]);
    review.changed(EDITED);
    assert.equal(review.editor.editorDiff.getModel().modified.getValue(), EDITED);
    await dialog.saveSchema();
    assert.deepEqual(be.saved.map(save => save.code), [EDITED]);
    review.gone();
});

test('Back, then Review the schema again : the new editor shows the two codes again', async () => {
    const be = server();
    const dialog = syncDialog(be);
    await dialog.schemaFollows();
    const first = reviewEditor(editor => dialog.editorReady(editor));
    first.ready();
    first.changed(EDITED);
    // Back : the answer and its editor go.
    dialog.answer = null;
    first.gone();

    await dialog.schemaFollows();
    const second = reviewEditor(editor => dialog.editorReady(editor));
    second.ready();
    assert.deepEqual(second.diffs(), [SHOWN]);
    await dialog.saveSchema();
    assert.deepEqual(be.saved.map(save => save.code), [AFTER], 'what was changed in the editor gone with Back is not saved');
    second.gone();
});

// ── The designer, once a table changed ─────────────────────────────────────────────────────────────────────────────

test('the designer : once a table changed, its schema is reviewed the same way, and what the person changed is saved', async () => {
    const be = server();
    const designer = new TableDesignerC(be.instanceS, be.notificationS, {}, {}, { detectChanges() {} }, { run: run => run() }, be.schemaSyncS);
    designer.ctx = { instanceName: 'ui_mysql', database: 'am_ui_shop', tables: ['persons'], table: 'persons' };
    await designer.followSchema('persons', [], '');
    assert.equal(designer.syncAnswer, ANSWER);

    const review = reviewEditor(editor => designer.syncEditorReady(editor));
    await wait(200);
    assert.deepEqual(review.diffs(), []);
    review.ready();
    assert.deepEqual(review.diffs(), [SHOWN]);
    review.changed(EDITED);
    await designer.acceptSync();
    assert.deepEqual(be.saved.map(save => save.code), [EDITED]);
    assert.equal(designer.syncAnswer, null);
    review.gone();
});

test('the designer : the schema is named by its table once it follows it', async () => {
    const be = server();
    be.instanceS.answer = ANSWER;
    const designer = new TableDesignerC(be.instanceS, be.notificationS, {}, {}, { detectChanges() {} }, { run: run => run() }, be.schemaSyncS);
    designer.ctx = { instanceName: 'ui_mysql', database: 'am_ui_shop', tables: ['persons'], table: 'persons' };
    await designer.followSchema('persons', [], '');
    const review = reviewEditor(editor => designer.syncEditorReady(editor));
    review.ready();
    await designer.acceptSync();
    assert.deepEqual(be.said, ['The schema of persons is updated to follow the table.']);
    review.gone();
});

test('the designer : a new schema has no left side, its code is shown in one column', async () => {
    const be = server();
    const fresh = { ...ANSWER, schemaId: null, schemaName: 'mysql_am_ui_shop_persons', before: '', changed: ['a new schema of 2 properties'] };
    be.instanceS.answer = fresh;
    const designer = new TableDesignerC(be.instanceS, be.notificationS, {}, {}, { detectChanges() {} }, { run: run => run() }, be.schemaSyncS);
    designer.ctx = { instanceName: 'ui_mysql', database: 'am_ui_shop', tables: [] };
    designer.mode = 'create';
    await designer.followSchema('persons', [], '');
    assert.equal(designer.syncAnswer, fresh);
    const review = reviewEditor(editor => designer.syncEditorReady(editor));
    review.ready();
    assert.deepEqual(review.diffs(), [{ ...SHOWN, text: '', renderSideBySide: false }]);
    await designer.acceptSync();
    assert.deepEqual(be.saved.map(save => save.code), [AFTER]);
    assert.deepEqual(be.said, ['The schema of persons is made.']);
    review.gone();
});

// ── The templates ──────────────────────────────────────────────────────────────────────────────────────────────────

/** Every element of a template, inside the ones of `*ngIf` and the others. */
function* elements(nodes) {
    for (const node of nodes || []) {
        if (node.name !== undefined && node.outputs) yield node;
        yield* elements(node.children);
    }
}

test('the templates give the review editors the types of a schema : \'types\' and its interfaces are known there', async () => {
    const { parseTemplate } = await import('@angular/compiler');
    for (const [file, handler] of [[`${DIALOG}.html`, 'editorReady'], [`${DESIGNER}.html`, 'syncEditorReady']]) {
        const name = path.relative(ROOT, file);
        const parsed = parseTemplate(fs.readFileSync(file, 'utf8'), file);
        const editor = [...elements(parsed.nodes)].filter(element => element.name === 'app-monaco-editor')
            .find(element => element.outputs.some(output => output.name === 'editorGenerated' && output.handler.source.includes(handler)));
        assert.ok(editor, `${name} : the editor of ${handler}`);
        const schemaEditor = editor.inputs.find(input => input.name === 'isSchemaEditor');
        assert.ok(schemaEditor && schemaEditor.value.source.trim() === 'true', `${name} : [isSchemaEditor]="true"`);
        const typesFor = editor.attributes.find(attribute => attribute.name === 'typesFor');
        assert.equal(typesFor && typesFor.value, 'settings', `${name} : typesFor="settings", the types of the editor of a schema`);
    }
});

test('the templates hand the review the editor itself : what the editor emits (its proxy) shows only one code', async () => {
    const { parseTemplate } = await import('@angular/compiler');
    for (const [file, handler] of [[`${DIALOG}.html`, 'editorReady'], [`${DESIGNER}.html`, 'syncEditorReady']]) {
        const name = path.relative(ROOT, file);
        const parsed = parseTemplate(fs.readFileSync(file, 'utf8'), file);
        assert.deepEqual(parsed.errors || [], [], name);
        const bound = [...elements(parsed.nodes)].filter(element => element.name === 'app-monaco-editor')
            .map(element => ({ element, output: element.outputs.find(output => output.name === 'editorGenerated') }))
            .filter(({ output }) => output && output.handler.ast.receiver && output.handler.ast.receiver.name === handler);
        assert.equal(bound.length, 1, `${name} : one editor calls ${handler}`);
        const { element, output } = bound[0];
        const call = output.handler.ast;
        const itself = element.references.find(reference => reference.value === '');
        assert.ok(itself, `${name} : the editor of ${handler} has a reference of its own (#name)`);
        assert.equal(call.args.length, 1, `${name} : ${output.handler.source}`);
        assert.equal(call.args[0].name, itself.name, `${name} : ${output.handler.source} is given #${itself.name}, not $event`);
    }
});
