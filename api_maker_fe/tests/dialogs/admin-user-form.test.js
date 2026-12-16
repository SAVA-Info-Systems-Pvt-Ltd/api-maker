/* eslint-disable */
// The Add User dialog of the root user (src/app/modules/accounts/admin-user-m/admin-user/admin-user-form) : "Insert
// Default Data" is checked when the dialog opens and is sent with a new account as `insertDefaultData`. Unchecked, the
// server leaves the sample data out (custom APIs, schemas, migration scripts…) ; the default secret, group and API user
// are made either way. An edit of an account sends nothing of it.
//
//   node --test tests/
//
// The component is the real one, its TypeScript transpiled here, with the real forms of Angular ; the services it is
// given are stand-ins. The template is read with the compiler of Angular.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const FORM = path.join(ROOT, 'src/app/modules/accounts/admin-user-m/admin-user/admin-user-form/admin-user-form-c');

const EFormMode = { ADD: 'ADD', EDIT: 'EDIT', VIEW: 'VIEW' };
const EFormAction = {
    SAVED: 'SAVED',
    UPDATED: 'UPDATED',
    OPEN_FORM_IN_ADD_MODE: 'OPEN_FORM_IN_ADD_MODE',
    OPEN_FORM_IN_EDIT_MODE: 'OPEN_FORM_IN_EDIT_MODE',
    OPEN_FORM_IN_VIEW_MODE: 'OPEN_FORM_IN_VIEW_MODE',
};

async function load(file) {
    // The forms of Angular ask for its compiler outside a build.
    await import('@angular/compiler');
    const forms = await import('@angular/forms');
    const source = `${file}.ts`;
    const { outputText } = ts.transpileModule(fs.readFileSync(source, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, experimentalDecorators: true, useDefineForClassFields: false },
        fileName: source,
    });
    const module = { exports: {} };
    const decorator = () => target => target;
    const ask = id => {
        if (id === '@angular/core') return { Component: decorator, Input: () => () => undefined };
        if (id === '@angular/forms') return forms;
        if (id.endsWith('/EFormMode')) return { EFormMode };
        if (id.endsWith('/EFormAction')) return { EFormAction };
        if (id.endsWith('/EUserType')) return { EUserType: { ADMIN: 'ADMIN' } };
        if (id.endsWith('/InterfaceProps')) return { IModelBaseProps: { _id: '_id' } };
        return {};
    };
    new Function('module', 'exports', 'require', outputText)(module, module.exports, ask);
    return { AdminUserFormC: module.exports.AdminUserFormC, FormBuilder: forms.FormBuilder };
}

const loaded = load(FORM);

/** The dialog opened in a mode, with what it sent to the server. `stored` : the account an edit opens. */
async function dialog(mode, stored) {
    const { AdminUserFormC, FormBuilder } = await loaded;
    const sent = [];
    let opened;
    const userS = {
        post: body => (sent.push(['post', body]), { toPromise: async () => ({ data: body }) }),
        put: (id, body) => (sent.push(['put', id, body]), { toPromise: async () => ({ data: body }) }),
        getById: () => ({ toPromise: async () => ({ data: stored }) }),
    };
    const ns = { showSuccess() {}, showErrorFromResponse(error) { throw error; } };
    const constants = { user: { addSuccess: 'Admin user added successfully.', editSuccess: 'Admin user updated successfully.' } };
    const component = new AdminUserFormC(new FormBuilder(), ns, userS, { unsubscribe() {} }, constants, { getUserId: () => 'the-root' });
    component.data = {
        mode,
        formData: stored || {},
        eventChannel: { subscribe: fn => ((opened = fn), { unsubscribe() {} }), emit() {} },
    };
    component.ngOnInit();
    const open = () => opened({ action: mode === EFormMode.ADD ? EFormAction.OPEN_FORM_IN_ADD_MODE : EFormAction.OPEN_FORM_IN_EDIT_MODE });
    await open();
    return { component, sent, open };
}

test('a new account is sent with its default data, unless "Insert Default Data" is unchecked', async () => {
    for (const checked of [true, false]) {
        const { component, sent, open } = await dialog(EFormMode.ADD);
        const insert = component.form.get('insertDefaultData');
        assert.equal(insert.value, true, 'checked when the dialog opens');
        component.form.patchValue({ name: 'Tom Becker', email: 'tom@example.com', password: 'a password', apiPath: 'calmhome_qa' });
        if (!checked) insert.setValue(false);
        assert.equal(component.form.valid, true);
        await component.save();
        assert.equal(sent.length, 1);
        const [how, body] = sent[0];
        assert.equal(how, 'post');
        assert.equal(body.insertDefaultData, checked);
        assert.equal(body.userType, 'ADMIN');
        // The next account starts checked again.
        await open();
        assert.equal(insert.value, true);
    }
});

test('an edit of an account sends nothing of the default data', async () => {
    const stored = { _id: 'ada-id', name: 'Ada', email: 'ada@example.com', apiPath: 'ada', userType: 'ADMIN', active: true };
    const { component, sent } = await dialog(EFormMode.EDIT, stored);
    await component.save();
    assert.equal(sent.length, 1);
    const [how, id, body] = sent[0];
    assert.deepEqual([how, id], ['put', 'ada-id']);
    assert.ok(!('insertDefaultData' in body), JSON.stringify(body));
});

test('the template : the checkbox is bound to insertDefaultData, and is shown on a new account only', async () => {
    const { parseTemplate } = await import('@angular/compiler');
    const file = `${FORM}.html`;
    const parsed = parseTemplate(fs.readFileSync(file, 'utf8'), file, { preserveWhitespaces: false });
    assert.deepEqual((parsed.errors || []).map(error => error.toString()), []);
    // The checkboxes, each with the conditions of the *ngIf around it.
    const found = [];
    const walk = (nodes, conditions) => {
        for (const node of nodes || []) {
            const ngIf = (node.templateAttrs || []).find(attribute => attribute.name === 'ngIf');
            const here = ngIf ? [...conditions, ngIf.value.source.trim()] : conditions;
            if (node.name === 'p-checkbox') found.push({ node, conditions: here });
            walk(node.children, here);
        }
    };
    walk(parsed.nodes, []);
    assert.equal(found.length, 1);
    const [{ node, conditions }] = found;
    const text = Object.fromEntries(node.attributes.map(attribute => [attribute.name, attribute.value]));
    const bound = Object.fromEntries(node.inputs.map(input => [input.name, input.value.source.trim()]));
    assert.equal(text.formControlName, 'insertDefaultData');
    assert.equal(text.inputId, 'idAMUsersFormInsertDefaultData');
    assert.equal(bound.binary, 'true');
    assert.deepEqual(conditions, ['data.mode === EFormMode.ADD']);
});
