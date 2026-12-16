/* eslint-disable */
// The Appearance page (src/app/modules/accounts/appearance) drawn by Angular itself : its real template, with the real
// dropdown and tooltips of PrimeNG, in jsdom. The service is a stand-in which keeps what it was asked and draws the
// change, as AppearanceS does.
//
//   node --test tests/appearance/appearance-render.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { angular, modules, load, settle, words, ROOT } = require('../render/angular');
const brandIcons = require('../../scripts/brand-icons');

let testing;
let found;
let AppearanceC;
let AppearancePreviewC;
let FontPreviewD;
let engine;
/** The requests to Google Fonts the page made : each the fonts asked for, and which weights. */
const fontLoads = [];
/** The titles the page gave the browser tab. */
const titles = [];
let declared;
let Service;
let current = null;

/** The palette of root-styles.css, the aliases resolved : what the page reads before a palette covers it. */
function palette() {
    const text = fs.readFileSync(path.join(ROOT, 'src/assets/styles/root-styles.css'), 'utf8');
    const block = text.slice(text.indexOf(':root {'), text.indexOf('html.DARK {'));
    const steps = { ...brandIcons.readPalette() };
    for (const [, name, said] of block.matchAll(/(--am-[a-z]+-\d+[a-z]?):\s*var\((--am-[a-z]+-\d+[a-z]?)\)\s*;/g)) steps[name] = steps[said];
    return steps;
}
const BASE = palette();

test.afterEach(() => {
    current?.fixture.destroy();
    current = null;
});

test.before(async () => {
    ({ testing } = await angular());
    // jsdom lays nothing out : the dropdown's scroll to its picked option is a no-op here.
    HTMLElement.prototype.scrollIntoView = HTMLElement.prototype.scrollIntoView || function scrollIntoView() {};
    document.defaultView.matchMedia = document.defaultView.matchMedia || (() => ({ matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {} }));
    found = await modules('@angular/platform-browser/animations', 'primeng/api', 'primeng/dropdown', 'primeng/tooltip', 'rxjs');
    Service = class AppearanceS {};
    const cache = new Map();
    const stand = {
        'common/app/services/general-c.s': { GeneralCS: class GeneralCS {} },
        '../../../../services/utils/appearance.s': { AppearanceS: Service, LOGO_FILES: { dark: 'assets/brand/logo-white.svg', light: 'assets/brand/logo-light.svg' } },
        '../../../../shared/appearance/appearance-dom': {
            baseColours: () => BASE,
            loadGoogleFonts: (doc, fonts, load = 'all') => fontLoads.push({ keys: fonts.map((one) => one.key), load }),
        },
        '../../../shared/appearance/appearance-dom': {
            loadGoogleFonts: (doc, fonts, load = 'all') => fontLoads.push({ keys: fonts.map((one) => one.key), load }),
        },
    };
    ({ AppearanceC } = load('src/app/modules/accounts/appearance/appearance-c/appearance.c.ts', found, stand, cache));
    ({ AppearancePreviewC } = load('src/app/modules/accounts/appearance/preview-c/appearance-preview.c.ts', found, stand, cache));
    ({ FontPreviewD } = load('src/app/modules/accounts/appearance/font-preview.directive.ts', found, stand, cache));
    engine = load('src/app/shared/appearance/appearance-engine.ts', found, stand, cache);
    declared = {
        imports: [
            found['@angular/common'].CommonModule, found['@angular/forms'].FormsModule, found['@angular/platform-browser/animations'].NoopAnimationsModule,
            found['primeng/dropdown'].DropdownModule, found['primeng/tooltip'].TooltipModule,
        ],
        declarations: [AppearanceC, AppearancePreviewC, FontPreviewD],
    };
});

/** Draws the page with a stand-in of the service, the person's appearance being `kept`. */
async function draw(kept = {}, paintable = true) {
    const { BehaviorSubject } = found.rxjs;
    const gallery = (logos, theme) => logos.map((one) => ({ key: one.key, name: one.name, src: `/pictures/${theme}-${one.key}.svg` }));
    const asked = [];
    let stored = { ...kept };
    const service = {
        loaded: true,
        current: new BehaviorSubject(engine.normalize(stored)),
        saving: new BehaviorSubject('idle'),
        logos: new BehaviorSubject({
            paintable, dark: '/pictures/dark-chosen.svg', light: '/pictures/light-chosen.svg',
            gallery: paintable ? { dark: gallery(engine.LOGOS_DARK, 'dark'), light: gallery(engine.LOGOS_LIGHT, 'light') } : { dark: [], light: [] },
        }),
        load: async () => asked.push(['load']),
        save: async () => asked.push(['save']),
        reset: async () => {
            asked.push(['reset']);
            stored = {};
            service.current.next(engine.normalize(stored));
        },
        change: (changes) => {
            asked.push(['change', changes]);
            stored = { ...stored, ...changes };
            service.current.next(engine.normalize(stored));
        },
    };
    testing.TestBed.resetTestingModule();
    testing.TestBed.configureTestingModule({ ...declared, providers: [
        { provide: Service, useValue: service },
        { provide: Reflect.getMetadata('design:paramtypes', AppearanceC)[1], useValue: { setNewTitle: (title) => titles.push(title) } },
    ] });
    const fixture = testing.TestBed.createComponent(AppearanceC);
    fixture.detectChanges();
    await settle(fixture);
    const element = fixture.nativeElement;
    const at = (hook) => element.querySelector(`[data-test="${hook}"]`);
    const all = (selector) => [...element.querySelectorAll(selector)];
    current = { fixture, component: fixture.componentInstance, element, at, all, asked, service };
    return current;
}

const checked = (button) => button?.getAttribute('aria-checked') === 'true';

test('a person who chose nothing sees the panel as it comes, every choice in its place', async () => {
    titles.length = 0;
    const { at, all } = await draw();
    assert.deepEqual(titles, ['Appearance'], 'the browser tab names the page');
    assert.match(words(at('appearance')), /^Appearance Follows you to every browser Reset to default/);
    assert.equal(at('ap-reset').disabled, true, 'nothing to reset');
    // The theme : the one the browser shows.
    assert.deepEqual(all('[data-test^="ap-mode-"]').map((button) => words(button)), ['Light', 'Dark', 'System']);
    assert.equal(checked(at('ap-mode-dark')), true);
    assert.ok(at('ap-mode-dark').classList.contains('btn-primary'));
    // Eleven palettes and the person's own colours, the brand picked, its tick on it.
    const tiles = all('.ap-tile');
    assert.equal(tiles.length, engine.PALETTES.length + 1);
    assert.deepEqual(tiles.map((tile) => tile.querySelector('.ap-tile__name').textContent.trim()).slice(0, 3), ['Brand', 'Ocean', 'Indigo']);
    assert.equal(words(tiles[tiles.length - 1]), 'Your colours Pick any two.');
    assert.equal(checked(at('ap-palette-brand')), true);
    assert.ok(at('ap-palette-brand').querySelector('.ap-tile__check'));
    assert.equal(at('ap-custom'), null, 'the fields of your colours wait for their tile');
    assert.equal(checked(at('ap-style-gradients')), true);
    // The corners : as they come.
    assert.deepEqual(all('[data-test^="ap-radius-"]').map((button) => words(button)), ['Square', 'Small', 'Medium · Default', 'Large', 'Round']);
    assert.equal(checked(at('ap-radius-default')), true);
    assert.match(words(at('ap-shape')), /The corners of the panel, as they come\./);
    // The text : the font of the panel, the size of the panel.
    assert.match(words(at('ap-text')), /Font Default Roboto where installed, else your system font\./);
    assert.deepEqual(all('[data-test^="ap-size-"]').map((button) => words(button)), ['A 12', 'A 13', 'A 14 · Default', 'A 15', 'A 16']);
    assert.equal(checked(at('ap-size-14')), true);
    // The preview in both themes.
    assert.ok(at('ap-preview-dark') && at('ap-preview-light'));
    assert.match(words(at('ap-preview-light')), /^Light Development Testing Security Me Orders API 3 new GET \/orders 12 ms/);
});

test('a palette is picked in one click : drawn at once, saved by the service', async () => {
    const { fixture, at, asked } = await draw();
    at('ap-palette-grape').click();
    await settle(fixture);
    assert.deepEqual(asked, [['change', { palette: 'grape' }]]);
    assert.equal(checked(at('ap-palette-grape')), true);
    assert.equal(checked(at('ap-palette-brand')), false);
    assert.equal(at('ap-reset').disabled, false);
    // A second click on it asks nothing.
    at('ap-palette-grape').click();
    await settle(fixture);
    assert.equal(asked.length, 1);
});

test('the corners are picked in one click : each button draws its own corner, whatever the corners are', async () => {
    const { fixture, at, all, asked } = await draw();
    const corners = () => all('.ap-corner__glyph').map((glyph) => glyph.style.borderTopLeftRadius);
    assert.deepEqual(corners(), ['0px', '2.5px', '5px', '7.5px', '10px']);
    at('ap-radius-square').click();
    await settle(fixture);
    assert.deepEqual(asked, [['change', { radius: 'square' }]]);
    assert.equal(checked(at('ap-radius-square')), true);
    assert.equal(checked(at('ap-radius-default')), false);
    assert.equal(at('ap-reset').disabled, false);
    assert.match(words(at('ap-shape')), /Sharp corners on every box, button, badge and field\./);
    assert.deepEqual(corners(), ['0px', '2.5px', '5px', '7.5px', '10px'], 'the pictures stay');
    at('ap-radius-square').click();
    await settle(fixture);
    assert.equal(asked.length, 1, 'a second click asks nothing');
});

test('the picture of a palette is its sweep, one colour with flat colours', async () => {
    const { fixture, at, asked, component } = await draw({ palette: 'sunset' });
    // jsdom keeps no gradient in a style : the tile's picture is read where the page made it.
    const art = () => component.tiles.find((tile) => tile.key === 'sunset').art;
    assert.match(art(), /linear-gradient/);
    at('ap-style-flat').click();
    await settle(fixture);
    assert.deepEqual(asked, [['change', { flat: true }]]);
    assert.equal(checked(at('ap-style-flat')), true);
    assert.doesNotMatch(art(), /gradient/);
    assert.match(words(at('ap-colours')), /One solid colour for buttons, chips and headers\./);
});

test('your colours start from the palette on screen, and take a swatch, a picked colour or a typed one', async () => {
    const { fixture, at, all, asked, component } = await draw({ palette: 'brand' });
    at('ap-palette-custom').click();
    await settle(fixture);
    assert.deepEqual(asked[0], ['change', { palette: 'custom', custom: { primary: BASE['--am-blue-35'], accent: BASE['--am-accent-27'] } }]);
    assert.ok(at('ap-custom'));
    assert.equal(all('[data-test="ap-custom-primary"] .ap-swatch').length, engine.PALETTES.length + 3);
    // A swatch.
    all('[data-test="ap-custom-accent"] .ap-swatch')[2].click();
    await settle(fixture);
    assert.equal(asked[1][1].custom.accent, component.SWATCHES[2]);
    assert.equal(asked[1][1].custom.primary, BASE['--am-blue-35'], 'the other colour stays');
    // A typed colour : nothing until it is one, kept in small letters.
    const field = at('ap-hex-primary');
    for (const typed of ['#7c', '#7C3AED']) {
        field.value = typed;
        field.dispatchEvent(new Event('input'));
        await settle(fixture);
    }
    assert.equal(asked.length, 3);
    assert.equal(asked[2][1].custom.primary, '#7c3aed');
    // Left with what is no colour, the field shows the colour again.
    field.value = 'blue';
    field.dispatchEvent(new Event('input'));
    await settle(fixture);
    field.dispatchEvent(new Event('blur'));
    await settle(fixture);
    assert.equal(asked.length, 3);
    assert.equal(field.value, '#7c3aed');
});

test('the font and the size of the text', async () => {
    const { fixture, at, asked, component, element } = await draw();
    component.pickFont('inter');
    await settle(fixture);
    assert.deepEqual(asked, [['change', { font: 'inter' }]]);
    assert.match(words(at('ap-text')), /Inter Made for screens\. Clear when small\./);
    at('ap-size-16').click();
    await settle(fixture);
    assert.deepEqual(asked[1], ['change', { textSize: 16 }]);
    assert.equal(checked(at('ap-size-16')), true);
    assert.match(words(at('ap-text')), /The text of every page is larger : 16 px instead of 14\. Boxes and icons keep their sizes\./);
    // Each font of the list draws its name in itself.
    element.querySelector('[data-test="ap-font"] .p-dropdown').click();
    await settle(fixture);
    const options = [...document.querySelectorAll('.ap-font-panel .ap-font-item')];
    assert.equal(options.length, engine.FONTS.length);
    const poppins = options.find((one) => one.getAttribute('data-test') === 'ap-font-poppins');
    assert.match(poppins.querySelector('.ap-font-item__name').style.fontFamily, /^"?Poppins"?, /);
    assert.match(words(poppins), /Poppins Aa Bb 123 Geometric, with character\./);
    // Under their headings, each with how many fonts it holds.
    const headings = [...document.querySelectorAll('.ap-font-panel .ap-font-group')].map((one) => words(one));
    assert.deepEqual(headings.slice(0, 3), ['In the panel 2', 'On your computer 3', `Google Fonts : sans serif ${engine.FONTS.filter((one) => one.group === 'Google Fonts : sans serif').length}`]);
    // The fonts of Google in the list are asked for to show their names : the regular weight, never a file of the panel.
    await new Promise((resolve) => setTimeout(resolve, 80));
    const previews = fontLoads.filter((one) => one.load === 'preview').flatMap((one) => one.keys);
    assert.ok(previews.includes('poppins') && previews.includes('open-sans'));
    assert.ok(!previews.includes('roboto') && !previews.includes('default'));
});

test('the weight of the text, and the font of the code editors and its weight', async () => {
    const { fixture, at, all, asked } = await draw({ font: 'fira-sans' });
    // The weights Fira Sans has, each a button which draws "Aa" at its weight ; regular drawn.
    assert.deepEqual(all('[data-test^="ap-weight-"]').map((one) => one.getAttribute('data-test')),
        engine.fontOf('fira-sans').weights.map((weight) => `ap-weight-${weight}`));
    assert.equal(checked(at('ap-weight-400')), true);
    assert.equal(at('ap-weight-300').querySelector('.ap-weight__glyph').style.fontWeight, '300');
    assert.match(words(at('ap-text')), /Weight .* The text of every page as it comes\. Bold stays bold\./);
    at('ap-weight-300').click();
    await settle(fixture);
    assert.deepEqual(asked.at(-1), ['change', { fontWeight: 300 }]);
    assert.equal(checked(at('ap-weight-300')), true);
    assert.match(words(at('ap-text')), /The text of every page is drawn at 300 Light instead of 400 Regular\./);
    // A font without that weight draws the nearest it has, and says so.
    const { fixture: second, at: at2 } = await draw({ font: 'roboto', fontWeight: 300 });
    await settle(second);
    assert.equal(checked(at2('ap-weight-400')), true);
    assert.match(words(at2('ap-text')), /Roboto has no 300 : the text of every page is drawn at 400 Regular, the nearest it has\./);

    // The code editors : JetBrains Mono as they come, its weights, a sample in it.
    const { fixture: third, at: at3, all: all3, asked: asked3, component } = await draw();
    assert.match(words(at3('ap-editor')), /Code editors Font JetBrains Mono Made for code\. Tall letters\./);
    assert.match(at3('ap-code-sample').style.fontFamily, /^"?JetBrains Mono"?, /);
    assert.equal(all3('[data-test^="ap-editor-weight-"]').length, engine.editorFontOf('jetbrains-mono').weights.length);
    component.pickEditorFont('fira-code');
    await settle(third);
    assert.deepEqual(asked3.at(-1), ['change', { editorFont: 'fira-code' }]);
    assert.match(at3('ap-code-sample').style.fontFamily, /^"?Fira Code"?, /);
    assert.deepEqual(all3('[data-test^="ap-editor-weight-"]').map((one) => one.getAttribute('data-test')),
        [300, 400, 500, 600, 700].map((weight) => `ap-editor-weight-${weight}`));
    at3('ap-editor-weight-500').click();
    await settle(third);
    assert.deepEqual(asked3.at(-1), ['change', { editorWeight: 500 }]);
    assert.equal(at3('ap-code-sample').style.fontWeight, '500');
    // The page draws the sample in the font of the editors : asked for at every weight.
    assert.ok(fontLoads.some((one) => one.load === 'all' && one.keys.includes('fira-code')));
    assert.equal(at3('ap-reset').disabled, false, 'a font of the editors is something to reset');
});

test('the theme, and System which follows the computer', async () => {
    const { fixture, at, asked } = await draw({ mode: 'light' });
    assert.equal(checked(at('ap-mode-light')), true);
    at('ap-mode-system').click();
    await settle(fixture);
    assert.deepEqual(asked, [['change', { mode: 'system' }]]);
    assert.match(words(at('ap-mode')), /Light or dark, as your computer is set\./);
});

test('reset brings the panel as it comes, and the bar says whether the choices are saved', async () => {
    const { fixture, at, asked, service } = await draw({ palette: 'forest', textSize: 13 });
    assert.equal(at('ap-reset').disabled, false);
    service.saving.next('saving');
    await settle(fixture);
    assert.equal(words(at('ap-saving')), 'Saving…');
    service.saving.next('failed');
    await settle(fixture);
    assert.match(words(at('ap-saving')), /Not saved/);
    assert.ok(at('ap-saving').querySelector('.fa-exclamation-triangle'));
    service.saving.next('saved');
    await settle(fixture);
    assert.equal(words(at('ap-saving')), 'Saved to your account');
    at('ap-reset').click();
    await settle(fixture);
    assert.deepEqual(asked, [['reset']]);
    assert.equal(checked(at('ap-palette-brand')), true);
    assert.equal(at('ap-reset').disabled, true);
});

test('leaving the page saves what waits', async () => {
    const { fixture, asked } = await draw();
    fixture.destroy();
    current = null;
    assert.deepEqual(asked, [['save']]);
});

test('a logo for each theme : each gallery on the colour of its top bar, the previews show the ones picked', async () => {
    const { fixture, at, all, asked } = await draw();
    assert.equal(all('[data-test="ap-logos-dark"] .ap-logo').length, engine.LOGOS_DARK.length);
    assert.equal(all('[data-test="ap-logos-light"] .ap-logo').length, engine.LOGOS_LIGHT.length);
    assert.ok(all('[data-test="ap-logos-dark"] .ap-logo').every((tile) => tile.classList.contains('ap-logo--dark')));
    assert.equal(checked(at('ap-logo-dark-original')), true);
    assert.equal(checked(at('ap-logo-light-original')), true);
    assert.equal(at('ap-logo-dark-gold').querySelector('img').getAttribute('src'), '/pictures/dark-gold.svg');
    at('ap-logo-dark-gold').click();
    await settle(fixture);
    at('ap-logo-light-ink').click();
    await settle(fixture);
    assert.deepEqual(asked, [['change', { logoDark: 'gold' }], ['change', { logoLight: 'ink' }]]);
    assert.equal(checked(at('ap-logo-dark-gold')), true);
    assert.equal(checked(at('ap-logo-light-ink')), true);
    assert.equal(at('ap-reset').disabled, false, 'a logo is something to reset');
    assert.equal(at('ap-preview-dark').querySelector('.pv__logo').getAttribute('src'), '/pictures/dark-chosen.svg');
    assert.equal(at('ap-preview-light').querySelector('.pv__logo').getAttribute('src'), '/pictures/light-chosen.svg');
});

test('the logo of another brand keeps its own colours : the page says so', async () => {
    const { at, all } = await draw({}, false);
    assert.equal(all('.ap-logo').length, 0);
    assert.match(words(at('ap-logo-own')), /keeps its own colours/);
});
