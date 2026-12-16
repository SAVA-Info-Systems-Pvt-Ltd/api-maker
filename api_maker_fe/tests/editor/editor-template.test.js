/* eslint-disable */
// The buttons of the editors of code (common/app/components/monaco-editor) : Types and the zoom in one row, of one
// height, the zoom a square ; the iframe of the editor never inside what comes and goes (moved, it would load again,
// and the code of the page with it) ; the page of the editor packed with its scripts.
//
//   node --test tests/
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.join(__dirname, '../..');
const EDITOR = path.join(ROOT, 'common/app/components/monaco-editor');
const read = file => fs.readFileSync(file, 'utf8');

/** The elements of a template, as the compiler gives them. */
async function parsed(file) {
    const { parseTemplate } = await import('@angular/compiler');
    const template = parseTemplate(read(file), file);
    assert.deepEqual(template.errors || [], [], file);
    return template.nodes;
}

/** Every element of nodes, with the chain of the elements and templates it is in. */
function walk(nodes, visit, chain = []) {
    for (const node of nodes || []) {
        const isTemplate = node.tagName !== undefined && node.templateAttrs !== undefined;
        if (node.name !== undefined || isTemplate) visit(node, chain);
        walk(node.children, visit, [...chain, node]);
    }
}

const classesOf = node => [
    ...(node.attributes || []).filter(attribute => attribute.name === 'class').flatMap(attribute => attribute.value.split(/\s+/)),
];

test('the buttons of the editor are in one row : Types, then the zoom', async () => {
    const nodes = await parsed(path.join(EDITOR, 'monaco-editor.c.html'));
    let toolbar = null;
    walk(nodes, (node) => {
        if (classesOf(node).includes('monaco-editor-toolbar')) toolbar = node;
    });
    assert.ok(toolbar, 'the toolbar');
    // Each button comes with its condition (*ngIf), the order is the order of the template.
    const buttons = toolbar.children.filter(node => node.tagName === 'button' || node.name === 'button').map((node) => {
        const button = node.tagName === 'button' && node.children ? (node.children.find(child => child.name === 'button') || node) : node;
        return classesOf(button.attributes ? button : node);
    });
    assert.equal(buttons.length, 2);
    assert.ok(buttons.every(classes => classes.includes('monaco-editor-btn')), 'one kind of button');
    assert.ok(buttons[0].includes('monaco-editor-btn--types'));
    assert.ok(buttons[1].includes('monaco-editor-zoom-btn'));
    const html = read(path.join(EDITOR, 'monaco-editor.c.html'));
    assert.match(html, /\(click\)="reloadTypes\(\)"/);
    assert.match(html, /\(click\)="toggleZoom\(\)"/);
});

test('the buttons have one height, and the zoom is a square', () => {
    const scss = read(path.join(EDITOR, 'monaco-editor.c.scss'));
    const rule = selector => {
        const start = scss.indexOf(`\n${selector} {`);
        assert.ok(start >= 0, selector);
        return scss.slice(start, scss.indexOf('}', start));
    };
    assert.match(rule('.monaco-editor-btn'), /height: 2rem;/);
    assert.match(rule('.monaco-editor-btn'), /min-width: 2rem;/);
    assert.match(rule('.monaco-editor-zoom-btn'), /width: 2rem;/);
    assert.ok(!/border-radius: 999px/.test(rule('.monaco-editor-btn')), 'no circle beside a square');
    // The Types button is no longer one of the page of the editor, at another height below the others.
    assert.ok(!read(path.join(ROOT, 'src/assets/public/monaco-editor/index.html')).includes('id="reload-types-btn"'));
});

test('the iframe of the editor is never inside what comes and goes', async () => {
    const nodes = await parsed(path.join(EDITOR, 'monaco-editor.c.html'));
    let found = null;
    walk(nodes, (node, chain) => {
        if (node.name === 'iframe') found = { node, chain };
    });
    assert.ok(found, 'the iframe');
    const conditional = found.chain.filter(node => node.templateAttrs && node.templateAttrs.length);
    assert.deepEqual(conditional, [], 'no *ngIf on the iframe or around it');
    assert.equal(found.chain.length, 1, 'a child of the shell itself');
});

test('the module of the editor declares the editor, and the page of the editor is packed with its scripts', () => {
    const module = read(path.join(EDITOR, 'monaco-editor.m.ts'));
    assert.match(module, /const components = \[MonacoEditorC\];/);
    assert.match(module, /imports: \[CommonModule\]/);
    const frame = read(path.join(ROOT, 'common/app/services/monaco-frame-c.s.ts'));
    assert.match(frame, /SCRIPT_URL = '\/assets\/public\/monaco-editor\/index\.js'/);
    assert.match(frame, /RECORDED_CHANGES_URL = '\/assets\/public\/monaco-editor\/recorded-changes\.js'/);
    assert.match(frame, /recordedChanges\.indexOf\('AmRecordedChanges'\) < 0/, 'a server which answers something else for it is not trusted');
    const index = read(path.join(ROOT, 'src/assets/public/monaco-editor/index.html'));
    assert.ok(index.indexOf('recorded-changes.js') < index.indexOf("require(['vs/editor/editor.main']"), 'loaded before index.js, which hands it Monaco');
    // The page loads its own scripts only.
    const scripts = [...index.matchAll(/<script src="([^"]+)"/g)].map(match => match[1]);
    assert.deepEqual(scripts, [
        'https://cdnjs.cloudflare.com/ajax/libs/monaco-editor/0.52.2/min/vs/loader.min.js',
        '/assets/public/monaco-editor/recorded-changes.js',
    ]);
    assert.deepEqual(fs.readdirSync(path.join(ROOT, 'src/assets/public/monaco-editor')).sort(), ['index.html', 'index.js', 'recorded-changes.js']);
});

test('the editor of a page is the editor alone : no right-click item, no panel of its own beside it', () => {
    const component = read(path.join(EDITOR, 'monaco-editor.c.ts'));
    const html = read(path.join(EDITOR, 'monaco-editor.c.html'));
    for (const gone of ['IdeController', 'DebuggerCS', 'EditorAskCS', 'ASK_AI', 'debugOrigin', 'ideStandalone']) {
        assert.ok(!component.includes(gone), gone);
    }
    assert.ok(!html.includes('app-ide-chrome'));
    const index = read(path.join(ROOT, 'src/assets/public/monaco-editor/index.js'));
    for (const gone of ['AmIde', 'AmDebugger', 'AmCodeIntel', 'ASK_CONTEXT', 'REPLACE_RANGE', 'withContext']) {
        assert.ok(!index.includes(gone), gone);
    }
});
