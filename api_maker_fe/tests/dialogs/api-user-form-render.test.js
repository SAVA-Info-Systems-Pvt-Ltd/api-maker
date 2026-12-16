/* eslint-disable */
// The dialog of an API user (src/app/modules/permissions/api-user-m/api-user/api-user-form) drawn by Angular itself : its
// real template with the real dropdown and switches of PrimeNG, in jsdom ; the services are stand-ins. What is checked is
// what the person sees and what is sent : no password to type, no switch for it, a key of the default secret required.
//
//   node --test tests/dialogs/api-user-form-render.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const { angular, modules, load, settle, text } = require('../render/angular');

const KEYS = [
    { name: 'common.apiUserPasswords.default', value: 'common.apiUserPasswords.default' },
    { name: 'common.apiUserPasswords.mobile', value: 'common.apiUserPasswords.mobile' },
];
const FOLDER = 'src/app/modules/permissions/api-user-m/api-user/api-user-form';

let testing, found, stands, ApiUserFormC, EFormMode, EFormAction, declared, core;
let current = null;

test.afterEach(() => {
    current?.fixture.destroy();
    current = null;
});

test.before(async () => {
    ({ testing, core } = await angular().then(async (started) => ({ ...started, core: await import('@angular/core') })));
    found = await modules(
        '@angular/platform-browser/animations', 'primeng/dropdown', 'primeng/inputswitch', 'primeng/progressspinner', 'primeng/tooltip',
    );
    stands = {
        ApiUserS: class ApiUserS {},
        NotificationCS: class NotificationCS {},
        GeneralCS: class GeneralCS {},
        InstanceS: class InstanceS {},
        EventCenterS: class EventCenterS {},
        SecretS: class SecretS {},
        ConstantsS: class ConstantsS {},
        AuthCS: class AuthCS {},
    };
    const dialog = load(`${FOLDER}/api-user-form.c.ts`, found, {
        'src/app/services/models/api-user.s': { ApiUserS: stands.ApiUserS },
        'common/app/services/notification-c.s': { NotificationCS: stands.NotificationCS },
        'common/app/services/general-c.s': { GeneralCS: stands.GeneralCS },
        '../../../../../services/models/instance.s': { InstanceS: stands.InstanceS },
        '../../../../../services/utils/event-center.s': { EventCenterS: stands.EventCenterS },
        '../../../../../services/models/secret.s': { SecretS: stands.SecretS },
        'src/app/services/utils/constants.s': { ConstantsS: stands.ConstantsS },
        '../../../../../../../common/app/services/auth-c.s': { AuthCS: stands.AuthCS },
    });
    ApiUserFormC = dialog.ApiUserFormC;
    ({ EFormMode } = load('common/app/enums/EFormMode.ts', found));
    ({ EFormAction } = load('common/app/enums/EFormAction.ts', found));
    const { DlgStatusC } = load('common/app/components/dlg-status/dlg-status.c.ts', found);
    const { Component, Input } = core;
    class GitHistoryStand {}
    Reflect.decorate([Input(), Reflect.metadata('design:type', Object)], GitHistoryStand.prototype, 'gitSyncType');
    Reflect.decorate([Input(), Reflect.metadata('design:type', Object)], GitHistoryStand.prototype, 'itemId');
    Reflect.decorate([Input(), Reflect.metadata('design:type', Object)], GitHistoryStand.prototype, 'name');
    const Stand = Reflect.decorate([Component({ selector: 'app-git-history-btn', template: '' })], GitHistoryStand);
    global.$ = () => ({ modal() {} });
    declared = {
        imports: [
            found['@angular/common'].CommonModule, found['@angular/forms'].ReactiveFormsModule, found['@angular/platform-browser/animations'].NoopAnimationsModule,
            found['primeng/dropdown'].DropdownModule, found['primeng/inputswitch'].InputSwitchModule,
            found['primeng/progressspinner'].ProgressSpinnerModule, found['primeng/tooltip'].TooltipModule,
        ],
        declarations: [ApiUserFormC, DlgStatusC, Stand],
    };
});

/** The dialog with stand-in services, opened in a mode : `stored` is what the server holds for the API user. */
async function dialog(mode, action, stored = {}, answers = {}) {
    const sent = { posts: [], puts: [], errors: [], successes: [], events: [] };
    const answer = (value) => ({ toPromise: () => (value instanceof Error ? Promise.reject(value) : Promise.resolve({ success: true, data: value })) });
    const apiUserS = {
        post: (body) => { sent.posts.push(body); return answer(answers.save ?? { _id: 'new' }); },
        put: (id, body) => { sent.puts.push([id, body]); return answer(answers.save ?? { _id: id }); },
        getById: () => answer(stored),
    };
    const notes = {
        showError: (message) => sent.errors.push(message), showSuccess: (message) => sent.successes.push(message),
        showErrorFromResponse: (response, message) => sent.errors.push(message),
    };
    const { EventEmitter } = core;
    const channel = new EventEmitter();
    channel.subscribe((event) => sent.events.push(event?.action));
    testing.TestBed.resetTestingModule();
    testing.TestBed.configureTestingModule({
        ...declared,
        providers: [
            { provide: stands.ApiUserS, useValue: apiUserS },
            { provide: stands.NotificationCS, useValue: notes },
            { provide: stands.GeneralCS, useValue: { unsubscribe: () => undefined, getRandomStringWithCapitals: () => 'random' } },
            { provide: stands.InstanceS, useValue: { getConnectionStringSecret: () => answer(KEYS) } },
            { provide: stands.EventCenterS, useValue: { headerC: { dataSecretForm: { eventChannel: new EventEmitter() } } } },
            { provide: stands.SecretS, useValue: {} },
            { provide: stands.ConstantsS, useValue: { apiUser: { passwordError: 'Please select the password path', addSuccess: 'added', editSuccess: 'saved' } } },
            { provide: stands.AuthCS, useValue: { getUserId: () => 'u1', getUserPath: () => 'calmhome' } },
        ],
    });
    const fixture = testing.TestBed.createComponent(ApiUserFormC);
    const component = fixture.componentInstance;
    component.data = { eventChannel: channel, formData: { _id: stored._id, name: stored.name }, mode };
    await settle(fixture);
    channel.emit({ action });
    await settle(fixture);
    const page = fixture.nativeElement;
    current = { fixture, component, page, sent };
    return current;
}

/** Fills the name and the username as a person types them. */
function typeNames({ component, fixture }) {
    component.form.patchValue({ name: 'Mobile app', username: 'mobile_app' });
    fixture.detectChanges();
}

const saveButton = (page) => [...page.querySelectorAll('.modal-footer button')].find((button) => /Save User|Update User/.test(text(button)));

test('nothing in the dialog asks for a password : no field, no switch for it', async () => {
    const { page, component } = await dialog(EFormMode.ADD, EFormAction.OPEN_FORM_IN_ADD_MODE);
    assert.equal(page.querySelectorAll('input[type="password"]').length, 0);
    assert.equal(page.querySelector('[formcontrolname="password"]'), null);
    assert.ok(!text(page).includes('Enable Password From Secret Path'));
    assert.equal(component.form.get('password'), null);
    assert.equal(component.form.get('enablePasswordPath'), null);
    assert.ok(text(page).includes('Password Path'));
    assert.ok(text(page).includes('does not travel with Git'));
    // The keys of the default secret are what can be chosen.
    assert.deepEqual(component.connectionStringSecrets, KEYS);
    assert.ok(page.querySelector('p-dropdown[formcontrolname="apiUserPasswordPath"]'));
});

test('without a key of the secret it can not be saved : the button stays off, and a forced save sends nothing', async () => {
    const { page, component, fixture, sent } = await dialog(EFormMode.ADD, EFormAction.OPEN_FORM_IN_ADD_MODE);
    typeNames(current);
    assert.equal(component.form.valid, false);
    assert.equal(saveButton(page).disabled, true);
    assert.ok(text(page).includes('Password Path'), 'the footer names what is missing');

    await component.save();
    assert.deepEqual(sent.posts, []);
    assert.deepEqual(sent.errors, ['Please select the password path']);
    assert.equal(component.loading.form, false);

    component.form.patchValue({ apiUserPasswordPath: KEYS[1].value });
    fixture.detectChanges();
    assert.equal(component.form.valid, true);
    assert.equal(saveButton(page).disabled, false);
});

test('a new API user is sent with its key and for its account : never a password', async () => {
    const { component, sent } = await dialog(EFormMode.ADD, EFormAction.OPEN_FORM_IN_ADD_MODE);
    typeNames(current);
    component.form.patchValue({ apiUserPasswordPath: KEYS[0].value });
    await component.save();
    assert.equal(sent.posts.length, 1);
    const body = sent.posts[0];
    assert.equal(body.name, 'Mobile app');
    assert.equal(body.username, 'mobile_app');
    assert.equal(body.apiUserPasswordPath, KEYS[0].value);
    assert.equal(body.user, 'u1');
    assert.ok(!('password' in body), JSON.stringify(body));
    assert.ok(!('enablePasswordPath' in body), JSON.stringify(body));
    assert.deepEqual(sent.successes, ['added']);
    assert.ok(sent.events.includes(EFormAction.SAVED));
});

test('an API user with a key opens with it, no warning, and is saved by its id', async () => {
    const stored = { _id: 'a1', name: 'Mobile app', username: 'mobile_app', apiUserPasswordPath: KEYS[1].value };
    const { page, component, sent } = await dialog(EFormMode.EDIT, EFormAction.OPEN_FORM_IN_EDIT_MODE, stored);
    assert.equal(component.holdsOldPassword, false);
    assert.ok(!text(page).includes('typed earlier'));
    assert.equal(component.form.get('apiUserPasswordPath').value, KEYS[1].value);
    await component.save();
    assert.equal(sent.puts.length, 1);
    assert.equal(sent.puts[0][0], 'a1');
    assert.ok(!('password' in sent.puts[0][1]));
    assert.deepEqual(sent.successes, ['saved']);
    assert.ok(sent.events.includes(EFormAction.UPDATED));
});

test('an API user made before keys says so : it needs one to be saved, and the warning goes when it is opened again with one', async () => {
    const stored = { _id: 'a2', name: 'Old app', username: 'old_app', enablePasswordPath: false };
    const { page, component, fixture, sent } = await dialog(EFormMode.EDIT, EFormAction.OPEN_FORM_IN_EDIT_MODE, stored);
    assert.equal(component.holdsOldPassword, true);
    assert.ok(text(page).includes('typed earlier'), text(page));
    assert.equal(saveButton(page).disabled, true);
    await component.save();
    assert.deepEqual(sent.puts, []);

    component.form.patchValue({ apiUserPasswordPath: KEYS[0].value });
    fixture.detectChanges();
    await component.save();
    assert.equal(sent.puts[0][1].apiUserPasswordPath, KEYS[0].value);
});

test('seen without editing : everything off, no button to save', async () => {
    const stored = { _id: 'a3', name: 'Mobile app', username: 'mobile_app', apiUserPasswordPath: KEYS[0].value };
    const { page, component } = await dialog(EFormMode.VIEW, EFormAction.OPEN_FORM_IN_VIEW_MODE, stored);
    assert.equal(component.form.disabled, true);
    assert.equal(saveButton(page), undefined);
});

test('what the server refuses is said, the dialog stays and is not left waiting', async () => {
    const { component, sent } = await dialog(EFormMode.ADD, EFormAction.OPEN_FORM_IN_ADD_MODE, {}, { save: new Error('refused') });
    typeNames(current);
    component.form.patchValue({ apiUserPasswordPath: KEYS[0].value });
    await component.save();
    assert.deepEqual(sent.errors, ['Unable to save user info.']);
    assert.deepEqual(sent.successes, []);
    assert.equal(component.loading.form, false);
    assert.ok(!sent.events.includes(EFormAction.SAVED));
});
