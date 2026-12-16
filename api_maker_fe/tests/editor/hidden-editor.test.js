/* eslint-disable */
// An editor made while its page is hidden (src/assets/public/monaco-editor/index.js) : the code of the test cases page
// until a file is chosen, a dialog which is not open yet. Monaco can not measure the font of an iframe which is not
// drawn (display: none) : every width reads 0, it takes 5 px a character and measures again only 5 seconds later. Once
// shown, the guides of the brackets, the cursor and the line numbers were off the text for up to those 5 seconds.
// The page measures the font again the moment the editor gets a size, and lays the editor out at once.
//
//   node --test "tests/editor/*.test.js"
//
// The page runs with a window, a Monaco and a ResizeObserver which are just enough for it, as in diff-editor.test.js.
// What Chrome does (the widths read in a hidden iframe, the ruler beside the scrollbar) was checked in Chrome itself :
// these tests keep the order of the calls which that check found right.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const INDEX_JS = fs.readFileSync(path.join(__dirname, '../../src/assets/public/monaco-editor/index.js'), 'utf8');
// The palette of the page (root-styles.css) : the themes of its editors read their colours from it.
const PALETTE = require('../../scripts/brand-icons').readPalette();

/** An editor page whose font was measured while hidden (`trusted` false) or while shown. */
function editorPage({ trusted = false } = {}) {
    /** What happened, in order : the observer made, an editor made, the font measured again, an editor laid out. */
    const calls = [];
    const listeners = {};
    const nothing = () => ({ dispose() {} });
    const FONT_INFO = 50;
    const fontInfo = { isTrusted: trusted };
    const codeEditor = name => ({
        onDidChangeModelContent: nothing, onDidBlurEditorText: nothing, onDidChangeConfiguration: nothing, onDidChangeCursorPosition: nothing, onDidChangeCursorSelection: nothing,
        addCommand() {}, dispose() {}, getValue: () => '', updateOptions() {}, getModel: () => null, setModel() {}, trigger() {}, focus() {},
        getOption: option => (option === FONT_INFO ? fontInfo : undefined),
        layout() { calls.push(`layout ${name}`); },
    });
    let editors = [];
    const monaco = {
        KeyMod: { Shift: 1024 }, KeyCode: { Delete: 20, Backspace: 1 },
        Range: class Range {}, Uri: { parse: text => ({ toString: () => text }) },
        editor: {
            defineTheme() {}, setTheme() {}, onDidChangeMarkers() {},
            remeasureFonts() {
                calls.push('remeasure');
                fontInfo.isTrusted = true; // measured while shown : the real widths
            },
            create() {
                calls.push('create');
                editors = [codeEditor('editor')];
                return editors[0];
            },
            createModel: () => ({ onDidChangeContent: nothing, getValue: () => '', dispose() {} }),
            createDiffEditor() {
                calls.push('create diff');
                editors = [codeEditor('original'), codeEditor('modified')];
                return { setModel() {}, dispose() {}, layout() { calls.push('layout diff'); } };
            },
            getEditors: () => editors,
            setModelLanguage() {}, EditorOption: { fontSize: 1, fontInfo: FONT_INFO },
        },
        languages: { typescript: { typescriptDefaults: { setCompilerOptions() {}, setDiagnosticsOptions() {}, getCompilerOptions: () => ({}) } } },
    };
    const element = () => ({ innerHTML: '', classList: { add() {}, remove() {} }, addEventListener() {} });
    const holder = element();
    const observers = [];
    class ResizeObserver {
        constructor(callback) {
            calls.push('observer');
            this.callback = callback;
            this.targets = [];
            observers.push(this);
        }
        observe(target) { this.targets.push(target); }
    }
    const sandbox = {
        monaco,
        ResizeObserver,
        localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
        console: { error() {}, log() {}, warn() {} },
        setTimeout: (run, delay, ...args) => setTimeout(run, delay, ...args).unref(),
        clearTimeout, setInterval, clearInterval,
        getComputedStyle: () => ({ getPropertyValue: name => PALETTE[name] || '' }),
        document: {
            getElementById: id => (id === 'editor' ? holder : element()),
            documentElement: { classList: { toggle() {} } },
            fonts: { forEach() {}, load: () => Promise.resolve() },
        },
    };
    const context = vm.createContext(sandbox);
    vm.runInContext('globalThis.window = globalThis; globalThis.self = globalThis;', context);
    sandbox.parent = { postMessage() {} };
    sandbox.frameElement = null;
    sandbox.addEventListener = (type, run) => {
        (listeners[type] = listeners[type] || []).push(run);
    };
    vm.runInContext(INDEX_JS, context, { filename: 'index.js' });
    const observer = observers.find(made => made.targets.includes(holder));
    return {
        calls,
        observer,
        fontInfo,
        /** The browser tells the size of the editor's holder (0 x 0 while the iframe is hidden) : what the page did then. */
        resize(width, height) {
            calls.length = 0;
            observer.callback([{ contentRect: { width, height } }]);
            return calls.slice();
        },
        /** What MonacoEditorC sends the page. */
        send(type, payload) {
            (listeners.message || []).forEach(run => run({ data: { type, payload } }));
        },
    };
}

test('the holder of the editor is watched before the editor is made', () => {
    const page = editorPage();
    assert.ok(page.observer, 'the holder of the editor is watched');
    // Resize observers are called in the order they were made : this one runs before Monaco's own (automaticLayout),
    // so the new size reaches Monaco after the new measures. The other way round, Chrome left the ruler beside the
    // scrollbar (the marks of errors) blank.
    assert.deepEqual(page.calls.slice(0, 2), ['observer', 'create']);
});

test('while hidden, nothing is measured nor laid out', () => {
    const page = editorPage({ trusted: false });
    assert.deepEqual(page.resize(0, 0), []);
});

test('shown after being made hidden : the font is measured again, then the editor is laid out and drawn at once', () => {
    const page = editorPage({ trusted: false });
    page.resize(0, 0);
    assert.deepEqual(page.resize(900, 420), ['remeasure', 'layout editor']);
    assert.equal(page.fontInfo.isTrusted, true);
});

test('a font measured while shown is not measured again, and the editor is still drawn at once when it shows', () => {
    const page = editorPage({ trusted: true });
    assert.deepEqual(page.resize(900, 420), ['layout editor']);
});

test('once shown, a new size is left to Monaco', () => {
    const page = editorPage({ trusted: false });
    page.resize(900, 420);
    assert.deepEqual(page.resize(1200, 500), []);
});

test('hidden again and shown again : laid out again, and measured again only when it was measured hidden meanwhile', () => {
    const page = editorPage({ trusted: false });
    page.resize(900, 420);
    page.resize(0, 0);
    assert.deepEqual(page.resize(900, 420), ['layout editor']);
    page.resize(0, 0);
    page.fontInfo.isTrusted = false; // a new font size while hidden : measured hidden again
    assert.deepEqual(page.resize(900, 420), ['remeasure', 'layout editor']);
});

test('an editor of two codes made while hidden is measured again and laid out when it shows', () => {
    const page = editorPage({ trusted: false });
    page.send('INIT_DIFF', { text: 'a', editedText: 'b', language: 'typescript' });
    page.resize(0, 0);
    assert.deepEqual(page.resize(900, 420), ['remeasure', 'layout diff']);
});
