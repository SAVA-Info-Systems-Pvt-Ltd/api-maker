#!/usr/bin/env node
/**
 * Writes the brand colours of the palette into the icons of the pages.
 *
 * The icons (src/assets/images/icons/*.svg) are shown with <img>, and an image can not read the variables of
 * src/assets/styles/root-styles.css : their brand colours are written in them, in the stops of a few named gradients.
 * This script writes the colour of each stop again from its step of the palette, so a new brand reaches the icons :
 *
 *   node scripts/brand-icons.js            the icons take the colours of the palette
 *   node scripts/brand-icons.js --check    lists the icons whose colours are not the palette's (npm test runs it)
 *
 * A gradient is found by its id and its stops are taken in order, so running it again changes nothing.
 */

const fs = require('fs');
const path = require('path');

const ROOT = path.join(__dirname, '..');
const PALETTE_FILE = path.join(ROOT, 'src/assets/styles/root-styles.css');
const ICONS_DIR = path.join(ROOT, 'src/assets/images/icons');

/** The brand sweep (blue, teal, green) in its four shades : the stops of the gradients, in order. */
const BRAND = ['--am-blue-35', '--am-teal-23', '--am-green-27'];
const LIGHT = ['--am-blue-63', '--am-teal-45', '--am-green-54'];
const MID = ['--am-blue-49b', '--am-teal-30', '--am-green-35'];
const DEEP = ['--am-blue-27', '--am-teal-17', '--am-green-18'];

/** The steps of the palette of each gradient of the icons, stop by stop. */
const GRADIENT_STEPS = {
    amBrandGradient: BRAND,
    amBrandLight: LIGHT,
    amBrandMid: MID,
    amBrandDeep: DEEP,
    amCheckGradient: BRAND.slice(1),
    paint0_linear_10865_7707: MID,
};

/** The icons which draw a gradient of one of these names in other shades. */
const ICON_GRADIENT_STEPS = {
    'ide-light.svg': { amBrandDeep: BRAND },
    'test-cases-light.svg': { amBrandDeep: BRAND },
    'security-report.svg': { amBrandGradient: MID, amCheckGradient: MID.slice(1) },
};

/** The value of every step of the palette (the `:root` block of root-styles.css), by its name. */
function readPalette(file = PALETTE_FILE) {
    const text = fs.readFileSync(file, 'utf8');
    const block = text.slice(text.indexOf(':root {'), text.indexOf('html.DARK {'));
    const steps = {};
    for (const [, name, value] of block.matchAll(/(--am-[a-z]+-\d+[a-z]?):\s*(#[0-9a-fA-F]{6})\s*;/g)) steps[name] = value;
    return steps;
}

/** The text of an icon (`name` : its file name) with the colours of the palette in its brand gradients. */
function withPaletteColours(svg, steps, name = '') {
    const own = ICON_GRADIENT_STEPS[name] || {};
    return svg.replace(/<linearGradient id="([^"]+)"[^>]*>[\s\S]*?<\/linearGradient>/g, (gradient, id) => {
        const names = own[id] || GRADIENT_STEPS[id];
        if (!names) return gradient;
        let stop = 0;
        return gradient.replace(/stop-color="#[0-9a-fA-F]{6}"/g, () => {
            const name = names[stop++];
            if (!name || !steps[name]) throw new Error(`gradient ${id} : no step of the palette for its stop ${stop}`);
            return `stop-color="${steps[name].toUpperCase()}"`;
        });
    });
}

/** The icons, with their text now and their text in the colours of the palette. */
function icons(steps = readPalette()) {
    return fs.readdirSync(ICONS_DIR)
        .filter(name => name.endsWith('.svg'))
        .sort()
        .map(name => {
            const file = path.join(ICONS_DIR, name);
            const text = fs.readFileSync(file, 'utf8');
            return { name, file, text, wanted: withPaletteColours(text, steps, name) };
        });
}

if (require.main === module) {
    const all = icons();
    const stale = all.filter(icon => icon.text !== icon.wanted);
    if (process.argv.includes('--check')) {
        stale.forEach(icon => console.log(`not in the colours of the palette : ${icon.name}`));
        process.exit(stale.length ? 1 : 0);
    }
    stale.forEach(icon => fs.writeFileSync(icon.file, icon.wanted));
    console.log(`${stale.length} of ${all.length} icons took the colours of the palette.`);
}

module.exports = { GRADIENT_STEPS, ICON_GRADIENT_STEPS, readPalette, withPaletteColours, icons };
