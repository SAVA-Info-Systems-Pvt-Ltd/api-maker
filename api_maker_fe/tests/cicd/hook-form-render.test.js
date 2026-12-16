/* eslint-disable */
// The dialog of a deployment hook (src/app/shared/c/deployment-hooks-form) drawn by Angular itself : its real template
// and form with the real switches and table of PrimeNG, in jsdom ; the services and the two small dialogs are
// stand-ins. A hook pulls the branch of this project : nothing else to choose.
//
//   node --test tests/cicd/hook-form-render.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const { angular, modules, load, settle, text, words } = require('../render/angular');

const FOLDER = 'src/app/shared/c/deployment-hooks-form';
const SAVED = {
    _id: 'h1', hookUrl: 'release_hook', hookAccessToken: 'the_token', active: true, user: 'u1',
    allowedIPs: [{ _id: 'a', hookAllowedIP: '203.0.113.9' }],
};

let testing, found, stands, DeploymentHooksFormC, EFormMode, declared, AddIpStand;
let current = null;

test.afterEach(() => {
    current?.fixture.destroy();
    current = null;
});

test.before(async () => {
    ({ testing } = await angular());
    found = await modules('@angular/platform-browser/animations', 'primeng/inputswitch', 'primeng/progressspinner', 'primeng/table', 'primeng/tooltip');
    const core = found['@angular/core'];
    stands = {
        NotificationCS: class NotificationCS {},
        GeneralCS: class GeneralCS {},
        AuthCS: class AuthCS {},
        ConstantsCS: class ConstantsCS {},
        EventCenterCS: class EventCenterCS {},
        DeploymentHooksS: class DeploymentHooksS {},
    };
    ({ DeploymentHooksFormC } = load(`${FOLDER}/deployment-hooks-form.c.ts`, found, {
        '../../../../../common/app/services/notification-c.s': { NotificationCS: stands.NotificationCS },
        '../../../../../common/app/services/general-c.s': { GeneralCS: stands.GeneralCS },
        '../../../../../common/app/services/auth-c.s': { AuthCS: stands.AuthCS },
        '../../../../../common/app/services/constants-c.s': { ConstantsCS: stands.ConstantsCS },
        '../../../../../common/app/services/event-center-c.s': { EventCenterCS: stands.EventCenterCS },
        '../../../services/models/deployment-hooks-s': { DeploymentHooksS: stands.DeploymentHooksS },
        '../../../../environments/environment': { environment: { BE_HOST_PORT: 'https://server.example' } },
        // The two small dialogs : the template draws stand-ins of them.
        './add-ip-model/add-ip-model.c': { AddIpModelC: class AddIpModelC {} },
        './hook-allowed-ip-model/recent-hits-from-ips-model.c': { RecentHitsFromIpsModelC: class RecentHitsFromIpsModelC {} },
    }));
    ({ EFormMode } = load('common/app/enums/EFormMode.ts', found));
    AddIpStand = class AddIpStand {
        showModal(answer) {
            AddIpStand.answer = answer;
        }
    };
    const AddIp = Reflect.decorate([core.Component({ selector: 'app-add-ip-model', template: '' })], AddIpStand);
    class HitsStand {
        showModal() {}
    }
    const Hits = Reflect.decorate([core.Component({ selector: 'app-hook-recent-hits-from-ips', template: '' })], HitsStand);
    declared = {
        imports: [
            found['@angular/common'].CommonModule, found['@angular/forms'].ReactiveFormsModule, found['@angular/platform-browser/animations'].NoopAnimationsModule,
            found['primeng/inputswitch'].InputSwitchModule, found['primeng/progressspinner'].ProgressSpinnerModule,
            found['primeng/table'].TableModule, found['primeng/tooltip'].TooltipModule,
        ],
        declarations: [DeploymentHooksFormC, AddIp, Hits],
    };
});

/** The dialog with stand-in services, closed : `open` shows it as the page does. */
async function dialog(answers = {}) {
    const sent = { posts: [], puts: [], errors: [], warnings: [], successes: [], saved: [], shown: [], copied: [] };
    const answer = (value) => ({ toPromise: () => (value instanceof Error ? new Promise((_, reject) => setTimeout(() => reject(value), 0)) : Promise.resolve({ success: true, data: value })) });
    global.$ = (selector) => ({
        modal: (what) => sent.shown.push(`${selector} ${what}`),
        ready: () => {},
        on: () => {},
    });
    let random = 0;
    testing.TestBed.resetTestingModule();
    testing.TestBed.configureTestingModule({
        ...declared,
        providers: [
            { provide: stands.NotificationCS, useValue: { showWarning: (m) => sent.warnings.push(m), showSuccess: (m) => sent.successes.push(m), showErrorFromResponse: (r, m) => sent.errors.push(m) } },
            { provide: stands.GeneralCS, useValue: { getRandomStringWithCapitals: (length) => `Random_${++random}`.padEnd(length, 'x'), copyToClipboard: async (value) => { sent.copied.push(value); return true; }, unsubscribe: () => {} } },
            { provide: stands.AuthCS, useValue: { getUserId: () => 'u1', getUserPath: () => 'calmhome' } },
            { provide: stands.ConstantsCS, useValue: { deploymentHooks: { addSuccess: 'added', editSuccess: 'saved' } } },
            { provide: stands.EventCenterCS, useValue: {} },
            { provide: stands.DeploymentHooksS, useValue: {
                post: (body) => { sent.posts.push(body); return answer(answers.save ?? { _id: 'new' }); },
                put: (id, body) => { sent.puts.push([id, body]); return answer(answers.save ?? { _id: id }); },
            } },
        ],
    });
    const fixture = testing.TestBed.createComponent(DeploymentHooksFormC);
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

const at = (page, name) => page.querySelector(`[data-test="${name}"]`);

test('a new hook starts with three random values, on, and pulls : there is nothing else for it to do', async () => {
    const { component, page, open, sent } = await dialog();
    await open({}, EFormMode.ADD);
    assert.ok(sent.shown.includes('#idDeploymentHookForm show'));
    const values = component.form.getRawValue();
    assert.deepEqual(Object.keys(values).sort(), ['active', 'hookAccessToken', 'hookSecret', 'hookUrl']);
    assert.equal(values.hookUrl.length, 32);
    assert.equal(new Set([values.hookUrl, values.hookAccessToken, values.hookSecret]).size, 3, 'three values, not one');
    assert.equal(values.active, true);
    assert.equal(at(page, 'hook-action'), null, 'no choice of what it does');
    assert.match(words(page), /pulls a branch of this project into this server, and runs its new migration scripts/);
    assert.ok(!/pipeline to run|Runs a pipeline/i.test(words(page)));
    assert.ok(text(page).includes('Copy it now'), 'the secret can not be read back');
});

test('the address a call gets, and how each Git host calls it, follow the hook url and its token', async () => {
    const { component, page, fixture, open } = await dialog();
    await open({}, EFormMode.ADD);
    component.form.patchValue({ hookUrl: 'release_hook', hookAccessToken: 'the_token' });
    fixture.detectChanges();
    assert.equal(component.finalUrl, 'https://server.example/api/sites/deploy/calmhome/release_hook?token=the_token&branch=DEPLOY_FROM_BRANCH&secret=YOUR_SECRET_VALUE');
    assert.ok(text(page).includes(component.finalUrl));
    // The guides of the Git hosts are always there : a pull hook takes the pushes of a Git host.
    const guides = at(page, 'hook-guides');
    assert.ok(guides, 'the guides of the Git hosts');
    assert.ok(at(page, 'hook-guide-github') && at(page, 'hook-guide-gitlab') && at(page, 'hook-guide-other'));
    const steps = words(at(page, 'hook-guide-steps'));
    assert.ok(steps.includes('https://server.example/api/sites/deploy/calmhome/release_hook?token=the_token'), steps);
    assert.ok(!steps.includes('YOUR_SECRET_VALUE'), 'GitHub gets the secret in its own field');
    at(page, 'hook-guide-gitlab').click();
    fixture.detectChanges();
    assert.match(words(at(page, 'hook-guide-steps')), /Secret token : the secret of this hook/);

    await component.copyFinalUrl();
    assert.deepEqual(current.sent.copied, [component.finalUrl]);
    assert.equal(component.copied, true);
});

test('a new hook is sent with its secret, its addresses and its account, and nothing about a pipeline', async () => {
    const { component, open, sent } = await dialog();
    await open({}, EFormMode.ADD);
    component.form.patchValue({ hookUrl: 'release', hookAccessToken: 'token_1', hookSecret: 'the secret' });
    component.allowedIPs = [{ _id: 'a', hookAllowedIP: '203.0.113.9' }];
    await component.save();
    assert.equal(sent.posts.length, 1);
    const body = sent.posts[0];
    assert.deepEqual(Object.keys(body).sort(), ['active', 'allowedIPs', 'hookAccessToken', 'hookSecret', 'hookUrl', 'user']);
    assert.equal(body.user, 'u1');
    assert.equal(body.hookSecret, 'the secret');
    assert.deepEqual(body.allowedIPs, [{ _id: 'a', hookAllowedIP: '203.0.113.9' }]);
    assert.deepEqual(sent.successes, ['added']);
    assert.deepEqual(sent.saved, [true]);
    assert.ok(sent.shown.includes('#idDeploymentHookForm hide'));
});

test('what can not be an address is not sent, and a saved hook keeps its secret unless it is replaced', async () => {
    const { component, open, sent } = await dialog();
    await open({}, EFormMode.ADD);
    component.form.patchValue({ hookUrl: 'with spaces' });
    await component.save();
    assert.deepEqual(sent.posts, []);
    assert.deepEqual(sent.warnings, ['Hook URL and access token take letters, digits and _ only.']);

    await open(SAVED, EFormMode.EDIT);
    assert.equal(component.showPassField, false);
    assert.equal(component.allowedIPs.length, 1);
    await component.save();
    assert.equal(sent.puts[0][0], 'h1');
    assert.ok(!('hookSecret' in sent.puts[0][1]), 'no secret in an edit which does not replace it');
    assert.deepEqual(sent.successes, ['saved']);
});

test('an address is added from its small dialog, and a failed save leaves the dialog open', async () => {
    const { component, open, sent } = await dialog({ save: new Error('refused') });
    await open({}, EFormMode.ADD);
    component.addIP();
    AddIpStand.answer(true, { _id: 'n', hookAllowedIP: '198.51.100.4' });
    assert.deepEqual(component.allowedIPs, [{ _id: 'n', hookAllowedIP: '198.51.100.4' }]);
    component.removeIP(null, component.allowedIPs[0]);
    assert.deepEqual(component.allowedIPs, []);
    await component.save();
    assert.deepEqual(sent.errors, ['Unable to save data.']);
    assert.deepEqual(sent.saved, [false]);
    assert.ok(!sent.shown.includes('#idDeploymentHookForm hide'), 'what was typed can be corrected');
});
