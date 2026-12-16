/* eslint-disable */
// The dialog of an engine webhook (src/app/modules/utility/deploy-api-maker/engine-hooks/engine-hook-form) drawn by Angular
// itself : its real template and form with the real switches and table of PrimeNG, in jsdom ; the services are stand-ins.
//
//   node --test tests/deploy/engine-hook-form-render.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const { angular, modules, load, settle, text } = require('../render/angular');

const FOLDER = 'src/app/modules/utility/deploy-api-maker/engine-hooks';
const SAVED = {
    _id: 'h1', name: 'Release pipeline', hookUrl: 'release_hook', hookAccessToken: 'the_token', allowDowngrade: false, active: true, user: 'u1',
    allowedIPs: [{ _id: 'a', hookAllowedIP: '203.0.113.9' }, { _id: 'b', hookAllowedIP: '203.0.113.10' }],
};

let testing, found, stands, EngineHookFormC, EFormMode, declared, core;
let current = null;

test.afterEach(() => {
    current?.fixture.destroy();
    current = null;
});

test.before(async () => {
    ({ testing } = await angular());
    core = await import('@angular/core');
    found = await modules(
        '@angular/platform-browser/animations', 'primeng/inputswitch', 'primeng/progressspinner', 'primeng/table', 'primeng/tooltip',
    );
    stands = {
        NotificationCS: class NotificationCS {},
        GeneralCS: class GeneralCS {},
        AuthCS: class AuthCS {},
        ConstantsCS: class ConstantsCS {},
        EngineHooksS: class EngineHooksS {},
    };
    const dialog = load(`${FOLDER}/engine-hook-form.c.ts`, found, {
        '../../../../../../common/app/services/notification-c.s': { NotificationCS: stands.NotificationCS },
        '../../../../../../common/app/services/general-c.s': { GeneralCS: stands.GeneralCS },
        '../../../../../../common/app/services/auth-c.s': { AuthCS: stands.AuthCS },
        '../../../../../../common/app/services/constants-c.s': { ConstantsCS: stands.ConstantsCS },
        '../../../../services/models/engine-hooks.s': { EngineHooksS: stands.EngineHooksS },
        '../../../../../environments/environment': { environment: { BE_HOST_PORT: 'https://server.example' } },
    });
    EngineHookFormC = dialog.EngineHookFormC;
    ({ EFormMode } = load('common/app/enums/EFormMode.ts', found));
    const { DlgStatusC } = load('common/app/components/dlg-status/dlg-status.c.ts', found);
    const { Component } = core;
    const asked = [];
    class AddIpStand {
        showModal(answer) { asked.push(answer); AddIpStand.answer = answer; }
    }
    current = null;
    const Stand = Reflect.decorate([Component({ selector: 'app-add-ip-model', template: '' })], AddIpStand);
    stands.AddIp = Stand;
    declared = {
        imports: [
            found['@angular/common'].CommonModule, found['@angular/forms'].ReactiveFormsModule, found['@angular/platform-browser/animations'].NoopAnimationsModule,
            found['primeng/inputswitch'].InputSwitchModule, found['primeng/progressspinner'].ProgressSpinnerModule,
            found['primeng/table'].TableModule, found['primeng/tooltip'].TooltipModule,
        ],
        declarations: [EngineHookFormC, DlgStatusC, Stand],
    };
});

/** The dialog with stand-in services, closed : `open` shows it as the page does. */
async function dialog(answers = {}) {
    const sent = { posts: [], puts: [], errors: [], successes: [], saved: [], shown: [] };
    const answer = (value) => ({ toPromise: () => (value instanceof Error ? Promise.reject(value) : Promise.resolve({ success: true, data: value })) });
    global.$ = (selector) => ({ modal: (what) => sent.shown.push(`${selector} ${what}`) });
    let random = 0;
    testing.TestBed.resetTestingModule();
    testing.TestBed.configureTestingModule({
        ...declared,
        providers: [
            { provide: stands.NotificationCS, useValue: { showError: (m) => sent.errors.push(m), showSuccess: (m) => sent.successes.push(m), showErrorFromResponse: (r, m) => sent.errors.push(m) } },
            { provide: stands.GeneralCS, useValue: { getRandomStringWithCapitals: (length) => `Random_${++random}`.padEnd(length, 'x'), copyToClipboard: async () => answers.copied ?? true } },
            { provide: stands.AuthCS, useValue: { getUserId: () => 'u1', getUserPath: () => 'calmhome' } },
            { provide: stands.ConstantsCS, useValue: { engineHooks: { addSuccess: 'added', editSuccess: 'saved' } } },
            { provide: stands.EngineHooksS, useValue: {
                post: (body) => { sent.posts.push(body); return answer(answers.save ?? { _id: 'new' }); },
                put: (id, body) => { sent.puts.push([id, body]); return answer(answers.save ?? { _id: id }); },
            } },
        ],
    });
    const fixture = testing.TestBed.createComponent(EngineHookFormC);
    await settle(fixture);
    const component = fixture.componentInstance;
    current = {
        fixture, component, page: fixture.nativeElement, sent,
        open: async (hook, mode) => {
            component.showModal(hook, mode, (saved) => sent.saved.push(saved));
            await settle(fixture);
        },
    };
    return current;
}

const hook = (page, name) => page.querySelector(`[data-test="${name}"]`);

test('a new webhook starts with three random values, on, and its address follows the hook url', async () => {
    const { component, page, fixture, open, sent } = await dialog();
    await open({}, EFormMode.ADD);
    assert.ok(sent.shown.includes('#idEngineHookForm show'));
    const { hookUrl, hookAccessToken, hookSecret, allowDowngrade, active } = component.form.getRawValue();
    assert.equal(hookUrl.length, 32);
    assert.equal(hookAccessToken.length, 32);
    assert.equal(hookSecret.length, 32);
    assert.equal(new Set([hookUrl, hookAccessToken, hookSecret]).size, 3, 'three values, not one');
    assert.equal(allowDowngrade, true);
    assert.equal(active, true);
    assert.equal(component.form.valid, false, 'a name is what it needs');
    assert.ok(text(hook(page, 'engine-hook-address')).endsWith(`/api/sites/engine-update/calmhome/${hookUrl}`));

    component.form.patchValue({ hookUrl: 'release_pipeline' });
    fixture.detectChanges();
    assert.equal(text(hook(page, 'engine-hook-address')), 'https://server.example/api/sites/engine-update/calmhome/release_pipeline');
    assert.ok(text(page).includes('Git does not commit, pull or push it.'));
    assert.ok(text(page).includes('Copy it now'), 'the secret can not be read back');
});

test('a new webhook is sent with its secret, its addresses and its account, and the dialog closes', async () => {
    const { component, open, sent } = await dialog();
    await open({}, EFormMode.ADD);
    component.form.patchValue({ name: 'Release pipeline', hookUrl: 'release', hookAccessToken: 'token_1', hookSecret: 'the secret', allowDowngrade: false });
    component.allowedIPs = [{ _id: 'a', hookAllowedIP: '203.0.113.9' }];
    await component.save();
    assert.equal(sent.posts.length, 1);
    const body = sent.posts[0];
    assert.equal(body.user, 'u1');
    assert.equal(body.hookSecret, 'the secret');
    assert.equal(body.allowDowngrade, false);
    assert.deepEqual(body.allowedIPs, [{ _id: 'a', hookAllowedIP: '203.0.113.9' }]);
    assert.deepEqual(sent.successes, ['added']);
    assert.deepEqual(sent.saved, [true]);
    assert.ok(sent.shown.includes('#idEngineHookForm hide'));
    assert.equal(component.loading.form, false);
});

test('what can not be an address is not sent : the dialog says which field and why', async () => {
    const { component, page, fixture, open, sent } = await dialog();
    await open({}, EFormMode.ADD);
    component.form.patchValue({ name: 'A name', hookUrl: 'with spaces' });
    await component.save();
    fixture.detectChanges();
    assert.deepEqual(sent.posts, []);
    assert.equal(component.form.get('hookUrl').invalid, true);
    assert.equal(component.form.get('hookUrl').touched, true);
    assert.ok(text(page).includes('Letters, digits and _ only.'));

    for (const [name, value] of [['hookUrl', 'a/b'], ['hookUrl', '../x'], ['hookAccessToken', 'a-b'], ['hookAccessToken', 'a b']]) {
        component.form.patchValue({ hookUrl: 'fine', hookAccessToken: 'fine', [name]: value });
        assert.equal(component.form.get(name).invalid, true, `${name} : ${value}`);
    }
    component.form.patchValue({ hookUrl: 'Fine_1', hookAccessToken: 'Fine_2', name: '' });
    assert.equal(component.form.get('hookUrl').valid, true);
    assert.equal(component.form.get('name').invalid, true);
    await component.save();
    assert.deepEqual(sent.posts, [], 'no name');
});

test('a saved webhook shows no secret : it stays unless it is replaced', async () => {
    const { component, page, fixture, open, sent } = await dialog();
    await open(SAVED, EFormMode.EDIT);
    assert.equal(component.showSecretField, false);
    assert.equal(page.querySelector('input[name="hookSecret"]'), null);
    assert.ok(text(page).includes('Replace the secret'));
    assert.equal(component.form.get('allowDowngrade').value, false);
    assert.equal(component.allowedIPs.length, 2);
    assert.equal(component.form.valid, true, 'no secret is needed to edit');

    await component.save();
    assert.equal(sent.puts[0][0], 'h1');
    assert.ok(!('hookSecret' in sent.puts[0][1]), 'no secret in an edit which does not replace it');
    assert.deepEqual(sent.saved, [true]);
    assert.deepEqual(sent.successes, ['saved']);

    // Replaced : the field comes, and what is typed goes.
    await open(SAVED, EFormMode.EDIT);
    page.querySelector('a.dlg-link').click();
    fixture.detectChanges();
    assert.ok(page.querySelector('input[name="hookSecret"]'));
    component.form.patchValue({ hookSecret: 'a new secret' });
    await component.save();
    assert.equal(sent.puts[1][1].hookSecret, 'a new secret');
});

test('addresses are added and removed one by one, and the table follows', async () => {
    const { component, page, fixture, open } = await dialog();
    await open(SAVED, EFormMode.EDIT);
    assert.ok(text(page).includes('Only these callers are answered'));
    assert.ok(text(page).includes('203.0.113.10'));
    component.removeIP(SAVED.allowedIPs[1]);
    await settle(fixture);
    assert.ok(!text(page).includes('203.0.113.10'));
    assert.equal(SAVED.allowedIPs.length, 2, 'the row of the page is not changed before a save');

    component.addIP();
    stands.AddIp.answer(false, null);
    assert.equal(component.allowedIPs.length, 1, 'closed without adding');
    component.addIP();
    stands.AddIp.answer(true, { _id: 'c', hookAllowedIP: '198.51.100.4' });
    await settle(fixture);
    assert.ok(text(page).includes('198.51.100.4'));

    component.removeIP(SAVED.allowedIPs[0]);
    component.removeIP({ _id: 'c' });
    await settle(fixture);
    assert.ok(text(page).includes('Any caller with the token and the secret is answered'));
    assert.ok(text(page).includes('No allowed IP'));
});

test('what the server refuses is said, and the dialog stays with what was typed', async () => {
    const { component, open, sent } = await dialog({ save: new Error('refused') });
    await open({}, EFormMode.ADD);
    component.form.patchValue({ name: 'Release pipeline', hookUrl: 'release', hookAccessToken: 'token_1', hookSecret: 'the secret' });
    await component.save();
    assert.deepEqual(sent.errors, ['Unable to save the engine webhook.']);
    assert.deepEqual(sent.saved, []);
    assert.ok(!sent.shown.includes('#idEngineHookForm hide'));
    assert.equal(component.form.get('name').value, 'Release pipeline');
    assert.equal(component.loading.form, false);
});

test('opened again, a dialog holds nothing of the last webhook', async () => {
    const { component, open } = await dialog();
    await open(SAVED, EFormMode.EDIT);
    component.showSecret = true;
    await open({}, EFormMode.ADD);
    assert.notEqual(component.form.get('name').value, 'Release pipeline');
    assert.deepEqual(component.allowedIPs, []);
    assert.equal(component.showSecret, false);
    assert.equal(component.showSecretField, true);
});

test('the address is copied, and its button says so for a moment', async (t) => {
    const { component, open } = await dialog();
    await open({}, EFormMode.ADD);
    t.mock.timers.enable({ apis: ['setTimeout'] });
    await component.copyAddress();
    assert.equal(component.copied, true);
    t.mock.timers.tick(1500);
    assert.equal(component.copied, false);
});
