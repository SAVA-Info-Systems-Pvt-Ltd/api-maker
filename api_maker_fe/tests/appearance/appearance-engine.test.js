/* eslint-disable */
// The appearance of the panel (src/app/shared/appearance) : what a person keeps, the colours of every palette in both
// themes, flat colours, and what keeps the panel as it comes for everybody who picks nothing.
//
//   node --test tests/appearance/appearance-engine.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { load, ROOT } = require('../support/loader');
const brandIcons = require('../../scripts/brand-icons');

const engine = load('src/app/shared/appearance/appearance-engine.ts');
const dom = load('src/app/shared/appearance/appearance-dom.ts', {
    '../../../../common/app/enums/ELocalStorage': { ELocalStorage: { THEME: 'THEME' } },
    '../../../../common/app/enums/EThemeType': { EThemeType: { DARK: 'DARK', LIGHT: 'LIGHT' } },
});

const PALETTE_FILE = path.join(ROOT, 'src/assets/styles/root-styles.css');
const APPEARANCE_SCSS = path.join(ROOT, 'src/assets/styles/appearance.scss');
const read = (file) => fs.readFileSync(path.join(ROOT, file), 'utf8');

/** Every step of the palette as root-styles.css says it : hex steps, and the aliases resolved. */
function palette() {
    const text = fs.readFileSync(PALETTE_FILE, 'utf8');
    const block = text.slice(text.indexOf(':root {'), text.indexOf('html.DARK {'));
    const steps = { ...brandIcons.readPalette() };
    for (const [, name, said] of block.matchAll(/(--am-[a-z]+-\d+[a-z]?):\s*var\((--am-[a-z]+-\d+[a-z]?)\)\s*;/g)) steps[name] = steps[said];
    return steps;
}

const BASE = palette();
const full = (more = {}) => engine.normalize({ ...more });

test('a person who chose nothing sees the panel as it comes', () => {
    assert.deepEqual(engine.normalize({}), engine.DEFAULT_APPEARANCE);
    assert.deepEqual(engine.normalize(null), engine.DEFAULT_APPEARANCE);
    assert.equal(engine.normalize({}, 'light').mode, 'light', 'the theme the browser shows, for a person who chose no mode');
    assert.equal(engine.paletteCss(full(), BASE), '', 'no style is added');
    assert.deepEqual(engine.paletteSteps(full(), BASE), {});
    assert.equal(engine.isBrandColours(full()), true);
    assert.equal(engine.textScaleOf(14), 1);
});

test('what the panel does not know shows its default', () => {
    const kept = engine.normalize({
        mode: 'dim', palette: 'neon', font: 'comic', textSize: 40, flat: 'yes', custom: { primary: 'red' }, radius: 'blob',
        fontWeight: 450, editorFont: 'comic-mono', editorWeight: 'bold',
    });
    assert.deepEqual(kept, engine.DEFAULT_APPEARANCE);
    // Your colours without both colours is the brand.
    assert.equal(engine.normalize({ palette: 'custom' }).palette, 'brand');
    assert.equal(engine.normalize({ palette: 'custom', custom: { primary: '#7C3AED', accent: '#db2777' } }).palette, 'custom');
    assert.deepEqual(engine.normalize({ palette: 'grape', custom: { primary: '#7C3AED', accent: '#db2777' } }).custom, { primary: '#7c3aed', accent: '#db2777' });
});

test('the palettes, fonts and sizes are names the server keeps', () => {
    const name = /^[a-z0-9-]{1,40}$/;
    for (const one of [...engine.PALETTES, ...engine.FONTS, ...engine.EDITOR_FONTS, ...engine.RADII]) assert.match(one.key, name);
    assert.equal(new Set(engine.EDITOR_FONTS.map((one) => one.key)).size, engine.EDITOR_FONTS.length);
    assert.equal(new Set(engine.RADII.map((one) => one.key)).size, engine.RADII.length);
    assert.equal(new Set(engine.PALETTES.map((one) => one.key)).size, engine.PALETTES.length);
    assert.equal(new Set(engine.FONTS.map((one) => one.key)).size, engine.FONTS.length);
    assert.equal(engine.PALETTES[0].key, 'brand');
    assert.equal(engine.FONTS[0].key, 'default');
    for (const size of engine.TEXT_SIZES) assert.ok(size >= 10 && size <= 20, `${size} : the server keeps 10 to 20`);
    // The words name no product : a white label keeps them.
    for (const one of [...engine.PALETTES, ...engine.FONTS]) assert.ok(!/API Maker/i.test(`${one.name} ${one.mood || one.note}`), one.key);
});

test('the default font is the stack the panel had, word for word', () => {
    const styles = read('src/assets/styles/styles.scss');
    assert.ok(styles.includes(`font-family: var(--am-font-ui, ${engine.DEFAULT_FONT_STACK}) !important;`), 'styles.scss falls back to the same stack');
    // Every font of its own is a file of the panel, declared in appearance.scss.
    const scss = fs.readFileSync(APPEARANCE_SCSS, 'utf8');
    for (const font of engine.FONTS) {
        const own = /"(AM [^"]+)"/.exec(font.stack)?.[1];
        if (!own) continue;
        assert.ok(scss.includes(`font-family: "${own}";`), `${own} has its @font-face`);
    }
    for (const [, file] of scss.matchAll(/url\('\/assets\/styles\/fonts\/([^']+)'\)/g)) {
        assert.ok(fs.existsSync(path.join(ROOT, 'src/assets/styles/fonts', file)), file);
    }
});

test('oklch and back gives the colour again', () => {
    for (const hex of ['#0c53a4', '#00893f', '#0a6a5f', '#ffffff', '#000000', '#61afef', '#ff00aa']) {
        assert.equal(engine.hexOfOklch(engine.oklchOfHex(hex)), hex);
    }
    // A chroma no screen shows is lowered : the colour stays a colour.
    assert.match(engine.hexOfOklch({ l: 0.5, c: 0.6, h: 140 }), /^#[0-9a-f]{6}$/);
});

test('a palette keeps the lightness of every step it recolours', () => {
    for (const palette of engine.PALETTES.slice(1)) {
        const steps = engine.paletteSteps(full({ palette: palette.key }), BASE);
        for (const [name, hex] of Object.entries(steps)) {
            const from = name.startsWith('--am-accent-') ? BASE[name.replace('accent', 'green')]
                : name.startsWith('--am-bridge-') ? BASE[engine.BRIDGE_STEPS[name.replace('--am-bridge-', '')].of]
                    : BASE[name];
            const delta = Math.abs(engine.oklchOfHex(hex).l - engine.oklchOfHex(from).l);
            assert.ok(delta < 0.012, `${palette.key} ${name} : lightness moved by ${delta.toFixed(3)}`);
        }
    }
});

test('every palette reads in the dark theme and in the light theme', () => {
    const contrast = engine.contrastOf;
    const white = BASE['--am-slate-100'];
    const dark = { canvas: BASE['--am-slate-05'], panel: BASE['--am-slate-12'] };
    const light = { canvas: BASE['--am-slate-95'], panel: BASE['--am-slate-100'] };
    const checks = [];
    // What the brand itself reaches : white on the end of the brand gradient of a button (green 31) is 3.4, so a palette
    // is held to 4.5 or to the brand's own value, whichever is lower.
    const brand = engine.brandColours(full(), BASE);
    const least = (step, wanted) => Math.min(wanted, contrast(white, brand[step]) - 0.05);
    const custom = { palette: 'custom', custom: { primary: '#facc15', accent: '#a3e635' } }; // yellow and lime : the hardest
    for (const appearance of [...engine.PALETTES.map((one) => ({ palette: one.key })), custom]) {
        for (const flat of [false, true]) {
            const colours = engine.brandColours(full({ ...appearance, flat }), BASE);
            const name = `${appearance.palette}${flat ? ' flat' : ''}`;
            // White text on a button, a chip, the avatar : the brand colours a gradient goes through.
            for (const step of ['--am-blue-35', '--am-blue-39', '--am-bridge-23', '--am-accent-27', '--am-accent-31']) {
                checks.push([`${name} : white on ${step}`, contrast(white, colours[step]), least(step, 4.5)]);
            }
            // Links and bright text of the dark theme, links of the light theme.
            checks.push([`${name} : ${'--am-blue-66'} on the dark canvas`, contrast(colours['--am-blue-66'], dark.canvas), 7]);
            checks.push([`${name} : ${'--am-blue-66'} on a dark panel`, contrast(colours['--am-blue-66'], dark.panel), 5.5]);
            checks.push([`${name} : ${'--am-blue-35'} on a light panel`, contrast(colours['--am-blue-35'], light.panel), 7]);
            checks.push([`${name} : ${'--am-blue-35'} on the light canvas`, contrast(colours['--am-blue-35'], light.canvas), 6]);
        }
    }
    const weak = checks.filter(([, value, least]) => value < least).map(([what, value, least]) => `${what} : ${value.toFixed(2)} < ${least}`);
    assert.deepEqual(weak, []);
    assert.ok(checks.length > 200);
});

test('the colours of success, danger and code are no palette\'s', () => {
    const names = Object.keys(engine.paletteSteps(full({ palette: 'sunset' }), BASE));
    assert.ok(names.length > 50);
    assert.ok(names.every((name) => /^--am-(blue|accent|bridge)-\w+$/.test(name)), names.filter((name) => !/^--am-(blue|accent|bridge)-/.test(name)).join(', '));
    for (const step of engine.FIXED_BLUE_STEPS) assert.ok(!names.includes(`--am-blue-${step}`), `--am-blue-${step} keeps its colour`);
    // The blue steps of code : the token rules of the code editors.
    const code = new Set();
    const monaco = read('src/assets/public/monaco-editor/index.js');
    for (const [, step] of monaco.matchAll(/foreground:\s*ink\('--am-blue-(\d+[a-z]?)'\)/g)) code.add(step);
    for (const step of code) assert.ok(engine.FIXED_BLUE_STEPS.includes(step), `--am-blue-${step} paints code : FIXED_BLUE_STEPS`);
});

test('the blue steps a palette recolours are every blue step of the palette but the code colours', () => {
    const blues = Object.keys(brandIcons.readPalette()).filter((name) => name.startsWith('--am-blue-')).map((name) => name.replace('--am-blue-', ''));
    const wanted = blues.filter((step) => !engine.FIXED_BLUE_STEPS.includes(step)).sort();
    assert.deepEqual([...engine.BLUE_STEPS].sort(), wanted, 'a new blue step : add it to BLUE_STEPS, or to FIXED_BLUE_STEPS if it paints code');
});

test('ACCENT and BRIDGE are the aliases of root-styles.css, and flat colours give each the blue it meets', () => {
    const text = fs.readFileSync(PALETTE_FILE, 'utf8');
    const said = Object.fromEntries([...text.matchAll(/(--am-(?:accent|bridge)-\d+):\s*var\((--am-[a-z]+-\d+)\);/g)].map((m) => [m[1], m[2]]));
    const accents = Object.keys(said).filter((name) => name.startsWith('--am-accent-')).map((name) => name.replace('--am-accent-', ''));
    assert.deepEqual(accents.sort(), Object.keys(engine.ACCENT_STEPS).sort());
    for (const [step, bridge] of Object.entries(engine.BRIDGE_STEPS)) assert.equal(said[`--am-bridge-${step}`], bridge.of, `--am-bridge-${step}`);
    assert.equal(Object.keys(said).filter((name) => name.startsWith('--am-bridge-')).length, Object.keys(engine.BRIDGE_STEPS).length);

    // Flat colours : drawn with the palette (the frames of the panel get it too), for the brand's colours as well.
    const flat = engine.flatAliasCss();
    assert.ok(flat.startsWith('html.am-flat:root{'));
    assert.ok(engine.paletteCss(full({ flat: true }), BASE).includes(flat), 'flat colours alone draw the aliases');
    assert.ok(!engine.paletteCss(full({ palette: 'grape' }), BASE).includes('am-flat'), 'gradients do not');
    for (const [step, meets] of Object.entries(engine.ACCENT_STEPS)) {
        assert.ok(flat.includes(`--am-accent-${step}:var(${meets});`), `--am-accent-${step} : ${meets}`);
        assert.ok(flat.includes(`--am-accent-${step}-rgb:var(${meets}-rgb);`), `--am-accent-${step}-rgb`);
    }
    for (const [step, bridge] of Object.entries(engine.BRIDGE_STEPS)) {
        assert.ok(flat.includes(`--am-bridge-${step}:var(${bridge.meets});`), `--am-bridge-${step} : ${bridge.meets}`);
        assert.ok(flat.includes(`--am-bridge-${step}-rgb:var(${bridge.meets}-rgb);`), `--am-bridge-${step}-rgb`);
    }
});

test('flat colours make every gradient of the palette file one colour', () => {
    const text = fs.readFileSync(PALETTE_FILE, 'utf8');
    const scss = fs.readFileSync(APPEARANCE_SCSS, 'utf8');
    const flatTokens = new Set([...scss.matchAll(/(--am-(?:grad|page)-[\w-]+):\s*(?:linear-gradient\(|none\b)/g)].map((m) => m[1]));
    // Lines and masks stay what they are : they are no wash of colour.
    const patterns = ['--am-grad-canvas-streaks', '--am-grad-grid-x', '--am-grad-grid-y', '--am-grad-grid-fade'];
    const missing = [];
    for (const [, name, value] of text.matchAll(/(--am-(?:grad|page)-[\w-]+):\s*([^;]+);/g)) {
        if (!/gradient\(/.test(value) || patterns.includes(name) || flatTokens.has(name)) continue;
        // A gradient of the brand steps only : flat ACCENT and BRIDGE already make it one colour.
        const stops = [...value.matchAll(/var\((--am-[a-z]+-\d+[a-z]?)(?:-rgb)?\)/g)].map((m) => m[1]);
        const ones = new Set(stops.map((stop) => {
            const accent = /^--am-accent-(\d+)$/.exec(stop);
            const bridge = /^--am-bridge-(\d+)$/.exec(stop);
            return accent ? engine.ACCENT_STEPS[accent[1]] : bridge ? engine.BRIDGE_STEPS[bridge[1]].meets : stop;
        }));
        const alpha = new Set([...value.matchAll(/,\s*(\.?\d+(?:\.\d+)?)\)\s*\d*%?/g)].map((m) => m[1]));
        if (ones.size === 1 && alpha.size <= 1) continue;
        missing.push(name);
    }
    assert.deepEqual([...new Set(missing)], [], 'a gradient of root-styles.css without its flat colour in appearance.scss');
});

test('inside a gradient with the brand blue, green, teal and cyan are ACCENT and BRIDGE', () => {
    // The pages of their own (iframes), the loader before the panel and the sign in pages keep the brand.
    const skip = [/^src\/assets\/public\//, /^src\/index\.html$/, /^src\/app\/modules\/auth\//];
    const out = execFileSync('git', ['ls-files', '-z', '--cached', '--others', '--exclude-standard', 'src', 'common'], { cwd: ROOT, encoding: 'utf8' });
    const files = out.split('\0').filter(Boolean).filter((file) => /\.(scss|css|ts|html|js)$/.test(file) && !skip.some((one) => one.test(file)))
        .filter((file) => fs.existsSync(path.join(ROOT, file)) && !fs.lstatSync(path.join(ROOT, file)).isSymbolicLink());
    const found = [];
    for (const file of files) {
        const text = read(file);
        for (const match of text.matchAll(/(?:repeating-)?(?:linear|radial|conic)-gradient\(/g)) {
            let depth = 0;
            let end = match.index;
            for (let at = text.indexOf('(', match.index); at < text.length; at++) {
                if (text[at] === '(') depth++;
                else if (text[at] === ')' && --depth === 0) { end = at + 1; break; }
            }
            const gradient = text.slice(match.index, end);
            if (/--am-blue-\d/.test(gradient) && /--am-(?:green|teal|cyan)-\d/.test(gradient)) {
                found.push(`${file}:${text.slice(0, match.index).split('\n').length}`);
            }
        }
    }
    assert.deepEqual(found, [], 'name the partner of the blue : --am-accent-<L> for green, --am-bridge-<L> for teal or cyan');
});

test('the icons are painted with the gradients brand-icons.js writes into them', () => {
    assert.deepEqual(JSON.parse(JSON.stringify(engine.ICON_GRADIENTS)), brandIcons.GRADIENT_STEPS);
    assert.deepEqual(JSON.parse(JSON.stringify(engine.ICON_OWN_GRADIENTS)), brandIcons.ICON_GRADIENT_STEPS);
    const icon = read('src/assets/images/icons/custom.svg');
    assert.equal(engine.paintIcon(icon, 'custom.svg', full(), BASE), icon, 'the brand leaves an icon as it is');
    const grape = engine.paintIcon(icon, 'custom.svg', full({ palette: 'grape' }), BASE);
    assert.notEqual(grape, icon);
    assert.ok(!/stop-color="#0C53A4"/i.test(grape), 'the brand blue is gone');
    assert.equal(grape.replace(/stop-color="#[0-9a-fA-F]{6}"/g, ''), icon.replace(/stop-color="#[0-9a-fA-F]{6}"/g, ''), 'only stops change');
    // Flat : every stop of a gradient is its first colour.
    const flat = engine.paintIcon(icon, 'custom.svg', full({ flat: true }), BASE);
    const stops = [...flat.matchAll(/stop-color="(#[0-9a-fA-F]{6})"/g)].map((m) => m[1].toLowerCase());
    assert.ok(stops.length >= 3);
    assert.equal(new Set(stops).size, 1);
    assert.equal(stops[0], BASE['--am-blue-35']);
});

test('the steps the page reads are steps of the palette', () => {
    const missing = engine.baseStepNames().filter((name) => !BASE[name]);
    assert.deepEqual(missing, []);
});

test('the size of a text follows the person, a relative one through its parent', () => {
    const scaled = dom.scaledSize;
    assert.equal(scaled('13px'), 'calc(13px * var(--am-text-scale, 1))');
    assert.equal(scaled(' .875rem '), 'calc(.875rem * var(--am-text-scale, 1))');
    assert.equal(scaled('10pt'), 'calc(10pt * var(--am-text-scale, 1))');
    assert.equal(scaled('calc(1rem + 2px)'), 'calc(calc(1rem + 2px) * var(--am-text-scale, 1))');
    for (const same of ['0', '0px', '1.2em', '80%', 'inherit', 'smaller', 'var(--x)', 'calc(1em + 2px)', 'calc(100% - 2px)', '1.5', 'normal',
        'calc(13px * var(--am-text-scale, 1))', 'clamp(12px, 2vw, 16px)']) {
        assert.equal(scaled(same), null, same);
    }
});

test('the corners : from square to round, as they come by default, a circle stays a circle', () => {
    assert.equal(engine.DEFAULT_APPEARANCE.radius, 'default');
    assert.equal(engine.radiusScaleOf('default'), 1);
    assert.deepEqual(engine.RADII.map((one) => one.scale), [0, 0.5, 1, 1.5, 2], 'from square to round');
    assert.equal(engine.normalize({ radius: 'round' }).radius, 'round');
    assert.equal(engine.radiusScaleOf('blob'), 1, 'a key the panel does not know : as they come');

    const rounded = dom.roundedLength;
    const formula = (len) => `calc(${len} * min(var(--am-radius-scale, 1), 1) + min(${len}, 8px) * max(var(--am-radius-scale, 1) - 1, 0))`;
    assert.equal(rounded('10px'), formula('10px'));
    assert.equal(rounded(' .25rem '), formula('.25rem'));
    assert.equal(rounded('999px'), formula('999px'), 'a pill stays a pill, or turns square');
    assert.equal(rounded('calc(.25rem - 1px)'), formula('calc(.25rem - 1px)'));
    for (const same of ['0', '0px', '50%', '100%', 'calc(50% - 2px)', 'var(--am-panel-radius)', 'calc(var(--am-panel-radius) - 2px)', 'inherit', formula('4px')]) {
        assert.equal(rounded(same), null, same);
    }
    const value = dom.roundedValue;
    assert.equal(value('6px 6px 0 0'), `${formula('6px')} ${formula('6px')} 0 0`);
    assert.equal(value('10px / 20px'), `${formula('10px')} / ${formula('20px')}`);
    assert.equal(value('50%'), null);
    assert.equal(value(value('8px')), null, 'once only');

    // What the formula draws : smaller in proportion, a large corner larger by 8 px at most for each step.
    const draw = (px, scale) => px * Math.min(scale, 1) + Math.min(px, 8) * Math.max(scale - 1, 0);
    assert.deepEqual([0, 0.5, 1, 1.5, 2].map((scale) => draw(4, scale)), [0, 2, 4, 6, 8]);
    assert.deepEqual([0, 0.5, 1, 1.5, 2].map((scale) => draw(18, scale)), [0, 9, 18, 22, 26]);
});

test('flat colours paint the pictures of the panel itself : brand gradients of the palette, other lights gone', () => {
    assert.equal(dom.paintedFileOf('/assets/images/icons/api-testing.svg'), 'api-testing.svg');
    assert.equal(dom.paintedFileOf('/assets/brand/logo_docs-light.svg'), 'logo_docs-light.svg');
    assert.equal(dom.paintedFileOf('assets/brand/launchpad-icon.svg'), 'launchpad-icon.svg', 'a path of the page, without its first slash');
    assert.equal(dom.paintedFileOf('/assets/brand/logo-light.svg'), undefined, 'the logo of the top bar has its own colourings');
    assert.equal(dom.paintedFileOf('/assets/images/runtimes/nodejs.svg'), undefined, 'a logo of another product keeps its colours');

    const flat = full({ flat: true });
    const docs = engine.paintIcon(read('src/assets/brand/logo_docs-light.svg'), 'logo_docs-light.svg', flat, BASE);
    for (const gradient of docs.match(/<linearGradient[\s\S]*?<\/linearGradient>/g)) {
        assert.equal(new Set(gradient.match(/stop-color="[^"]+"/g)).size, 1, 'one colour');
    }
    const launchpad = engine.paintIcon(read('src/assets/brand/launchpad-icon.svg'), 'launchpad-icon.svg', flat, BASE);
    const stopsOf = (id) => new RegExp(`<(?:linear|radial)Gradient id="${id}"[\\s\\S]*?<\\/(?:linear|radial)Gradient>`).exec(launchpad)[0];
    assert.deepEqual(new Set(stopsOf('tile').match(/stop-color="[^"]+"/g)), new Set(['stop-color="#10284a"']), 'a sweep : its first colour');
    for (const glow of ['glowBlue', 'glowGreen']) assert.deepEqual(new Set(stopsOf(glow).match(/stop-opacity="[^"]+"/g)), new Set(['stop-opacity="0"']), `${glow} : a light is gone`);
    const sheen = engine.flatSvgGradient('<linearGradient id="s"><stop offset="0" stop-color="#ffffff" stop-opacity="0.22"/><stop offset="1" stop-color="#ffffff" stop-opacity="0"/></linearGradient>', false);
    assert.equal(new Set(sheen.match(/stop-opacity="[^"]+"/g)).size, 1);
    assert.ok(sheen.includes('stop-opacity="0"'), 'a white which fades : a sheen, gone');
    assert.equal(engine.paintIcon(read('src/assets/brand/launchpad-icon.svg'), 'launchpad-icon.svg', full({ palette: 'grape' }), BASE),
        read('src/assets/brand/launchpad-icon.svg'), 'a palette leaves the gradients it does not know');
});

test('a mode shows its theme', () => {
    assert.equal(dom.themeOfMode('dark'), 'DARK');
    assert.equal(dom.themeOfMode('light'), 'LIGHT');
});

test('the logos : names the server keeps, steps of the palette, colours which read on their top bar', () => {
    const logo = read('src/assets/brand/logo-light.svg');
    assert.equal(engine.isPaintableLogo(logo), true);
    assert.equal(engine.isPaintableLogo(read('src/assets/brand/logo-white.svg')), true, 'the dark file draws the same shapes');
    assert.equal(engine.isPaintableLogo(read('src/assets/brand/favicon.svg')), false, 'another picture is not the logo');
    const contrast = engine.contrastOf;
    const resolve = (step) => {
        const accent = /^--am-accent-(\w+)$/.exec(step);
        return (accent ? BASE[`--am-green-${accent[1]}`] : BASE[step]) || '';
    };
    for (const [dark, logos, bar] of [[true, engine.LOGOS_DARK, BASE['--am-slate-12']], [false, engine.LOGOS_LIGHT, BASE['--am-slate-100']]]) {
        assert.equal(logos[0].key, 'original');
        assert.equal(logos[0].parts, undefined, 'the original is the file itself');
        assert.equal(new Set(logos.map((one) => one.key)).size, logos.length);
        for (const one of logos.slice(1)) {
            assert.match(one.key, /^[a-z0-9-]{1,40}$/);
            assert.deepEqual(Object.keys(one.parts).sort(), [...new Set(engine.LOGO_SHAPES)].sort(), one.key);
            for (const step of Object.values(one.parts)) assert.ok(resolve(step), `${one.key} : ${step} is a step of the palette`);
            // The words of the logo read on the top bar of their theme.
            for (const part of ['api', 'maker']) {
                const value = contrast(resolve(one.parts[part]), bar);
                assert.ok(value >= 3, `${dark ? 'dark' : 'light'} ${one.key} ${part} : ${value.toFixed(2)} on its top bar`);
            }
            // Painted : only the colours change, every shape gets its part's colour.
            const colours = Object.fromEntries(Object.entries(one.parts).map(([part, step]) => [part, resolve(step)]));
            const painted = engine.paintLogo(logo, colours);
            assert.equal(painted.replace(/(fill|stroke)="[^"]*"/g, ''), logo.replace(/(fill|stroke)="[^"]*"/g, ''), one.key);
            assert.ok(painted.includes(`fill="${colours.api}"`), `${one.key} : the word API`);
        }
    }
    assert.equal(engine.paintLogo('<svg><path d="M1 1" fill="red"/></svg>', {}), '<svg><path d="M1 1" fill="red"/></svg>', 'another logo stays');
    assert.deepEqual([engine.normalize({ logoDark: 'gold', logoLight: 'ink' }).logoDark, engine.normalize({ logoDark: 'gold', logoLight: 'ink' }).logoLight], ['gold', 'ink']);
    assert.deepEqual([engine.normalize({ logoDark: 'ink', logoLight: 'neon' }).logoDark, engine.normalize({ logoLight: 'neon' }).logoLight], ['original', 'original'], 'a logo of the other theme, or none the panel knows');
});

test('flat colours : a gradient is one colour, glass and glows are gone, lines and rings stay', () => {
    const layer = dom.flatLayer;
    assert.equal(layer('linear-gradient(135deg, var(--am-blue-35) 0%, var(--am-accent-27) 100%)'), 'linear-gradient(var(--am-blue-35), var(--am-blue-35))');
    assert.equal(layer('linear-gradient(90deg, rgba(var(--h-brand-a-rgb), .5) 0%, rgba(var(--h-brand-b-rgb), .5) 100%) border-box'),
        'linear-gradient(rgba(var(--h-brand-a-rgb), .5), rgba(var(--h-brand-a-rgb), .5)) border-box', 'what follows the gradient stays');
    // A line which glows in its middle : its colour ; a light which sweeps : gone.
    assert.equal(layer('linear-gradient(180deg, rgba(var(--h-brand-a-rgb), 0) 0%, rgba(var(--h-brand-a-rgb), .4) 50%, rgba(var(--h-brand-b-rgb), 0) 100%)'),
        'linear-gradient(rgba(var(--h-brand-a-rgb), .4), rgba(var(--h-brand-a-rgb), .4))');
    assert.equal(layer('linear-gradient(105deg, rgba(var(--am-slate-100-rgb), 0) 30%, rgba(var(--am-slate-100-rgb), var(--d-sheen)) 50%, rgba(var(--am-slate-100-rgb), 0) 70%)'),
        'none');
    // Lights : gone, a layer of nothing in their place.
    assert.equal(layer('radial-gradient(260px 60px at var(--mx, 50%) 100%, rgba(var(--h-brand-a-rgb), var(--h-spot)) 0%, rgba(var(--h-brand-a-rgb), 0) 70%)'), 'none');
    assert.equal(layer('radial-gradient(120% 110% at 0% 0%, rgba(var(--am-blue-35-rgb), .5) 0%, rgba(var(--am-blue-35-rgb), 0) 55%) border-box'), 'none border-box');
    // Textures (streaks and grids too faint to say anything) : gone.
    assert.equal(layer('repeating-linear-gradient(135deg, transparent 0 140px, rgba(var(--am-blue-66-rgb), .04) 140px 141px, transparent 141px 320px)'), 'none');
    assert.equal(layer('linear-gradient(to right, rgba(var(--am-blue-66-rgb), .1) 1px, transparent 1px)'), 'none');
    // A scale of meaning : its colours side by side, flat bands from half way to half way.
    assert.equal(layer('linear-gradient(90deg, var(--am-green-44) 0%, var(--am-amber-50) 50%, var(--am-red-61) 100%)'),
        'linear-gradient(90deg, var(--am-green-44) 0% 25%, var(--am-amber-50) 25% 75%, var(--am-red-61) 75% 100%)');
    assert.equal(layer('linear-gradient(90deg, var(--im-info) 0%, var(--im-warn) 60%, var(--im-bad) 100%)'),
        'linear-gradient(90deg, var(--im-info) 0% 30%, var(--im-warn) 30% 80%, var(--im-bad) 80% 100%)', 'colours named by what they mean');
    assert.equal(layer('linear-gradient(var(--x-good), var(--x-bad))'), 'linear-gradient(var(--x-good) 0% 50%, var(--x-bad) 50% 100%)');
    assert.equal(layer('linear-gradient(90deg, var(--am-red-44) 0%, var(--am-red-61) 100%)'), 'linear-gradient(var(--am-red-44), var(--am-red-44))', 'one family is no scale');
    // Kept : patterns (lines, dots, stripes, checks), one colour, images.
    for (const kept of [
        'radial-gradient(circle at center, var(--content-tertiary) 1.1px, transparent 1.6px)',
        'repeating-linear-gradient(135deg, rgba(var(--am-slate-100-rgb), .18) 0 4px, transparent 4px 8px)',
        'repeating-conic-gradient(var(--sw-well) 0% 25%, transparent 0% 50%) 50%/18px 18px',
        'linear-gradient(45deg, rgba(var(--tc-run-rgb), .45) 25%, rgba(var(--tc-run-rgb), .2) 25%, rgba(var(--tc-run-rgb), .2) 50%, rgba(var(--tc-run-rgb), .45) 50%, rgba(var(--tc-run-rgb), .45) 75%, rgba(var(--tc-run-rgb), .2) 75%)',
        'linear-gradient(rgba(var(--am-blue-35-rgb), .05), rgba(var(--am-blue-35-rgb), .05))',
        'linear-gradient(var(--h-field), var(--h-field)) padding-box',
        'url(/assets/images/x.svg)',
        'none',
    ]) assert.equal(layer(kept), null, kept);
    assert.equal(dom.flatBackground('radial-gradient(60% 75% at 0% 0%, rgba(var(--acc), var(--h-glow)) 0%, rgba(var(--acc), 0) 72%), var(--h-menu-bg)'),
        'none, var(--h-menu-bg)', 'a shorthand which holds a variable');
    assert.equal(dom.familyOf('var(--am-amber-52)'), 'amber');
    assert.equal(dom.familyOf('var(--gt-good)'), 'green');
    assert.equal(dom.familyOf('var(--status-error-rgb)'), 'red');
    assert.equal(dom.familyOf('var(--book)'), undefined);
    assert.equal(dom.familyOf('var(--am-blue-35)'), undefined);

    // A mask which fades : gone, what it faded shows whole. A ring, lines, a mask of several layers : kept.
    const mask = dom.flatMask;
    assert.equal(mask('linear-gradient(90deg, transparent 0%, black 45%, black 80%, transparent 100%)'), 'none');
    assert.equal(mask('radial-gradient(ellipse at center, black 25%, transparent 80%)'), 'none');
    assert.equal(mask('radial-gradient(farthest-side, transparent calc(100% - 3px), var(--am-slate-00) calc(100% - 3px))'), null, 'a ring');
    assert.equal(mask('var(--captcha-ink), linear-gradient(90deg, transparent 0%, #000 12%, #000 88%, transparent 100%)'), null);
    assert.equal(mask('url(#x)'), null);
    assert.equal(dom.flatValue('-webkit-mask-image', 'linear-gradient(90deg, transparent 35%, black 100%)'), 'none');
    assert.equal(dom.flatBackground('var(--h-bar)'), null);

    const shadow = dom.flatShadow;
    assert.equal(shadow('0 4px 10px -4px rgba(var(--h-chip-glow), .35), inset 0 1px 0 rgba(var(--am-slate-100-rgb), .25)'), 'none', 'a glow and a light edge');
    assert.equal(shadow('0 30px 60px -20px rgba(var(--am-slate-00-rgb), .85), 0 0 0 1px rgba(var(--am-slate-00-rgb), .3), inset 0 1px 0 rgba(var(--am-slate-100-rgb), .07)'),
        '0 30px 60px -20px rgba(var(--am-slate-00-rgb), .85), 0 0 0 1px rgba(var(--am-slate-00-rgb), .3)', 'what lifts and rings stays');
    assert.equal(shadow('0 0 0 2px rgba(var(--am-blue-66-rgb), .6)'), null, 'a focus ring stays');
    assert.equal(shadow('inset 0 0 0 1px var(--am-blue-66)'), null);
    assert.equal(shadow('0 6px 18px -10px rgba(var(--am-blue-66-rgb), .9)'), 'none');
    assert.equal(shadow('none'), null);
    assert.equal(shadow('var(--h-menu-shadow)'), null, 'a variable : its own value is flattened where it is set');

    const value = dom.flatValue;
    assert.equal(value('backdrop-filter', 'blur(22px) saturate(140%)'), 'none');
    assert.equal(value('-webkit-backdrop-filter', 'none'), null);
    assert.equal(value('filter', 'drop-shadow(0 0 6px rgba(var(--h-brand-a-rgb), .3))'), 'none');
    assert.equal(value('filter', 'brightness(1.3) drop-shadow(0 1px 2px rgba(var(--am-slate-00-rgb), .4))'), null);
    assert.equal(value('text-shadow', '0 0 12px rgba(var(--am-blue-66-rgb), .6)'), 'none');
    assert.equal(value('--h-bar', 'linear-gradient(90deg, rgba(var(--am-blue-35-rgb), .14) 0%, rgba(var(--am-blue-35-rgb), 0) 34%), linear-gradient(180deg, var(--am-slate-16) 0%, var(--am-slate-12) 100%)'),
        'linear-gradient(rgba(var(--am-blue-35-rgb), .14), rgba(var(--am-blue-35-rgb), .14)), linear-gradient(var(--am-slate-16), var(--am-slate-16))');
    assert.equal(value('--h-menu-shadow', '0 30px 60px -20px rgba(var(--am-blue-14-rgb), .38)'), 'none');
    assert.equal(value('--h-glow', '.11'), null);
    assert.equal(value('color', 'red'), null);
    assert.deepEqual(dom.splitOutside('rgba(1, 2, 3) 0%, var(--a, b) 50%', ','), ['rgba(1, 2, 3) 0%', 'var(--a, b) 50%']);
});

test('the top bar sheds the same steps when its content does not fit as when the window is narrow', () => {
    const scss = read('src/app/shared/c/header/header.c.scss');
    const steps = ['shed-search', 'shed-names', 'shed-user-name', 'shed-carets', 'shed-labels'];
    const widths = ['1520', '1340', '1240', '1200', '1024'];
    steps.forEach((step, at) => {
        assert.ok(scss.includes(`@mixin ${step} {`), step);
        assert.match(scss, new RegExp(`@media \\(max-width: ${widths[at]}px\\) \\{\\s*@include ${step};`), `${step} at ${widths[at]}px`);
        const fit = [...Array(5 - at).keys()].map((n) => `.hdr--fit-${n + at + 1}`).join(', ');
        assert.ok(scss.includes(`${fit} { @include ${step}; }`) || scss.includes(`.hdr--fit-5 {\n    @include ${step};`), `${step} for ${fit}`);
    });
    const header = read('src/app/shared/c/header/header.c.ts');
    assert.match(header, /bar\.classList\.toggle\(`hdr--fit-\$\{step\}`/);
});

test('the fonts : Roboto in the panel, some two hundred of Google Fonts, Verdana and Helvetica from the computer', () => {
    const own = engine.FONTS.filter((one) => !one.google).map((one) => one.key);
    assert.deepEqual(own, ['default', 'roboto', 'system', 'classic', 'verdana']);
    assert.match(engine.fontOf('roboto').stack, /^"AM Roboto", /, 'the one font of the page in the panel');
    assert.doesNotMatch(engine.fontOf('verdana').stack, /"AM /, 'Verdana of the computer, no file of the panel');
    const google = engine.FONTS.filter((one) => one.google);
    const text = google.filter((one) => one.group !== 'Google Fonts : monospace');
    assert.ok(text.length >= 150, 'some two hundred fonts of text');
    // Only fonts for text : sans serif and serif, each with a regular and a bold weight. No display, handwriting or
    // pixel fonts (Press Start 2P, Lobster, Pacifico, VT323).
    assert.deepEqual(engine.FONT_GROUPS.filter((group) => /display|handwriting/i.test(group)), []);
    for (const one of text) {
        assert.ok(['Google Fonts : sans serif', 'Google Fonts : serif'].includes(one.group), one.key);
        assert.ok(one.weights.includes(400) && one.weights.includes(700), `${one.key} has regular and bold`);
    }
    for (const key of ['press-start-2p', 'lobster', 'pacifico', 'bebas-neue', 'orbitron', 'vt323', 'monofett']) {
        assert.equal(engine.fontOf(key).key, engine.DEFAULT_FONT, `${key} is not offered`);
        assert.equal(engine.editorFontOf(key).key, engine.DEFAULT_EDITOR_FONT, `${key} is not offered to the editors`);
    }
    // Fonts a person may have picked already are still known : now from Google Fonts.
    for (const key of ['inter', 'lato', 'poppins', 'open-sans', 'fira-code', 'jetbrains-mono']) assert.ok(engine.fontOf(key).google, key);
    for (const one of engine.FONTS) {
        assert.ok(engine.FONT_GROUPS.includes(one.group), `${one.key} has a heading`);
        assert.ok(one.weights.length > 0, `${one.key} has weights`);
        assert.deepEqual([...one.weights].sort((a, b) => a - b), [...one.weights], `${one.key} : lightest first`);
        for (const weight of one.weights) assert.ok(engine.isWeight(weight), `${one.key} ${weight}`);
        assert.ok(one.note, `${one.key} has a line about it`);
    }
    for (const one of google) {
        assert.equal(one.key, engine.keyOfFamily(one.name));
        assert.ok(one.stack.startsWith(`"${one.name}", `), `${one.key} is drawn in its own name first`);
    }
    // Every face of a file of the panel is declared, every file it names is there.
    const scss = fs.readFileSync(APPEARANCE_SCSS, 'utf8');
    assert.doesNotMatch(scss, /"AM (Inter|Lato|Poppins|Verdana)"/);
    const files = fs.readdirSync(path.join(ROOT, 'src/assets/styles/fonts')).sort();
    // The licence of a font (OFL-<font>.txt) goes with its files.
    assert.deepEqual(files.filter((file) => !/^(roboto-|JetBrainsMono|OFL-JetBrainsMono\.txt$)/.test(file)), [], 'only Roboto and JetBrains Mono are files of the panel');
});

test('the fonts of the code editors : JetBrains Mono as they come, then some forty monospace families made for code', () => {
    const fonts = engine.EDITOR_FONTS;
    assert.equal(fonts[0].key, engine.DEFAULT_EDITOR_FONT);
    assert.equal(fonts[0].stack, engine.EDITOR_FONT_STACK, 'the fontFamily of the editors, word for word');
    assert.deepEqual(fonts[0].localWeights, [400], 'its regular weight is the file of the panel');
    assert.equal(fonts[1].key, 'system-mono');
    assert.ok(fonts.length >= 40, `${fonts.length} fonts for the editors`);
    for (const one of fonts.slice(2)) assert.equal(one.group, 'Google Fonts : monospace', one.key);
    for (const key of ['fira-code', 'cascadia-code', 'source-code-pro', 'ibm-plex-mono', 'roboto-mono', 'space-mono']) {
        assert.equal(engine.editorFontOf(key).key, key);
    }
    assert.equal(engine.editorFontOf('comic-mono').key, 'jetbrains-mono', 'a font the panel does not know');
    // The stack of the editors is the one of their page and of their component.
    for (const file of ['src/assets/public/monaco-editor/index.js', 'common/app/components/monaco-editor/monaco-editor.c.ts']) {
        const text = read(file).replace(/'\s*\n?\s*\+\s*'/g, '');
        assert.ok(text.includes(engine.EDITOR_FONT_STACK), file);
    }
});

test('Google Fonts is asked for every weight of a font, or for one to show it in a list, never for a file of the panel', () => {
    const url = (keys, load) => engine.googleFontsUrl(keys.map((key) => engine.FONTS.find((one) => one.key === key)), load);
    assert.equal(url(['fira-code']), 'https://fonts.googleapis.com/css2?family=Fira+Code:wght@300;400;500;600;700&display=swap');
    assert.equal(url(['fira-code'], 'preview'), 'https://fonts.googleapis.com/css2?family=Fira+Code:wght@400&display=swap');
    assert.equal(url(['open-sans', 'share-tech-mono'], 'preview'),
        'https://fonts.googleapis.com/css2?family=Open+Sans:wght@400&family=Share+Tech+Mono:wght@400&display=swap');
    assert.equal(url(['jetbrains-mono']),
        'https://fonts.googleapis.com/css2?family=JetBrains+Mono:wght@100;200;300;500;600;700;800&display=swap', 'not its 400');
    assert.equal(url(['jetbrains-mono'], 'preview'), undefined, 'its 400 is in the panel');
    assert.equal(url(['default', 'roboto', 'verdana']), undefined);
    // A font without a regular weight shows the one nearest to it.
    assert.match(engine.googleFontsUrl([{ ...engine.fontOf('fira-code'), weights: [100, 700] }], 'preview'), /wght@100&/);
});

test('the weight of a font : the nearest it has to the person\'s, and a bold above it', () => {
    assert.equal(engine.nearestWeight([300, 400, 700], 400), 400);
    assert.equal(engine.nearestWeight([400, 700], 300), 400);
    assert.equal(engine.nearestWeight([300, 500], 400), 300, 'as near : the lighter, below regular');
    assert.equal(engine.nearestWeight([400, 600], 500), 600, 'as near : the bolder, above regular');
    assert.equal(engine.nearestWeight([], 500), 400);
    const roboto = engine.fontOf('roboto');
    assert.equal(engine.weightOf(roboto, 300), 400, 'the files of the panel have no 300');
    assert.equal(engine.boldWeightOf(engine.fontOf('fira-code'), 300), 700);
    assert.equal(engine.boldWeightOf(engine.fontOf('inter'), 600), 800);
    assert.equal(engine.boldWeightOf(engine.fontOf('verdana'), 700), 900, 'bolder than the regular weight, as CSS draws it');
    for (const weight of [100, 400, 900]) assert.ok(engine.isWeight(weight));
    for (const weight of [0, 50, 450, 1000, '400', 400.5, null]) assert.ok(!engine.isWeight(weight), String(weight));
    const kept = engine.normalize({ font: 'inter', fontWeight: 300, editorFont: 'fira-code', editorWeight: 500 });
    assert.deepEqual([kept.font, kept.fontWeight, kept.editorFont, kept.editorWeight], ['inter', 300, 'fira-code', 500]);
});

test('the font the code editors are told : nothing as they come, else its family, its weight and its stylesheet', () => {
    assert.equal(engine.editorFontFor(full()), null);
    assert.equal(engine.editorFontFor(full({ editorWeight: 450 })), null, 'a weight the panel does not know');
    assert.deepEqual(engine.editorFontFor(full({ editorWeight: 500 })), {
        family: engine.EDITOR_FONT_STACK, weight: 500,
        css: 'https://fonts.googleapis.com/css2?family=JetBrains+Mono:wght@100;200;300;500;600;700;800&display=swap',
    });
    const fira = engine.editorFontFor(full({ editorFont: 'fira-code', editorWeight: 200 }));
    assert.equal(fira.family.split(',')[0], '"Fira Code"');
    assert.equal(fira.weight, 300, 'Fira Code has no 200');
    assert.deepEqual(engine.editorFontFor(full({ editorFont: 'system-mono' })), { family: engine.editorFontOf('system-mono').stack, weight: 400 });
});

test('a weight of text reads the person\'s weight : regular and bolder ones, never the weight of an icon', () => {
    assert.equal(dom.weightedValue('400'), 'var(--am-weight-normal, 400)');
    assert.equal(dom.weightedValue(' normal '), 'var(--am-weight-normal, normal)');
    assert.equal(dom.weightedValue('bolder'), 'var(--am-weight-bold, bolder)');
    for (const same of ['700', '500', 'bold', 'lighter', 'inherit', 'var(--am-weight-normal, 400)', '']) {
        assert.equal(dom.weightedValue(same), null, same);
    }
});

test('the list of Google Fonts is the one its script writes, and every line reads', () => {
    const text = read('src/app/shared/appearance/google-fonts.ts');
    assert.match(text, /^\/\/ Written by scripts\/google-fonts\.js/);
    const lines = text.split('\n').filter((line) => line.split('|').length === 4);
    assert.equal(lines.length, engine.GOOGLE_FONTS.length);
    for (const line of lines) assert.match(line, /^[A-Za-z0-9 ]+\|[srm]\|[1-9]+\|[^`$|]*$/, line);
});
