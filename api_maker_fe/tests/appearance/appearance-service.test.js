/* eslint-disable */
// AppearanceS (src/app/services/utils/appearance.s.ts) : what it reads after the sign in, what it draws at once, what it
// saves a moment later in one request, what a refused save does, and the light or dark switch of the top bar.
//
//   node --test tests/appearance/appearance-service.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const rxjs = require('rxjs');
const { load } = require('../support/loader');

const memory = new Map();
global.localStorage = {
    getItem: (key) => memory.has(key) ? memory.get(key) : null,
    setItem: (key, value) => memory.set(key, String(value)),
    removeItem: (key) => memory.delete(key),
    clear: () => memory.clear(),
};
/** What the page listens to : the storage event of another tab. */
const listeners = {};
global.window = global.window || { matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener: (type, handler) => { listeners[type] = handler; } };

const fs = require('node:fs');
const path = require('node:path');
const LOGO = fs.readFileSync(path.join(__dirname, '../../src/assets/brand/logo-light.svg'), 'utf8');
let logoText = LOGO;

const drawn = [];
let kept = null;
const { AppearanceS } = load('src/app/services/utils/appearance.s.ts', {
    'rxjs': rxjs,
    '../../../../common/app/enums/ELocalStorage': { ELocalStorage: { THEME: 'THEME' } },
    '../../../../common/app/enums/EThemeType': { EThemeType: { DARK: 'DARK', LIGHT: 'LIGHT' } },
    '../../../environments/environment': { environment: { BE_HOST_PORT_SITES: 'http://server/api/sites' } },
    '../../shared/appearance/appearance-dom': {
        drawAppearance: (appearance) => drawn.push(appearance),
        keepAppearance: (appearance) => { kept = appearance && Object.keys(appearance).length ? appearance : null; },
        keptAppearance: () => kept,
        themeOfMode: (mode) => mode === 'light' ? 'LIGHT' : 'DARK',
        logoSvg: async () => logoText,
        logoUrl: (svg, style) => `data:${style.key}`,
    },
});

/** A service with a stand-in of the server : `answers` by route name, each a function of the body. */
function service({ answers = {}, theme = 'DARK', user = { userType: 'ADMIN', apiPath: 'shop' } } = {}) {
    const asked = [];
    const themes = [];
    const http = {
        post: (url, body) => ({
            toPromise: async () => {
                const name = url.split('/').pop();
                asked.push([url.replace('http://server/api/sites', ''), body]);
                const answer = answers[name] ? answers[name](body) : { success: true, data: { appearance: body } };
                if (answer instanceof Error) throw answer;
                return answer;
            },
        }),
    };
    const themeCS = {
        theme: new rxjs.BehaviorSubject(theme),
        setTheme: async (next) => { themes.push(next); themeCS.theme.next(next); },
    };
    const auth = { gUser: user, getUserPath: () => user?.apiPath || '' };
    const zone = { run: (work) => work() };
    return { appearance: new AppearanceS(http, auth, themeCS, zone), asked, themes, themeCS };
}

test.beforeEach(() => {
    drawn.length = 0;
    kept = null;
    memory.clear();
});

test('after the sign in : what the person chose is drawn and kept for the next page load', async () => {
    const { appearance, asked, themes } = service({ answers: { state: () => ({ success: true, data: { appearance: { palette: 'grape', textSize: 15 } } }) } });
    await appearance.load();
    assert.deepEqual(asked, [['/appearance/shop/state', {}]]);
    assert.equal(appearance.loaded, true);
    assert.equal(appearance.current.value.palette, 'grape');
    assert.equal(appearance.current.value.textSize, 15);
    assert.equal(appearance.current.value.mode, 'dark', 'no mode chosen : the theme the browser shows');
    assert.deepEqual(themes, [], 'the theme stays');
    assert.deepEqual(kept, { palette: 'grape', textSize: 15 });
    assert.equal(drawn.at(-1).palette, 'grape');
});

test('the root user has no path : the server goes by its token', async () => {
    const { appearance, asked } = service({ user: { userType: 'ROOT' } });
    await appearance.load();
    assert.equal(asked[0][0], '/appearance/root/state');
});

test('a person who chose a mode sees it, in any browser', async () => {
    const { appearance, themes } = service({ answers: { state: () => ({ success: true, data: { appearance: { mode: 'light' } } }) } });
    await appearance.load();
    assert.deepEqual(themes, ['LIGHT']);
    assert.equal(appearance.current.value.mode, 'light');
});

test('changes are drawn at once and saved a moment later, in one request', async (t) => {
    t.mock.timers.enable({ apis: ['setTimeout'] });
    const { appearance, asked } = service();
    const states = [];
    appearance.saving.subscribe((state) => states.push(state));
    appearance.change({ palette: 'sunset' });
    appearance.change({ flat: true });
    appearance.change({ palette: 'forest' });
    assert.equal(appearance.current.value.palette, 'forest');
    assert.equal(appearance.current.value.flat, true);
    assert.equal(drawn.length, 3, 'each change is drawn');
    assert.deepEqual(asked, [], 'nothing saved yet');
    t.mock.timers.tick(500);
    await new Promise((resolve) => setImmediate(resolve));
    assert.deepEqual(asked, [['/appearance/shop/save', { palette: 'forest', flat: true }]]);
    assert.deepEqual(states, ['idle', 'saving', 'saved']);
    assert.deepEqual(kept, { palette: 'forest', flat: true });
});

test('a refused save keeps the changes on screen and sends them again with the next change', async () => {
    let refuse = true;
    const { appearance, asked } = service({ answers: { save: (body) => refuse ? new Error('offline') : { success: true, data: { appearance: body } } } });
    appearance.change({ textSize: 16 });
    await appearance.save();
    assert.equal(appearance.saving.value, 'failed');
    assert.equal(appearance.current.value.textSize, 16, 'still drawn');
    refuse = false;
    appearance.change({ font: 'inter' });
    await appearance.save();
    assert.deepEqual(asked.at(-1), ['/appearance/shop/save', { textSize: 16, font: 'inter' }]);
    assert.equal(appearance.saving.value, 'saved');
});

test('reset : colours, font and size as they come ; a chosen mode stays', async () => {
    const { appearance, asked } = service({ answers: { state: () => ({ success: true, data: { appearance: { mode: 'system', palette: 'berry', font: 'lato' } } }), reset: () => ({ success: true, data: { appearance: {} } }) } });
    await appearance.load();
    await appearance.reset();
    assert.deepEqual(asked[1], ['/appearance/shop/reset', {}]);
    assert.equal(appearance.current.value.palette, 'brand');
    assert.equal(appearance.current.value.font, 'default');
    assert.equal(appearance.current.value.mode, 'system');
    await appearance.save();
    assert.deepEqual(asked[2], ['/appearance/shop/save', { mode: 'system' }], 'the mode is saved again');
});

test('the switch of the top bar stays this browser\'s own until the person chooses a mode', async () => {
    const { appearance, asked, themes } = service();
    appearance.toggleTheme();
    await new Promise((resolve) => setImmediate(resolve));
    assert.deepEqual(themes, ['LIGHT']);
    assert.equal(appearance.current.value.mode, 'light');
    await appearance.save();
    assert.deepEqual(asked, [], 'nothing reaches the server');
});

test('once a mode is chosen, the switch of the top bar changes it, saved', async () => {
    const { appearance, asked, themes } = service({ answers: { state: () => ({ success: true, data: { appearance: { mode: 'dark' } } }) } });
    await appearance.load();
    appearance.toggleTheme();
    assert.deepEqual(themes, ['LIGHT']);
    await appearance.save();
    assert.deepEqual(asked.at(-1), ['/appearance/shop/save', { mode: 'light' }]);
});

test('a change made while the person is read stays, and is saved', async () => {
    let answer;
    const { appearance, asked } = service({ answers: { state: () => answer } });
    answer = { success: true, data: { appearance: { palette: 'ocean', textSize: 13 } } };
    appearance.change({ palette: 'aurora' });
    await appearance.load();
    assert.equal(appearance.current.value.palette, 'aurora');
    assert.equal(appearance.current.value.textSize, 13);
    await appearance.save();
    assert.deepEqual(asked.at(-1), ['/appearance/shop/save', { palette: 'aurora' }]);
});

test('nobody signed in : nothing is asked', async () => {
    const { appearance, asked } = service({ user: null });
    await appearance.load();
    assert.deepEqual(asked, []);
});

test('another tab changed the appearance : this one shows it at once, and saves nothing', async () => {
    const { appearance, asked, themes } = service();
    listeners.storage({ key: 'AM_APPEARANCE', newValue: JSON.stringify({ palette: 'lagoon', mode: 'light', textSize: 13 }) });
    assert.equal(appearance.current.value.palette, 'lagoon');
    assert.equal(appearance.current.value.textSize, 13);
    assert.deepEqual(themes, ['LIGHT']);
    listeners.storage({ key: 'USER', newValue: '{}' });
    listeners.storage({ key: 'AM_APPEARANCE', newValue: '{not json' });
    assert.equal(appearance.current.value.palette, 'lagoon', 'other keys and broken values change nothing');
    await appearance.save();
    assert.deepEqual(asked, []);
});

test('the logo of the top bar : the file of each theme, or the picture of the colouring picked ; a gallery of each', async () => {
    const { appearance } = service({ answers: { state: () => ({ success: true, data: { appearance: { logoDark: 'gold' } } }) } });
    await appearance.load();
    await new Promise((resolve) => setImmediate(resolve));
    assert.equal(appearance.logoFor(true), 'data:gold');
    assert.equal(appearance.logoFor(false), 'assets/brand/logo-light.svg', 'the original : its file');
    assert.equal(appearance.logos.value.paintable, true);
    assert.equal(appearance.logos.value.gallery.dark.length, 11);
    assert.equal(appearance.logos.value.gallery.light.find((one) => one.key === 'ink').src, 'data:ink');
    assert.equal(appearance.logos.value.gallery.dark[0].src, 'assets/brand/logo-white.svg');
});

test('another brand\'s logo keeps its file whatever is picked', async () => {
    logoText = '<svg><path d="M1 1" fill="red"/></svg>';
    try {
        const { appearance } = service({ answers: { state: () => ({ success: true, data: { appearance: { logoDark: 'gold', logoLight: 'ink' } } }) } });
        await appearance.load();
        await new Promise((resolve) => setImmediate(resolve));
        assert.equal(appearance.logos.value.paintable, false);
        assert.equal(appearance.logoFor(true), 'assets/brand/logo-white.svg');
        assert.equal(appearance.logoFor(false), 'assets/brand/logo-light.svg');
    } finally {
        logoText = LOGO;
    }
});
