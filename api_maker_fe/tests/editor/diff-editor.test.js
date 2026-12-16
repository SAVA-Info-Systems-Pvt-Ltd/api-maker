/* eslint-disable */
// The editor page showing two codes side by side (src/assets/public/monaco-editor/index.js, INIT_DIFF) : what a review
// of a schema shows (the dialog of a table and its schema which differ, the designer once a table changed), and what
// the page tells the panel of the right side, which the person may change before the schema is saved.
//
//   node --test tests/
//
// The page runs with a window and a Monaco which are just enough for it, as in editor-types.test.js.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const INDEX_JS = fs.readFileSync(path.join(__dirname, '../../src/assets/public/monaco-editor/index.js'), 'utf8');
// The palette of the page (root-styles.css) : the themes of its editors read their colours from it.
const PALETTE = require('../../scripts/brand-icons').readPalette();

/** A model of Monaco : its text, and who listens to its changes. */
function model(value, language, uri) {
    const listeners = [];
    return {
        uri,
        language,
        getValue: () => value,
        setValue(text) {
            value = text;
            listeners.forEach(run => run({}));
        },
        onDidChangeContent(run) {
            listeners.push(run);
            return { dispose() { listeners.splice(listeners.indexOf(run), 1); } };
        },
        getLanguageId: () => language,
        dispose() {},
    };
}

/** An editor page : index.js as the browser runs it in the iframe of an editor without types. */
function editorPage() {
    const messages = [];
    const listeners = {};
    const nothing = () => ({ dispose() {} });
    const editor = {
        onDidChangeModelContent: nothing, onDidBlurEditorText: nothing, onDidChangeConfiguration: nothing, onDidChangeCursorPosition: nothing, onDidChangeCursorSelection: nothing,
        addCommand() {}, dispose() {}, getValue: () => '', updateOptions() {}, getModel: () => null, setModel() {}, trigger() {}, focus() {},
    };
    /** The editors of two codes the page made, the last one last. */
    const diffs = [];
    const monaco = {
        KeyMod: { Shift: 1024 }, KeyCode: { Delete: 20, Backspace: 1 },
        Range: class Range {}, Uri: { parse: text => ({ toString: () => text }) },
        editor: {
            defineTheme() {}, setTheme() {}, remeasureFonts() {}, onDidChangeMarkers() {},
            create: () => editor,
            createModel: (value, language, uri) => model(value, language, uri),
            createDiffEditor(element, options) {
                const diff = { options, models: null, setModel(models) { diff.models = models; }, dispose() { diff.disposed = true; } };
                diffs.push(diff);
                return diff;
            },
            setModelLanguage() {}, EditorOption: { fontSize: 1 },
        },
        languages: { typescript: { typescriptDefaults: { setCompilerOptions() {}, setDiagnosticsOptions() {}, getCompilerOptions: () => ({}) } } },
    };
    const sandbox = {
        monaco,
        localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
        console: { error() {}, log() {}, warn() {} },
        setTimeout: (run, delay, ...args) => setTimeout(run, delay, ...args).unref(),
        clearTimeout, setInterval, clearInterval,
        getComputedStyle: () => ({ getPropertyValue: name => PALETTE[name] || '' }),
        document: {
            getElementById: () => ({ innerHTML: '', classList: { add() {}, remove() {} }, addEventListener() {} }),
            documentElement: { classList: { toggle() {} } },
            fonts: { forEach() {}, load: () => Promise.resolve() },
        },
    };
    const context = vm.createContext(sandbox);
    vm.runInContext('globalThis.window = globalThis; globalThis.self = globalThis;', context);
    sandbox.parent = { postMessage: message => messages.push(message) };
    sandbox.frameElement = null;
    sandbox.addEventListener = (type, run) => {
        (listeners[type] = listeners[type] || []).push(run);
    };
    vm.runInContext(INDEX_JS, context, { filename: 'index.js' });
    return {
        messages,
        diffs,
        /** What MonacoEditorC sends the page. */
        send(type, payload) {
            (listeners.message || []).forEach(run => run({ data: { type, payload } }));
        },
        said: type => messages.filter(message => message.type === type),
    };
}

/** The schema of `persons` as it is, and as it is once it says what the table says : the field is_active added. */
const BEFORE = [
    'let schema: any = {',
    '    name: { type: EType.string, required: true },',
    '};',
    'module.exports = schema;',
].join('\n');
const AFTER = [
    'let schema: any = {',
    '    name: { type: EType.string, required: true },',
    '    is_active: { type: EType.number },',
    '};',
    'module.exports = schema;',
].join('\n');

test('a review shows the schema as it is on the left, read only, and as it will be on the right, which can be changed', () => {
    const page = editorPage();
    assert.equal(page.said('EDITOR_READY').length, 1);
    // What the dialog of a table and its schema which differ asks for (MonacoEditorC.initDiffEditor).
    page.send('INIT_DIFF', { text: BEFORE, editedText: AFTER, language: 'typescript', isEditable: false, isReadOnly: false, renderSideBySide: true });
    assert.equal(page.diffs.length, 1);
    const [diff] = page.diffs;
    assert.equal(diff.models.original.getValue(), BEFORE);
    assert.equal(diff.models.modified.getValue(), AFTER);
    assert.equal(diff.models.modified.language, 'typescript');
    assert.equal(diff.options.originalEditable, false, 'the schema as it is is not changed there');
    assert.equal(diff.options.readOnly, false, 'the schema as it will be can be changed');
    assert.equal(diff.options.renderSideBySide, true);
    // Showing the two codes says nothing of a change.
    assert.equal(page.said('CONTENT_CHANGED').length, 0);
});

test('each change of the right side is told to the panel with the whole code : the code the review saves', () => {
    const page = editorPage();
    page.send('INIT_DIFF', { text: BEFORE, editedText: AFTER, language: 'typescript', isEditable: false, isReadOnly: false });
    const { modified } = page.diffs[0].models;
    const edited = AFTER.replace('{ type: EType.number }', '{ type: EType.number, required: true }');
    modified.setValue(edited);
    // (The messages are objects of the page's own realm : their texts are compared.)
    assert.deepEqual(page.said('CONTENT_CHANGED').map(message => message.payload.value), [edited]);
    modified.setValue(`${edited}\n// checked in the review`);
    assert.deepEqual(page.said('CONTENT_CHANGED').map(message => message.payload.value), [edited, `${edited}\n// checked in the review`]);
});

test('a second review in the same page shows its own codes, and tells the changes of its right side', () => {
    const page = editorPage();
    page.send('INIT_DIFF', { text: BEFORE, editedText: AFTER, language: 'typescript', isEditable: false, isReadOnly: false });
    page.send('INIT_DIFF', { text: AFTER, editedText: `${AFTER}\n`, language: 'typescript', isEditable: false, isReadOnly: false });
    assert.equal(page.diffs.length, 2);
    assert.equal(page.diffs[0].disposed, true, 'the first editor of two codes is gone');
    assert.equal(page.diffs[1].models.original.getValue(), AFTER);
    page.diffs[1].models.modified.setValue('changed');
    assert.deepEqual(page.said('CONTENT_CHANGED').map(message => message.payload.value), ['changed']);
});
