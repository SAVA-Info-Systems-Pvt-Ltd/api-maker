/**
 * The words and the pictures of the Appearance page (`/accounts/appearance`) : no Angular here, the tests read them.
 */
import {
    brandColours,
    CUSTOM_PALETTE,
    DEFAULT_RADIUS,
    DEFAULT_TEXT_SIZE,
    DEFAULT_WEIGHT,
    FONT_GROUPS,
    hexOfOklch,
    IAppearanceCustom,
    IAppearanceFull,
    IFont,
    PALETTES,
    RADII,
    radiusOf,
    TAppearanceMode,
    TBase,
    TEXT_SIZES,
    WEIGHT_NAMES,
    weightOf,
} from '../../../shared/appearance/appearance-engine';
import { TAppearanceSaving } from '../../../services/utils/appearance.s';

/** A choice of the mode. */
export interface IModeChoice {
    key: TAppearanceMode;
    label: string;
    icon: string;
    hint: string;
}

export const MODES: readonly IModeChoice[] = [
    { key: 'light', label: 'Light', icon: 'fa-sun', hint: 'Bright pages, for daylight.' },
    { key: 'dark', label: 'Dark', icon: 'fa-moon', hint: 'Dark pages, easy on the eyes.' },
    { key: 'system', label: 'System', icon: 'fa-desktop', hint: 'Light or dark, as your computer is set. It changes when your computer does.' },
];

/** Flat colours or gradients. */
export interface IStyleChoice {
    flat: boolean;
    label: string;
    icon: string;
    hint: string;
}

export const STYLES: readonly IStyleChoice[] = [
    { flat: false, label: 'Gradients', icon: 'fa-fill-drip', hint: 'The two colours of the palette flow into each other.' },
    { flat: true, label: 'Flat colours', icon: 'fa-square', hint: 'One solid colour for buttons, chips and headers.' },
];

/** A size of the text, as its button names it. */
export interface ISizeChoice {
    size: number;
    label: string;
    /** The size of the letter on its button, in px. */
    glyph: number;
}

export const SIZES: readonly ISizeChoice[] = TEXT_SIZES.map((size) => ({
    size,
    label: size === DEFAULT_TEXT_SIZE ? `${size} · Default` : String(size),
    glyph: 9 + (size - 12) * 1.5,
}));

/** What the size of the text does, for the person who picks it. */
export function sizeHint(size: number): string {
    if (size === DEFAULT_TEXT_SIZE) return 'The text of every page, as it comes. To make everything bigger, zoom the browser (⌘ + or Ctrl +).';
    const way = size > DEFAULT_TEXT_SIZE ? 'larger' : 'smaller';
    return `The text of every page is ${way} : ${size} px instead of ${DEFAULT_TEXT_SIZE}. Boxes and icons keep their sizes. `
        + 'Code editors take it too, until you zoom one yourself.';
}

/** The fonts of a list under their headings (In the panel, On your computer, Google Fonts by kind), for a dropdown. */
export function fontGroupsOf(fonts: readonly IFont[]): { label: string; items: IFont[] }[] {
    return FONT_GROUPS
        .map((label) => ({ label, items: fonts.filter((one) => one.group === label) }))
        .filter((group) => group.items.length > 0);
}

/** A weight of a font, as its button shows it. */
export interface IWeightChoice {
    weight: number;
    /** Its name : Light, Regular, Bold. */
    name: string;
}

/** The weights a font has, lightest first. */
export function weightChoices(font: IFont): IWeightChoice[] {
    return font.weights.map((weight) => ({ weight, name: WEIGHT_NAMES[weight] || String(weight) }));
}

/** A weight with its name : `300 Light`. */
function weightWords(weight: number): string {
    return `${weight} ${WEIGHT_NAMES[weight] || ''}`.trim();
}

/** What the weight of a font does, for the person who picks it : `what` is the text it changes. */
export function weightHint(font: IFont, wanted: number, what: string): string {
    const drawn = weightOf(font, wanted);
    if (font.weights.length === 1) return `${font.name} has one weight : ${weightWords(drawn)}.`;
    if (drawn !== wanted) return `${font.name} has no ${wanted} : ${what} is drawn at ${weightWords(drawn)}, the nearest it has.`;
    if (drawn === DEFAULT_WEIGHT) return `${what[0].toUpperCase()}${what.slice(1)} as it comes. Bold stays bold.`;
    return `${what[0].toUpperCase()}${what.slice(1)} is drawn at ${weightWords(drawn)} instead of 400 Regular. Bold stays bold.`;
}

/** Where a font comes from, after its line : Google Fonts needs internet. */
export function fontSourceHint(font: IFont): string {
    if (font.google && font.localWeights?.length) return ' Its regular weight is in the panel, the others come from Google Fonts.';
    return font.google ? ' Comes from Google Fonts : needs internet.' : '';
}

/** A choice of the corners, as its button shows it : a corner drawn as round as the choice makes a button. */
export interface ICornerChoice {
    key: string;
    label: string;
    /** The radius of the corner drawn on its button, in px : the picture keeps it, whatever the corners are. */
    sample: number;
}

export const CORNERS: readonly ICornerChoice[] = RADII.map((one) => ({
    key: one.key,
    label: one.key === DEFAULT_RADIUS ? `${one.name} · Default` : one.name,
    sample: Math.round(5 * one.scale * 10) / 10,
}));

/** What the corners do, for the person who picks them. */
export function radiusHint(key: string): string {
    return radiusOf(key).note;
}

export function modeHint(mode: TAppearanceMode): string {
    return MODES.find((one) => one.key === mode)?.hint || '';
}

export function styleHint(flat: boolean): string {
    return STYLES.find((one) => one.flat === flat)?.hint || '';
}

/** A tile of the palettes : its picture is a sweep of its colours, flat when flat colours are on. */
export interface IPaletteTile {
    key: string;
    name: string;
    mood: string;
    /** The CSS `background` of its picture. */
    art: string;
    /** The colour of its dot : the bright step of its main colour. */
    dot: string;
}

/** The colours of a palette as a picture : the brand sweep (blue, teal, green) in its colours. */
export function artOf(colours: Record<string, string>, flat: boolean): string {
    const [from, middle, to] = [colours['--am-blue-35'], colours['--am-bridge-23'], colours['--am-accent-27']];
    if (flat) return from;
    return `linear-gradient(135deg, ${from} 0%, ${middle} 52%, ${to} 100%)`;
}

/** The tiles of the palettes, the person's own colours last. */
export function paletteTiles(current: IAppearanceFull, base: TBase): IPaletteTile[] {
    const tiles = PALETTES.map((palette) => {
        const colours = brandColours({ ...current, palette: palette.key }, base);
        return { key: palette.key, name: palette.name, mood: palette.mood, art: artOf(colours, current.flat), dot: colours['--am-blue-66'] };
    });
    const custom = current.custom || customOf(current, base);
    const colours = brandColours({ ...current, palette: CUSTOM_PALETTE, custom }, base);
    tiles.push({ key: CUSTOM_PALETTE, name: 'Your colours', mood: 'Pick any two.', art: artOf(colours, current.flat), dot: colours['--am-blue-66'] });
    return tiles;
}

/**
 * The colours "Your colours" starts from : the person's own when it has some, else the two which lead the palette it
 * sees now.
 */
export function customOf(current: IAppearanceFull, base: TBase): IAppearanceCustom {
    if (current.custom) return current.custom;
    const colours = brandColours({ ...current, flat: false }, base);
    return { primary: colours['--am-blue-35'], accent: colours['--am-accent-27'] };
}

/** The colours offered for a palette of the person's own : a turn of the colour wheel, at one lightness. */
export const SWATCHES: readonly string[] = [350, 15, 40, 65, 95, 130, 152, 180, 205, 230, 256, 278, 300, 325]
    .map((h) => hexOfOklch({ l: 0.56, c: 0.16, h }));

/** The words beside the title of the page : whether what the person sees is saved. */
export function savingText(saving: TAppearanceSaving): string {
    switch (saving) {
        case 'saving':
            return 'Saving…';
        case 'failed':
            return 'Not saved. It is tried again with your next change.';
        case 'saved':
            return 'Saved to your account';
        default:
            return 'Follows you to every browser';
    }
}

export function savingIcon(saving: TAppearanceSaving): string {
    switch (saving) {
        case 'saving':
            // The kit has no spinning glyphs : a save is short, its icon only says it travels.
            return 'fa-cloud-upload-alt text-info';
        case 'failed':
            return 'fa-exclamation-triangle text-warning';
        case 'saved':
            return 'fa-check-circle text-success';
        default:
            return 'fa-cloud text-info';
    }
}
