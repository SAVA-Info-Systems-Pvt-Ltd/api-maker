/* eslint-disable */
// Every dropdown of the panel gets the same options while they are the same.
//
// A getter which maps a list into new `{ label, value }` objects gave a PrimeNG dropdown new options at every change
// detection : the panel runs one on mousedown, the option under the pointer was another element at mouseup, the browser
// sent no click, and the value could not be changed (4 December 2026). Such a getter keeps its last list itself, and
// gives it back while what it holds is the same.
//
// The second test : the search field of a dropdown inside a dialog. Bootstrap gave the focus back to the dialog
// (src/app/shared/modal-focus.ts).
//
//   node --test tests/dialogs/dropdown-options-stable.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');
const { JSDOM } = require('jsdom');

const ROOT = path.join(__dirname, '../..');
const PICKERS = /^(p-dropdown|p-multiSelect|p-listbox|p-selectButton|p-cascadeSelect|p-treeSelect)$/;

function templates() {
    const found = [];
    const walk = (dir) => {
        for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
            const full = path.join(dir, entry.name);
            if (entry.isDirectory()) {
                if (!['node_modules', 'assets'].includes(entry.name)) walk(full);
            } else if (full.endsWith('.html')) {
                found.push(full);
            }
        }
    };
    walk(path.join(ROOT, 'src/app'));
    walk(path.join(ROOT, 'common/app'));
    return found;
}

/** The elements of a template, with their attributes : a `>` inside quotes does not end an element. */
function elements(html) {
    const all = [];
    let at = 0;
    while ((at = html.indexOf('<', at)) !== -1) {
        const name = html.slice(at + 1).match(/^([A-Za-z][\w-]*)/);
        if (!name) {
            at++;
            continue;
        }
        let end = at + 1 + name[1].length;
        let quote = null;
        for (; end < html.length; end++) {
            const letter = html[end];
            if (quote) {
                if (letter === quote) quote = null;
            } else if (letter === '"' || letter === "'") {
                quote = letter;
            } else if (letter === '>') {
                break;
            }
        }
        all.push({ name: name[1], attributes: html.slice(at + 1 + name[1].length, end), at });
        at = end;
    }
    return all;
}

/** The body of a getter or a method of a component, or null. */
function bodyOf(code, name) {
    const start = new RegExp(`(\\bget\\s+${name}\\s*\\(|^\\s*(public |private |protected )?${name}\\s*\\([^)]*\\)\\s*(:[^\\n]+)?\\{\\s*$)`, 'm').exec(code);
    if (!start) return null;
    const open = code.indexOf('{\n', code.indexOf(')', start.index));
    let depth = 0;
    for (let end = open; end < code.length; end++) {
        if (code[end] === '{') depth++;
        else if (code[end] === '}' && --depth === 0) return code.slice(open, end + 1);
    }
    return null;
}

/** Whether a body makes new objects at each call, and does not keep them. */
const makesObjects = (body) => /=>\s*\(\{|return\s*\[\s*\{|\[\s*\{\s*(label|value)\b/.test(body);
const keepsThem = (body) => /[Kk]ept|[Cc]ache|choicesOf|optionsOf/.test(body);

test('no dropdown takes options a getter makes again at each change detection', () => {
    const bad = [];
    let checked = 0;
    for (const file of templates()) {
        const html = fs.readFileSync(file, 'utf8');
        const codeFile = file.replace(/\.html$/, '.ts');
        if (!fs.existsSync(codeFile)) continue;
        const code = fs.readFileSync(codeFile, 'utf8');
        for (const element of elements(html)) {
            if (!PICKERS.test(element.name)) continue;
            const bound = element.attributes.match(/\[options\]="\s*([A-Za-z_$][\w$]*)/);
            if (!bound) continue;
            const body = bodyOf(code, bound[1]);
            if (!body) continue;
            checked++;
            if (makesObjects(body) && !keepsThem(body)) {
                const line = html.slice(0, element.at).split('\n').length;
                bad.push(`${path.relative(ROOT, file)}:${line} <${element.name} [options]="${bound[1]}">`);
            }
        }
    }
    assert.ok(checked > 5, `the dropdowns bound to a getter or a method were found (${checked})`);
    assert.deepEqual(bad, [], 'these options are new objects at every change detection : keep the last list, and give it back while it is the same');
});

test('a dialog of Bootstrap lets the search of a dropdown keep the focus, and still takes it back from anything else', () => {
    const { letOverlaysKeepFocus } = loadTs('src/app/shared/modal-focus.ts');
    const dom = new JSDOM(`<body><div class="modal" tabindex="-1"><input id="inside"></div>
        <div class="p-overlay p-component"><div class="p-dropdown-header"><input id="search"></div></div><input id="stray"></body>`);
    const { document } = dom.window;
    const modalElement = document.querySelector('.modal');
    // Bootstrap 4.3 as it is : the focus anywhere outside of the modal goes back to the modal.
    const handlers = {};
    const jq = (target) => ({
        off(name) {
            delete handlers[name];
            return this;
        },
        on(name, handler) {
            handlers[name] = handler;
            return this;
        },
        has: (inner) => ({ length: target !== document && target.contains(inner) ? 1 : 0 }),
    });
    function Modal(element) {
        this._element = element;
    }
    Modal.prototype._enforceFocus = function () {
        jq(document).off('focusin.bs.modal').on('focusin.bs.modal', (event) => {
            if (document !== event.target && this._element !== event.target && jq(this._element).has(event.target).length === 0) this._element.focus();
        });
    };
    jq.fn = { modal: { Constructor: Modal } };

    assert.equal(letOverlaysKeepFocus({}), false, 'no Bootstrap : nothing to change');
    assert.equal(letOverlaysKeepFocus(jq), true);
    assert.equal(letOverlaysKeepFocus(jq), true, 'once only');
    // The keeper listens on the document of the page.
    const before = global.document;
    global.document = document;
    try {
        new Modal(modalElement)._enforceFocus();
    } finally {
        global.document = before;
    }
    const focused = [];
    modalElement.focus = () => focused.push('modal');
    const focusOn = (id) => handlers['focusin.bs.modal']({ target: document.getElementById(id) });
    focusOn('search');
    focusOn('inside');
    assert.deepEqual(focused, [], 'the search of the dropdown and the fields of the dialog keep the focus');
    focusOn('stray');
    assert.deepEqual(focused, ['modal'], 'a field outside of the dialog gives it back');
});

/** A TypeScript file of the panel, transpiled here. */
function loadTs(file) {
    const source = fs.readFileSync(path.join(ROOT, file), 'utf8');
    const { outputText } = ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020 } });
    const module = { exports: {} };
    new Function('module', 'exports', 'require', outputText)(module, module.exports, require);
    return module.exports;
}
