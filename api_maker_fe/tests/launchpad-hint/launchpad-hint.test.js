/* eslint-disable */
// The tour of API Maker Launchpad : it comes only for a server that Launchpad does not run (the install script, the
// Docker image run by hand, npm, a folder of one's own), to the root user and administrators, on the dashboard, once a
// week at most, never after "Don't show again", and never while the product tour or a dialog has the screen.
//
//   node --test tests/launchpad-hint/launchpad-hint.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const { load } = require('../support/loader');

const rule = load('src/app/shared/c/launchpad-hint/launchpad-hint-rule.ts');
const { slidesFor, installedSentence, lengthOfVideo } = load('src/app/shared/c/launchpad-hint/launchpad-hint-slides.ts');

const DAY = 24 * 60 * 60 * 1000;
const NOW = Date.UTC(2026, 11, 8, 10, 0, 0);
const at = (more = {}) => ({ url: '/dashboard/welcome', now: NOW, busy: false, ...more });

/** A store of the browser, in memory. */
function storage(start = {}) {
    const kept = new Map(Object.entries(start));
    return {
        kept,
        getItem: (key) => (kept.has(key) ? kept.get(key) : null),
        setItem: (key, value) => kept.set(key, String(value)),
    };
}

test('only a server that Launchpad does not run is offered Launchpad', () => {
    for (const by of ['script', 'docker', 'npm', 'manual']) assert.equal(rule.suggestsLaunchpad(by), true, by);
    // API Maker Cloud or Launchpad runs it ; the sources of API Maker (development, the tests) ; an older server says nothing.
    for (const by of ['cloud', 'launchpad', 'source', undefined, null, '']) assert.equal(rule.suggestsLaunchpad(by), false, String(by));
});

test('the root user and administrators see it, developers do not', () => {
    assert.equal(rule.hintIsFor({ root: true, admin: false }), true);
    assert.equal(rule.hintIsFor({ root: false, admin: true }), true);
    assert.equal(rule.hintIsFor({ root: false, admin: false }), false);
});

test('it comes on the dashboards only', () => {
    assert.equal(rule.shouldShowHint('script', undefined, at()), true);
    assert.equal(rule.shouldShowHint('script', undefined, at({ url: '/dashboard/root' })), true);
    assert.equal(rule.shouldShowHint('script', undefined, at({ url: '/dashboard/welcome?x=1#a' })), true);
    assert.equal(rule.shouldShowHint('script', undefined, at({ url: '/utility/deploy-api-maker' })), false);
});

test('never on a server Launchpad runs, never while something else has the screen', () => {
    assert.equal(rule.shouldShowHint('launchpad', undefined, at()), false);
    assert.equal(rule.shouldShowHint('cloud', undefined, at()), false);
    assert.equal(rule.shouldShowHint('source', undefined, at()), false);
    assert.equal(rule.shouldShowHint(undefined, undefined, at()), false);
    assert.equal(rule.shouldShowHint('script', undefined, at({ busy: true })), false);
});

test('once it showed, it waits a week ; "Don\'t show again" and a download end it', () => {
    const shown = rule.choiceWhenShown(undefined, NOW);
    assert.deepEqual(shown, { again: NOW + 7 * DAY });
    assert.equal(rule.shouldShowHint('manual', shown, at({ now: NOW + 6 * DAY })), false);
    assert.equal(rule.shouldShowHint('manual', shown, at({ now: NOW + 7 * DAY })), true);
    assert.deepEqual(rule.choiceAfter(shown, 'later', NOW + DAY), { again: NOW + 8 * DAY });
    const off = rule.choiceAfter(shown, 'off', NOW);
    assert.equal(off.off, true);
    assert.equal(rule.shouldShowHint('manual', off, at({ now: NOW + 365 * DAY })), false);
    assert.equal(rule.choiceAfter(undefined, 'download', NOW).off, true);
});

test('the answers are kept per person, and a broken store is empty', () => {
    const store = storage();
    rule.writeChoice(store, 'a1', { again: 5 });
    rule.writeChoice(store, 'root', { off: true });
    assert.deepEqual(rule.readChoices(store), { a1: { again: 5 }, root: { off: true } });
    rule.writeChoice(store, '', { off: true });
    assert.deepEqual(Object.keys(rule.readChoices(store)), ['a1', 'root'], 'nobody : nothing kept');
    assert.deepEqual(rule.readChoices(storage({ [rule.HINT_STORE]: '{not json' })), {});
    assert.deepEqual(rule.readChoices(storage({ [rule.HINT_STORE]: '[1]' })), {});
    // A full store keeps nothing, and says nothing.
    rule.writeChoice({ getItem: () => null, setItem: () => { throw new Error('QuotaExceededError'); } }, 'a1', { off: true });
});

test('the key of a person : the id of an administrator, root for the root user', () => {
    assert.equal(rule.personKey({ _id: 'u1', userType: 'ADMIN' }), 'u1');
    assert.equal(rule.personKey({ userType: 'ROOT' }), 'root');
    assert.equal(rule.personKey(undefined), '');
});

test('the first slide says how this server was installed, in short words', () => {
    assert.equal(installedSentence('script'), 'This server was installed with the install script.');
    assert.equal(installedSentence('docker'), 'This server runs the Docker image, started by hand.');
    assert.equal(installedSentence('npm'), 'This server runs from the npm package.');
    assert.equal(installedSentence('manual'), 'This server was installed by hand.');
    assert.equal(installedSentence('launchpad'), '');
    const [first] = slidesFor('script');
    assert.match(first.text, /^This server was installed with the install script\. API Maker Launchpad is a free desktop app\./);
    assert.match(slidesFor(undefined)[0].text, /^API Maker Launchpad is a free desktop app\./);
});

test('the slides : what Launchpad does, then how to get it', () => {
    const slides = slidesFor('manual');
    assert.deepEqual(slides.map((slide) => slide.key), ['launchpad', 'local', 'cloud', 'day-two', 'start']);
    for (const slide of slides) {
        assert.ok(slide.title && slide.kicker && slide.text, slide.key);
        assert.ok((slide.points || []).length <= 3, slide.key);
        // Simple words : short sentences.
        for (const sentence of slide.text.split(/(?<=\.)\s+/)) assert.ok(sentence.split(/\s+/).length <= 20, sentence);
    }
    // The videos are the website's own : a slug, a title and a length from its list.
    const videos = slides.filter((slide) => slide.video).map((slide) => slide.video.slug);
    assert.deepEqual(videos, ['launchpad-local-mode', 'launchpad-cloud-mode', 'launchpad-day-two']);
    for (const slide of slides.filter((s) => s.video)) assert.ok(slide.video.title && slide.video.seconds > 0, slide.key);
    assert.equal(slides[4].steps.length, 4);
    assert.equal(lengthOfVideo(573), '9:33');
    assert.equal(lengthOfVideo(60), '1:00');
});

// ── The service : when it comes by itself ───────────────────────────────────────────────────────────────────────────

class NavigationEnd {
    constructor(url) { this.url = url; }
}

/** The service, the server saying `settings`, the panel on `url`. */
function service({ settings = { installedBy: 'script' }, adminSettings, url = '/dashboard/welcome', store = storage(), onScreen = false } = {}) {
    const { LaunchpadHintS } = load('src/app/services/utils/launchpad-hint.s.ts', {
        '@angular/router': { NavigationEnd },
        'rxjs': {},
        '../../../environments/environment': { environment: { BE_HOST_PORT_SITES: 'http://server/api/sites' } },
    });
    const asked = [];
    const handlers = [];
    const http = { get: (address) => { asked.push(address); return { toPromise: () => (settings instanceof Error ? Promise.reject(settings) : Promise.resolve({ success: true, data: settings })) }; } };
    const router = {
        url,
        events: { subscribe: (handler) => { handlers.push(handler); return { unsubscribe: () => handlers.splice(handlers.indexOf(handler), 1) }; } },
    };
    global.localStorage = store;
    global.document = { querySelector: () => (onScreen ? {} : null) };
    const it = new LaunchpadHintS(http, { backendSettings: adminSettings }, router, {}, {});
    const opened = [];
    it.open = async () => { opened.push(router.url); };
    const navigate = (to) => { router.url = to; [...handlers].forEach((handler) => handler(new NavigationEnd(to))); };
    return { it, asked, opened, store, navigate, handlers };
}

const admin = { root: false, admin: true, person: 'a1', busy: () => false };

test('an administrator of a server installed by the script sees it on the dashboard, once', async (t) => {
    t.mock.timers.enable({ apis: ['setTimeout', 'Date'], now: NOW });
    const { it, opened, store, asked } = service({ adminSettings: { installedBy: 'script' } });
    await it.boot(admin);
    assert.deepEqual(asked, [], 'an administrator\'s panel read the settings at the sign in');
    assert.equal(it.offered, true);
    assert.deepEqual(opened, [], 'the dashboard draws first');
    t.mock.timers.tick(900);
    await Promise.resolve();
    assert.deepEqual(opened, ['/dashboard/welcome']);
    assert.deepEqual(rule.readChoices(store), { a1: { again: NOW + 900 + 7 * DAY } }, 'a week before it comes again by itself');
});

test('the root user\'s panel asks the server how it was installed', async (t) => {
    t.mock.timers.enable({ apis: ['setTimeout', 'Date'], now: NOW });
    const { it, opened, asked } = service({ settings: { installedBy: 'docker' }, url: '/dashboard/root' });
    await it.boot({ root: true, admin: false, person: 'root', busy: () => false });
    assert.deepEqual(asked, ['http://server/api/sites/instances/settings/backend-settings']);
    t.mock.timers.tick(900);
    await Promise.resolve();
    assert.deepEqual(opened, ['/dashboard/root']);
});

test('it waits for the dashboard when the panel opens on another page', async (t) => {
    t.mock.timers.enable({ apis: ['setTimeout', 'Date'], now: NOW });
    const { it, opened, navigate, handlers } = service({ adminSettings: { installedBy: 'manual' }, url: '/utility/git/main' });
    await it.boot(admin);
    t.mock.timers.tick(900);
    assert.deepEqual(opened, []);
    navigate('/utility/deploy-api-maker');
    assert.equal(handlers.length, 1, 'still waiting');
    navigate('/dashboard/welcome');
    assert.equal(handlers.length, 0, 'done waiting');
    t.mock.timers.tick(900);
    await Promise.resolve();
    assert.deepEqual(opened, ['/dashboard/welcome']);
});

test('nothing for Launchpad, a build of the sources, a developer, or a failed read', async (t) => {
    t.mock.timers.enable({ apis: ['setTimeout', 'Date'], now: NOW });
    for (const by of ['cloud', 'launchpad', 'source', undefined]) {
        const { it, opened } = service({ adminSettings: { installedBy: by } });
        await it.boot(admin);
        t.mock.timers.tick(900);
        assert.deepEqual(opened, [], String(by));
        assert.equal(it.offered, false, String(by));
    }
    const developer = service({ adminSettings: { installedBy: 'script' } });
    await developer.it.boot({ ...admin, admin: false });
    t.mock.timers.tick(900);
    assert.deepEqual(developer.opened, []);
    assert.equal(developer.it.offered, false, 'no menu item either');
    const failed = service({ settings: new Error('offline'), url: '/dashboard/root' });
    await failed.it.boot({ root: true, admin: false, person: 'root', busy: () => false });
    assert.equal(failed.it.offered, false);
});

test('the product tour, the migration dialog or another dialog has the screen : the next load', async (t) => {
    t.mock.timers.enable({ apis: ['setTimeout', 'Date'], now: NOW });
    const tour = service({ adminSettings: { installedBy: 'script' } });
    await tour.it.boot({ ...admin, busy: () => true });
    t.mock.timers.tick(900);
    assert.deepEqual(tour.opened, []);
    assert.equal(tour.it.offered, true, 'the user menu still offers it');
    assert.deepEqual(rule.readChoices(tour.store), {}, 'nothing kept : it comes at the next load');
    // A dialog opened while the dashboard drew.
    const dialog = service({ adminSettings: { installedBy: 'script' }, onScreen: true });
    await dialog.it.boot(admin);
    t.mock.timers.tick(900);
    await Promise.resolve();
    assert.deepEqual(dialog.opened, []);
});

test('a week after, or after "Don\'t show again"', async (t) => {
    t.mock.timers.enable({ apis: ['setTimeout', 'Date'], now: NOW });
    const store = storage();
    rule.writeChoice(store, 'a1', { again: NOW + DAY });
    const soon = service({ adminSettings: { installedBy: 'script' }, store });
    await soon.it.boot(admin);
    t.mock.timers.tick(900);
    assert.deepEqual(soon.opened, [], 'not yet');
    soon.it.answer('off');
    assert.equal(rule.readChoices(store).a1.off, true);
    const never = service({ adminSettings: { installedBy: 'script' }, store });
    await never.it.boot(admin);
    t.mock.timers.tick(900);
    assert.deepEqual(never.opened, []);
    assert.equal(never.it.offered, true, 'the user menu still opens it');
});
