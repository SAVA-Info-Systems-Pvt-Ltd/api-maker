/* eslint-disable */
// The brand of the panel is in two places, so another brand is a change of files, not of code :
//   - src/assets/brand/ : the logos, the favicons, the rocket of the loaders ;
//   - src/assets/styles/root-styles.css : every colour (the palette), which the icons of the pages take through
//     scripts/brand-icons.js.
// These tests keep it so : every colour of the code is a step of the palette, the -rgb twin of a step says the same
// colour, the icons are in the colours of the palette, and the brand files the code names are there.
//
//   node --test tests/
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const brandIcons = require('../../scripts/brand-icons');

const ROOT = path.join(__dirname, '../..');
const PALETTE_FILE = path.join(ROOT, 'src/assets/styles/root-styles.css');

/** The files of the repository under src/ and common/ (git knows them ; the symlinks of common/ are left out). */
function files() {
    const out = execFileSync('git', ['ls-files', '-z', '--cached', '--others', '--exclude-standard', 'src', 'common'], { cwd: ROOT, encoding: 'utf8' });
    return out.split('\0').filter(Boolean).filter(file => fs.existsSync(path.join(ROOT, file)) && !fs.lstatSync(path.join(ROOT, file)).isSymbolicLink());
}

/** Files whose colours are not the panel's : vendor code, the logos of other products, type declarations, data. */
const NOT_OURS = [
    /^src\/app\/shared\/c\/code-logo\//,
    /^src\/types\//,
    /^src\/assets\/json\//,
];

/** Lines which hold a colour on purpose, each with its reason. */
const ALLOWED = [
    // The colour pictures are flattened onto when they lose their transparency : a setting sent to the server.
    { file: 'src/app/modules/ssr-websites/services/ssr-images.ts', line: /^\s*background: '#ffffff',$/ },
];

const COLOUR = /(?<![\w&/\-$%])#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3})(?![0-9a-zA-Z_-])|\brgba?\(\s*\d|\bhsla?\(\s*\d/;

/** The code of a file without its comments (their colours are words, not paint), keeping the line numbers. */
function code(file, text) {
    const blank = match => match.replace(/[^\n]/g, ' ');
    if (file.endsWith('.html')) text = text.replace(/<!--[\s\S]*?-->/g, blank);
    text = text.replace(/\/\*[\s\S]*?\*\//g, blank);
    return text.replace(/(?<![:'"\w\\])\/\/[^\n]*/g, blank);
}

/** What a line paints with : not the data of a url(...), not the selectors which read an inline style, not a mask. */
function paint(line) {
    return line
        .replace(/url\([^)]*\)/g, '')
        .replace(/\[style\*="[^"]*"\]/g, '')
        .replace(/(?:-webkit-)?mask(?:-image)?\s*:[^;]*/g, '');
}

test('every colour of the panel is a step of the palette', () => {
    const found = [];
    for (const file of files()) {
        if (!/\.(ts|js|html|scss|css)$/.test(file) || file === 'src/assets/styles/root-styles.css') continue;
        if (NOT_OURS.some(pattern => pattern.test(file))) continue;
        let text = fs.readFileSync(path.join(ROOT, file), 'utf8');
        if (file === 'src/assets/primeng-theme/theme.css') {
            // PrimeNG's stock named ramps : no rule of the panel reads them.
            const at = text.indexOf("/* PrimeNG's stock named ramps");
            assert.ok(at >= 0, 'theme.css lost the note before its stock ramps');
            text = text.slice(0, at) + text.slice(text.indexOf('}', at) + 1);
        }
        code(file, text).split('\n').forEach((line, index) => {
            if (!COLOUR.test(paint(line))) return;
            if (ALLOWED.some(allowed => allowed.file === file && allowed.line.test(line))) return;
            found.push(`${file}:${index + 1}: ${line.trim().slice(0, 140)}`);
        });
    }
    assert.deepEqual(found, [], 'a colour written in the code : make it a step of src/assets/styles/root-styles.css and use var(--am-...)');
});

test('the -rgb twin of every step says the colour of the step', () => {
    const text = fs.readFileSync(PALETTE_FILE, 'utf8');
    const block = text.slice(text.indexOf(':root {'), text.indexOf('html.DARK {'));
    const twins = Object.fromEntries([...block.matchAll(/(--am-[a-z]+-\d+[a-z]?)-rgb:\s*([^;]+);/g)].map(m => [m[1], m[2].trim()]));
    const wrong = [];
    for (const [name, hex] of Object.entries(brandIcons.readPalette())) {
        const rgb = [1, 3, 5].map(at => parseInt(hex.slice(at, at + 2), 16)).join(', ');
        if (twins[name] !== rgb) wrong.push(`${name}-rgb: ${rgb};  (it says ${twins[name] === undefined ? 'nothing' : twins[name]})`);
    }
    assert.deepEqual(wrong, []);
});

/**
 * The steps of the palette which say another step (`--am-accent-27: var(--am-green-27);`) : ACCENT and BRIDGE, the
 * partners of the brand blue that the Appearance page re-points. Each with the step it says.
 */
function aliases() {
    const text = fs.readFileSync(PALETTE_FILE, 'utf8');
    const block = text.slice(text.indexOf(':root {'), text.indexOf('html.DARK {'));
    return Object.fromEntries([...block.matchAll(/(--am-[a-z]+-\d+[a-z]?(?:-rgb)?):\s*var\((--am-[a-z]+-\d+[a-z]?(?:-rgb)?)\)\s*;/g)].map(m => [m[1], m[2]]));
}

test('an alias of the palette says a step of the palette, and its twin says the twin of that step', () => {
    const steps = brandIcons.readPalette();
    const said = aliases();
    const names = Object.keys(said).filter(name => !name.endsWith('-rgb'));
    assert.ok(names.length >= 10, `only ${names.length} aliases`);
    const wrong = [];
    for (const name of names) {
        if (!steps[said[name]]) wrong.push(`${name} says ${said[name]}, which is no step`);
        if (said[`${name}-rgb`] !== `${said[name]}-rgb`) wrong.push(`${name}-rgb says ${said[`${name}-rgb`]}, not ${said[name]}-rgb`);
        // An alias says the step of its own lightness : ACCENT 27 is GREEN 27.
        if (said[name].replace(/^--am-[a-z]+-/, '') !== name.replace(/^--am-[a-z]+-/, '')) wrong.push(`${name} says ${said[name]}`);
    }
    assert.deepEqual(wrong, []);
});

test('the steps a file names are in the palette', () => {
    const steps = new Set([...Object.keys(brandIcons.readPalette()), ...Object.keys(aliases()).filter(name => !name.endsWith('-rgb'))]);
    const missing = new Set();
    for (const file of files()) {
        if (!/\.(ts|js|html|scss|css)$/.test(file) || NOT_OURS.some(pattern => pattern.test(file))) continue;
        const text = fs.readFileSync(path.join(ROOT, file), 'utf8');
        for (const [, name] of text.matchAll(/(--am-[a-z]+-\d+[a-z]?)(?:-rgb)?(?![\w-])/g)) {
            if (!steps.has(name)) missing.add(`${file} : ${name}`);
        }
    }
    assert.deepEqual([...missing], []);
});

test('the icons of the pages are in the colours of the palette (else : node scripts/brand-icons.js)', () => {
    const stale = brandIcons.icons().filter(icon => icon.text !== icon.wanted).map(icon => icon.name);
    assert.deepEqual(stale, []);
});

test('the icons take a new brand completely, and the palette back byte for byte', () => {
    const steps = brandIcons.readPalette();
    const brandSteps = [...new Set([
        ...Object.values(brandIcons.GRADIENT_STEPS).flat(),
        ...Object.values(brandIcons.ICON_GRADIENT_STEPS).flatMap(own => Object.values(own).flat()),
    ])];
    const other = { ...steps };
    brandSteps.forEach(name => { other[name] = '#123456'; });
    const old = new RegExp(brandSteps.map(name => steps[name].slice(1)).join('|'), 'i');
    for (const icon of brandIcons.icons(steps)) {
        const recoloured = brandIcons.withPaletteColours(icon.text, other, icon.name);
        assert.ok(!old.test(recoloured), `${icon.name} keeps a colour of the old brand`);
        assert.equal(brandIcons.withPaletteColours(recoloured, steps, icon.name), icon.text, icon.name);
    }
});

test('the brand files the code names are in src/assets/brand', () => {
    const named = new Set();
    const oldFolder = [];
    for (const file of files()) {
        if (!/\.(ts|js|html|scss|css)$/.test(file)) continue;
        const text = fs.readFileSync(path.join(ROOT, file), 'utf8');
        for (const [, name] of text.matchAll(/assets\/brand\/([\w.-]+)/g)) named.add(name);
        if (/assets\/images\/logo\//.test(text)) oldFolder.push(file);
    }
    assert.deepEqual(oldFolder, [], 'the logos moved to src/assets/brand');
    assert.ok(named.size >= 10, `only ${named.size} brand files named`);
    for (const name of named) assert.ok(fs.existsSync(path.join(ROOT, 'src/assets/brand', name)), `src/assets/brand/${name}`);
    // The light variant the themeIcon pipe asks for in the light theme.
    assert.ok(fs.existsSync(path.join(ROOT, 'src/assets/brand/logo_docs-light.svg')));
});
