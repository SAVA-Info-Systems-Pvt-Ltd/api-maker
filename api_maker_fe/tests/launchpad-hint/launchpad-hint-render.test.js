/* eslint-disable */
// The tour of API Maker Launchpad (src/app/shared/c/launchpad-hint) drawn by Angular itself in jsdom : its real template,
// the service a stand-in that keeps the answers.
//
//   node --test tests/launchpad-hint/launchpad-hint-render.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const { angular, modules, load, settle, words } = require('../render/angular');

let testing, LaunchpadHintC, LaunchpadHintS;
let current = null;

test.before(async () => {
    ({ testing } = await angular());
    const found = await modules();
    LaunchpadHintS = class LaunchpadHintS {};
    ({ LaunchpadHintC } = load('src/app/shared/c/launchpad-hint/launchpad-hint.c.ts', found, {
        '../../../services/utils/launchpad-hint.s': { LaunchpadHintS },
    }));
});

test.afterEach(() => {
    current?.fixture.destroy();
    current = null;
});

/** The tour of a server installed `by`, shown as the service shows it. */
async function shown(by = 'script') {
    const answers = [];
    testing.TestBed.resetTestingModule();
    testing.TestBed.configureTestingModule({
        imports: [LaunchpadHintC],
        providers: [{ provide: LaunchpadHintS, useValue: { installedBy: by, answer: (answer) => answers.push(answer) } }],
    });
    const fixture = testing.TestBed.createComponent(LaunchpadHintC);
    fixture.detectChanges();
    fixture.componentInstance.show();
    await settle(fixture);
    const el = fixture.nativeElement;
    const $ = (selector) => el.querySelector(selector);
    const click = async (selector) => { $(selector).click(); await settle(fixture); };
    const key = async (name) => { document.dispatchEvent(new KeyboardEvent('keydown', { key: name, bubbles: true })); await settle(fixture); };
    current = { fixture };
    return { fixture, el, $, click, key, answers, it: fixture.componentInstance };
}

test('nothing until it is shown', async () => {
    testing.TestBed.resetTestingModule();
    testing.TestBed.configureTestingModule({ imports: [LaunchpadHintC], providers: [{ provide: LaunchpadHintS, useValue: { installedBy: 'script', answer() {} } }] });
    const fixture = testing.TestBed.createComponent(LaunchpadHintC);
    fixture.detectChanges();
    current = { fixture };
    assert.equal(fixture.nativeElement.querySelector('[data-test="lp-hint"]'), null);
});

test('the first slide says how this server was installed, and what Launchpad is', async () => {
    const { $, el } = await shown('script');
    const dialog = $('[data-test="lp-hint"]');
    assert.ok(dialog);
    assert.equal(dialog.getAttribute('data-slide'), 'launchpad');
    assert.equal($('[role="dialog"]').getAttribute('aria-labelledby'), 'idLpHintTitle');
    assert.equal(words($('#idLpHintTitle')), 'Let Launchpad run API Maker for you');
    assert.match(words($('#idLpHintText')), /^This server was installed with the install script\. API Maker Launchpad is a free desktop app\./);
    assert.deepEqual([...el.querySelectorAll('.lph-points li')].map(words), ['macOS, Windows and Linux', 'On your computer and on your own servers', 'Free on your computer']);
    assert.equal(el.querySelectorAll('[data-test="lp-hint-dot"]').length, 5);
    assert.equal($('[data-test="lp-hint-back"]'), null, 'no way back from the first slide');
    assert.ok($('[data-test="lp-hint-next"]'));
    assert.equal($('[data-test="lp-hint-download"]'), null);
    assert.ok($('.lph-logo').getAttribute('src').endsWith('assets/brand/launchpad-icon.svg'));
});

test('Next, Back, the dots and the arrow keys move between the slides', async () => {
    const { $, el, click, key } = await shown('docker');
    await click('[data-test="lp-hint-next"]');
    assert.equal($('[data-test="lp-hint"]').getAttribute('data-slide'), 'local');
    assert.equal(words($('#idLpHintTitle')), 'Pick a folder and press Start');
    const video = $('[data-test="lp-hint-video"]');
    assert.equal(video.getAttribute('href'), 'https://apimaker.dev/videos/launchpad-local-mode');
    assert.equal(video.getAttribute('target'), '_blank');
    assert.match(words(video), /^Watch it done \d+:\d\d$/);
    await click('[data-test="lp-hint-back"]');
    assert.equal($('[data-test="lp-hint"]').getAttribute('data-slide'), 'launchpad');
    el.querySelectorAll('[data-test="lp-hint-dot"]')[3].click();
    await settle(current.fixture);
    assert.equal($('[data-test="lp-hint"]').getAttribute('data-slide'), 'day-two');
    assert.equal(el.querySelectorAll('[data-test="lp-hint-dot"]')[3].getAttribute('aria-current'), 'step');
    await key('ArrowLeft');
    assert.equal($('[data-test="lp-hint"]').getAttribute('data-slide'), 'cloud');
    assert.match(words($('.lph-net')), /Launchpad SSH Gateway API Maker × 2 Replica set × 3/);
    await key('ArrowRight');
    await key('ArrowRight');
    await key('ArrowRight');
    assert.equal($('[data-test="lp-hint"]').getAttribute('data-slide'), 'start', 'the last slide stays the last');
});

test('the last slide : four steps and the download page', async () => {
    const { $, el, click, it, answers } = await shown('npm');
    it.go(4);
    await settle(current.fixture);
    // From the angle of a server : Cloud mode, as the docs page "Put API Maker on a server" says it.
    assert.equal(words($('#idLpHintTitle')), 'Your server, ready in 4 steps');
    assert.deepEqual([...el.querySelectorAll('.lph-step b')].map(words), ['Get Launchpad', 'Add your server', 'Choose a layout', 'Review and deploy']);
    assert.match(words($('.lph-steps')), /Open it, then press Cloud\./);
    const docs = $('[data-test="lp-hint-docs"]');
    assert.equal(docs.getAttribute('href'), 'https://docs.apimaker.dev/v4/docs/getting-started/install-on-server.html');
    assert.equal(docs.getAttribute('target'), '_blank');
    assert.equal(words(docs), 'Step by step Put API Maker on a server');
    assert.equal($('[data-test="lp-hint-next"]'), null);
    const download = $('[data-test="lp-hint-download"]');
    assert.equal(download.getAttribute('href'), 'https://apimaker.dev/download');
    assert.equal(download.getAttribute('target'), '_blank');
    assert.equal(download.getAttribute('rel'), 'noopener');
    // jsdom opens no tab : the click is the answer.
    download.addEventListener('click', (e) => e.preventDefault());
    await click('[data-test="lp-hint-download"]');
    assert.deepEqual(answers, ['download']);
    assert.equal($('[data-test="lp-hint"]'), null, 'the tour is done');
});

test('Don\'t show again, the close button and Escape', async () => {
    const off = await shown('manual');
    await off.click('[data-test="lp-hint-off"]');
    assert.deepEqual(off.answers, ['off']);
    assert.equal(off.$('[data-test="lp-hint"]'), null);
    current.fixture.destroy();

    const closed = await shown('manual');
    await closed.click('[data-test="lp-hint-close"]');
    assert.deepEqual(closed.answers, ['later']);
    current.fixture.destroy();

    const escaped = await shown('manual');
    await escaped.key('Escape');
    assert.deepEqual(escaped.answers, ['later']);
    assert.equal(escaped.$('[data-test="lp-hint"]'), null);
    // Shown again from the user menu : from its first slide.
    escaped.it.go(2);
    escaped.it.show();
    await settle(current.fixture);
    assert.equal(escaped.$('[data-test="lp-hint"]').getAttribute('data-slide'), 'launchpad');
});
