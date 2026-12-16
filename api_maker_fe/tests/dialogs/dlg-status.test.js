/* eslint-disable */
// The line of a dialog's footer which says why Save can not be pressed (common/app/components/dlg-status), and the
// dialog of a database which hands it what the server found wrong with the database as it is filled
// (src/app/modules/api-info/db-cell/databases/databases-form) : a database whose statements have an error does not say
// "Ready to save" while Save can not be pressed.
//
//   node --test tests/
//
// The components are the real ones, their TypeScript transpiled here ; what they import is a stand-in, the template of
// the form is read with the compiler of Angular.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const STATUS = path.join(ROOT, 'common/app/components/dlg-status/dlg-status.c');
const FORM = path.join(ROOT, 'src/app/modules/api-info/db-cell/databases/databases-form/databases-form.c');

/** Whatever a module of the panel asks for and the test does not care about : any property, any call, any class. */
const anything = new Proxy(function () {}, {
    get: (target, name) => (name === Symbol.toPrimitive ? () => '' : name === 'prototype' ? {} : anything),
    apply: () => anything,
    construct: () => anything,
});
const decorator = () => target => target;
const STAND_INS = {
    '@angular/core': { Component: decorator, Input: () => () => undefined, Output: () => () => undefined },
    'common/app/enums/EFormMode': { EFormMode: { ADD: 'ADD', EDIT: 'EDIT', VIEW: 'VIEW' } },
};

function load(file) {
    const source = `${file}.ts`;
    const { outputText } = ts.transpileModule(fs.readFileSync(source, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, experimentalDecorators: true, useDefineForClassFields: false },
        fileName: source,
    });
    const module = { exports: {} };
    const ask = id => STAND_INS[id] || (id.endsWith('/EFormMode') ? STAND_INS['common/app/enums/EFormMode'] : anything);
    new Function('module', 'exports', 'require', outputText)(module, module.exports, ask);
    return module.exports;
}

const { DlgStatusC } = load(STATUS);
const { DatabasesFormC } = load(FORM);

/** A form as the status reads it : valid or not, its controls, whether it was changed. */
const form = (controls = {}, dirty = false) => ({
    controls,
    get invalid() { return Object.values(controls).some(control => control.invalid); },
    dirty,
});

function status(inputs) {
    const line = new DlgStatusC();
    Object.assign(line, inputs);
    return line.status();
}

test('the status line : a form filled in is ready to save', () => {
    assert.deepEqual(status({ form: form(), mode: 'ADD' }), { tone: 'ok', icon: 'fa-check', text: 'Ready to save' });
});

test('the status line : what the server found wrong is said in place of "Ready to save"', () => {
    const said = status({ form: form(), mode: 'ADD', problem: 'The user of the database needs a password.' });
    assert.deepEqual(said, { tone: 'bad', icon: 'fa-exclamation-circle', text: 'The user of the database needs a password.' });
});

test('the status line : a field the form itself misses comes first, the problem of the server after it', () => {
    const name = { invalid: true, errors: { required: true } };
    const said = status({ form: form({ name }), mode: 'ADD', labels: { name: 'Name' }, problem: 'The name is too long.' });
    assert.deepEqual(said, { tone: 'todo', icon: 'fa-pen', text: 'Fill in : Name' });
});

test('the status line : no problem, nothing changes (the dialogs which do not hand one)', () => {
    assert.equal(status({ form: form(), mode: 'ADD', problem: '' }).text, 'Ready to save');
    assert.equal(status({ form: form({}, false), mode: 'EDIT' }).text, 'No changes');
});

test('the database form : its problem is the first error of the statements written for it', () => {
    const problem = Object.getOwnPropertyDescriptor(DatabasesFormC.prototype, 'previewProblem').get;
    assert.equal(problem.call({ preview: null }), '', 'nothing written yet');
    assert.equal(problem.call({ preview: { valid: true, issues: [{ level: 'warning', message: 'A note.' }] } }), '', 'a warning stops nothing');
    const wrong = { valid: false, issues: [{ level: 'warning', path: 'ifNotExists', message: 'A note.' }, { level: 'error', path: 'name', message: 'The name of the database is too long.' }] };
    assert.equal(problem.call({ preview: wrong }), 'The name of the database is too long.');
});

test('the database form : its template hands the status line that problem', async () => {
    const { parseTemplate } = await import('@angular/compiler');
    const file = `${FORM}.html`;
    const parsed = parseTemplate(fs.readFileSync(file, 'utf8'), file);
    assert.deepEqual(parsed.errors || [], []);
    const found = [];
    const walk = nodes => {
        for (const node of nodes || []) {
            if (node.name === 'app-dlg-status') found.push(node);
            walk(node.children);
        }
    };
    walk(parsed.nodes);
    assert.equal(found.length, 1);
    const problem = found[0].inputs.find(input => input.name === 'problem');
    assert.ok(problem, 'app-dlg-status is given [problem]');
    assert.equal(problem.value.source.trim(), 'previewProblem');
});

test('the database form : a warning of the name is not said in red under it, only with the statements', () => {
    // Edit of a PostgreSQL database renamed : the server warns that the connections to it are closed first
    const rename = { level: 'warning', path: 'name', message: 'PostgreSQL renames a database nobody is connected to : the connections of the instance to it are closed first.' };
    const issueOf = DatabasesFormC.prototype.issueOf;
    const warnings = Object.getOwnPropertyDescriptor(DatabasesFormC.prototype, 'previewWarnings').get;
    const errors = Object.getOwnPropertyDescriptor(DatabasesFormC.prototype, 'previewErrors').get;
    const form = { preview: { valid: true, issues: [rename] } };
    assert.equal(issueOf.call(form, 'name', 'error'), undefined, 'no error of the name');
    assert.equal(issueOf.call(form, 'name'), rename, 'any issue of the name, when no level is asked');
    assert.deepEqual(warnings.call(form), [rename], 'said once, with the statements');
    assert.deepEqual(errors.call(form), []);
    const refused = { level: 'error', path: 'name', message: 'The name is too long.' };
    assert.equal(issueOf.call({ preview: { valid: false, issues: [rename, refused] } }, 'name', 'error'), refused, 'an error of the name is said under it');
});

test('the database form : its template says only an error of the name under the name', async () => {
    const source = fs.readFileSync(`${FORM}.html`, 'utf8');
    const asked = [...source.matchAll(/issueOf\('name'([^)]*)\)/g)].map(match => match[1]);
    assert.ok(asked.length >= 3, 'the hint, the error, its message');
    assert.deepEqual([...new Set(asked)], [", 'error'"]);
});
