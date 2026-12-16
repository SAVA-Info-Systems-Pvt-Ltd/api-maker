/* eslint-disable */
// The page Active Sessions (src/app/modules/accounts/active-sessions/active-sessions-c) drawn by Angular itself : its
// real template with the real tables, dropdowns and tooltips of PrimeNG, in jsdom. The service is a stand-in which
// answers what a test gives it, and keeps what it was asked.
//
//   node --test tests/active-sessions/active-sessions-render.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const { angular, modules, load, words } = require('../render/angular');

let testing;
let found;
let ActiveSessionsC;
let declared;
let stands;
let current = null;

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const NOW = Date.now();

test.afterEach(() => {
    current?.fixture.destroy();
    current = null;
});

test.before(async () => {
    ({ testing } = await angular());
    global.ResizeObserver = class ResizeObserver { observe() {} unobserve() {} disconnect() {} };
    document.defaultView.matchMedia = document.defaultView.matchMedia || (() => ({ matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {} }));
    found = await modules(
        '@angular/platform-browser/animations', 'primeng/api', 'primeng/table', 'primeng/dropdown', 'primeng/progressspinner', 'primeng/tooltip',
    );
    stands = {
        UserSessionsS: class UserSessionsS {},
        NotificationCS: class NotificationCS {},
        GeneralCS: class GeneralCS {},
        AuthCS: class AuthCS {},
    };
    ({ ActiveSessionsC } = load('src/app/modules/accounts/active-sessions/active-sessions-c/active-sessions.c.ts', found, {
        '../../../../services/models/user-sessions.s': { UserSessionsS: stands.UserSessionsS },
        'common/app/services/notification-c.s': { NotificationCS: stands.NotificationCS },
        'common/app/services/general-c.s': { GeneralCS: stands.GeneralCS },
        'common/app/services/auth-c.s': { AuthCS: stands.AuthCS },
    }));
    declared = {
        imports: [
            found['@angular/common'].CommonModule, found['@angular/forms'].FormsModule, found['@angular/platform-browser/animations'].NoopAnimationsModule,
            found['primeng/table'].TableModule, found['primeng/dropdown'].DropdownModule, found['primeng/progressspinner'].ProgressSpinnerModule,
            found['primeng/tooltip'].TooltipModule,
        ],
        declarations: [ActiveSessionsC],
    };
});

function session(more = {}) {
    return {
        id: 's1', user: 'root', name: 'Root', email: 'root@acme.com', userType: 'ROOT', account: '',
        createdAt: NOW - 2 * HOUR, lastSeenAt: NOW - 5 * MINUTE, refreshedAt: 0, refreshes: 0, validUntil: NOW + 3 * DAY, endedAt: 0,
        state: 'active', reason: '', endedBy: null, ip: '10.0.0.5', lastIp: '10.0.0.5', ipNetwork: 'private', lastIpNetwork: 'private',
        browser: 'Chrome 131', os: 'macOS', device: 'Desktop', userAgent: 'Mozilla/5.0 (Macintosh)', method: 'PASSWORD',
        trusted: false, newDevice: false, newIp: false, legacy: false, current: false, tabs: 1,
        ...more,
    };
}

/**
 * The page of the root user : its own session on this browser and another one, an admin on a phone, a developer ; an
 * admin signed in with no tab open, and two sessions which are over.
 */
function rootPage(more = {}) {
    return {
        now: NOW, scope: 'all', me: 'root', current: 's1', keptDays: 30, more: false, silentServers: 0,
        people: [
            { id: 'root', name: 'Root', email: 'root@acme.com', userType: 'ROOT', account: '', active: true, sessions: 2 },
            { id: 'ada', name: 'Ada', email: 'ada@acme.com', userType: 'ADMIN', account: 'shop', active: true, sessions: 1 },
            { id: 'dev', name: 'Dev', email: 'dev@acme.com', userType: 'DEVELOPER', account: 'shop', active: true, sessions: 1 },
        ],
        active: [
            session({ current: true }),
            session({ id: 's2', browser: 'Firefox 133', os: 'Windows', ip: '9.9.9.9', lastIp: '1.1.1.1', ipNetwork: 'public', lastSeenAt: NOW - 3 * HOUR }),
            session({ id: 's3', user: 'ada', name: 'Ada', email: 'ada@acme.com', userType: 'ADMIN', account: 'shop', browser: 'Safari 17', os: 'iOS 17', device: 'Mobile', newDevice: true, newIp: true, ip: '8.8.8.8', lastIp: '8.8.8.8', ipNetwork: 'public' }),
            session({ id: 's4', user: 'dev', name: 'Dev', email: 'dev@acme.com', userType: 'DEVELOPER', account: 'shop', browser: 'Postman 7', os: '', device: 'Program', trusted: true }),
        ],
        inactive: [
            session({ id: 's5', user: 'ada', name: 'Ada', userType: 'ADMIN', state: 'ended', reason: 'ended', endedAt: NOW - DAY, endedBy: { id: 'root', name: 'Root', userType: 'ROOT' }, tabs: 0 }),
            session({ id: 's6', user: 'dev', name: 'Dev', userType: 'DEVELOPER', state: 'expired', reason: 'expired', validUntil: NOW - 2 * DAY, endedAt: NOW - 2 * DAY, tabs: 0 }),
            session({ id: 's7', user: 'ada', name: 'Ada', userType: 'ADMIN', state: 'idle', tabs: 0, browser: 'Edge 131', os: 'Windows' }),
        ],
        ...more,
    };
}

/** The page of a developer : its own sessions only. */
function ownPage() {
    return {
        now: NOW, scope: 'own', me: 'dev', current: 's1', keptDays: 30, more: false, silentServers: 0,
        people: [{ id: 'dev', name: 'Dev', email: 'dev@acme.com', userType: 'DEVELOPER', account: 'shop', active: true, sessions: 1 }],
        active: [session({ user: 'dev', name: 'Dev', userType: 'DEVELOPER', current: true })],
        inactive: [],
    };
}

/** Rounds of timers and drawings : the page has a timer of its own, so it is never « stable ». */
async function settle(fixture, rounds = 6) {
    for (let round = 0; round < rounds; round++) {
        await new Promise((resolve) => setTimeout(resolve, 0));
        fixture.detectChanges();
    }
}

/** Draws the page against a stand-in of the service which answers `pages` one after the other (the last one again). */
async function draw(...pages) {
    const asked = [];
    const told = [];
    const signedOut = [];
    let answers = 0;
    const next = () => JSON.parse(JSON.stringify(pages[Math.min(answers++, pages.length - 1)]));
    const service = {
        list: async (person) => {
            asked.push(['list', person]);
            return { success: true, data: next() };
        },
        end: async (id) => {
            asked.push(['end', id]);
            return { success: true, data: { ended: 1, current: false } };
        },
        endOthers: async () => {
            asked.push(['endOthers']);
            return { success: true, data: { ended: 1 } };
        },
        endPerson: async (person) => {
            asked.push(['endPerson', person]);
            return { success: true, data: { ended: 2, current: person === 'root' } };
        },
    };
    const notifications = {
        showSuccess: (message) => told.push(['success', message]),
        showError: (message) => told.push(['error', message]),
    };
    testing.TestBed.resetTestingModule();
    testing.TestBed.configureTestingModule({
        ...declared,
        providers: [
            { provide: stands.UserSessionsS, useValue: service },
            { provide: stands.NotificationCS, useValue: notifications },
            { provide: stands.GeneralCS, useValue: { setNewTitle() {} } },
            { provide: stands.AuthCS, useValue: { logout: (notice) => signedOut.push(notice) } },
            { provide: found['primeng/api'].ConfirmationService, useValue: { confirm: (options) => { told.push(['asked', options.message]); options.accept(); } } },
        ],
    });
    const fixture = testing.TestBed.createComponent(ActiveSessionsC);
    fixture.detectChanges();
    await settle(fixture);
    const element = fixture.nativeElement;
    const at = (hook) => element.querySelector(`[data-test="${hook}"]`);
    current = { fixture, component: fixture.componentInstance, element, at, asked, told, signedOut };
    return current;
}

test('the root user sees every active session : who, which device, where from, and what is worth a look', async () => {
    const { at, element } = await draw(rootPage());
    assert.match(words(at('as-scope')), /Every person of this server/);
    assert.equal(words(at('as-tile-active')), '4 active sessions');
    assert.equal(words(at('as-tile-people')), '3 people signed in');
    assert.equal(words(at('as-tile-attention')), '1 from a new device or IP');
    assert.equal(words(at('as-tile-inactive')), '3 inactive sessions · 1 still signed in');
    assert.match(words(at('as-tab-active')), /Active 4/);
    assert.match(words(at('as-tab-inactive')), /Inactive 3/);
    const rows = element.querySelectorAll('[data-test="as-table"] tbody tr');
    assert.equal(rows.length, 4);
    const mine = at('as-row-s1');
    assert.match(words(mine), /Chrome 131 on macOS This device You Root/);
    assert.match(words(mine), /10\.0\.0\.5 · Private network/);
    const phone = at('as-row-s3');
    assert.match(words(phone), /Safari 17 on iOS 17 New device New IP Ada Admin shop · ada@acme\.com/);
    assert.ok(phone.querySelector('[data-test="as-mark-new-device"].g-chip--warn'));
    assert.ok(phone.querySelector('.fa-mobile-alt') && phone.querySelector('.fa-safari'), 'the icons of its device and browser');
    assert.match(words(at('as-row-s2')), /IP changed/);
    assert.match(words(at('as-row-s2')), /1\.1\.1\.1/, 'where it was used last');
    assert.match(words(at('as-row-s4')), /Postman 7 Server token Dev Developer/);
    assert.match(words(at('as-row-s4').querySelectorAll('td')[5]), /^1 tab$/, 'how many tabs are open with it');
    assert.match(words(at('as-row-s4').querySelectorAll('td')[6]), /in 3 days/, 'when its tokens run out');
    // The other session of the root user can be ended from here : the button says how many.
    assert.match(words(at('as-end-others')), /Sign out other sessions \(1\)/);
});

test('a session counts the tabs open with it', async () => {
    const page = rootPage();
    page.active[0].tabs = 3;
    const { at } = await draw(page);
    assert.equal(words(at('as-row-s1').querySelector('[data-test="as-tabs"]')), '3 tabs');
});

test('the inactive tab says why each session is inactive, and by whom it ended', async () => {
    const { fixture, at, element } = await draw(rootPage());
    at('as-tab-inactive').click();
    await settle(fixture);
    assert.equal(at('as-tab-inactive').getAttribute('aria-selected'), 'true');
    const rows = element.querySelectorAll('[data-test="as-table"] tbody tr');
    assert.equal(rows.length, 3);
    assert.match(words(at('as-row-s5')), /Ended by you/);
    assert.match(words(at('as-row-s6')), /Ran out/);
    assert.equal(at('as-end-s5'), null, 'what ended has no sign out');
    // Signed in, but no tab open : its tokens still work, so it can be signed out.
    assert.match(words(at('as-row-s7')), /No tab open Still signed in · ends in 3 days/);
    assert.ok(at('as-row-s7').querySelector('.g-dot--warn'));
    assert.ok(at('as-end-s7'), 'a session with no tab open can be signed out');
    assert.equal(at('as-tabs'), null, 'no column of tabs');
    assert.match(words(at('as-tabs-card')), /Ended sessions stay here 30 days/);
});

test('a session of another browser is signed out at once, after a yes ; the list is read again', async () => {
    const after = rootPage({ active: rootPage().active.filter((one) => one.id !== 's3') });
    const { fixture, at, asked, told, signedOut } = await draw(rootPage(), after);
    at('as-end-s3').click();
    await settle(fixture);
    assert.deepEqual(asked, [['list', undefined], ['end', 's3'], ['list', undefined]]);
    assert.match(told[0][1], /Sign out the session of Ada on Safari 17 on iOS 17/);
    assert.deepEqual(told[1], ['success', 'Signed out. That session has ended.']);
    assert.deepEqual(signedOut, [], 'the reader stays signed in');
    assert.equal(at('as-row-s3'), null);
});

test('the session of this browser is a sign out of the panel', async () => {
    const { fixture, at, asked, signedOut } = await draw(rootPage());
    at('as-end-s1').click();
    await settle(fixture);
    assert.deepEqual(asked, [['list', undefined]], 'no end is asked : the sign out ends it');
    assert.equal(signedOut.length, 1);
});

test('every other session of the reader ends from the bar', async () => {
    const { fixture, at, asked, told } = await draw(rootPage());
    at('as-end-others').click();
    await settle(fixture);
    assert.deepEqual(asked.slice(1, 2), [['endOthers']]);
    assert.ok(told.some(([kind, message]) => kind === 'success' && message === 'Signed out 1 other session.'));
});

test('a person is chosen : their sessions are read, and all of them can be signed out', async () => {
    const ofAda = rootPage({ active: [rootPage().active[2]], inactive: [rootPage().inactive[0]] });
    const { fixture, at, asked, component } = await draw(rootPage(), ofAda, ofAda);
    assert.ok(at('as-person'), 'the root user filters by person');
    component.person = 'ada';
    component.pick();
    await settle(fixture);
    assert.deepEqual(asked[1], ['list', 'ada']);
    assert.match(words(at('as-end-person')), /Sign out Ada everywhere/);
    at('as-end-person').click();
    await settle(fixture);
    assert.deepEqual(asked[2], ['endPerson', 'ada']);
});

test('the column filters keep the rows which hold their words', async () => {
    const { fixture, at, element } = await draw(rootPage());
    assert.ok(at('as-filters'), 'a row of filters under the heads');
    const find = (hook, text) => {
        const input = element.querySelector(`[data-test="${hook}"] input`);
        input.value = text;
        input.dispatchEvent(new document.defaultView.Event('input'));
        input.dispatchEvent(new document.defaultView.KeyboardEvent('keydown', { key: 'Enter' }));
    };
    find('as-find-device', 'firefox');
    await settle(fixture);
    assert.equal(element.querySelectorAll('[data-test="as-table"] tbody tr').length, 1);
    assert.ok(at('as-row-s2'));
    find('as-find-device', '');
    await settle(fixture);
    find('as-find-ip', '8.8.8');
    await settle(fixture);
    assert.ok(at('as-row-s3'));
    assert.equal(at('as-row-s2'), null);
    find('as-find-ip', 'nothing like it');
    await settle(fixture);
    assert.match(words(at('as-empty')), /No session matches the filters/);
});

test('a developer sees its own sessions, without the column of people nor their filter', async () => {
    const { at, element } = await draw(ownPage());
    assert.match(words(at('as-scope')), /Your own sessions/);
    assert.equal(at('as-tile-people'), null);
    assert.equal(at('as-person'), null);
    assert.equal(at('as-end-others'), null, 'no other session');
    const headers = [...element.querySelectorAll('[data-test="as-table"] thead tr:first-child th')].map((th) => words(th));
    assert.deepEqual(headers, ['#', 'Device', 'Signed in', 'Last active', 'Open tabs', 'Ends', '']);
    assert.equal(at('as-intro'), null, 'no words above the numbers');
});

test('a server which did not say which tabs are open on it is said so', async () => {
    const { at } = await draw(rootPage({ silentServers: 2 }));
    assert.match(words(at('as-silent')), /2 servers did not answer\. Their open tabs are not counted\./);
    const quiet = await draw(rootPage());
    assert.equal(quiet.at('as-silent'), null);
});

test('a page which can not be read says so, and tries again', async () => {
    const asked = [];
    testing.TestBed.resetTestingModule();
    testing.TestBed.configureTestingModule({
        ...declared,
        providers: [
            { provide: stands.UserSessionsS, useValue: { list: async () => { asked.push('list'); return { success: false, errors: [{ message: 'The store is away.' }] }; } } },
            { provide: stands.NotificationCS, useValue: { showSuccess() {}, showError() {} } },
            { provide: stands.GeneralCS, useValue: { setNewTitle() {} } },
            { provide: stands.AuthCS, useValue: { logout() {} } },
            { provide: found['primeng/api'].ConfirmationService, useValue: { confirm() {} } },
        ],
    });
    const fixture = testing.TestBed.createComponent(ActiveSessionsC);
    fixture.detectChanges();
    await settle(fixture);
    current = { fixture };
    const element = fixture.nativeElement;
    assert.match(words(element.querySelector('[data-test="as-error"]')), /The store is away\./);
    assert.equal(element.querySelector('[data-test="as-table"]'), null);
});
