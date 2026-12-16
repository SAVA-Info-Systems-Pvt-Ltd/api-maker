/* eslint-disable */
// What the page Active Sessions works out by itself (src/app/modules/accounts/active-sessions/active-sessions-logic.ts) :
// devices, times, reasons and marks in words. And what the panel and the engine must say alike : the text of a session
// which was signed out (the panel signs out when it reads it) and the routes of the sessions.
//
//   node --test tests/active-sessions/active-sessions-logic.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { load, ROOT } = require('../support/loader');

const logic = load('src/app/modules/accounts/active-sessions/active-sessions-logic.ts');
const auth = load('common/app/services/auth-c.s.ts', {
    '@angular/router': {},
    '../enums/ELocalStorage': { ELocalStorage: { USER: 'USER' } },
    '../enums/shared/EUserType': { EUserType: { ADMIN: 'ADMIN', DEVELOPER: 'DEVELOPER', ROOT: 'ROOT' } },
});
const ws = load('common/app/services/web-socket-client-c.s.ts', {
    '../../assets/schema-types/types': { EWSObjectType: { CONNECTED: 'CONNECTED', REGISTER: 'REGISTER' }, EWSEventType: {}, ELocalClientSubEventType: {} },
    '../../../src/environments/environment': { environment: {} },
    './secure-channel-c.s': { WS_SESSION_OVER: 4001 },
    '../../../src/app/services/utils/git-folder-names': { gitKindFolder: () => '' },
    './local-clients': { localClientsOf: () => [] },
    '../enums/shared/git/EGitSyncType': { EGitSyncType: {} },
    './auth-c.s': auth,
});

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const NOW = Date.UTC(2026, 11, 7, 12, 0, 0);

function session(more = {}) {
    return {
        id: 's1', user: 'u1', name: 'Ada', email: 'ada@acme.com', userType: 'ADMIN', account: 'shop',
        createdAt: NOW - 2 * HOUR, lastSeenAt: NOW - 5 * MINUTE, refreshedAt: 0, refreshes: 0, validUntil: NOW + 3 * DAY, endedAt: 0,
        state: 'active', reason: '', endedBy: null, ip: '8.8.8.8', lastIp: '8.8.8.8', ipNetwork: 'public', lastIpNetwork: 'public',
        browser: 'Chrome 131', os: 'macOS', device: 'Desktop', userAgent: 'Mozilla/5.0', method: 'PASSWORD',
        trusted: false, newDevice: false, newIp: false, legacy: false, current: false, tabs: 1,
        ...more,
    };
}

function page(more = {}) {
    return { now: NOW, scope: 'all', me: 'root', current: 's9', keptDays: 30, more: false, silentServers: 0, people: [], active: [], inactive: [], ...more };
}

test('a device is named by its browser and its system, with an icon of each', () => {
    assert.equal(logic.deviceText(session()), 'Chrome 131 on macOS');
    assert.equal(logic.deviceText(session({ browser: 'curl 8', os: '' })), 'curl 8');
    assert.equal(logic.deviceText(session({ browser: '', os: '' })), 'Unknown browser');
    assert.equal(logic.deviceIcon(session({ device: 'Mobile' })), 'fas fa-mobile-alt');
    assert.equal(logic.deviceIcon(session({ device: 'Tablet' })), 'fas fa-tablet-alt');
    assert.equal(logic.deviceIcon(session({ device: 'Program' })), 'fas fa-terminal');
    assert.equal(logic.deviceIcon(session({ device: 'Desktop' })), 'fas fa-desktop');
    assert.equal(logic.browserIcon('Edge 131'), 'fab fa-edge');
    assert.equal(logic.browserIcon('Headless Chrome 131'), 'fab fa-chrome');
    assert.equal(logic.browserIcon('Firefox 133'), 'fab fa-firefox-browser');
    assert.equal(logic.browserIcon('Safari 18'), 'fab fa-safari');
    assert.equal(logic.browserIcon('WebKit'), 'fab fa-safari');
    assert.equal(logic.browserIcon('Opera 115'), 'fab fa-opera');
    assert.equal(logic.browserIcon('Postman 7'), 'fas fa-globe');
    assert.equal(logic.browserIcon(''), 'fas fa-globe');
});

test('how a person signed in, their role and their network are said in words', () => {
    assert.equal(logic.methodText('PASSWORD'), 'Password');
    assert.equal(logic.methodText('TOTP'), 'Password and authenticator app');
    assert.equal(logic.methodText('EMAIL_OTP'), 'Password and code by email');
    assert.equal(logic.methodText('RECOVERY_CODE'), 'Password and recovery code');
    assert.equal(logic.methodText('RENEWED'), 'Signed in before sessions were kept');
    assert.equal(logic.methodText(''), 'Unknown');
    assert.deepEqual(['ROOT', 'ADMIN', 'DEVELOPER', 'X'].map(logic.roleText), ['Root', 'Admin', 'Developer', 'X']);
    assert.deepEqual(['local', 'private', 'public', 'unknown'].map(logic.networkText), ['This server', 'Private network', 'Internet', '']);
});

test('why a session is over names who ended it', () => {
    const by = (id, name, userType) => ({ id, name, userType });
    assert.equal(logic.reasonText(session({ reason: 'signedOut' }), 'root'), 'Signed out');
    assert.equal(logic.reasonText(session({ reason: 'ended', endedBy: by('root', 'Root', 'ROOT') }), 'root'), 'Ended by you');
    assert.equal(logic.reasonText(session({ reason: 'ended', endedBy: by('u1', 'Ada', 'ADMIN') }), 'root'), 'Ended by the person, from another session');
    assert.equal(logic.reasonText(session({ reason: 'ended', endedBy: by('u7', 'Bob', 'ROOT') }), 'root'), 'Ended by Bob (Root)');
    assert.equal(logic.reasonText(session({ reason: 'ended', endedBy: by('', 'x', 'PROCESS') }), 'root'), 'Ended by the access token of the server');
    assert.equal(logic.reasonText(session({ reason: 'ended', endedBy: null }), 'root'), 'Ended');
    assert.equal(logic.reasonText(session({ reason: 'passwordChanged' }), 'root'), 'Password changed');
    assert.equal(logic.reasonText(session({ reason: 'deactivated' }), 'root'), 'Person deactivated');
    assert.equal(logic.reasonText(session({ reason: 'removed' }), 'root'), 'Person removed');
    assert.equal(logic.reasonText(session({ reason: 'expired' }), 'root'), 'Ran out');
    assert.equal(logic.reasonText(session({ reason: '' }), 'root'), '');
    assert.equal(logic.reasonText(session({ state: 'idle', reason: '' }), 'root'), 'No tab open');
});

test('times are said from now', () => {
    assert.equal(logic.agoText(0, NOW), 'never');
    assert.equal(logic.agoText(NOW - 10_000, NOW), 'just now');
    assert.equal(logic.agoText(NOW - 5 * MINUTE, NOW), '5 min ago');
    assert.equal(logic.agoText(NOW - 3 * HOUR, NOW), '3 h ago');
    assert.equal(logic.agoText(NOW - DAY, NOW), 'yesterday');
    assert.equal(logic.agoText(NOW - 4 * DAY, NOW), '4 days ago');
    assert.equal(logic.inText(0, NOW), '');
    assert.equal(logic.inText(NOW - 1, NOW), 'now');
    assert.equal(logic.inText(NOW + 30_000, NOW), 'in 1 min');
    assert.equal(logic.inText(NOW + 5 * HOUR, NOW), 'in 5 h');
    assert.equal(logic.inText(NOW + 3 * DAY + 15 * MINUTE, NOW), 'in 3 days');
    assert.equal(logic.dateText(0), '');
    assert.ok(logic.dateText(NOW).length > 5);
});

test('what is worth a look in a session is marked, each mark with its reason', () => {
    const ids = (one) => logic.marks(one, 30).map((mark) => mark.id);
    assert.deepEqual(ids(session()), []);
    assert.deepEqual(ids(session({ newDevice: true, newIp: true })), ['new-device', 'new-ip']);
    assert.deepEqual(ids(session({ lastIp: '9.9.9.9' })), ['ip-changed']);
    assert.deepEqual(ids(session({ lastIp: '' })), [], 'no address used since the sign in');
    assert.deepEqual(ids(session({ method: 'RECOVERY_CODE' })), ['recovery-code']);
    assert.deepEqual(ids(session({ trusted: true })), ['server-token']);
    assert.deepEqual(ids(session({ legacy: true })), ['legacy']);
    const [device] = logic.marks(session({ newDevice: true }), 30);
    assert.equal(device.tone, 'warn');
    assert.match(device.tip, /last 30 days/);
    const [changed] = logic.marks(session({ lastIp: '9.9.9.9' }), 30);
    assert.equal(changed.tip, 'Signed in from 8.8.8.8. Used last from 9.9.9.9.');
    for (const mark of logic.marks(session({ newDevice: true, newIp: true, lastIp: '1.1.1.1', method: 'RECOVERY_CODE', trusted: true, legacy: true }), 30)) {
        assert.ok(!/ : /.test(mark.tip), `simple sentences : ${mark.tip}`);
    }
});

test('the numbers of the page count the active sessions, their people and what needs a look', () => {
    assert.deepEqual(logic.summary(null), { active: 0, people: 0, attention: 0, inactive: 0, idle: 0 });
    const seen = page({
        active: [session(), session({ id: 's2', newDevice: true }), session({ id: 's3', user: 'u2', newIp: true })],
        inactive: [session({ id: 's4', state: 'ended' }), session({ id: 's5', state: 'idle', tabs: 0 })],
    });
    assert.deepEqual(logic.summary(seen), { active: 3, people: 2, attention: 2, inactive: 2, idle: 1 });
});

test('a session stands while a tab is open with it, or while its tokens work without a tab', () => {
    assert.equal(logic.stands(session()), true);
    assert.equal(logic.stands(session({ state: 'idle' })), true);
    assert.equal(logic.stands(session({ state: 'ended' })), false);
    assert.equal(logic.stands(session({ state: 'expired' })), false);
    const seen = page({ active: [session()], inactive: [session({ id: 's2', state: 'idle' }), session({ id: 's3', state: 'ended' })] });
    assert.deepEqual(logic.standing(seen).map((one) => one.id), ['s1', 's2']);
    assert.deepEqual(logic.standing(null), []);
    assert.equal(logic.tabsText(1), '1 tab');
    assert.equal(logic.tabsText(3), '3 tabs');
    assert.equal(logic.tabsText(0), '0 tabs');
});

test('the rows of a tab are the same objects, with the texts the column filters look in', () => {
    const list = [session(), session({ id: 's2', browser: 'Firefox 133', os: 'Windows', device: 'Desktop', userAgent: 'Mozilla/5.0 (Windows NT 10.0)', ip: '9.9.9.9', lastIp: '1.1.1.1', ipNetwork: 'public', lastIpNetwork: 'public' })];
    const rows = logic.rowsOf(list);
    assert.equal(rows[1], list[1], 'the same object : a click is not lost');
    assert.match(rows[1].findDevice, /Firefox 133/);
    assert.match(rows[1].findDevice, /Windows NT 10\.0/);
    assert.match(rows[1].findIp, /9\.9\.9\.9/);
    assert.match(rows[1].findIp, /1\.1\.1\.1/);
    assert.match(rows[1].findIp, /Internet/);
    assert.deepEqual(logic.rowsOf(null), []);
});

test('a filter holds a value only when it is not empty', () => {
    assert.equal(logic.filtering(null), false);
    assert.equal(logic.filtering({ findDevice: { value: null, matchMode: 'contains' }, findIp: { value: '  ', matchMode: 'contains' } }), false);
    assert.equal(logic.filtering({ findIp: { value: '9.9', matchMode: 'contains' } }), true);
    assert.equal(logic.filtering({ findDevice: [{ value: 'fire', matchMode: 'contains' }] }), true);
});

test('who may end what : the root user and an admin anybody they see, a developer itself', () => {
    const ada = { id: 'u1', name: 'Ada', email: '', userType: 'ADMIN', account: 'shop', active: true, sessions: 2 };
    const dev = { id: 'u2', name: 'Dev', email: '', userType: 'DEVELOPER', account: 'shop', active: true, sessions: 0 };
    assert.equal(logic.mayEndEveryOne(page({ scope: 'all' }), ada), true);
    assert.equal(logic.mayEndEveryOne(page({ scope: 'account', me: 'u1' }), dev), true);
    assert.equal(logic.mayEndEveryOne(page({ scope: 'own', me: 'u2' }), dev), true);
    assert.equal(logic.mayEndEveryOne(page({ scope: 'own', me: 'u2' }), ada), false);
    assert.equal(logic.mayEndEveryOne(null, ada), false);
    assert.equal(logic.mayEndEveryOne(page(), undefined), false);
    assert.equal(logic.showsPeople(page({ scope: 'own' })), false);
    assert.equal(logic.showsPeople(page({ scope: 'account' })), true);
    const options = logic.peopleOptions(page({ scope: 'account', me: 'u1', people: [ada, dev] }));
    assert.deepEqual(options, [{ value: 'u1', label: 'You · Admin (2)' }, { value: 'u2', label: 'Dev · Developer' }]);
    assert.equal(logic.personOf(page({ people: [ada] }), 'u1'), ada);
    const mine = page({ me: 'u1', active: [session({ current: true }), session({ id: 's2' }), session({ id: 's3', user: 'u2' })] });
    assert.equal(logic.othersOfMine(mine), 1, 'the other sessions of the reader, not this one, not other people');
    mine.inactive = [session({ id: 's4', state: 'idle' }), session({ id: 's5', state: 'ended' })];
    assert.equal(logic.othersOfMine(mine), 2, 'a session of the reader with no tab open is signed out too');
    assert.equal(logic.othersOfMine(null), 0);
});

test('a message of the server which says the session of the tab was signed out', () => {
    const ended = auth.SESSION_ENDED;
    assert.equal(ws.isSessionEnded({ type: 'TOKEN_VALIDATION', errors: [ended] }), true, 'a connection refused');
    assert.equal(ws.isSessionEnded({ type: 'TOKEN_VALIDATION', errors: [{ message: ended }] }), true, 'a connection closed');
    assert.equal(ws.isSessionEnded({ type: 'TOKEN_VALIDATION', errors: [{ message: 'Password changed.' }] }), false);
    assert.equal(ws.isSessionEnded({ type: 'NOTIFICATION', errors: [ended] }), false);
    assert.equal(ws.isSessionEnded({ type: 'TOKEN_VALIDATION' }), false);
    assert.equal(ws.isSessionEnded(null), false);
});

test('a sign out ends the session on the server, then leaves ; a forced one leaves a notice for the login page', async () => {
    const stored = new Map();
    const left = [];
    global.window = { location: { replace: (to) => left.push(to) } };
    global.document = { baseURI: 'http://localhost/' };
    global.localStorage = { clear: () => stored.set('cleared', true), setItem() {}, getItem() { return null; } };
    global.sessionStorage = { setItem: (key, value) => stored.set(key, value), getItem: (key) => stored.get(key), removeItem: (key) => stored.delete(key) };
    try {
        const told = [];
        const one = new auth.AuthCS({}, {});
        one.setAccessToken('access');
        one.setRefreshToken('refresh');
        let answer;
        one.signOutFun = (refresh) => {
            told.push(refresh);
            return new Promise((resolve) => (answer = resolve));
        };
        one.logout(auth.SESSION_ENDED_NOTICE);
        one.logout(); // a second call while it leaves does nothing
        assert.deepEqual(told, ['refresh'], 'the server is told once, with the refresh token');
        assert.equal(one.getAccessToken(), '', 'the tokens are gone at once');
        assert.equal(stored.get('cleared'), true);
        assert.equal(stored.get(auth.SIGNED_OUT_NOTICE), auth.SESSION_ENDED_NOTICE);
        assert.deepEqual(left, [], 'it waits for the server');
        answer();
        await new Promise((resolve) => setTimeout(resolve, 0));
        assert.deepEqual(left, ['http://localhost/']);

        // Without a session to end (or before the panel started), it leaves at once ; a sign out asked for says nothing.
        stored.clear();
        const other = new auth.AuthCS({}, {});
        other.logout();
        assert.deepEqual(left, ['http://localhost/', 'http://localhost/']);
        assert.equal(stored.get(auth.SIGNED_OUT_NOTICE), undefined);
    } finally {
        delete global.window;
        delete global.document;
        delete global.localStorage;
        delete global.sessionStorage;
    }
});

