/**
 * The appearance of the panel for a person (the Appearance page, `/accounts/appearance`) : what the person chose, and
 * what draws it. No Angular and no page here : main.ts applies the appearance this browser keeps before the panel
 * starts, the page draws its previews with it, and the tests run it in node.
 *
 * The colours. Every colour of the panel is a step of the palette (`src/assets/styles/root-styles.css`). A palette of
 * this page gives new values to three families of steps, and to nothing else :
 *   - the brand blue (`--am-blue-*`) : buttons, links, focus, the first colour of the brand gradients ;
 *   - ACCENT (`--am-accent-*`) : the brand green where it meets the blue, the last colour of those gradients ;
 *   - BRIDGE (`--am-bridge-*`) : the teal or cyan between them.
 * The green of success, the red of danger, the amber of warnings, the colours of the sections of the dashboard and of
 * the code stay as they are. A new step keeps the lightness of the step it replaces (OKLCH, which measures lightness as
 * eyes see it) : text which reads on a step reads on its new colour, in the light and in the dark theme.
 *
 * Flat colours (`html.am-flat`, src/assets/styles/appearance.scss) make ACCENT and BRIDGE the blue they meet : every
 * brand gradient is then one colour, of the palette.
 *
 * The corners ([`RADII`]) : every corner of every stylesheet of the panel and of its frames is multiplied by the scale
 * of the choice (`--am-radius-scale`, appearance-dom.ts), from square to round.
 *
 * The fonts ([`FONTS`], [`EDITOR_FONTS`]) : Roboto and JetBrains Mono (its regular weight) are files of the panel, the
 * rest comes from Google Fonts (google-fonts.ts, scripts/google-fonts.js) or from the computer. Each font has its weights :
 * the person chooses the weight of the text and the weight of the code editors among them.
 */
import { GOOGLE_FONT_LINES } from './google-fonts';

/** Light, dark, or as the system of the person says. */
export type TAppearanceMode = 'dark' | 'light' | 'system';

/** The two colours of a palette of the person's own, `#rrggbb`. */
export interface IAppearanceCustom {
    primary: string;
    accent: string;
}

/** What the server keeps (`appearance` of the person) : every key may be missing. */
export interface IAppearance {
    mode?: TAppearanceMode;
    palette?: string;
    custom?: IAppearanceCustom | null;
    flat?: boolean;
    font?: string;
    /** The weight of the text (400 regular) : a weight of CSS, from 100 to 900. */
    fontWeight?: number;
    textSize?: number;
    /** The font of the code editors (Monaco) : a key of [`EDITOR_FONTS`]. */
    editorFont?: string;
    /** The weight of the code of the editors (400 regular). */
    editorWeight?: number;
    /** The colours of the logo of the top bar in the dark theme, and in the light theme. */
    logoDark?: string;
    logoLight?: string;
    /** How round the corners of the panel are : a key of [`RADII`]. */
    radius?: string;
}

/** What the panel draws : every key there, the default where the person chose nothing the panel knows. */
export interface IAppearanceFull {
    mode: TAppearanceMode;
    palette: string;
    custom: IAppearanceCustom | null;
    flat: boolean;
    font: string;
    fontWeight: number;
    textSize: number;
    editorFont: string;
    editorWeight: number;
    logoDark: string;
    logoLight: string;
    radius: string;
}

/** A hue (degrees of OKLCH) and the chroma of the colour which leads a family. */
export interface IHueChroma {
    h: number;
    c: number;
}

/** A palette of the page. */
export interface IPalette {
    key: string;
    name: string;
    /** A few words under its name. */
    mood: string;
    /** What the brand blue becomes, then what ACCENT becomes. */
    primary: IHueChroma;
    accent: IHueChroma;
}

/** A choice of the corners of the panel. */
export interface IRadius {
    key: string;
    name: string;
    /**
     * What every corner of the panel is multiplied by : 0 square, 1 as it comes. Above 1 a small corner grows in
     * proportion and a large one by a few pixels only ([`RADIUS_GROWTH_PX`] for each step of 1), so a button gets
     * rounder and a large box stays calm. A circle (a corner in %) stays a circle.
     */
    scale: number;
    /** One short line about it. */
    note: string;
}

/** A font of the page, or of the code editors. */
export interface IFont {
    key: string;
    name: string;
    /** What `font-family` becomes. */
    stack: string;
    /** One short line about it. */
    note: string;
    /** The heading it is listed under on the Appearance page : one of FONT_GROUPS. */
    group: string;
    /** Its weights, in hundreds of CSS (400 regular, 700 bold) : the ones a person can choose. */
    weights: readonly number[];
    /**
     * A family of Google Fonts : the panel asks Google for its stylesheet only when it is drawn (picked, or shown in a
     * list), see googleFontsUrl. Without internet the text falls back to the fonts after it in `stack`.
     */
    google?: string;
    /** Weights the panel has files of (JetBrains Mono 400) : never asked of Google. */
    localWeights?: readonly number[];
}

export const BRAND_PALETTE = 'brand';
/** The logo of the top bar as its files draw it (src/assets/brand/logo-white.svg, logo-light.svg). */
export const ORIGINAL_LOGO = 'original';
export const CUSTOM_PALETTE = 'custom';
export const DEFAULT_FONT = 'default';
/** The font of the code editors as they come : JetBrains Mono, a file of the panel. */
export const DEFAULT_EDITOR_FONT = 'jetbrains-mono';
/** The weight of text as it comes : regular. */
export const DEFAULT_WEIGHT = 400;
export const DEFAULT_TEXT_SIZE = 14;
/** The sizes of the text of a page the person can pick, in pixels : 14 is the size of the panel. */
export const TEXT_SIZES: readonly number[] = [12, 13, 14, 15, 16];

/** The corners of the panel as they come. */
export const DEFAULT_RADIUS = 'default';
/** How much a large corner grows, at most, for each step of 1 above the corners as they come. */
export const RADIUS_GROWTH_PX = 8;

/** The corners the person can pick, from square to round : the keys are what the server keeps. */
export const RADII: readonly IRadius[] = [
    { key: 'square', name: 'Square', scale: 0, note: 'Sharp corners on every box, button, badge and field. Circles, as a picture of a person or a radio button, stay round.' },
    { key: 'small', name: 'Small', scale: 0.5, note: 'Every corner half as round as it comes.' },
    { key: DEFAULT_RADIUS, name: 'Medium', scale: 1, note: 'The corners of the panel, as they come.' },
    { key: 'large', name: 'Large', scale: 1.5, note: 'Softer corners : buttons and fields half as round again, large boxes a little.' },
    { key: 'round', name: 'Round', scale: 2, note: 'Buttons and fields twice as round. Large boxes stay calm.' },
];

/** Where this browser keeps the last appearance it drew, so the next page load starts with it. */
export const APPEARANCE_CACHE_KEY = 'AM_APPEARANCE';

/**
 * The palettes. The brand comes first : it changes nothing. Hues and chromas are of OKLCH ; a step keeps its own
 * lightness, so these are the colours of the leading steps (blue 35, green 27) on a light page.
 */
export const PALETTES: readonly IPalette[] = [
    { key: BRAND_PALETTE, name: 'Brand', mood: 'Blue to green, as it comes.', primary: { h: 256.1, c: 0.146 }, accent: { h: 150.4, c: 0.15 } },
    { key: 'ocean', name: 'Ocean', mood: 'Deep blue to cyan.', primary: { h: 240, c: 0.15 }, accent: { h: 212, c: 0.12 } },
    { key: 'indigo', name: 'Indigo', mood: 'Indigo to violet.', primary: { h: 278, c: 0.19 }, accent: { h: 300, c: 0.19 } },
    { key: 'grape', name: 'Grape', mood: 'Violet to pink.', primary: { h: 296, c: 0.2 }, accent: { h: 352, c: 0.19 } },
    { key: 'berry', name: 'Berry', mood: 'Raspberry to violet.', primary: { h: 350, c: 0.19 }, accent: { h: 300, c: 0.18 } },
    { key: 'sunset', name: 'Sunset', mood: 'Rust to rose.', primary: { h: 42, c: 0.17 }, accent: { h: 12, c: 0.19 } },
    { key: 'copper', name: 'Copper', mood: 'Copper to gold.', primary: { h: 62, c: 0.12 }, accent: { h: 86, c: 0.13 } },
    { key: 'forest', name: 'Forest', mood: 'Pine to teal.', primary: { h: 152, c: 0.14 }, accent: { h: 188, c: 0.1 } },
    { key: 'lagoon', name: 'Lagoon', mood: 'Teal to sky blue.', primary: { h: 192, c: 0.1 }, accent: { h: 236, c: 0.12 } },
    { key: 'aurora', name: 'Aurora', mood: 'Green to violet.', primary: { h: 168, c: 0.13 }, accent: { h: 298, c: 0.18 } },
    { key: 'graphite', name: 'Graphite', mood: 'Calm greys.', primary: { h: 257, c: 0.028 }, accent: { h: 257, c: 0.02 } },
];

/** The font of the panel as it comes : Roboto where it is installed, else the font of the system. */
export const DEFAULT_FONT_STACK =
    '"Roboto", -apple-system, BlinkMacSystemFont, "Segoe UI", Helvetica, Arial, sans-serif, "Apple Color Emoji", "Segoe UI Emoji", "Segoe UI Symbol"';

/**
 * The font of the code editors as they come : the text of `fontFamily` of the editors (getDefaultOptions() of
 * MonacoEditorC and of src/assets/public/monaco-editor/index.js), word for word, or Monaco measures every letter again.
 */
export const EDITOR_FONT_STACK = '"JetBrains Mono", "MonoLisa", "Cascadia Code", "Cascadia Mono", '
    + 'ui-monospace, "SF Mono", "SFMono-Regular", Menlo, Monaco, Consolas, '
    + '"DejaVu Sans Mono", "Liberation Mono", "Courier New", monospace';

/** What follows a font of its own while it loads, or for the characters it does not have. */
const FALLBACK = '-apple-system, BlinkMacSystemFont, "Segoe UI", Helvetica, Arial, sans-serif, "Apple Color Emoji", "Segoe UI Emoji", "Segoe UI Symbol"';
/** The same for a serif font. */
const SERIF_FALLBACK = 'Georgia, "Times New Roman", Times, serif, "Apple Color Emoji", "Segoe UI Emoji", "Segoe UI Symbol"';
/** The same for a font whose letters all have one width. */
const MONO_FALLBACK = 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", "Courier New", monospace';

/** The weights of CSS and their names. */
export const WEIGHT_NAMES: Readonly<Record<number, string>> = {
    100: 'Thin', 200: 'Extra light', 300: 'Light', 400: 'Regular', 500: 'Medium',
    600: 'Semi bold', 700: 'Bold', 800: 'Extra bold', 900: 'Black',
};

/** The headings of the lists of fonts, in their order. */
const IN_THE_PANEL = 'In the panel';
const ON_THE_COMPUTER = 'On your computer';
const GOOGLE_SANS = 'Google Fonts : sans serif';
const GOOGLE_SERIF = 'Google Fonts : serif';
const GOOGLE_MONO = 'Google Fonts : monospace';
export const FONT_GROUPS: readonly string[] = [
    IN_THE_PANEL, ON_THE_COMPUTER, GOOGLE_SANS, GOOGLE_SERIF, GOOGLE_MONO,
];

/** Where the panel asks Google for its fonts. */
export const GOOGLE_FONTS_HOST = 'https://fonts.googleapis.com';

/** The kinds of a line of google-fonts.ts : the heading of the list, what follows the font, how a line about it starts. */
const KINDS: Readonly<Record<string, { group: string; fallback: string; label: string }>> = {
    s: { group: GOOGLE_SANS, fallback: FALLBACK, label: 'Sans serif' },
    r: { group: GOOGLE_SERIF, fallback: SERIF_FALLBACK, label: 'Serif' },
    m: { group: GOOGLE_MONO, fallback: MONO_FALLBACK, label: 'Monospace' },
};

/** The key a family of Google Fonts is saved under (as scripts/google-fonts.js checks them) : `Open Sans` is `open-sans`. */
export function keyOfFamily(family: string): string {
    return family.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '');
}

/** A line about a font the list has none for : its kind and its weights. */
function noteOf(label: string, weights: readonly number[]): string {
    if (weights.length === 1) return `${label}. One weight.`;
    return `${label}. Weights ${weights[0]} to ${weights[weights.length - 1]}.`;
}

/** The fonts of Google Fonts (google-fonts.ts) : the most used families of text, then every monospace family. */
export const GOOGLE_FONTS: readonly IFont[] = GOOGLE_FONT_LINES.trim().split('\n').map((line) => {
    const [name, kind, digits, note] = line.split('|');
    const of = KINDS[kind] || KINDS.s;
    const weights = digits.split('').map((digit) => Number(digit) * 100);
    const font: IFont = {
        key: keyOfFamily(name), name, stack: `"${name}", ${of.fallback}`, note: note || noteOf(of.label, weights),
        group: of.group, weights, google: name,
    };
    // Its regular weight is a file of the panel (src/assets/styles/fonts, variables.scss) : the font of the code editors.
    if (font.key === DEFAULT_EDITOR_FONT) font.localWeights = [DEFAULT_WEIGHT];
    return font;
});

/**
 * The fonts of the text. Roboto is a file of the panel (appearance.scss), the next three the computer's own fonts, the
 * rest comes from Google Fonts : a browser loads one only when the person picks it, or sees it in the list.
 */
export const FONTS: readonly IFont[] = [
    { key: DEFAULT_FONT, name: 'Default', stack: DEFAULT_FONT_STACK, note: 'Roboto where installed, else your system font.', group: IN_THE_PANEL, weights: [300, 400, 500, 600, 700] },
    { key: 'roboto', name: 'Roboto', stack: `"AM Roboto", ${FALLBACK}`, note: 'Open and friendly. Works without internet.', group: IN_THE_PANEL, weights: [400, 500, 700] },
    { key: 'system', name: 'System', stack: `system-ui, ${FALLBACK}`, note: 'The font of your computer.', group: ON_THE_COMPUTER, weights: [300, 400, 500, 600, 700] },
    { key: 'classic', name: 'Helvetica', stack: `"Helvetica Neue", Helvetica, Arial, sans-serif, "Apple Color Emoji", "Segoe UI Emoji"`, note: 'Neutral and classic.', group: ON_THE_COMPUTER, weights: [300, 400, 500, 700] },
    { key: 'verdana', name: 'Verdana', stack: `Verdana, Geneva, ${FALLBACK}`, note: 'Wide letters. Easy to read. Windows and macOS have it.', group: ON_THE_COMPUTER, weights: [400, 700] },
    ...GOOGLE_FONTS,
];

/**
 * The fonts of the code editors : JetBrains Mono as they come (its regular weight a file of the panel, the others from
 * Google), the code font of the computer, then every monospace family of Google Fonts.
 */
export const EDITOR_FONTS: readonly IFont[] = [
    {
        ...GOOGLE_FONTS.find((one) => one.key === DEFAULT_EDITOR_FONT),
        stack: EDITOR_FONT_STACK, group: IN_THE_PANEL, note: 'Made for code. Tall letters. The editors\' own font.',
    },
    { key: 'system-mono', name: 'System', stack: MONO_FALLBACK, note: 'The code font of your computer : SF Mono, Menlo, Consolas.', group: ON_THE_COMPUTER, weights: [300, 400, 500, 600, 700] },
    ...GOOGLE_FONTS.filter((one) => one.group === GOOGLE_MONO && one.key !== DEFAULT_EDITOR_FONT),
];

/** The weight of a list nearest to the one wanted : below regular the lighter of two as near, above it the bolder. */
export function nearestWeight(weights: readonly number[], wanted: number): number {
    let best = weights.length ? weights[0] : DEFAULT_WEIGHT;
    for (const one of weights) {
        const gap = Math.abs(one - wanted);
        const bestGap = Math.abs(best - wanted);
        if (gap < bestGap || (gap === bestGap && (wanted <= DEFAULT_WEIGHT ? one < best : one > best))) best = one;
    }
    return best;
}

/** The weight a font draws for the weight a person chose : the one it has nearest to it. */
export function weightOf(font: IFont, wanted: number): number {
    return nearestWeight(font.weights, wanted);
}

/** The weight of bold text over a regular weight : 700, or two steps above a heavy regular one, as the font has it. */
export function boldWeightOf(font: IFont, regular: number): number {
    const wanted = regular <= 500 ? 700 : Math.min(900, regular + 200);
    const bold = nearestWeight(font.weights, wanted);
    return bold > regular ? bold : Math.max(regular, wanted);
}

/** A weight of CSS the server keeps : a hundred from 100 to 900. */
export function isWeight(value: unknown): value is number {
    return typeof value === 'number' && Number.isInteger(value) && value >= 100 && value <= 900 && value % 100 === 0;
}

/** Which weights a request asks Google for : every weight of the font, or the one a list shows its name in. */
export type TFontLoad = 'all' | 'preview';

/**
 * The stylesheet address of Google Fonts for some fonts, in one request ; `undefined` when none of them needs Google.
 * `all` : every weight of each font (a browser then fetches only the files of the weights the page draws), less the
 * weights the panel has files of ; `preview` : the weight nearest to regular. `display=swap` : the text shows at once in
 * the font after it, then in its own when it has come.
 */
export function googleFontsUrl(fonts: readonly IFont[], load: TFontLoad = 'all'): string | undefined {
    const families: string[] = [];
    for (const font of fonts) {
        if (!font.google) continue;
        const wanted = load === 'all' ? font.weights : [nearestWeight(font.weights, DEFAULT_WEIGHT)];
        const weights = wanted.filter((one) => !font.localWeights?.includes(one));
        if (weights.length) families.push(`family=${font.google.replace(/ /g, '+')}:wght@${weights.join(';')}`);
    }
    return families.length ? `${GOOGLE_FONTS_HOST}/css2?${families.join('&')}&display=swap` : undefined;
}

/** What this browser keeps for the code editors (their page reads it before it makes an editor) : see editorFontFor. */
export const EDITOR_FONT_KEY = 'AM_EDITOR_FONT';

/** The font of the code editors as their page draws it : its `fontFamily`, its `fontWeight`, the stylesheet it needs. */
export interface IEditorFont {
    family: string;
    weight: number;
    css?: string;
}

/** What the code editors draw for an appearance : nothing when they stay as they come (JetBrains Mono, regular). */
export function editorFontFor(appearance: IAppearanceFull): IEditorFont | null {
    const font = editorFontOf(appearance.editorFont);
    const weight = weightOf(font, appearance.editorWeight);
    if (font.key === DEFAULT_EDITOR_FONT && weight === DEFAULT_WEIGHT) return null;
    const css = googleFontsUrl([font]);
    return css ? { family: font.stack, weight, css } : { family: font.stack, weight };
}

/** The appearance of the panel as it comes. */
export const DEFAULT_APPEARANCE: IAppearanceFull = {
    mode: 'dark',
    palette: BRAND_PALETTE,
    custom: null,
    flat: false,
    font: DEFAULT_FONT,
    fontWeight: DEFAULT_WEIGHT,
    textSize: DEFAULT_TEXT_SIZE,
    editorFont: DEFAULT_EDITOR_FONT,
    editorWeight: DEFAULT_WEIGHT,
    logoDark: ORIGINAL_LOGO,
    logoLight: ORIGINAL_LOGO,
    radius: DEFAULT_RADIUS,
};

const HEX = /^#[0-9a-f]{6}$/;

/** A colour `#rrggbb` in small letters, or nothing. */
export function hexOf(value: unknown): string | undefined {
    if (typeof value !== 'string') return undefined;
    const text = value.trim().toLowerCase();
    return HEX.test(text) ? text : undefined;
}

/**
 * Every key of an appearance, from what the server or this browser kept : what the panel does not know (a palette of a
 * newer panel, a size out of range) is its default. `fallbackMode` : the mode of a person who chose none, the theme
 * this browser shows.
 */
export function normalize(raw: unknown, fallbackMode: TAppearanceMode = DEFAULT_APPEARANCE.mode): IAppearanceFull {
    const kept = (raw && typeof raw === 'object' ? raw : {}) as IAppearance;
    const mode = (['dark', 'light', 'system'] as TAppearanceMode[]).includes(kept.mode) ? kept.mode : fallbackMode;
    const primary = hexOf(kept.custom?.primary);
    const accent = hexOf(kept.custom?.accent);
    const custom = primary && accent ? { primary, accent } : null;
    let palette = PALETTES.some((one) => one.key === kept.palette) ? kept.palette : BRAND_PALETTE;
    if (kept.palette === CUSTOM_PALETTE && custom) palette = CUSTOM_PALETTE;
    const font = FONTS.some((one) => one.key === kept.font) ? kept.font : DEFAULT_FONT;
    const fontWeight = isWeight(kept.fontWeight) ? kept.fontWeight : DEFAULT_WEIGHT;
    const textSize = TEXT_SIZES.includes(kept.textSize) ? kept.textSize : DEFAULT_TEXT_SIZE;
    const editorFont = EDITOR_FONTS.some((one) => one.key === kept.editorFont) ? kept.editorFont : DEFAULT_EDITOR_FONT;
    const editorWeight = isWeight(kept.editorWeight) ? kept.editorWeight : DEFAULT_WEIGHT;
    const logoDark = LOGOS_DARK.some((one) => one.key === kept.logoDark) ? kept.logoDark : ORIGINAL_LOGO;
    const logoLight = LOGOS_LIGHT.some((one) => one.key === kept.logoLight) ? kept.logoLight : ORIGINAL_LOGO;
    const radius = RADII.some((one) => one.key === kept.radius) ? kept.radius : DEFAULT_RADIUS;
    return {
        mode, palette, custom, flat: kept.flat === true, font, fontWeight, textSize, editorFont, editorWeight, logoDark, logoLight,
        radius,
    };
}

/** Whether the colours are the brand's : no palette, no flat colours. */
export function isBrandColours(appearance: IAppearanceFull): boolean {
    return appearance.palette === BRAND_PALETTE && !appearance.flat;
}

/** The font of a key, the default one for a key the panel does not know. */
export function fontOf(key: string): IFont {
    return FONTS.find((one) => one.key === key) || FONTS[0];
}

/** The font of the code editors of a key, JetBrains Mono for a key the panel does not know. */
export function editorFontOf(key: string): IFont {
    return EDITOR_FONTS.find((one) => one.key === key) || EDITOR_FONTS[0];
}

/** The corners of a key, the corners as they come for a key the panel does not know. */
export function radiusOf(key: string): IRadius {
    return RADII.find((one) => one.key === key) || RADII.find((one) => one.key === DEFAULT_RADIUS);
}

/** What every corner of the panel is multiplied by (1 : the corners as they come). */
export function radiusScaleOf(key: string): number {
    return radiusOf(key).scale;
}

/** How much larger than the panel the text of a page is (1 : its own size). */
export function textScaleOf(textSize: number): number {
    return Math.round((textSize / DEFAULT_TEXT_SIZE) * 10000) / 10000;
}

// ── Colour : sRGB and OKLCH ──────────────────────────────────────────────────────────────────────────────────────────

/** A colour as three numbers from 0 to 1. */
export type TRgb = [number, number, number];

/** OKLCH : lightness 0 to 1, chroma, hue in degrees. */
export interface IOklch {
    l: number;
    c: number;
    h: number;
}

export function rgbOfHex(hex: string): TRgb {
    return [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16) / 255) as TRgb;
}

export function hexOfRgb(rgb: TRgb): string {
    return '#' + rgb.map((part) => Math.round(Math.min(1, Math.max(0, part)) * 255).toString(16).padStart(2, '0')).join('');
}

/** `r, g, b` from 0 to 255 : the `-rgb` twin of a step. */
export function channelsOfHex(hex: string): string {
    return rgbOfHex(hex).map((part) => Math.round(part * 255)).join(', ');
}

const toLinear = (part: number) => part <= 0.04045 ? part / 12.92 : Math.pow((part + 0.055) / 1.055, 2.4);
const fromLinear = (part: number) => part <= 0.0031308 ? 12.92 * part : 1.055 * Math.pow(part, 1 / 2.4) - 0.055;

/** OKLab of a colour (Björn Ottosson, 2020). */
function oklabOf([r, g, b]: TRgb): [number, number, number] {
    const [lr, lg, lb] = [toLinear(r), toLinear(g), toLinear(b)];
    const l = Math.cbrt(0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb);
    const m = Math.cbrt(0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb);
    const s = Math.cbrt(0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb);
    return [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ];
}

/** Linear sRGB of an OKLab colour : may be out of the screen's range (below 0, above 1). */
function linearOfOklab([lightness, a, b]: [number, number, number]): TRgb {
    const l = Math.pow(lightness + 0.3963377774 * a + 0.2158037573 * b, 3);
    const m = Math.pow(lightness - 0.1055613458 * a - 0.0638541728 * b, 3);
    const s = Math.pow(lightness - 0.0894841775 * a - 1.2914855480 * b, 3);
    return [
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    ];
}

export function oklchOfHex(hex: string): IOklch {
    const [l, a, b] = oklabOf(rgbOfHex(hex));
    const c = Math.hypot(a, b);
    return { l, c, h: c < 1e-6 ? 0 : (Math.atan2(b, a) * 180 / Math.PI + 360) % 360 };
}

const inRange = (rgb: TRgb) => rgb.every((part) => part >= -1e-4 && part <= 1 + 1e-4);

/**
 * The colour of an OKLCH, `#rrggbb`. A screen can not show every chroma at every lightness : the chroma is lowered
 * until it can, lightness and hue kept, which keeps what text reads on it.
 */
export function hexOfOklch({ l, c, h }: IOklch): string {
    const at = (chroma: number) => {
        const angle = h * Math.PI / 180;
        return linearOfOklab([l, chroma * Math.cos(angle), chroma * Math.sin(angle)]);
    };
    let linear = at(c);
    if (!inRange(linear)) {
        let low = 0;
        let high = c;
        for (let step = 0; step < 24; step++) {
            const middle = (low + high) / 2;
            if (inRange(at(middle))) low = middle; else high = middle;
        }
        linear = at(low);
    }
    return hexOfRgb(linear.map((part) => fromLinear(Math.min(1, Math.max(0, part)))) as TRgb);
}

/** The relative luminance of a colour (WCAG 2). */
export function luminanceOf(hex: string): number {
    const [r, g, b] = rgbOfHex(hex).map(toLinear);
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** The contrast of two colours (WCAG 2) : 4.5 reads as text, 3 as large text and icons. */
export function contrastOf(one: string, other: string): number {
    const [light, dark] = [luminanceOf(one), luminanceOf(other)].sort((a, b) => b - a);
    return (light + 0.05) / (dark + 0.05);
}

// ── The steps a palette changes ──────────────────────────────────────────────────────────────────────────────────────

/**
 * The blue steps no palette changes : the colours of code (the token rules of the code editors,
 * src/assets/public/monaco-editor/index.js), which say what a word of code is.
 */
export const FIXED_BLUE_STEPS: readonly string[] = ['25', '34', '50', '59', '67', '80'];

/** The steps of the brand blue of root-styles.css a palette recolours : all of the ramp but the fixed ones. */
export const BLUE_STEPS: readonly string[] = [
    '10', '14', '15', '19', '20', '23', '26', '27', '28', '29', '33', '35', '36', '37', '38', '39', '40', '41',
    '42', '45', '46', '47', '48', '49', '49b', '51', '52', '53', '58', '60', '60b', '61', '62', '63', '66',
    '68', '76', '77', '81', '86', '90',
];

/** The steps of ACCENT (each says the green step of its name in root-styles.css), and the blue it meets in a gradient. */
export const ACCENT_STEPS: Readonly<Record<string, string>> = {
    '05': '--am-slate-07', '13': '--am-blue-19', '20': '--am-blue-19', '27': '--am-blue-35', '28': '--am-blue-39',
    '31': '--am-blue-39', '35': '--am-blue-66', '38': '--am-blue-60', '44': '--am-blue-66', '52': '--am-blue-66',
    '65': '--am-blue-77', '69': '--am-slate-80', '95': '--am-slate-95',
};

/** The steps of BRIDGE, the teal or cyan step each says, and the blue it meets in a gradient. */
export const BRIDGE_STEPS: Readonly<Record<string, { of: string; meets: string }>> = {
    '19': { of: '--am-cyan-19', meets: '--am-blue-19' },
    '23': { of: '--am-teal-23', meets: '--am-blue-35' },
    '29': { of: '--am-teal-29', meets: '--am-blue-39' },
    '41': { of: '--am-cyan-41', meets: '--am-blue-66' },
};

/** The step each family is measured from : the colour a palette names is the colour of this step. */
const LEADS = { primary: '--am-blue-35', accent: '--am-green-27', bridge: '--am-teal-23' };

/** Every step whose colour the page needs to know, as root-styles.css says it : the base of every palette. */
export function baseStepNames(): string[] {
    const names = new Set<string>(Object.values(LEADS));
    BLUE_STEPS.forEach((step) => names.add(`--am-blue-${step}`));
    Object.keys(ACCENT_STEPS).forEach((step) => names.add(`--am-green-${step}`));
    Object.values(BRIDGE_STEPS).forEach((bridge) => names.add(bridge.of));
    Object.values(ICON_GRADIENTS).forEach((stops) => stops.forEach((name) => names.add(name)));
    return [...names];
}

/** The colours of the three families of a palette, the bridge between the other two. */
export interface IPaletteHues {
    primary: IHueChroma;
    accent: IHueChroma;
    bridge: IHueChroma;
}

/** The hue half way from one to the other, the short way round. */
function hueBetween(one: number, other: number): number {
    const turn = ((other - one + 540) % 360) - 180;
    return (one + turn / 2 + 360) % 360;
}

/** The hues of an appearance, nothing for the brand's own colours. */
export function huesOf(appearance: IAppearanceFull): IPaletteHues | null {
    let primary: IHueChroma;
    let accent: IHueChroma;
    if (appearance.palette === CUSTOM_PALETTE && appearance.custom) {
        const one = oklchOfHex(appearance.custom.primary);
        const other = oklchOfHex(appearance.custom.accent);
        primary = { h: one.h, c: one.c };
        accent = { h: other.h, c: other.c };
    } else {
        const palette = PALETTES.find((one) => one.key === appearance.palette);
        if (!palette || palette.key === BRAND_PALETTE) return null;
        primary = palette.primary;
        accent = palette.accent;
    }
    return { primary, accent, bridge: { h: hueBetween(primary.h, accent.h), c: (primary.c + accent.c) / 2 } };
}

/**
 * The new colour of a step : the step turned round as far as the family's lead turns to its new hue, its chroma in the
 * same proportion, its lightness kept.
 */
export function recolour(hex: string, leadHex: string, to: IHueChroma): string {
    const lead = oklchOfHex(leadHex);
    const step = oklchOfHex(hex);
    const chroma = lead.c > 1e-6 ? step.c * (to.c / lead.c) : to.c;
    return hexOfOklch({ l: step.l, c: chroma, h: (step.h + (to.h - lead.h) + 720) % 360 });
}

/** The colours of root-styles.css a palette starts from, by step name (`--am-blue-35` → `#0c53a4`). */
export type TBase = Readonly<Record<string, string>>;

/**
 * The new value of every step a palette changes, by the name of its variable : the brand blue, ACCENT and BRIDGE.
 * Empty for the brand's colours.
 */
export function paletteSteps(appearance: IAppearanceFull, base: TBase): Record<string, string> {
    const hues = huesOf(appearance);
    const steps: Record<string, string> = {};
    if (!hues) return steps;
    const lead = (name: string) => hexOf(base[name]);
    const [blue, green, teal] = [lead(LEADS.primary), lead(LEADS.accent), lead(LEADS.bridge)];
    if (!blue || !green || !teal) return steps;
    for (const step of BLUE_STEPS) {
        const hex = hexOf(base[`--am-blue-${step}`]);
        if (hex) steps[`--am-blue-${step}`] = recolour(hex, blue, hues.primary);
    }
    for (const step of Object.keys(ACCENT_STEPS)) {
        const hex = hexOf(base[`--am-green-${step}`]);
        if (hex) steps[`--am-accent-${step}`] = recolour(hex, green, hues.accent);
    }
    for (const [step, bridge] of Object.entries(BRIDGE_STEPS)) {
        // Every bridge is measured from the teal which leads it : a cyan one keeps its distance to that teal.
        const hex = hexOf(base[bridge.of]);
        if (hex) steps[`--am-bridge-${step}`] = recolour(hex, teal, hues.bridge);
    }
    return steps;
}

/**
 * The CSS of an appearance on the root element : the steps of its palette and their `-rgb` twins, and with flat colours
 * ACCENT and BRIDGE as the blue each meets, so every brand gradient is one colour. Empty for the panel as it comes. The
 * pages of the panel's frames (the code editors, the viewers) get the same text.
 */
export function paletteCss(appearance: IAppearanceFull, base: TBase): string {
    const steps = paletteSteps(appearance, base);
    const names = Object.keys(steps);
    const lines = names.map((name) => `${name}:${steps[name]};${name}-rgb:${channelsOfHex(steps[name])};`);
    const css = lines.length ? `html:root{${lines.join('')}}` : '';
    return appearance.flat ? css + flatAliasCss() : css;
}

/** ACCENT and BRIDGE as the blue they meet (`html.am-flat`), each with its `-rgb` twin. */
export function flatAliasCss(): string {
    const lines: string[] = [];
    for (const [step, meets] of Object.entries(ACCENT_STEPS)) {
        lines.push(`--am-accent-${step}:var(${meets});--am-accent-${step}-rgb:var(${meets}-rgb);`);
    }
    for (const [step, bridge] of Object.entries(BRIDGE_STEPS)) {
        lines.push(`--am-bridge-${step}:var(${bridge.meets});--am-bridge-${step}-rgb:var(${bridge.meets}-rgb);`);
    }
    return `html.am-flat:root{${lines.join('')}}`;
}

// ── The icons of the pages ───────────────────────────────────────────────────────────────────────────────────────────

/**
 * The gradients of the icons of the pages (src/assets/images/icons) and their steps, stop by stop : what
 * scripts/brand-icons.js writes into them. An image can not read a variable : the page paints a copy of an icon in the
 * colours of a palette.
 */
const BRAND_SWEEP = ['--am-blue-35', '--am-teal-23', '--am-green-27'];
const LIGHT_SWEEP = ['--am-blue-63', '--am-teal-45', '--am-green-54'];
const MID_SWEEP = ['--am-blue-49b', '--am-teal-30', '--am-green-35'];
const DEEP_SWEEP = ['--am-blue-27', '--am-teal-17', '--am-green-18'];

export const ICON_GRADIENTS: Readonly<Record<string, readonly string[]>> = {
    amBrandGradient: BRAND_SWEEP,
    amBrandLight: LIGHT_SWEEP,
    amBrandMid: MID_SWEEP,
    amBrandDeep: DEEP_SWEEP,
    amCheckGradient: BRAND_SWEEP.slice(1),
    paint0_linear_10865_7707: MID_SWEEP,
};

/** The icons which draw a gradient of one of these names in other shades. */
export const ICON_OWN_GRADIENTS: Readonly<Record<string, Readonly<Record<string, readonly string[]>>>> = {
    'ide-light.svg': { amBrandDeep: BRAND_SWEEP },
    'test-cases-light.svg': { amBrandDeep: BRAND_SWEEP },
    'security-report.svg': { amBrandGradient: MID_SWEEP, amCheckGradient: MID_SWEEP.slice(1) },
};

/** The colour a stop of an icon takes in an appearance : its family recoloured, the first stop's colour when flat. */
export function iconStopColour(name: string, first: string, appearance: IAppearanceFull, base: TBase): string | undefined {
    const hues = huesOf(appearance);
    const wanted = appearance.flat ? first : name;
    const hex = hexOf(base[wanted]);
    if (!hex) return undefined;
    if (!hues) return hex;
    if (wanted.startsWith('--am-blue-')) return recolour(hex, base[LEADS.primary], hues.primary);
    if (wanted.startsWith('--am-teal-')) return recolour(hex, base[LEADS.bridge], hues.bridge);
    if (wanted.startsWith('--am-green-')) return recolour(hex, base[LEADS.accent], hues.accent);
    return hex;
}

/** The text of an icon in the colours of an appearance : only the stops of its brand gradients change. */
export function paintIcon(svg: string, file: string, appearance: IAppearanceFull, base: TBase): string {
    if (isBrandColours(appearance)) return svg;
    const own = ICON_OWN_GRADIENTS[file] || {};
    return svg.replace(/<(linear|radial)Gradient\b([^>]*)>[\s\S]*?<\/\1Gradient>/g, (gradient, kind: string, attributes: string) => {
        const id = /\bid="([^"]+)"/.exec(attributes)?.[1] || '';
        const names = kind === 'linear' ? own[id] || ICON_GRADIENTS[id] : undefined;
        if (!names) return appearance.flat ? flatSvgGradient(gradient, kind === 'radial') : gradient;
        let stop = 0;
        return gradient.replace(/stop-color="#[0-9a-fA-F]{6}"/g, (found) => {
            const name = names[stop++];
            const colour = name ? iconStopColour(name, names[0], appearance, base) : undefined;
            return colour ? `stop-color="${colour}"` : found;
        });
    });
}

/**
 * A gradient of a picture of the panel's own with flat colours, as the flat pass makes one of a stylesheet : a light
 * (radial) is gone, and so is a sheen (a white which fades) ; a sweep is the colour of its first stop which shows, every
 * stop that colour.
 */
export function flatSvgGradient(gradient: string, radial: boolean): string {
    const stops = (gradient.match(/<stop\b[^>]*>/g) || []).map((stop) => ({
        colour: /\bstop-color="([^"]+)"/.exec(stop)?.[1],
        opacity: /\bstop-opacity="([^"]+)"/.exec(stop)?.[1],
    }));
    const shows = stops.find((one) => one.colour && (one.opacity === undefined || parseFloat(one.opacity) > 0));
    const fades = new Set(stops.map((one) => one.opacity === undefined ? 1 : parseFloat(one.opacity))).size > 1;
    const hex = hexOf(shows?.colour);
    const sheen = fades && !!hex && luminanceOf(hex) >= 0.75;
    return gradient.replace(/<stop\b[^>]*>/g, (stop) => {
        if (radial || sheen || !shows) return /\bstop-opacity="/.test(stop) ? stop.replace(/\bstop-opacity="[^"]*"/, 'stop-opacity="0"') : stop.replace(/<stop\b/, '<stop stop-opacity="0"');
        let flat = stop.replace(/\bstop-color="[^"]*"/, `stop-color="${shows.colour}"`);
        if (shows.opacity !== undefined) {
            flat = /\bstop-opacity="/.test(flat) ? flat.replace(/\bstop-opacity="[^"]*"/, `stop-opacity="${shows.opacity}"`) : flat.replace(/<stop\b/, `<stop stop-opacity="${shows.opacity}"`);
        } else {
            flat = flat.replace(/\s*\bstop-opacity="[^"]*"/, '');
        }
        return flat;
    });
}

// ── The page's previews ──────────────────────────────────────────────────────────────────────────────────────────────

/** The brand steps a small picture of the panel is drawn with. */
export const PREVIEW_STEPS: readonly string[] = [
    '--am-blue-35', '--am-blue-39', '--am-blue-60', '--am-blue-66', '--am-accent-27', '--am-accent-31', '--am-accent-44',
    '--am-bridge-23',
];

/**
 * The colours of the brand steps of the previews and of the palette tiles in an appearance, by step name : the
 * palette's, and with flat colours ACCENT and BRIDGE the blue they meet, as appearance.scss makes them.
 */
export function brandColours(appearance: IAppearanceFull, base: TBase): Record<string, string> {
    const steps = paletteSteps(appearance, base);
    const of = (name: string): string => {
        if (steps[name]) return steps[name];
        const accent = /^--am-accent-(\w+)$/.exec(name);
        if (accent) return hexOf(base[`--am-green-${accent[1]}`]) || '';
        const bridge = /^--am-bridge-(\w+)$/.exec(name);
        if (bridge) return hexOf(base[BRIDGE_STEPS[bridge[1]]?.of]) || '';
        return hexOf(base[name]) || '';
    };
    const colours: Record<string, string> = {};
    for (const name of PREVIEW_STEPS) {
        const accent = /^--am-accent-(\w+)$/.exec(name);
        const bridge = /^--am-bridge-(\w+)$/.exec(name);
        const meets = accent ? ACCENT_STEPS[accent[1]] : bridge ? BRIDGE_STEPS[bridge[1]]?.meets : undefined;
        colours[name] = appearance.flat && meets ? of(meets) : of(name);
    }
    return colours;
}

// ── The logo of the top bar ─────────────────────────────────────────────────────────────────────────────────────────────

/**
 * The parts of the logo of the top bar (src/assets/brand/logo-light.svg and logo-white.svg draw the same 15 shapes, in
 * this order) : the two words, the gem in the E, the ® mark, and the rocket.
 */
export type TLogoPart = 'api' | 'maker' | 'gem' | 'mark' | 'markLetter' | 'flame' | 'flameDetail' | 'trim' | 'body' | 'window' | 'windowCore';

/** The part each drawn shape of the logo is, shape by shape (the stroke of the ® mark is its line). */
export const LOGO_SHAPES: readonly TLogoPart[] = [
    'api', 'maker', 'gem', 'mark', 'markLetter', 'mark', 'flame', 'flameDetail', 'trim', 'trim', 'body', 'window', 'windowCore', 'trim', 'trim',
];

/** A way of colouring the logo : each part a step of the palette. */
export interface ILogoStyle {
    key: string;
    name: string;
    /** Nothing for the logo as its file draws it. */
    parts?: Readonly<Record<TLogoPart, string>>;
}

/** A logo of one colour for its words and one for its rocket, with the small parts in `detail` and `ink`. */
function logoOf(words: string, maker: string, rocket: string, trim: string, detail: string, ink: string, gem = rocket): Record<TLogoPart, string> {
    return { api: words, maker, gem, mark: words, markLetter: ink, flame: rocket, flameDetail: detail, trim, body: rocket, window: detail, windowCore: trim };
}

/**
 * The logos of the dark theme : light colours, for the dark top bar. "Palette" takes the colours of the palette the
 * person picked ; the others keep their own.
 */
export const LOGOS_DARK: readonly ILogoStyle[] = [
    { key: ORIGINAL_LOGO, name: 'Original' },
    { key: 'palette', name: 'Palette', parts: logoOf('--am-blue-66', '--am-slate-100', '--am-accent-44', '--am-blue-66', '--am-slate-100', '--am-slate-07') },
    { key: 'white', name: 'White', parts: { ...logoOf('--am-slate-100', '--am-slate-100', '--am-slate-100', '--am-slate-100', '--am-slate-07', '--am-slate-07'), windowCore: '--am-slate-100' } },
    { key: 'brand', name: 'Brand', parts: logoOf('--am-azure-66', '--am-green-52', '--am-green-44', '--am-azure-66', '--am-slate-100', '--am-slate-07', '--am-green-52') },
    { key: 'gold', name: 'Gold', parts: logoOf('--am-amber-69', '--am-amber-69', '--am-amber-56', '--am-amber-62', '--am-slate-07', '--am-slate-07') },
    { key: 'ocean', name: 'Ocean', parts: logoOf('--am-slate-100', '--am-cyan-53', '--am-cyan-53', '--am-cyan-43', '--am-slate-100', '--am-slate-07') },
    { key: 'violet', name: 'Violet', parts: logoOf('--am-slate-100', '--am-violet-75', '--am-violet-75', '--am-indigo-76', '--am-slate-100', '--am-slate-07') },
    { key: 'sunset', name: 'Sunset', parts: { ...logoOf('--am-slate-100', '--am-orange-62', '--am-orange-62', '--am-red-72', '--am-slate-100', '--am-slate-07'), flame: '--am-red-72' } },
    { key: 'rose', name: 'Rose', parts: logoOf('--am-slate-100', '--am-pink-70', '--am-pink-70', '--am-red-81', '--am-slate-100', '--am-slate-07') },
    { key: 'mint', name: 'Mint', parts: logoOf('--am-green-67', '--am-slate-100', '--am-green-67', '--am-green-79', '--am-slate-07', '--am-slate-07') },
    { key: 'silver', name: 'Silver', parts: logoOf('--am-slate-85', '--am-slate-85', '--am-slate-74', '--am-slate-59', '--am-slate-07', '--am-slate-07') },
];

/** The logos of the light theme : deep colours, for the light top bar. */
export const LOGOS_LIGHT: readonly ILogoStyle[] = [
    { key: ORIGINAL_LOGO, name: 'Original' },
    { key: 'palette', name: 'Palette', parts: logoOf('--am-blue-35', '--am-accent-27', '--am-accent-44', '--am-blue-35', '--am-slate-100', '--am-slate-100', '--am-blue-35') },
    { key: 'ink', name: 'Ink', parts: logoOf('--am-slate-12', '--am-slate-12', '--am-slate-12', '--am-slate-12', '--am-slate-100', '--am-slate-100') },
    { key: 'blue', name: 'Blue', parts: logoOf('--am-azure-35', '--am-azure-35', '--am-azure-35', '--am-azure-35', '--am-slate-100', '--am-slate-100') },
    { key: 'forest', name: 'Forest', parts: logoOf('--am-green-27', '--am-green-27', '--am-green-27', '--am-green-18', '--am-slate-100', '--am-slate-100') },
    { key: 'two-tone', name: 'Two-tone', parts: logoOf('--am-azure-35', '--am-slate-21', '--am-green-27', '--am-azure-35', '--am-slate-100', '--am-slate-100', '--am-azure-35') },
    { key: 'ocean', name: 'Ocean', parts: logoOf('--am-cyan-37', '--am-cyan-37', '--am-cyan-41', '--am-cyan-32', '--am-slate-100', '--am-slate-100') },
    { key: 'violet', name: 'Violet', parts: logoOf('--am-violet-44', '--am-violet-44', '--am-indigo-57', '--am-violet-44', '--am-slate-100', '--am-slate-100') },
    { key: 'sunset', name: 'Sunset', parts: { ...logoOf('--am-orange-38', '--am-orange-38', '--am-orange-46', '--am-red-44', '--am-slate-100', '--am-slate-100'), flame: '--am-red-52' } },
    { key: 'gold', name: 'Gold', parts: logoOf('--am-amber-26', '--am-amber-26', '--am-amber-44', '--am-amber-35', '--am-slate-100', '--am-slate-100') },
    { key: 'graphite', name: 'Graphite', parts: logoOf('--am-slate-34', '--am-slate-34', '--am-slate-51', '--am-slate-43', '--am-slate-100', '--am-slate-100') },
];

/** The logos of a theme. */
export function logosOf(dark: boolean): readonly ILogoStyle[] {
    return dark ? LOGOS_DARK : LOGOS_LIGHT;
}

/** The attributes of the drawn shapes of an SVG : every path but the rectangle of its mask. */
function logoShapes(svg: string): string[] {
    const shapes: string[] = [];
    const path = /<path\b([^>]*?)\/?>/g;
    for (let found = path.exec(svg); found; found = path.exec(svg)) {
        if (!/\bd="M474\.254 0H0V233\.588H474\.254V0Z"/.test(found[1])) shapes.push(found[1]);
    }
    return shapes;
}

/**
 * Whether an SVG is the logo the colourings are drawn for : the 15 shapes of the logo of the top bar. Another brand's
 * logo (src/assets/brand) keeps its own colours : the page then offers its logo as it is.
 */
export function isPaintableLogo(svg: string): boolean {
    const shapes = logoShapes(svg);
    return shapes.length === LOGO_SHAPES.length && /\bd="M0\.5625 95\.1042/.test(shapes[0]);
}

/** The logo in colours : `colours` gives `#rrggbb` for every part. The SVG as it is when it is not the logo. */
export function paintLogo(svg: string, colours: Readonly<Record<TLogoPart, string>>): string {
    if (!isPaintableLogo(svg)) return svg;
    let at = -1;
    return svg.replace(/<path\b([^>]*?)(\/?)>/g, (whole, attributes: string, close: string) => {
        if (/\bd="M474\.254 0H0V233\.588H474\.254V0Z"/.test(attributes)) return whole;
        at++;
        const colour = hexOf(colours[LOGO_SHAPES[at]]);
        if (!colour) return whole;
        const painted = attributes
            .replace(/\bfill="(?!none")[^"]*"/, `fill="${colour}"`)
            .replace(/\bstroke="[^"]*"/, `stroke="${colour}"`);
        return `<path${painted}${close}>`;
    });
}
