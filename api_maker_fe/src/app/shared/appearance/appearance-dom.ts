/**
 * Draws an appearance ([`appearance-engine.ts`]) on the page : the colours of its palette, flat colours, its font and
 * the size of its text. No Angular : main.ts draws the appearance this browser keeps before the panel starts, so a
 * page never shows the brand's colours first ; AppearanceS draws what the server keeps once the person is known.
 *
 * Nothing here runs for the appearance of the panel as it comes : no style is added, no stylesheet is read, no image
 * or frame is touched.
 */
import { ELocalStorage } from '../../../../common/app/enums/ELocalStorage';
import { EThemeType } from '../../../../common/app/enums/EThemeType';
import {
    APPEARANCE_CACHE_KEY,
    baseStepNames,
    boldWeightOf,
    DEFAULT_FONT,
    DEFAULT_WEIGHT,
    EDITOR_FONT_KEY,
    editorFontFor,
    fontOf,
    googleFontsUrl,
    IAppearance,
    IEditorFont,
    IFont,
    IAppearanceFull,
    ILogoStyle,
    isBrandColours,
    isPaintableLogo,
    normalize,
    paintIcon,
    paintLogo,
    paletteCss,
    RADIUS_GROWTH_PX,
    radiusScaleOf,
    TAppearanceMode,
    TBase,
    textScaleOf,
    TFontLoad,
    TLogoPart,
    weightOf,
} from './appearance-engine';

/** The style element of a palette, after every stylesheet of the page. */
const PALETTE_STYLE_ID = 'am-appearance-palette';

/** The class of `<html>` for flat colours (src/assets/styles/appearance.scss). */
export const FLAT_CLASS = 'am-flat';

/** What the window hears after an appearance is drawn (`detail` : the appearance) : parts which draw on their own. */
export const APPEARANCE_EVENT = 'am-appearance';

/** What the page of a frame of the panel is told after an appearance is drawn into it : it draws its canvas again. */
export const FRAME_MESSAGE = 'AM_APPEARANCE';

let base: TBase | null = null;
/** The appearance drawn last : what a frame which loads now gets. */
let drawn: IAppearanceFull | null = null;

/** The colours root-styles.css gives the steps of the palette, read once, before a palette of a person covers them. */
export function baseColours(): TBase {
    if (base) return base;
    const style = document.getElementById(PALETTE_STYLE_ID) as HTMLStyleElement | null;
    if (style) style.disabled = true;
    const computed = getComputedStyle(document.documentElement);
    const read: Record<string, string> = {};
    for (const name of baseStepNames()) read[name] = computed.getPropertyValue(name).trim().toLowerCase();
    if (style) style.disabled = false;
    // Before root-styles.css has loaded nothing is known yet : the next call reads again.
    if (read['--am-blue-35']) base = read;
    return read;
}

/** The attribute of a stylesheet link of Google Fonts the panel added. */
const GOOGLE_FONTS_LINK = 'data-am-google-fonts';

/**
 * Asks Google Fonts for some fonts : one stylesheet link in the head of the page, added once for one same request. A
 * font which does not come from Google asks nothing. The browser then fetches only the letters and the weights the
 * page draws in them. `preview` : the weight nearest to regular only, for a list of fonts.
 */
export function loadGoogleFonts(doc: Document, fonts: readonly IFont[], load: TFontLoad = 'all'): void {
    const url = googleFontsUrl(fonts, load);
    if (!url || !doc.head) return;
    const links = Array.from(doc.head.querySelectorAll(`link[${GOOGLE_FONTS_LINK}]`));
    if (links.some((one) => one.getAttribute('href') === url)) return;
    const link = doc.createElement('link');
    link.rel = 'stylesheet';
    link.href = url;
    link.setAttribute(GOOGLE_FONTS_LINK, '');
    doc.head.appendChild(link);
}

/**
 * Draws an appearance : colours, flat colours, font, text size, the icons of the pages, and the pages of the panel's
 * frames (code editors, viewers). The mode is AppearanceS's.
 */
export function drawAppearance(appearance: IAppearanceFull): void {
    const colours = baseColours();
    const framesBefore = drawn && !isPanelAsItComes(drawn);
    drawn = appearance;
    keepEditorFont(editorFontFor(appearance));
    drawInto(document, appearance, paletteCss(appearance, colours), true);
    if (isBrandColours(appearance)) stopPaintingIcons(); else paintIcons(appearance, colours);
    if (framesBefore || !isPanelAsItComes(appearance)) followFrames();
    try {
        window.dispatchEvent(new CustomEvent(APPEARANCE_EVENT, { detail: appearance }));
    } catch (e) {
        // A browser without CustomEvent : nothing listens there.
    }
}

/** Nothing to draw : the colours, the font, the size of the text and the corners of the panel as it comes. */
function isPanelAsItComes(appearance: IAppearanceFull): boolean {
    return isBrandColours(appearance) && appearance.font === DEFAULT_FONT && textScaleOf(appearance.textSize) === 1
        && radiusScaleOf(appearance.radius) === 1 && textWeightOf(appearance) === DEFAULT_WEIGHT && !editorFontFor(appearance);
}

/** The weight the text of the panel draws : the one the font has nearest to the person's. */
function textWeightOf(appearance: IAppearanceFull): number {
    return weightOf(fontOf(appearance.font), appearance.fontWeight);
}

/** The style element of the weight of text : the controls the browser draws on its own (a bare button, an input). */
const WEIGHT_STYLE_ID = 'am-appearance-weight';

/** The variables of `<html>` the weights of the stylesheets read (see weightedValue). */
export const WEIGHT_NORMAL = '--am-weight-normal';
export const WEIGHT_BOLD = '--am-weight-bold';

/**
 * The weight of the text of the panel : two variables of `<html>`, which every regular and every `bolder` weight of
 * the stylesheets reads once a weight is chosen (the passes), and the controls the browser styles itself. A layer of
 * its own : every rule of the panel which gives a control a weight wins over it.
 */
function drawWeight(doc: Document, appearance: IAppearanceFull): boolean {
    const html = doc.documentElement;
    const font = fontOf(appearance.font);
    const weight = textWeightOf(appearance);
    let style = doc.getElementById(WEIGHT_STYLE_ID);
    if (weight === DEFAULT_WEIGHT) {
        html.style.removeProperty(WEIGHT_NORMAL);
        html.style.removeProperty(WEIGHT_BOLD);
        html.removeAttribute('data-am-weight');
        style?.remove();
        return false;
    }
    html.style.setProperty(WEIGHT_NORMAL, String(weight));
    html.style.setProperty(WEIGHT_BOLD, String(boldWeightOf(font, weight)));
    html.setAttribute('data-am-weight', String(weight));
    if (!style) {
        style = doc.createElement('style');
        style.id = WEIGHT_STYLE_ID;
        style.textContent = `@layer am-appearance { input, button, select, textarea, optgroup { font-weight: var(${WEIGHT_NORMAL}, normal); } }`;
        doc.head.insertBefore(style, doc.head.firstChild);
    }
    return true;
}

/** The font of the code editors this browser keeps for their page (EDITOR_FONT_KEY) ; nothing as they come. */
function keepEditorFont(font: IEditorFont | null): void {
    try {
        if (font) localStorage.setItem(EDITOR_FONT_KEY, JSON.stringify(font));
        else localStorage.removeItem(EDITOR_FONT_KEY);
    } catch (e) {
        // A browser without storage : the editors keep their own font.
    }
}

/**
 * Draws an appearance into a document : the panel's, or the page of one of its frames. A frame gets the colours, the
 * flat colours and the corners ; its page keeps its own fonts and sizes (the code editor takes the size of its text by
 * a message).
 */
function drawInto(doc: Document, appearance: IAppearanceFull, css: string, panel: boolean): void {
    const html = doc.documentElement;
    let style = doc.getElementById(PALETTE_STYLE_ID) as HTMLStyleElement | null;
    if (css) {
        if (!style) {
            style = doc.createElement('style');
            style.id = PALETTE_STYLE_ID;
        }
        if (style.textContent !== css) style.textContent = css;
        // After the stylesheets of the page ; its selector (html:root) wins over theirs (:root) anyway.
        if (style.parentNode !== doc.head) doc.head.appendChild(style);
    } else {
        style?.remove();
    }
    html.classList.toggle(FLAT_CLASS, appearance.flat);
    if (panel) {
        if (appearance.font === DEFAULT_FONT) {
            html.style.removeProperty('--am-font-ui');
            html.removeAttribute('data-am-font');
        } else {
            const font = fontOf(appearance.font);
            loadGoogleFonts(doc, [font]);
            html.style.setProperty('--am-font-ui', font.stack);
            html.setAttribute('data-am-font', appearance.font);
        }
        const scale = textScaleOf(appearance.textSize);
        if (scale === 1) html.style.removeProperty('--am-text-scale');
        else html.style.setProperty('--am-text-scale', String(scale));
    }
    const weighted = panel && drawWeight(doc, appearance);
    const radius = radiusScaleOf(appearance.radius);
    if (radius === 1) html.style.removeProperty(RADIUS_SCALE);
    else html.style.setProperty(RADIUS_SCALE, String(radius));
    passesOf(doc).draw(panel ? textScaleOf(appearance.textSize) : 1, radius, appearance.flat, weighted);
}

// ── The passes over the stylesheets : the size of the text, flat colours ─────────────────────────────────────────────

/**
 * A size of text the person's size multiplies : a length in px, rem or pt (a size which is relative to its parent
 * grows with it), or a calc() of such lengths. Nothing for what is already scaled or can not be.
 */
export function scaledSize(value: string): string | null {
    const text = value.trim();
    if (!text || text.includes('--am-text-scale')) return null;
    if (/^-?(?:\d+\.?\d*|\.\d+)(?:px|rem|pt)$/.test(text)) {
        return parseFloat(text) === 0 ? null : `calc(${text} * var(--am-text-scale, 1))`;
    }
    if (/^calc\(/i.test(text) && /\d(?:px|rem|pt)\b/.test(text) && !/\d(?:%|(?:em|ex|ch|vw|vh|vmin|vmax|lh|cq[a-z]+)\b)/.test(text)) {
        return `calc(${text} * var(--am-text-scale, 1))`;
    }
    return null;
}

/** The font of an icon (PrimeIcons, Font Awesome, the codicons) : its weight stays, or its glyphs would be drawn bold. */
const ICON_FONT = /icon|awesome|codicon|material|glyph/i;

/**
 * A weight the person's weight of text replaces : a regular one (`400`, `normal`) reads the weight of `<html>`, a
 * `bolder` one the bold weight over it. Without the variables (no weight chosen) each draws as before.
 */
export function weightedValue(value: string): string | null {
    const text = value.trim().toLowerCase();
    if (text === '400' || text === 'normal') return `var(${WEIGHT_NORMAL}, ${text})`;
    if (text === 'bolder') return `var(${WEIGHT_BOLD}, bolder)`;
    return null;
}

/** The weights of one declaration block read the person's weight ; the block of an icon font keeps its own. */
function weightBlock(style: CSSStyleDeclaration): void {
    const value = style.getPropertyValue('font-weight');
    if (!value || ICON_FONT.test(style.getPropertyValue('font-family'))) return;
    const weighted = weightedValue(value);
    if (weighted) style.setProperty('font-weight', weighted, style.getPropertyPriority('font-weight'));
}

/** Scales the sizes of one declaration block : its font size, and a line height of a fixed length with it. */
function scaleBlock(style: CSSStyleDeclaration): void {
    for (const property of ['font-size', 'line-height']) {
        const value = style.getPropertyValue(property);
        if (!value) continue;
        const scaled = scaledSize(value);
        if (scaled) style.setProperty(property, scaled, style.getPropertyPriority(property));
    }
}

/** The variable of `<html>` the corners of a page multiply by : 0 square, 1 as they come, 2 round. */
export const RADIUS_SCALE = '--am-radius-scale';

/** The properties of the corners of a box : each corner on its own (a shorthand reads as its four). */
const CORNER_PROPERTIES = [
    'border-top-left-radius', 'border-top-right-radius', 'border-bottom-right-radius', 'border-bottom-left-radius',
    'border-start-start-radius', 'border-start-end-radius', 'border-end-start-radius', 'border-end-end-radius',
];

/** The name of a variable which holds a corner (`--am-panel-radius`, the bend of a line of a tree `--sw-bend`). */
const CORNER_NAME = /radius|bend|corner/i;

/**
 * A length of a corner the person's corners multiply ([`RADIUS_SCALE`]) : below 1 in proportion, above 1 a small
 * corner grows in proportion and a large one by [`RADIUS_GROWTH_PX`] at most for each step of 1, so a button gets rounder
 * and a large box stays calm. A scale of 1 draws it as it was. Nothing for a corner in % (a circle stays a circle), for 0,
 * for a variable (its own value is changed where it is set) and for what is already done.
 */
export function roundedLength(value: string): string | null {
    const text = value.trim();
    if (!text || text.includes(RADIUS_SCALE) || text.includes('var(') || text.includes('%')) return null;
    if (/^(?:\d+\.?\d*|\.\d+)(?:px|rem|em|pt|vw|vh|vmin|vmax|ch|ex)$/i.test(text)) {
        if (parseFloat(text) === 0) return null;
    } else if (!/^(?:calc|min|max|clamp)\(/i.test(text) || !/\d(?:px|rem|em|pt|vw|vh|vmin|vmax|ch|ex)\b/i.test(text)) {
        return null;
    }
    return `calc(${text} * min(var(${RADIUS_SCALE}, 1), 1) + min(${text}, ${RADIUS_GROWTH_PX}px) * max(var(${RADIUS_SCALE}, 1) - 1, 0))`;
}

/** A value of a corner (`8px`, `8px 8px 0 0`, `10px / 20px`) with every length multiplied, nothing when none changes. */
export function roundedValue(value: string): string | null {
    let changed = false;
    const groups = splitOutside(value.trim(), '/').map((group) => splitOutside(group, ' ').map((part) => {
        const rounded = roundedLength(part);
        if (rounded === null) return part;
        changed = true;
        return rounded;
    }).join(' '));
    return changed ? groups.join(' / ') : null;
}

/** The variables a declaration block reads in its corners : each one holds a corner, wherever it is set. */
function cornerNamesOf(style: CSSStyleDeclaration, names: Set<string>): void {
    for (const property of ['border-radius', ...CORNER_PROPERTIES]) {
        const value = style.getPropertyValue(property);
        const reads = /var\(\s*(--[\w-]+)/g;
        for (let found = reads.exec(value); found; found = reads.exec(value)) names.add(found[1]);
    }
}

/** The corners of one declaration block multiplied, and the variables of corners it sets. */
function roundBlock(style: CSSStyleDeclaration, names: Set<string>): void {
    const own: string[] = [];
    for (const property of CORNER_PROPERTIES) {
        if (style.getPropertyValue(property)) own.push(property);
    }
    // A shorthand which holds a variable is kept whole by the browser : its corners then read as nothing.
    if (!own.length && style.getPropertyValue('border-radius')) own.push('border-radius');
    for (let at = 0; at < style.length; at++) {
        const name = style.item(at);
        if (name.startsWith('--') && (CORNER_NAME.test(name) || names.has(name))) own.push(name);
    }
    for (const property of own) {
        const rounded = roundedValue(style.getPropertyValue(property));
        if (rounded) style.setProperty(property, rounded, style.getPropertyPriority(property));
    }
}

/** The parts of a value split at a separator outside of parentheses : the layers of a background, of a shadow. */
export function splitOutside(value: string, separator: ',' | ' ' | '/'): string[] {
    const parts: string[] = [];
    let depth = 0;
    let current = '';
    for (const character of value) {
        if (character === '(') depth++;
        else if (character === ')') depth--;
        if (depth === 0 && (separator === ' ' ? /\s/.test(character) : character === separator)) {
            if (current.trim()) parts.push(current.trim());
            current = '';
        } else {
            current += character;
        }
    }
    if (current.trim()) parts.push(current.trim());
    return parts;
}

/** The colour a stop of a gradient or a layer of a shadow starts with : a function, a variable, a hex or a name. */
function colourAt(text: string): string {
    const trimmed = text.trim();
    const call = /^[a-z-]+\(/i.exec(trimmed);
    if (call) {
        let depth = 0;
        for (let at = call[0].length - 1; at < trimmed.length; at++) {
            if (trimmed[at] === '(') depth++;
            else if (trimmed[at] === ')' && --depth === 0) return trimmed.slice(0, at + 1);
        }
        return trimmed;
    }
    return trimmed.split(/\s+/)[0];
}

/** A colour of a shadow inside a layer : the first part which is no length and no `inset`. */
function colourIn(layer: string): string {
    for (const part of splitOutside(layer, ' ')) {
        if (part === 'inset' || /^-?(?:\d+\.?\d*|\.\d+)(?:[a-z%]*)$/i.test(part) || /^calc\(/i.test(part)) continue;
        return part;
    }
    return '';
}

/** A colour which shows nothing : `transparent`, or an alpha of 0. */
function isClear(colour: string): boolean {
    return /^transparent$/i.test(colour) || /,\s*0(?:\.0+)?\s*\)$/.test(colour) || /^#[0-9a-f]{6}00$/i.test(colour);
}

/** A light colour : white, or a light step of the slate ramp. */
function isLight(colour: string): boolean {
    return /slate-(?:100|[5-9]\d)[a-z]?\b|\bwhite\b|#f{3}(?:f{3})?\b|255,\s*255,\s*255/i.test(colour);
}

/** A dark colour : black, or a dark step of the slate ramp. */
function isDark(colour: string): boolean {
    return /slate-[0-2]\d[a-z]?\b|\bblack\b|#0{3}(?:0{3})?\b|\b0,\s*0,\s*0\b/i.test(colour);
}

/** What leads a gradient before its colours : a direction, an angle, a shape and its position. */
function isColour(argument: string): boolean {
    return /^(?:#|rgba?\(|hsla?\(|var\(|transparent\b|currentcolor\b|color-mix\(|white\b|black\b)/i.test(argument.trim());
}

/** A gradient of a layer : its kind, what leads its colours (a direction, a shape), its stops, what follows it. */
interface IGradient {
    repeating: boolean;
    kind: string;
    lead: string;
    stops: string[];
    colours: string[];
    rest: string;
}

function gradientOf(layer: string): IGradient | null {
    const found = /^(repeating-)?(linear|radial|conic)-gradient\(/i.exec(layer);
    if (!found) return null;
    let depth = 0;
    let end = -1;
    for (let at = found[0].length - 1; at < layer.length; at++) {
        if (layer[at] === '(') depth++;
        else if (layer[at] === ')' && --depth === 0) {
            end = at;
            break;
        }
    }
    if (end < 0) return null;
    const parts = splitOutside(layer.slice(found[0].length, end), ',');
    const lead = isColour(parts[0] || '') ? '' : parts[0];
    const stops = lead ? parts.slice(1) : parts;
    if (!stops.length) return null;
    return { repeating: !!found[1], kind: found[2].toLowerCase(), lead, stops, colours: stops.map(colourAt), rest: layer.slice(end + 1) };
}

/** The positions a stop says, in % (`red 10% 20%` : 10 and 20 ; `0` : 0) ; NaN for one in another unit. */
function percentsOf(stop: string): number[] {
    return splitOutside(stop.slice(colourAt(stop).length), ' ').map((at) => at === '0' ? 0 : /^-?(?:\d+\.?\d*|\.\d+)%$/.test(at) ? parseFloat(at) : NaN);
}

/**
 * A pattern, drawn in flat colours already : lines, dots and stripes (a stop at a length), or colours which meet
 * without a blend (each change of colour at one position, as stripes of a moving bar).
 */
function isPattern(gradient: IGradient): boolean {
    if (gradient.stops.some((stop) => /\d(?:px|rem|em)\b/.test(stop.slice(colourAt(stop).length)))) return true;
    let changes = 0;
    for (let at = 1; at < gradient.stops.length; at++) {
        if (gradient.colours[at] === gradient.colours[at - 1]) continue;
        const before = percentsOf(gradient.stops[at - 1]);
        const after = percentsOf(gradient.stops[at]);
        const end = before[before.length - 1];
        if (!after.length || end === undefined || isNaN(after[0]) || isNaN(end) || after[0] > end) return false;
        changes++;
    }
    return changes > 0;
}

/** A colour too faint to be more than a texture : nothing, or an alpha of 0.1 at most. */
function isFaint(colour: string): boolean {
    if (isClear(colour)) return true;
    const alpha = /^(?:rgba?|hsla?)\((?:[^()]|\([^()]*\))*,\s*(\d*\.?\d+)\s*\)$/i.exec(colour.trim());
    return !!alpha && parseFloat(alpha[1]) <= 0.1;
}

/** A texture : a pattern of colours too faint to say anything (the streaks and the grid of a canvas). */
function isTexture(gradient: IGradient): boolean {
    return gradient.colours.every(isFaint) && gradient.colours.some((colour) => !isClear(colour));
}

/** The family of meaning of a colour : the green of success, the amber of warnings, the red of danger. */
export function familyOf(colour: string): string | undefined {
    const step = /--am-(red|amber|orange|yellow|green|lime)-/.exec(colour);
    if (step) return step[1];
    const said = /var\(--[\w-]*?\b(good|ok|success|pass|warn|warning|caution|bad|danger|error|fail|crit|critical)\b/i.exec(colour);
    if (!said) return undefined;
    const word = said[1].toLowerCase();
    if (['good', 'ok', 'success', 'pass'].includes(word)) return 'green';
    return ['warn', 'warning', 'caution'].includes(word) ? 'amber' : 'red';
}

/**
 * The colours of a scale side by side, each a flat band from half way to the colour before it to half way to the one
 * after it (the positions the stops say, else spread evenly).
 */
function bandsOf(gradient: IGradient): string {
    const count = gradient.stops.length;
    let at = gradient.stops.map((stop) => percentsOf(stop)[0] ?? NaN);
    if (isNaN(at[0])) at[0] = 0;
    if (isNaN(at[count - 1])) at[count - 1] = 100;
    for (let one = 1; one < count - 1; one++) {
        if (!isNaN(at[one])) continue;
        let next = one + 1;
        while (isNaN(at[next])) next++;
        at[one] = at[one - 1] + (at[next] - at[one - 1]) / (next - one + 1);
    }
    if (at.some((position, one) => isNaN(position) || (one && position < at[one - 1]))) at = at.map((_, one) => one * 100 / (count - 1));
    const cuts = at.slice(0, -1).map((position, one) => Math.round(((position + at[one + 1]) / 2) * 100) / 100);
    return gradient.colours.map((colour, one) => `${colour} ${one ? cuts[one - 1] : 0}% ${one < count - 1 ? cuts[one] : 100}%`).join(', ');
}

/** A layer drawn as nothing with flat colours : `none` keeps its place among the layers of a background. */
const NOTHING = 'none';

/**
 * One layer of a background with flat colours : a gradient of colours is one colour (its first, or the first one which
 * shows when it starts with nothing), a radial or conic light is gone, a light which sweeps is gone, a scale of meaning
 * (green to red) is its colours side by side in flat bands, a texture (faint streaks and grids) is gone. Kept as they
 * are : patterns (lines, dots, stripes, checks), one colour, images.
 */
export function flatLayer(layer: string): string | null {
    const gradient = gradientOf(layer);
    if (!gradient) return null;
    const { colours, rest } = gradient;
    if (gradient.repeating || isPattern(gradient)) return isTexture(gradient) ? `${NOTHING}${rest}` : null;
    if (gradient.kind !== 'linear') return `${NOTHING}${rest}`;
    if (colours.every((colour) => colour === colours[0])) return null;
    if (new Set(colours.map(familyOf).filter(Boolean)).size >= 2) {
        return `linear-gradient(${gradient.lead ? `${gradient.lead}, ` : ''}${bandsOf(gradient)})${rest}`;
    }
    let solid = colours[0];
    if (isClear(solid)) {
        solid = colours.find((colour) => !isClear(colour));
        if (!solid) return null;
        if (isLight(solid)) return `${NOTHING}${rest}`;
    }
    return `linear-gradient(${solid}, ${solid})${rest}`;
}

/**
 * A mask with flat colours : a fade (one soft gradient) is gone, so what it faded shows whole. A ring, lines and a mask
 * of several layers (a picture through a fade) stay.
 */
export function flatMask(value: string): string | null {
    const layers = splitOutside(value, ',');
    if (layers.length !== 1) return null;
    const gradient = gradientOf(layers[0]);
    if (!gradient || gradient.repeating || isPattern(gradient)) return null;
    return NOTHING;
}

/** The layers of a background with flat colours, nothing when none changes. */
export function flatBackground(value: string): string | null {
    if (!/gradient\(/i.test(value)) return null;
    const layers = splitOutside(value, ',');
    let changed = false;
    const flat = layers.map((layer) => {
        const one = flatLayer(layer);
        if (one === null || one === layer) return layer;
        changed = true;
        return one;
    });
    return changed ? flat.join(', ') : null;
}

/**
 * The layers of a shadow with flat colours : a glow is gone (a coloured or light shadow with a blur, a light edge
 * inside), what lifts a box (a dark shadow) and what rings it (no blur) stay. Nothing when none changes.
 */
export function flatShadow(value: string): string | null {
    if (!value || value === 'none') return null;
    const layers = splitOutside(value, ',');
    const kept = layers.filter((layer) => {
        const colour = colourIn(layer);
        const lengths = splitOutside(layer, ' ').filter((part) => part !== 'inset' && part !== colour);
        if (!colour || lengths.length < 2 || lengths.some((part) => !/^-?(?:\d+\.?\d*|\.\d+)[a-z%]*$/i.test(part))) return true;
        const [x, y, blur] = lengths.map((part) => parseFloat(part) || 0);
        if (/\binset\b/.test(layer)) {
            if (isLight(colour) && (x !== 0 || y !== 0 || blur > 0)) return false;
            return isDark(colour) || isLight(colour) || !blur;
        }
        return !blur || isDark(colour);
    });
    if (kept.length === layers.length) return null;
    return kept.length ? kept.join(', ') : 'none';
}

/** A filter with flat colours : its coloured drop shadows are gone. */
function flatFilter(value: string): string | null {
    if (!/drop-shadow\(/i.test(value)) return null;
    const parts = splitOutside(value, ' ');
    const kept = parts.filter((part) => {
        if (!/^drop-shadow\(/i.test(part)) return true;
        const inner = part.slice(part.indexOf('(') + 1, -1);
        return isDark(colourIn(inner));
    });
    if (kept.length === parts.length) return null;
    return kept.length ? kept.join(' ') : 'none';
}

/** The new value of a declaration with flat colours, nothing when it stays. */
export function flatValue(property: string, value: string): string | null {
    const text = value.trim();
    if (!text) return null;
    if (property === 'backdrop-filter' || property === '-webkit-backdrop-filter') return text === 'none' ? null : 'none';
    if (property === 'filter') return flatFilter(text);
    if (property === 'box-shadow' || property === 'text-shadow') return flatShadow(text);
    if (property === 'background-image' || property === 'background') return flatBackground(text);
    if (/^(?:-webkit-)?mask(?:-image)?$/.test(property)) return flatMask(text);
    if (property.startsWith('--')) {
        if (/gradient\(/i.test(text)) return flatBackground(text);
        if (/shadow|glow/i.test(property)) return flatShadow(text);
    }
    return null;
}

/**
 * The properties the flat pass looks at, beside the variables. `background` too : a shorthand which holds a variable is
 * kept whole by the browser, its `background-image` then reads as nothing. The masks : a fade is a gradient too.
 */
const FLAT_PROPERTIES = [
    'background-image', 'background', 'box-shadow', 'text-shadow', 'filter', 'backdrop-filter', '-webkit-backdrop-filter',
    'mask-image', '-webkit-mask-image', 'mask', '-webkit-mask',
];

/** A value the flat pass changed, to put back. */
interface IFlatEdit {
    style: CSSStyleDeclaration;
    property: string;
    value: string;
    priority: string;
}

/** Every rule of a list, inside media and supports rules too ; keyframes are left as they are. */
function eachBlock(rules: CSSRuleList, visit: (style: CSSStyleDeclaration) => void): void {
    for (let at = 0; at < rules.length; at++) {
        const rule = rules[at] as CSSStyleRule & { cssRules?: CSSRuleList };
        if (rule.type === 7) continue; // CSSRule.KEYFRAMES_RULE
        if (rule.type === 1 && rule.style) visit(rule.style); // CSSRule.STYLE_RULE
        if (rule.cssRules) eachBlock(rule.cssRules, visit);
    }
}

/**
 * The passes of one document over its stylesheets : the ones there, and every one which comes later (a component draws
 * its first time, the theme gives another file). The size of the text multiplies every size of text and the corners
 * every corner (a scale of 1 draws as before, so nothing is undone) ; flat colours change gradients, glass and glows,
 * and are undone value by value.
 */
class Passes {
    private scale = 1;
    private radius = 1;
    private flat = false;
    private weight = false;
    private scaled = new WeakSet<CSSStyleSheet>();
    private weighted = new WeakSet<CSSStyleSheet>();
    private rounded = new WeakSet<CSSStyleSheet>();
    private flattened = new WeakSet<CSSStyleSheet>();
    /** The variables the corners of the page read : each holds a corner, wherever it is set. */
    private cornerNames = new Set<string>();
    private edits: IFlatEdit[] = [];
    private watching = false;

    constructor(private doc: Document) {
    }

    draw(scale: number, radius: number, flat: boolean, weight = false): void {
        if (this.flat && !flat) this.unflatten();
        this.scale = scale;
        this.radius = radius;
        this.flat = flat;
        this.weight = weight;
        if (scale === 1 && radius === 1 && !flat && !weight) return;
        for (const sheet of Array.from(this.doc.styleSheets)) this.pass(sheet as CSSStyleSheet);
        this.watch();
    }

    private pass(sheet: CSSStyleSheet | null): void {
        if (!sheet) return;
        const scale = this.scale !== 1 && !this.scaled.has(sheet);
        const round = this.radius !== 1 && !this.rounded.has(sheet);
        const flat = this.flat && !this.flattened.has(sheet);
        const weight = this.weight && !this.weighted.has(sheet);
        if (!scale && !round && !flat && !weight) return;
        let rules: CSSRuleList;
        try {
            rules = sheet.cssRules;
        } catch (e) {
            return; // a stylesheet of another site which does not let its rules be read
        }
        if (scale) this.scaled.add(sheet);
        if (round) {
            this.rounded.add(sheet);
            eachBlock(rules, (style) => cornerNamesOf(style, this.cornerNames));
        }
        if (flat) this.flattened.add(sheet);
        if (weight) this.weighted.add(sheet);
        eachBlock(rules, (style) => {
            if (scale) scaleBlock(style);
            if (weight) weightBlock(style);
            if (round) roundBlock(style, this.cornerNames);
            if (flat) this.flattenBlock(style);
        });
    }

    private flattenBlock(style: CSSStyleDeclaration): void {
        const properties = [...FLAT_PROPERTIES];
        for (let at = 0; at < style.length; at++) {
            const name = style.item(at);
            if (name.startsWith('--')) properties.push(name);
        }
        for (const property of properties) {
            const value = style.getPropertyValue(property);
            if (!value) continue;
            const flat = flatValue(property, value);
            if (flat === null || flat === value.trim()) continue;
            const priority = style.getPropertyPriority(property);
            this.edits.push({ style, property, value, priority });
            style.setProperty(property, flat, priority);
        }
    }

    private unflatten(): void {
        for (const edit of this.edits.reverse()) edit.style.setProperty(edit.property, edit.value, edit.priority);
        this.edits = [];
        this.flattened = new WeakSet<CSSStyleSheet>();
    }

    private watch(): void {
        if (this.watching || !this.doc.head) return;
        this.watching = true;
        const view = this.doc.defaultView;
        new (view?.MutationObserver || MutationObserver)((records) => {
            for (const record of records) {
                const target = record.target as Node;
                const owner = target.nodeType === Node.ELEMENT_NODE ? target as Element : target.parentElement;
                if (owner?.tagName === 'STYLE') this.pass((owner as HTMLStyleElement).sheet);
                record.addedNodes.forEach((node) => {
                    if ((node as Element).tagName === 'STYLE') this.pass((node as HTMLStyleElement).sheet);
                });
            }
        }).observe(this.doc.head, { childList: true, subtree: true, characterData: true });
        // A stylesheet which loads (a new <link>, or the theme giving one another file) is read once it is there.
        this.doc.addEventListener('load', (event) => {
            const link = event.target as HTMLLinkElement;
            if (link?.tagName === 'LINK' && link.rel === 'stylesheet') this.pass(link.sheet);
        }, true);
    }
}

const passes = new WeakMap<Document, Passes>();

function passesOf(doc: Document): Passes {
    let one = passes.get(doc);
    if (!one) {
        one = new Passes(doc);
        passes.set(doc, one);
    }
    return one;
}

// ── The frames of the panel : the code editors, the diagram and the table viewer ──────────────────────────────────────

let followingFrames = false;

/** The page of a frame of this site gets the appearance, and a word that it may draw again. */
function drawIntoFrame(frame: HTMLIFrameElement): void {
    if (!drawn) return;
    let doc: Document | null = null;
    try {
        doc = frame.contentDocument;
    } catch (e) {
        return; // a page of another site
    }
    if (!doc?.documentElement || !doc.head) return;
    drawInto(doc, drawn, paletteCss(drawn, baseColours()), false);
    try {
        frame.contentWindow?.postMessage({ type: FRAME_MESSAGE, textSize: drawn.textSize, editorFont: editorFontFor(drawn) },
            location.origin);
    } catch (e) {
        // The frame went away.
    }
}

/** Every frame of the panel, now and later, and each new page a frame loads, gets the appearance. */
function followFrames(): void {
    document.querySelectorAll('iframe').forEach(drawIntoFrame);
    if (followingFrames || !document.body) return;
    followingFrames = true;
    new MutationObserver((records) => {
        for (const record of records) {
            record.addedNodes.forEach((node) => {
                if (node instanceof HTMLIFrameElement) drawIntoFrame(node);
                else if (node instanceof Element) node.querySelectorAll('iframe').forEach(drawIntoFrame);
            });
        }
    }).observe(document.body, { childList: true, subtree: true });
    document.addEventListener('load', (event) => {
        if (event.target instanceof HTMLIFrameElement) drawIntoFrame(event.target);
    }, true);
}

// ── The logo of the top bar ─────────────────────────────────────────────────────────────────────────────────────────────

/** The file the colourings of the logo are drawn from. */
export const LOGO_FILE = '/assets/brand/logo-light.svg';

let logoText: Promise<string> | null = null;

/** The text of the logo of the top bar, read once. */
export function logoSvg(): Promise<string> {
    if (!logoText) logoText = fetch(LOGO_FILE).then((answer) => answer.ok ? answer.text() : '').catch(() => '');
    return logoText;
}

/** The logo in a colouring, as an address an image takes, with the steps as the page draws them now. */
export function logoUrl(svg: string, style: ILogoStyle): string | null {
    if (!style.parts || !isPaintableLogo(svg)) return null;
    const computed = getComputedStyle(document.documentElement);
    const colours = {} as Record<TLogoPart, string>;
    for (const [part, step] of Object.entries(style.parts) as [TLogoPart, string][]) {
        colours[part] = computed.getPropertyValue(step).trim().toLowerCase();
    }
    return 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(paintLogo(svg, colours));
}

// ── The icons of the pages ───────────────────────────────────────────────────────────────────────────────────────────

/** The path an icon was loaded from, on an image the page painted. */
const ICON_FROM = 'data-am-icon';
/**
 * The pictures the page paints : the icons of the pages, and the panel's own pictures of src/assets/brand drawn with
 * gradients (the logo of the docs, the icon of Launchpad). Logos of other products keep their own colours.
 */
const ICON_PATH = /(?:^|\/)assets\/(?:images\/icons\/([\w.-]+\.svg)|brand\/((?:logo_docs(?:-light)?|launchpad-icon)\.svg))(?:[?#].*)?$/;

/** The file of a picture the page paints, nothing for another one. */
export function paintedFileOf(path: string): string | undefined {
    const found = ICON_PATH.exec(path);
    return found ? found[1] || found[2] : undefined;
}

const iconTexts = new Map<string, Promise<string>>();
let iconsOf: { appearance: IAppearanceFull; colours: TBase } | null = null;
let watchingIcons: MutationObserver | null = null;
/** What the page last gave each image : a change it did not make is the panel's. */
const paintedSrc = new WeakMap<HTMLImageElement, string>();

function iconText(path: string): Promise<string> {
    let text = iconTexts.get(path);
    if (!text) {
        text = fetch(path).then((answer) => answer.ok ? answer.text() : '').catch(() => '');
        iconTexts.set(path, text);
    }
    return text;
}

async function paintImage(image: HTMLImageElement): Promise<void> {
    const src = image.getAttribute('src') || '';
    const painted = paintedSrc.get(image);
    const from = src === painted ? image.getAttribute(ICON_FROM) : src;
    const file = from ? paintedFileOf(from) : undefined;
    if (!from || !file) return;
    const text = await iconText(from);
    const now = iconsOf;
    if (!text || !now) return;
    // The panel gave the image another icon meanwhile : that one is painted when its change is seen.
    if ((image.getAttribute('src') || '') !== src) return;
    const url = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(paintIcon(text, file, now.appearance, now.colours));
    if (url === src) return;
    paintedSrc.set(image, url);
    image.setAttribute(ICON_FROM, from);
    image.setAttribute('src', url);
}

function paintWithin(node: Node): void {
    if (node instanceof HTMLImageElement) {
        paintImage(node).then();
    } else if (node instanceof Element) {
        node.querySelectorAll('img').forEach((image) => paintImage(image).then());
    }
}

/** Paints the icons of the pages in the colours of an appearance : the ones on the page, and every one which comes. */
function paintIcons(appearance: IAppearanceFull, colours: TBase): void {
    iconsOf = { appearance, colours };
    if (!document.body) return;
    paintWithin(document.body);
    if (watchingIcons) return;
    watchingIcons = new MutationObserver((records) => {
        for (const record of records) {
            if (record.type === 'attributes') paintWithin(record.target);
            record.addedNodes.forEach(paintWithin);
        }
    });
    watchingIcons.observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['src'] });
}

/** The icons as they come : every painted one gets its file back. */
function stopPaintingIcons(): void {
    if (!iconsOf && !watchingIcons) return;
    iconsOf = null;
    watchingIcons?.disconnect();
    watchingIcons = null;
    document.querySelectorAll(`img[${ICON_FROM}]`).forEach((image) => {
        const from = image.getAttribute(ICON_FROM);
        image.removeAttribute(ICON_FROM);
        if (from && (image.getAttribute('src') || '').startsWith('data:image/svg+xml')) image.setAttribute('src', from);
    });
}

// ── What this browser keeps ──────────────────────────────────────────────────────────────────────────────────────────

/** The appearance this browser drew last, as the server keeps it ; nothing when there is none. */
export function keptAppearance(): IAppearance | null {
    try {
        const text = localStorage.getItem(APPEARANCE_CACHE_KEY);
        const kept = text ? JSON.parse(text) : null;
        return kept && typeof kept === 'object' ? kept : null;
    } catch (e) {
        return null;
    }
}

export function keepAppearance(appearance: IAppearance | null): void {
    try {
        if (appearance && Object.keys(appearance).length) localStorage.setItem(APPEARANCE_CACHE_KEY, JSON.stringify(appearance));
        else localStorage.removeItem(APPEARANCE_CACHE_KEY);
    } catch (e) {
        // A browser without storage : the next page load starts with the brand's colours.
    }
}

/** Whether the system of the person shows dark pages. */
export function systemIsDark(): boolean {
    return !!window.matchMedia?.('(prefers-color-scheme: dark)').matches;
}

/** The theme of the panel a mode shows now. */
export function themeOfMode(mode: TAppearanceMode): EThemeType {
    if (mode === 'system') return systemIsDark() ? EThemeType.DARK : EThemeType.LIGHT;
    return mode === 'light' ? EThemeType.LIGHT : EThemeType.DARK;
}

/**
 * Before the panel starts (main.ts) : draws the appearance this browser kept, and gives the theme of its mode to the
 * start of the panel (`THEME`, which ThemeCS reads). Nothing for a browser which kept none.
 */
export function drawKeptAppearance(): void {
    const kept = keptAppearance();
    if (!kept) return;
    const appearance = normalize(kept, localStorage.getItem(ELocalStorage.THEME) === EThemeType.LIGHT ? 'light' : 'dark');
    if (kept.mode) {
        try {
            localStorage.setItem(ELocalStorage.THEME, themeOfMode(appearance.mode));
        } catch (e) {
            // The theme then starts as it did.
        }
    }
    drawAppearance(appearance);
}
