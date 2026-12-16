/* eslint-disable */
// The first password of a default user (named by a file of the settings of the server) works once :
// the sign in says so (mustChangePassword), and the login page asks for the person's own password before the panel
// opens (src/app/modules/auth/login/login.c.ts). The engine refuses that token anything else : the name of the mark and
// the request the page makes are the ones it takes.
//
//   node --test tests/login/first-password.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { load, ROOT } = require('../support/loader');

const login = load('src/app/modules/auth/login/login.c.ts', {
    'src/app/enums/shared/EUserType': { EUserType: { ADMIN: 'ADMIN', DEVELOPER: 'DEVELOPER', ROOT: 'ROOT' } },
    'src/app/enums/shared/EMfa': { EMfaMethod: {}, EMfaStage: {} },
    '@angular/forms': { Validators: { required: () => null, email: () => null, minLength: () => () => null, maxLength: () => () => null } },
});

/** A field of the form of the page. */
function control(value = '') {
    return { value, setValue(next) { this.value = next; }, setValidators() {}, updateValueAndValidity() {} };
}

/** The login page, with what it calls written down. */
function page({ putFails = null } = {}) {
    const said = [];
    const tokens = { access: '', refresh: '' };
    const userS = {
        put(id, body, query) {
            said.push(['put', id, body, query, tokens.access]);
            return { toPromise: async () => { if (putFails) throw putFails; return { success: true, data: { _id: id } }; } };
        },
        async signOut(refreshToken) { said.push(['signOut', refreshToken]); },
        async getUserInfo(id) { said.push(['getUserInfo', id]); return { _id: id, userType: 'ADMIN' }; },
        async loadSettings() { said.push(['loadSettings']); },
        async getCaptcha() { return { off: true }; },
    };
    const authCS = {
        setAccessToken(token) { tokens.access = token; },
        setRefreshToken(token) { tokens.refresh = token; },
        setUserToLocalStorage(user) { said.push(['stored', user._id]); },
        logout(notice) { said.push(['logout', notice]); },
    };
    const ns = {
        showError(text) { said.push(['error', text]); },
        showSuccess(text) { said.push(['success', text]); },
        showErrorFromResponse(e, fallback) { said.push(['error', e?.errors?.[0]?.message || fallback]); },
    };
    const generalS = { setNewTitle(title) { said.push(['title', title]); }, unsubscribe() {} };
    const navigationS = { gotoDashboard() { said.push(['dashboard']); } };
    const component = new login.LoginC({}, userS, generalS, ns, {}, {}, authCS, navigationS, { theme: { value: 'LIGHT' } }, {}, {});
    component.form = { get: (name) => component.fields[name] };
    component.fields = { password: control('i-0123456789abcdef0'), captcha: control('abc123'), email: control('admin@admin.com') };
    return { component, said, tokens };
}

const FIRST = { _id: 'u1', email: 'admin@admin.com', userType: 'ADMIN', mustChangePassword: true, accessToken: 'ACCESS', refreshToken: 'REFRESH' };

test('a sign in with the first password asks for the person\'s own password : the panel does not open', async () => {
    const { component, said } = page();
    await component.completeLogin({ ...FIRST });
    assert.equal(component.firstPasswordUser._id, 'u1');
    assert.deepEqual(said, [['title', 'Choose your password']]);
    // Nothing of the panel was asked with that token, nothing kept.
    assert.ok(!said.some(([what]) => ['getUserInfo', 'loadSettings', 'stored', 'dashboard', 'success'].includes(what)));
});

test('a sign in of a person who has its own password opens the panel as before', async () => {
    const { component, said } = page();
    await component.completeLogin({ ...FIRST, mustChangePassword: undefined });
    assert.equal(component.firstPasswordUser, null);
    assert.deepEqual(said.map(([what]) => what), ['success', 'getUserInfo', 'stored', 'loadSettings', 'dashboard']);
});

test('the password typed : long enough, not the first one, the same twice', async () => {
    const { component } = page();
    await component.completeLogin({ ...FIRST });
    const problem = (password, again = password) => {
        component.ownPassword = password;
        component.ownPasswordAgain = again;
        return component.ownPasswordProblem;
    };
    assert.equal(problem(''), 'Your password needs 8 characters or more.');
    assert.equal(problem('short'), 'Your password needs 8 characters or more.');
    assert.equal(problem('x'.repeat(41)), 'Your password can have 40 characters at most.');
    assert.equal(problem('i-0123456789abcdef0'), 'Choose another password than the one you signed in with.');
    assert.equal(problem('my own password', 'my own passwort'), 'The two passwords are not the same.');
    assert.equal(problem('my own password'), '');
});

test('the own password is saved with the token of the first one, then the panel signs out to sign in with it', async () => {
    const { component, said, tokens } = page();
    await component.completeLogin({ ...FIRST });
    component.ownPassword = component.ownPasswordAgain = 'my own password';
    await component.saveOwnPassword();
    const put = said.find(([what]) => what === 'put');
    assert.deepEqual(put, ['put', 'u1', { password: 'my own password' }, { select: '_id' }, 'ACCESS'], 'its own id, the password alone');
    assert.deepEqual(said.at(-1), ['logout', login.OWN_PASSWORD_SAVED]);
    assert.equal(tokens.refresh, 'REFRESH');
    assert.equal(component.loading.form, false);
});

test('a password the server refuses : said, the tokens dropped, the card stays', async () => {
    const refusal = { error: { errors: [{ message: 'Please choose a password other than the one you signed in with : it works once.' }] } };
    const { component, said, tokens } = page({ putFails: refusal });
    await component.completeLogin({ ...FIRST });
    component.ownPassword = component.ownPasswordAgain = 'my own password';
    await component.saveOwnPassword();
    assert.deepEqual(said.at(-1), ['error', 'Please choose a password other than the one you signed in with : it works once.']);
    assert.deepEqual(tokens, { access: '', refresh: '' });
    assert.equal(component.firstPasswordUser._id, 'u1');
    assert.ok(!said.some(([what]) => what === 'logout'));
});

test('a password with a problem is not sent', async () => {
    const { component, said } = page();
    await component.completeLogin({ ...FIRST });
    component.ownPassword = component.ownPasswordAgain = 'short';
    await component.saveOwnPassword();
    assert.ok(!said.some(([what]) => what === 'put'));
    assert.deepEqual(said.at(-1), ['error', 'Your password needs 8 characters or more.']);
});

test('back to sign in : the session of the first password ends, the form is empty again', async () => {
    const { component, said } = page();
    await component.completeLogin({ ...FIRST });
    component.ownPassword = 'typed';
    await component.cancelFirstPassword();
    assert.equal(component.firstPasswordUser, null);
    assert.equal(component.ownPassword, '');
    assert.deepEqual(said.find(([what]) => what === 'signOut'), ['signOut', 'REFRESH']);
    assert.equal(component.fields.password.value, '');
    assert.equal(component.fields.captcha.value, '');
});

test('the page shows the card instead of the form, with what it needs', () => {
    const html = fs.readFileSync(path.join(ROOT, 'src/app/modules/auth/login/login.c.html'), 'utf8');
    assert.match(html, /<ng-container \*ngIf="firstPasswordUser">/);
    assert.match(html, /<form [^>]*\*ngIf="!mfaChallenge && !issuedRecoveryCodes && !firstPasswordUser"/);
    for (const name of ['own-password', 'own-password-again', 'own-password-save', 'own-password-cancel']) {
        assert.ok(html.includes(`data-test="${name}"`), name);
    }
});

