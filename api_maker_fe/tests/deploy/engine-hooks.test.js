/* eslint-disable */
// The section "Upgrade or downgrade by API" of the page Upgrade/Downgrade Engine : the webhooks which install a version
// of the engine (`sites/engine_hooks.rs` of the server). They are never part of git, and the page says so.
//
//   node --test tests/
//
// The components are the real ones, their TypeScript transpiled here ; the services they are given are stand-ins. The
// templates are read with the compiler of Angular.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const FOLDER = path.join(__dirname, '../../src/app/modules/utility/deploy-api-maker/engine-hooks');

function load(file) {
    const source = path.join(FOLDER, `${file}.ts`);
    const { outputText } = ts.transpileModule(fs.readFileSync(source, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, experimentalDecorators: true, useDefineForClassFields: false },
        fileName: source,
    });
    const module = { exports: {} };
    const decorator = () => target => target;
    const ask = id => {
        if (id === '@angular/core') return { Component: decorator, ViewChild: () => () => undefined };
        if (id === '@angular/forms') return { Validators: { required: () => null, pattern: () => () => null } };
        if (id.endsWith('/environments/environment')) return { environment: { BE_HOST_PORT: 'https://server.example' } };
        if (id.endsWith('/EAPIId')) return { EModelApiPaths: { API: '/api', SITES: '/sites', ENGINE_HOOKS: '/engine-hooks' } };
        if (id.endsWith('/EFormMode')) return { EFormMode: { ADD: 'ADD', EDIT: 'EDIT', VIEW: 'VIEW' } };
        return {};
    };
    new Function('module', 'exports', 'require', outputText)(module, module.exports, ask);
    return module.exports;
}

const { EngineHooksC } = load('engine-hooks.c');
const { EngineHookFormC } = load('engine-hook-form.c');

const HOOK = {
    _id: 'h1', name: 'Release pipeline', hookUrl: 'release_hook', hookAccessToken: 'the_token', allowedIPs: [{ _id: 'a', hookAllowedIP: '203.0.113.9' }],
    allowDowngrade: false, active: true,
};

function page({ hooks = [HOOK], calls = {} } = {}) {
    const asked = { removed: [], cleared: [], reads: 0, errors: [], successes: [], confirms: [] };
    const engineHooksS = {
        query: () => ({ toPromise: async () => ({ data: hooks }) }),
        recentCalls: id => ({ toPromise: async () => { asked.reads++; return { data: calls[id] || [] }; } }),
        clearRecentCalls: id => ({ toPromise: async () => { asked.cleared.push(id); return { data: [] }; } }),
        permanentDelete: id => ({ toPromise: async () => { asked.removed.push(id); return { success: true }; } }),
    };
    const ns = { showSuccess: m => asked.successes.push(m), showErrorFromResponse: (e, m) => asked.errors.push(m) };
    const confirmationService = { confirm: options => asked.confirms.push(options) };
    const generalS = { unsubscribe: () => undefined, copyToClipboard: async () => true };
    const constantsCS = { engineHooks: { removePermanentConfirm: name => `Remove ${name}`, removePermanent: 'removed', removePermanentError: 'not removed' } };
    const eventCenterCS = { deployAPIMakerProgress: { subscribe: () => ({ unsubscribe: () => undefined }) } };
    const authCS = { getUserId: () => 'u1', getUserPath: () => 'calmhome' };
    const component = new EngineHooksC(engineHooksS, ns, confirmationService, generalS, constantsCS, eventCenterCS, authCS);
    return { component, asked };
}

test('the address and the samples name the webhook, and never its secret', async () => {
    const { component } = page();
    await component.load();
    assert.equal(component.addressOf(HOOK), 'https://server.example/api/sites/engine-update/calmhome/release_hook');
    for (const sample of ['CALL', 'STATUS', 'PIPELINE']) {
        component.showSample(HOOK, sample);
        const code = component.codeOf(HOOK);
        assert.ok(code.includes('https://server.example/api/sites/engine-update/calmhome/release_hook'), sample);
        assert.ok(code.includes('"token":"the_token"'), sample);
        assert.ok(code.includes('YOUR_SECRET_VALUE'), sample);
    }
    component.showSample(HOOK, 'CALL');
    assert.ok(component.codeOf(HOOK).includes('"version":"latest"'));
    component.showSample(HOOK, 'STATUS');
    assert.ok(component.codeOf(HOOK).includes('/status') && component.codeOf(HOOK).includes('deployId'));
    component.showSample(HOOK, 'PIPELINE');
    const step = component.codeOf(HOOK);
    assert.ok(step.includes('exit 0') && step.includes('DONE') && step.includes('FAILED'), 'the step ends with the run');
});

test('what a call became is said in words, with a colour of the kit', () => {
    const { component } = page();
    for (const [state, label, chip] of [
        ['CHECKED', 'Checked', 'g-chip--info'], ['REFUSED', 'Refused', 'g-chip--danger'], ['UNCHANGED', 'Up to date', 'g-chip--muted'],
        ['RUNNING', 'Installing', 'g-chip--warn'], ['RESTARTING', 'Restarting', 'g-chip--warn'], ['INSTALLED', 'Restarting', 'g-chip--warn'],
        ['DONE', 'Done', 'g-chip--success'], ['FAILED', 'Failed', 'g-chip--danger'],
    ]) {
        assert.equal(component.labelOf({ state }), label);
        assert.equal(component.chipOf({ state }), chip);
    }
    assert.equal(component.versionTitleOf({ from: '4.0.0', version: '4.1.0', asked: 'latest' }), '4.0.0 to 4.1.0 (asked : latest)');
    assert.equal(component.versionTitleOf({ from: '4.0.0', version: '4.1.0', asked: '4.1.0' }), '4.0.0 to 4.1.0');
    assert.equal(component.versionTitleOf({ asked: '9.9.9' }), '9.9.9');
});

test('the calls are read with the list, the last one is on the row, and they can be cleared', async () => {
    const calls = { h1: [{ deployId: '2', state: 'DONE', at: 2 }, { deployId: '1', state: 'REFUSED', at: 1 }] };
    const { component, asked } = page({ calls });
    await component.load();
    assert.equal(component.lastCall(HOOK).deployId, '2');
    assert.equal(component.callsOf(HOOK).length, 2);
    await component.clearCalls(HOOK);
    assert.deepEqual(asked.cleared, ['h1']);
    assert.equal(component.lastCall(HOOK), undefined);
});

test('a run which goes on keeps being read, one which is over does not', async () => {
    const { component } = page({ calls: { h1: [{ deployId: '1', state: 'RUNNING', at: 1 }] } });
    await component.load();
    assert.equal(component.callGoing(HOOK), true);
    component.calls.h1 = [{ deployId: '1', state: 'RESTARTING', at: 1 }];
    assert.equal(component.callGoing(HOOK), true);
    component.calls.h1 = [{ deployId: '1', state: 'DONE', at: 1 }];
    assert.equal(component.callGoing(HOOK), false);
});

test('a row shows the calls which came since the page opened : read when it opens, and while it stays open', async (t) => {
    const calls = { h1: [] };
    const { component } = page({ calls });
    await component.load();
    calls.h1 = [{ deployId: '1', state: 'REFUSED', at: 1 }];
    assert.equal(component.callsOf(HOOK).length, 0, 'nothing reads them yet');
    component.toggle(HOOK);
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(component.callsOf(HOOK).length, 1, 'read when the row opens');

    t.mock.timers.enable({ apis: ['setInterval'] });
    component.ngOnInit();
    await new Promise(resolve => setImmediate(resolve));
    calls.h1 = [{ deployId: '2', state: 'REFUSED', at: 2 }, { deployId: '1', state: 'REFUSED', at: 1 }];
    t.mock.timers.tick(component.POLL_MS);
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(component.callsOf(HOOK).length, 2, 'read while it stays open');

    component.toggle(HOOK);
    calls.h1 = [];
    t.mock.timers.tick(component.POLL_MS);
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(component.callsOf(HOOK).length, 2, 'a closed row with nothing going is not read');
    component.ngOnDestroy();
});

test('a row opens and closes, a webhook is removed after a question', async () => {
    const { component, asked } = page();
    await component.load();
    component.toggle(HOOK);
    assert.equal(component.expanded.h1, true);
    component.toggle(HOOK);
    assert.equal(component.expanded.h1, undefined);
    component.remove(HOOK);
    assert.equal(asked.confirms.length, 1);
    assert.equal(asked.removed.length, 0, 'nothing before the answer');
    assert.equal(asked.confirms[0].message, 'Remove Release pipeline');
    await asked.confirms[0].accept();
    assert.deepEqual(asked.removed, ['h1']);
});

test('a server which restarts answers nothing for a moment : the calls it read stay, and nothing is said', async () => {
    const calls = { h1: [{ deployId: '1', state: 'RESTARTING', at: 1 }] };
    const { component, asked } = page({ calls });
    await component.load();
    component.engineHooksS.recentCalls = () => ({ toPromise: async () => { throw new Error('no answer'); } });
    await component.readCalls();
    assert.equal(component.callsOf(HOOK).length, 1);
    assert.deepEqual(asked.errors, []);
});

test('what can not be read or cleared is said', async () => {
    const { component, asked } = page();
    component.engineHooksS.query = () => ({ toPromise: async () => { throw new Error('refused'); } });
    await component.load();
    assert.deepEqual(asked.errors, ['Unable to read the engine webhooks.']);
    assert.equal(component.loading.list, false, 'not left waiting');
    component.engineHooksS.clearRecentCalls = () => ({ toPromise: async () => { throw new Error('refused'); } });
    component.calls.h1 = [{ deployId: '1', state: 'DONE', at: 1 }];
    await component.clearCalls(HOOK);
    assert.deepEqual(asked.errors, ['Unable to read the engine webhooks.', 'Unable to clear the calls.']);
    assert.equal(component.callsOf(HOOK).length, 1, 'still there');
});

test('a run tells the tabs of the account how it goes : many events read the calls once', async (t) => {
    let told;
    const { component, asked } = page({ calls: { h1: [] } });
    component.eventCenterCS.deployAPIMakerProgress = { subscribe: (listener) => { told = listener; return { unsubscribe: () => undefined }; } };
    t.mock.timers.enable({ apis: ['setTimeout', 'setInterval'] });
    component.ngOnInit();
    await new Promise(resolve => setImmediate(resolve));
    const before = asked.reads;
    told({}); told({}); told({});
    t.mock.timers.tick(1500);
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(asked.reads, before + 1);
    told({});
    t.mock.timers.tick(1500);
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(asked.reads, before + 2, 'the next event reads again');
    component.ngOnDestroy();
});

test('a webhook removed on a question closes its row and goes from the list', async () => {
    const { component, asked } = page();
    await component.load();
    component.toggle(HOOK);
    component.engineHooksS.query = () => ({ toPromise: async () => ({ data: [] }) });
    component.remove(HOOK);
    await asked.confirms[0].accept();
    assert.equal(component.expanded.h1, undefined);
    assert.deepEqual(component.hooks, []);
    assert.deepEqual(asked.successes, ['removed']);
    assert.equal(component.loading.list, false);
});

test('a failed removal is said, the webhook stays', async () => {
    const { component, asked } = page();
    await component.load();
    component.engineHooksS.permanentDelete = () => ({ toPromise: async () => { throw new Error('refused'); } });
    component.remove(HOOK);
    await asked.confirms[0].accept();
    assert.deepEqual(asked.errors, ['not removed']);
    assert.equal(component.hooks.length, 1);
    assert.equal(component.loading.list, false);
});

test('the dialog gives a new webhook three random values, and a saved one keeps its secret', () => {
    const made = [];
    const controls = {};
    const control = name => (controls[name] ||= {
        value: null, setValidators() {}, updateValueAndValidity() {},
    });
    const form = {
        reset() { for (const name of Object.keys(controls)) controls[name].value = null; },
        patchValue(values) { for (const [name, value] of Object.entries(values)) control(name).value = value; },
        get: control,
    };
    const generalS = { getRandomStringWithCapitals: length => { made.push(length); return `random${made.length}`; } };
    const component = new EngineHookFormC({}, {}, generalS, { getUserPath: () => 'calmhome' }, {}, {});
    component.form = form;
    global.$ = () => ({ modal: () => undefined });
    component.showModal({}, 'ADD', () => undefined);
    assert.deepEqual(made, [32, 32, 32]);
    assert.equal(controls.hookUrl.value, 'random1');
    assert.equal(controls.allowDowngrade.value, true);
    assert.equal(component.showSecretField, true);
    assert.equal(component.address, 'https://server.example/api/sites/engine-update/calmhome/random1');
    component.showModal({ _id: 'h1', name: 'x', hookUrl: 'y', allowDowngrade: false, allowedIPs: [{ _id: 'a', hookAllowedIP: '1.1.1.1' }] }, 'EDIT', () => undefined);
    assert.equal(component.showSecretField, false, 'a saved secret can only be replaced');
    assert.equal(controls.allowDowngrade.value, false);
    assert.equal(component.allowedIPs.length, 1);
    delete global.$;
});

test('the templates read, and the section says the webhooks stay out of git', async () => {
    const { parseTemplate } = await import('@angular/compiler');
    for (const name of ['engine-hooks.c.html', 'engine-hook-form.c.html']) {
        const file = path.join(FOLDER, name);
        const template = fs.readFileSync(file, 'utf8');
        assert.deepEqual(parseTemplate(template, file).errors || [], [], name);
        assert.ok(template.includes('Git does not commit, pull or push it.'), name);
    }
});

test('the API user dialog has no password and no switch : it asks for the key of the secret', async () => {
    const { parseTemplate } = await import('@angular/compiler');
    const folder = path.join(__dirname, '../../src/app/modules/permissions/api-user-m/api-user/api-user-form');
    const template = fs.readFileSync(path.join(folder, 'api-user-form.c.html'), 'utf8');
    assert.deepEqual(parseTemplate(template, 'api-user-form.c.html').errors || [], []);
    assert.ok(!template.includes('formControlName="password"'));
    assert.ok(!template.includes('enablePasswordPath'));
    assert.ok(!template.includes('Enable Password From Secret Path'));
    assert.ok(template.includes('formControlName="apiUserPasswordPath"'));
    const code = fs.readFileSync(path.join(folder, 'api-user-form.c.ts'), 'utf8');
    assert.match(code, /apiUserPasswordPath: <any>\[null, \[Validators\.required\]\]/);
    assert.ok(!/password: <any>/.test(code));
});

test('the page of the security report has no switch for commits : the backend commits nothing', () => {
    const folder = path.join(__dirname, '../../src/app/modules/permissions/security-report/security-report-page');
    const template = fs.readFileSync(path.join(folder, 'security-report-page.c.html'), 'utf8');
    const code = fs.readFileSync(path.join(folder, 'security-report-page.c.ts'), 'utf8');
    for (const text of [template, code]) {
        assert.ok(!text.includes('autoCommit'));
        assert.ok(!text.includes('st.commit'));
    }
});
