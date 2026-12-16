/* eslint-disable */
// The login page (src/app/modules/auth/login) drawn by Angular itself, in jsdom : a sign in with the first password of a
// server made from an image of API Maker shows the card that asks for the person's own password in place of the form,
// and saves it with the token of the first one. The services are stand-ins which keep what they were asked.
//
//   node --test tests/login/first-password-render.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const { angular, modules, load, settle, words } = require('../render/angular');

let testing;
let found;
let LoginC;
let declared;
let current = null;

test.afterEach(() => {
    current?.fixture.destroy();
    current = null;
});

test.before(async () => {
    ({ testing } = await angular());
    found = await modules('@angular/platform-browser', '@angular/platform-browser/animations', 'primeng/tooltip', 'primeng/progressspinner');
    const named = (name) => ({ [name]: class {} }[name]);
    const stand = {
        'src/app/services/models/user.s': { UserS: named('UserS') },
        'common/app/services/notification-c.s': { NotificationCS: named('NotificationCS') },
        'common/app/services/general-c.s': { GeneralCS: named('GeneralCS') },
        '@angular/router': { ActivatedRoute: named('ActivatedRoute'), Router: named('Router') },
        'src/app/services/utils/navigation.s': { NavigationS: named('NavigationS') },
        '../../../../../common/app/services/auth-c.s': { AuthCS: named('AuthCS'), SIGNED_OUT_NOTICE: 'amSignedOutNotice' },
        '../../../../environments/environment': { environment: { VERSION: 'v4.6.0' } },
        '../../../../../common/app/services/theme-c.s': { ThemeCS: named('ThemeCS') },
        'src/app/services/models/mfa.s': { MfaS: named('MfaS') },
    };
    ({ LoginC } = load('src/app/modules/auth/login/login.c.ts', found, stand));
    declared = {
        imports: [
            found['@angular/common'].CommonModule, found['@angular/forms'].FormsModule, found['@angular/forms'].ReactiveFormsModule,
            found['@angular/platform-browser/animations'].NoopAnimationsModule, found['primeng/tooltip'].TooltipModule,
            found['primeng/progressspinner'].ProgressSpinnerModule,
        ],
        declarations: [LoginC],
    };
});

const FIRST = { _id: 'u1', email: 'admin@admin.com', userType: 'ADMIN', mustChangePassword: true, accessToken: 'ACCESS', refreshToken: 'REFRESH' };

/** Draws the login page ; `signIn` : what the sign in answers. */
async function draw(signIn) {
    const asked = [];
    const tokens = { access: '', refresh: '' };
    const userS = {
        getCaptcha: async () => ({ off: true }),
        login: async (email, password) => { asked.push(['login', email, password]); return signIn; },
        put: (id, body, query) => {
            asked.push(['put', id, body, query, tokens.access]);
            return { toPromise: async () => ({ success: true, data: { _id: id } }) };
        },
        signOut: async (refreshToken) => asked.push(['signOut', refreshToken]),
        getUserInfo: async (id) => { asked.push(['getUserInfo', id]); return { _id: id, userType: 'ADMIN' }; },
        loadSettings: async () => asked.push(['loadSettings']),
    };
    const services = {
        UserS: userS,
        GeneralCS: { setNewTitle: (title) => asked.push(['title', title]), unsubscribe() {} },
        NotificationCS: {
            showSuccess: (text) => asked.push(['success', text]),
            showError: (text) => asked.push(['error', text]),
            showErrorFromResponse: (e, fallback) => asked.push(['error', fallback]),
        },
        ActivatedRoute: { data: { subscribe: (next) => { next({ mode: 'LOGIN' }); return { unsubscribe() {} }; } } },
        Router: {},
        AuthCS: {
            setAccessToken: (token) => { tokens.access = token; },
            setRefreshToken: (token) => { tokens.refresh = token; },
            setUserToLocalStorage: (user) => asked.push(['stored', user._id]),
            logout: (notice) => asked.push(['logout', notice]),
        },
        NavigationS: { gotoDashboard: () => asked.push(['dashboard']) },
        ThemeCS: { theme: { value: 'DARK' }, setTheme() {} },
        MfaS: {},
    };
    const types = Reflect.getMetadata('design:paramtypes', LoginC);
    const providers = types.filter((type) => services[type.name]).map((type) => ({ provide: type, useValue: services[type.name] }));
    testing.TestBed.resetTestingModule();
    testing.TestBed.configureTestingModule({ ...declared, providers });
    const fixture = testing.TestBed.createComponent(LoginC);
    current = { fixture };
    fixture.detectChanges();
    await settle(fixture);
    const page = fixture.nativeElement;
    const $ = (selector) => page.querySelector(selector);
    const type = async (selector, value) => {
        const input = $(selector);
        assert.ok(input, `nothing at ${selector}`);
        input.value = value;
        input.dispatchEvent(new Event('input'));
        await settle(fixture);
    };
    const click = async (selector) => {
        const element = $(selector);
        assert.ok(element, `nothing at ${selector}`);
        element.click();
        await settle(fixture);
    };
    return { fixture, page, $, type, click, asked, tokens, component: fixture.componentInstance };
}

/** Signs in with the form of the page. */
async function signIn(drawn, password) {
    await drawn.type('#email', 'admin@admin.com');
    await drawn.type('input[name="password"]', password);
    await drawn.click('.login-submit-btn');
    await settle(drawn.fixture, 5);
}

test('the first password of the server : the card asks for the person\'s own password, the form is gone', async () => {
    const drawn = await draw({ ...FIRST });
    await signIn(drawn, 'i-0123456789abcdef0');
    assert.ok(drawn.$('[data-test="own-password"]'), 'the card');
    assert.equal(drawn.$('form'), null, 'the form of the sign in is gone');
    assert.match(words(drawn.$('.card-header')), /Choose Your Password/);
    assert.match(words(drawn.$('[data-test="first-password-intro"]')), /It works only once/);
    assert.match(words(drawn.$('[data-test="first-password-intro"]')), /admin@admin\.com/);
    assert.ok(!drawn.asked.some(([what]) => ['getUserInfo', 'stored', 'dashboard'].includes(what)), 'the panel is not opened');
    // Nothing to save yet : the button waits, the problem is said once something is typed.
    assert.equal(drawn.$('[data-test="own-password-save"]').disabled, true);
    await drawn.type('[data-test="own-password"]', 'i-0123456789abcdef0');
    assert.match(words(drawn.$('[data-test="own-password-problem"]')), /another password than the one you signed in with/);
    await drawn.type('[data-test="own-password"]', 'my own password');
    await drawn.type('[data-test="own-password-again"]', 'my own passwort');
    assert.match(words(drawn.$('[data-test="own-password-problem"]')), /not the same/);
    await drawn.type('[data-test="own-password-again"]', 'my own password');
    assert.equal(drawn.$('[data-test="own-password-problem"]'), null);
    assert.equal(drawn.$('[data-test="own-password-save"]').disabled, false);
    await drawn.click('[data-test="own-password-save"]');
    assert.deepEqual(drawn.asked.find(([what]) => what === 'put'), ['put', 'u1', { password: 'my own password' }, { select: '_id' }, 'ACCESS']);
    assert.deepEqual(drawn.asked.at(-1), ['logout', 'Your password is saved. Sign in with it.']);
});

test('back to sign in from the card : the form again, the session of the first password ended', async () => {
    const drawn = await draw({ ...FIRST });
    await signIn(drawn, 'i-0123456789abcdef0');
    await drawn.click('[data-test="own-password-cancel"]');
    assert.ok(drawn.$('form'), 'the form');
    assert.equal(drawn.$('[data-test="own-password"]'), null);
    assert.deepEqual(drawn.asked.find(([what]) => what === 'signOut'), ['signOut', 'REFRESH']);
});

test('a person with a password of its own : no card, the panel opens', async () => {
    const drawn = await draw({ ...FIRST, mustChangePassword: undefined });
    await signIn(drawn, 'my own password');
    assert.equal(drawn.$('[data-test="own-password"]'), null);
    assert.ok(drawn.asked.some(([what]) => what === 'dashboard'));
});
