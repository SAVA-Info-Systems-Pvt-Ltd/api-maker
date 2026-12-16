#!/usr/bin/env node
/**
 * Writes the fonts of Google Fonts the Appearance page offers : src/app/shared/appearance/google-fonts.ts.
 *
 * The list comes from the catalogue of Google Fonts (https://fonts.google.com/metadata/fonts) : the most used families
 * for the text of the panel (sans serif and serif, with a regular and a bold weight), and every monospace family made for
 * code for the code editors. Display and handwriting families (titles, posters, pixel art) are left out : they are not
 * fonts for the text of a panel. Only families with Latin letters, in one colour. Each line keeps the weights the
 * family has, so the panel asks Google for those only.
 *
 *   node scripts/google-fonts.js                       reads the catalogue from Google
 *   node scripts/google-fonts.js --from metadata.json  reads a copy of it
 *
 * The panel itself asks Google for a font only when it is drawn : nothing of Google is part of the build.
 */

const fs = require('fs');
const path = require('path');

const ROOT = path.join(__dirname, '..');
const OUT = path.join(ROOT, 'src/app/shared/appearance/google-fonts.ts');
const CATALOGUE = 'https://fonts.google.com/metadata/fonts';

/** Among how many of the most used families of text (not monospace) the list picks its own. */
const TEXT_COUNT = 300;

/** The kinds of Google Fonts the list keeps, as one letter of a line : no display and no handwriting families. */
const KINDS = { 'Sans Serif': 's', Serif: 'r', Monospace: 'm' };

/** The weights a family of text needs : the panel draws regular and bold text. One weight is a font for titles. */
const TEXT_WEIGHTS = [400, 700];

/**
 * Families the catalogue files as sans serif or serif that are made for titles : capitals only, small capitals, very
 * wide or very narrow letters, futuristic shapes.
 */
const NOT_FOR_TEXT = new Set([
    'Orbitron', 'Smooch Sans', 'Unbounded', 'Cinzel', 'Playfair Display SC', 'Montserrat Alternates', 'Yanone Kaffeesatz',
    'Alumni Sans', 'Lexend Giga', 'Lexend Zetta', 'Teko', 'Khand', 'Syne', 'Advent Pro', 'Quantico', 'Antonio',
]);

/** Families the catalogue files as monospace that are made for effect, not for code : pixel, stencil and poster ones. */
const NOT_FOR_CODE = new Set([
    'VT323', 'Monofett', 'Major Mono Display', 'Syne Mono', 'Xanh Mono', 'Nova Mono', 'Sixtyfour',
    'Sixtyfour Convergence', 'Workbench', 'Datatype',
]);

/** Code fonts the catalogue files as sans serif : every letter has one width, they belong with the monospace ones. */
const MONOSPACE_TOO = new Set([
    'Cascadia Code', 'Cascadia Mono', 'Noto Sans Mono', 'Atkinson Hyperlegible Mono', 'SUSE Mono', 'M PLUS Code Latin',
]);

/** The kind of a family, as the catalogue files it (code fonts filed elsewhere are monospace). */
function kindOf(family) {
    return MONOSPACE_TOO.has(family.family) ? 'Monospace' : family.category;
}

/** The font of the panel's own files : not asked of Google. */
const IN_THE_PANEL = new Set(['Roboto']);

/** A line about the best known families. The others get one from their kind and their weights. */
const NOTES = {
    'Inter': 'Made for screens. Clear when small.',
    'Lato': 'Warm and round.',
    'Poppins': 'Geometric, with character.',
    'Open Sans': 'The most used font of the web. Neutral and clear.',
    'Montserrat': 'Geometric and wide. Strong headings.',
    'Noto Sans': 'Plain and even. Covers most languages.',
    'Source Sans 3': 'Calm and compact. Made for interfaces.',
    'Raleway': 'Elegant and thin.',
    'Nunito': 'Rounded ends. Soft and friendly.',
    'Nunito Sans': 'Clean, with a soft touch.',
    'Work Sans': 'Simple and a little wide.',
    'Rubik': 'Slightly rounded corners.',
    'Manrope': 'Modern and tidy.',
    'DM Sans': 'Low contrast. Good when small.',
    'IBM Plex Sans': 'Technical, with character.',
    'Fira Sans': 'Narrow and very readable.',
    'PT Sans': 'Humanist. Easy on the eyes.',
    'Ubuntu': 'Round and recognisable.',
    'Mulish': 'Minimal and light.',
    'Karla': 'Quirky grotesque.',
    'Barlow': 'Slightly narrow. Calm.',
    'Plus Jakarta Sans': 'Modern geometric.',
    'Outfit': 'Geometric and fresh.',
    'Figtree': 'Clean and friendly.',
    'Lexend': 'Made to read faster.',
    'Public Sans': 'Strong and neutral.',
    'Atkinson Hyperlegible': 'Letters hard to confuse. Best for low vision.',
    'Quicksand': 'Round and light.',
    'Space Grotesk': 'Techy, with odd details.',
    'Titillium Web': 'Square and technical.',
    'Heebo': 'Compact and plain.',
    'Merriweather': 'Serif made for screens.',
    'Playfair Display': 'High contrast. Stylish.',
    'Lora': 'Calm serif for long text.',
    'PT Serif': 'Classic and sturdy.',
    'Source Serif 4': 'Book-like and clear.',
    'Roboto Slab': 'Slab serif. Bold and even.',
    'JetBrains Mono': 'Made for code. Tall letters.',
    'Fira Code': 'Code font with ligatures.',
    'Source Code Pro': 'Clean code font.',
    'IBM Plex Mono': 'Technical code font.',
    'Roboto Mono': 'Roboto, every letter one width.',
    'Ubuntu Mono': 'Narrow code font.',
    'Space Mono': 'Retro code font.',
    'Inconsolata': 'Narrow and crisp.',
    'DM Mono': 'Light, low-contrast code font.',
    'Red Hat Mono': 'Open and friendly code font.',
    'Geist Mono': 'Sharp and modern code font.',
    'Google Sans Code': 'Google\'s own code font.',
    'Courier Prime': 'Courier, made better for screens.',
    'Victor Mono': 'Slim, with cursive italics.',
    'Intel One Mono': 'Made for legibility, by Intel.',
    'Cascadia Code': 'The font of Windows Terminal. Ligatures.',
    'Cascadia Mono': 'Cascadia Code without ligatures.',
};

/** Families a person may have picked already : kept even when they are no longer among the most used. */
const KEPT = Object.keys(NOTES);

/** The key a font is saved under, as the server keeps names : small letters, digits and dashes. */
function keyOf(family) {
    return family.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '');
}

function weightsOf(family) {
    return [...new Set(Object.keys(family.fonts).filter((style) => !style.endsWith('i')).map(Number))]
        .filter((weight) => weight >= 100 && weight <= 900 && weight % 100 === 0)
        .sort((a, b) => a - b);
}

/**
 * Scripts whose families draw Latin letters as an extra : Chinese, Japanese and Korean (their letters are what they are
 * made for, and their names say so). A family made for another script with Latin letters of its own stays (Poppins).
 */
const OTHER_FIRST = new Set(['Jpan', 'Kore', 'Hans', 'Hant', 'Hani', 'Hira', 'Kana']);

function usable(family) {
    return family.subsets.includes('latin')
        && !OTHER_FIRST.has(family.primaryScript || '')
        // A Noto family of one script (Noto Sans Arabic) borrows its Latin letters from Noto Sans, which is in the list.
        && !(family.isNoto && family.primaryScript)
        && !/symbols/i.test(family.family)
        && !(family.colorCapabilities || []).length
        && weightsOf(family).length > 0
        && !IN_THE_PANEL.has(family.family);
}

/** A family the list offers : a kind it keeps, a family of text with regular and bold, a monospace one made for code. */
function wanted(family) {
    if (!KINDS[family.category]) return false;
    if (kindOf(family) === 'Monospace') return !NOT_FOR_CODE.has(family.family);
    return !NOT_FOR_TEXT.has(family.family) && TEXT_WEIGHTS.every((weight) => weightsOf(family).includes(weight));
}

async function catalogue() {
    const at = process.argv.indexOf('--from');
    const text = at > 0
        ? fs.readFileSync(process.argv[at + 1], 'utf8')
        : await (await fetch(CATALOGUE)).text();
    // Google starts its answer with a guard line against being read as a script.
    return JSON.parse(text.replace(/^\)\]\}'\s*/, '')).familyMetadataList;
}

async function main() {
    const families = (await catalogue()).filter(usable).sort((a, b) => a.popularity - b.popularity);
    // The most used families of text of every kind first, then the ones the list offers : a display family left out
    // makes no room for a little used one.
    const text = families.filter((one) => kindOf(one) !== 'Monospace');
    const chosen = text.slice(0, TEXT_COUNT).filter(wanted);
    for (const name of KEPT) {
        const family = families.find((one) => one.family === name);
        if (!family) throw new Error(`${name} is not in the catalogue any more.`);
        if (!chosen.includes(family) && kindOf(family) !== 'Monospace' && wanted(family)) chosen.push(family);
    }
    chosen.push(...families.filter((one) => kindOf(one) === 'Monospace' && wanted(one)));

    const keys = new Set(['default', 'system', 'classic', 'verdana', 'roboto', 'system-mono']);
    const lines = chosen.map((family) => {
        const key = keyOf(family.family);
        if (keys.has(key)) throw new Error(`Two fonts would be saved as ${key}.`);
        if (key.length > 40) throw new Error(`${family.family} : the server keeps names of 40 characters at most.`);
        keys.add(key);
        const note = NOTES[family.family] || '';
        for (const part of [family.family, note]) {
            if (/[`$|\\\n]/.test(part)) throw new Error(`${part} : a character the list can not hold.`);
        }
        const digits = weightsOf(family).map((weight) => weight / 100).join('');
        return [family.family, KINDS[kindOf(family)], digits, note].join('|');
    });

    const date = new Date().toISOString().slice(0, 10);
    fs.writeFileSync(OUT, `// Written by scripts/google-fonts.js from the catalogue of Google Fonts (${date}) : run it again to change the list.
//
// One family a line : its name, its kind (s sans serif, r serif, m monospace), its weights
// (each digit a hundred : "3457" is 300, 400, 500 and 700), and a line about it for the best known. The families of text
// among the ${TEXT_COUNT} most used first, then every monospace family made for code, each group the most used first.
export const GOOGLE_FONT_LINES = \`
${lines.join('\n')}
\`;
`);
    console.log(`${lines.length} fonts (${lines.filter((line) => line.split('|')[1] === 'm').length} monospace) : ${path.relative(ROOT, OUT)}`);
}

main().catch((error) => {
    console.error(error.message);
    process.exit(1);
});
