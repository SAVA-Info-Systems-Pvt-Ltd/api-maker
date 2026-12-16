import { Component, OnDestroy, OnInit } from '@angular/core';
import { Subscription } from 'rxjs';
import { GeneralCS } from 'common/app/services/general-c.s';
import { AppearanceS, ILogoChoice, ILogoPictures, LOGO_FILES, TAppearanceSaving } from '../../../../services/utils/appearance.s';
import { baseColours, loadGoogleFonts } from '../../../../shared/appearance/appearance-dom';
import {
    CUSTOM_PALETTE,
    DEFAULT_APPEARANCE,
    EDITOR_FONTS,
    editorFontOf,
    FONTS,
    fontOf,
    hexOf,
    IAppearanceCustom,
    IAppearanceFull,
    IFont,
    TAppearanceMode,
    weightOf,
} from '../../../../shared/appearance/appearance-engine';
import {
    CORNERS,
    customOf,
    fontGroupsOf,
    fontSourceHint,
    IPaletteTile,
    MODES,
    modeHint,
    paletteTiles,
    radiusHint,
    savingIcon,
    savingText,
    SIZES,
    sizeHint,
    STYLES,
    styleHint,
    SWATCHES,
    weightChoices,
    weightHint,
    IWeightChoice,
} from '../appearance-logic';

/** How often the panel is drawn again while the colour picker is dragged. */
const DRAG_DRAW_MS = 120;

/** A colour of "Your colours". */
type TColourField = keyof IAppearanceCustom;

/**
 * The Appearance page (`/accounts/appearance`), from the menu of the name of the person : light or dark, the palette,
 * flat colours, the corners, the logo, the font, its weight and the size of the text, the font of the code editors and
 * its weight. A change shows at once on the whole panel and
 * is saved on the server a moment later (AppearanceS), so it follows the person to every browser. The previews show the
 * panel in the other theme too.
 */
@Component({
    selector: 'app-appearance',
    templateUrl: './appearance.c.html',
    styleUrls: ['./appearance.c.scss'],
})
export class AppearanceC implements OnInit, OnDestroy {
    readonly MODES = MODES;
    readonly STYLES = STYLES;
    readonly CORNERS = CORNERS;
    readonly SIZES = SIZES;
    readonly SWATCHES = SWATCHES;
    readonly CUSTOM = CUSTOM_PALETTE;
    readonly COLOUR_FIELDS: readonly { key: TColourField; label: string }[] = [
        { key: 'primary', label: 'Main colour' },
        { key: 'accent', label: 'Second colour' },
    ];
    readonly fonts: IFont[] = [...FONTS];
    /** The fonts under their headings, for the list : the panel's own, the computer's, then Google Fonts by kind. */
    readonly fontGroups = fontGroupsOf(FONTS);
    /** The fonts of the code editors under their headings : JetBrains Mono, the computer's, then Google's monospace. */
    readonly editorFontGroups = fontGroupsOf(EDITOR_FONTS);
    readonly editorFontCount = EDITOR_FONTS.length;
    /** A few lines of code, to see the font of the editors : letters which look alike in a bad code font among them. */
    readonly CODE_SAMPLE = [
        'const orders = await g.sys.db.find({',
        "    collection: 'orders', // 0O 1lI {}[] => !=",
        '    find: { total: { $gt: 100 } },',
        '});',
    ].join('\n');

    current: IAppearanceFull = DEFAULT_APPEARANCE;
    saving: TAppearanceSaving = 'idle';
    /** The logos in the colours drawn now : the gallery of each theme. */
    logos: ILogoPictures = { paintable: false, dark: LOGO_FILES.dark, light: LOGO_FILES.light, gallery: { dark: [], light: [] } };
    /** The two galleries of the logo : the dark theme's, then the light theme's. */
    readonly LOGO_ROWS: readonly { dark: boolean; label: string }[] = [
        { dark: true, label: 'Dark theme' },
        { dark: false, label: 'Light theme' },
    ];
    tiles: IPaletteTile[] = [];
    /** The colours of "Your colours", as their fields show them. */
    custom: IAppearanceCustom = { primary: '', accent: '' };
    /** What the person types into a field of a colour, until it is a colour. */
    typed: Record<TColourField, string> = { primary: '', accent: '' };

    private subscriptions: Subscription[] = [];
    /** The colour picker being dragged : the colour waiting to be drawn, and the timer which draws it. */
    private dragged?: { which: TColourField; hex: string };
    private dragTimer?: ReturnType<typeof setTimeout>;

    constructor(public appearanceS: AppearanceS, private generalS: GeneralCS) {
    }

    ngOnInit(): void {
        this.generalS.setNewTitle('Appearance');
        this.subscriptions.push(this.appearanceS.current.subscribe((appearance) => this.show(appearance)));
        this.subscriptions.push(this.appearanceS.saving.subscribe((saving) => this.saving = saving));
        this.subscriptions.push(this.appearanceS.logos.subscribe((logos) => this.logos = logos));
        if (!this.appearanceS.loaded) this.appearanceS.load().then();
    }

    ngOnDestroy(): void {
        this.subscriptions.forEach((one) => one.unsubscribe());
        this.drawDragged();
        // Leaving the page saves at once what waits.
        this.appearanceS.save().then();
    }

    private show(appearance: IAppearanceFull): void {
        this.current = appearance;
        // The page draws the code of the editors in their font, at each of its weights : the panel itself does not.
        loadGoogleFonts(document, [editorFontOf(appearance.editorFont)]);
        const base = baseColours();
        this.tiles = paletteTiles(appearance, base);
        this.custom = customOf(appearance, base);
        this.typed = { ...this.custom };
    }

    get modeHint(): string {
        return modeHint(this.current.mode);
    }

    get styleHint(): string {
        return styleHint(this.current.flat);
    }

    get sizeHint(): string {
        return sizeHint(this.current.textSize);
    }

    get radiusHint(): string {
        return radiusHint(this.current.radius);
    }

    get font(): IFont {
        return fontOf(this.current.font);
    }

    get editorFont(): IFont {
        return editorFontOf(this.current.editorFont);
    }

    /** The weights of the font of the text, and the one drawn now (the nearest the font has to the person's). */
    get weights(): IWeightChoice[] {
        return weightChoices(this.font);
    }

    get weightDrawn(): number {
        return weightOf(this.font, this.current.fontWeight);
    }

    get weightHint(): string {
        return weightHint(this.font, this.current.fontWeight, 'the text of every page');
    }

    get editorWeights(): IWeightChoice[] {
        return weightChoices(this.editorFont);
    }

    get editorWeightDrawn(): number {
        return weightOf(this.editorFont, this.current.editorWeight);
    }

    get editorWeightHint(): string {
        return weightHint(this.editorFont, this.current.editorWeight, 'the code of the editors');
    }

    /** Where a font comes from, after its line. */
    sourceOf(font: IFont): string {
        return fontSourceHint(font);
    }

    get savingText(): string {
        return savingText(this.saving);
    }

    get savingIcon(): string {
        return savingIcon(this.saving);
    }

    /** The panel as it comes : nothing to reset. */
    get isDefault(): boolean {
        const { palette, flat, font, fontWeight, textSize, editorFont, editorWeight, logoDark, logoLight, radius } = this.current;
        return palette === DEFAULT_APPEARANCE.palette && flat === DEFAULT_APPEARANCE.flat
            && font === DEFAULT_APPEARANCE.font && fontWeight === DEFAULT_APPEARANCE.fontWeight
            && textSize === DEFAULT_APPEARANCE.textSize
            && editorFont === DEFAULT_APPEARANCE.editorFont && editorWeight === DEFAULT_APPEARANCE.editorWeight
            && logoDark === DEFAULT_APPEARANCE.logoDark && logoLight === DEFAULT_APPEARANCE.logoLight
            && radius === DEFAULT_APPEARANCE.radius;
    }

    pickMode(mode: TAppearanceMode): void {
        if (mode !== this.current.mode) this.appearanceS.change({ mode });
    }

    pickPalette(key: string): void {
        if (key === CUSTOM_PALETTE) {
            this.appearanceS.change({ palette: CUSTOM_PALETTE, custom: this.custom });
        } else if (key !== this.current.palette) {
            this.appearanceS.change({ palette: key });
        }
    }

    pickStyle(flat: boolean): void {
        if (flat !== this.current.flat) this.appearanceS.change({ flat });
    }

    pickRadius(key: string): void {
        if (key !== this.current.radius) this.appearanceS.change({ radius: key });
    }

    pickFont(key: string): void {
        if (key && key !== this.current.font) this.appearanceS.change({ font: key });
    }

    pickWeight(fontWeight: number): void {
        if (fontWeight !== this.current.fontWeight) this.appearanceS.change({ fontWeight });
    }

    pickEditorFont(key: string): void {
        if (key && key !== this.current.editorFont) this.appearanceS.change({ editorFont: key });
    }

    pickEditorWeight(editorWeight: number): void {
        if (editorWeight !== this.current.editorWeight) this.appearanceS.change({ editorWeight });
    }

    pickSize(textSize: number): void {
        if (textSize !== this.current.textSize) this.appearanceS.change({ textSize });
    }

    /** The logos of a theme, and the one picked there. */
    logosOf(dark: boolean): ILogoChoice[] {
        return dark ? this.logos.gallery.dark : this.logos.gallery.light;
    }

    pickedLogo(dark: boolean): string {
        return dark ? this.current.logoDark : this.current.logoLight;
    }

    pickLogo(dark: boolean, key: string): void {
        if (key === this.pickedLogo(dark)) return;
        this.appearanceS.change(dark ? { logoDark: key } : { logoLight: key });
    }

    /** A colour of "Your colours" : from a swatch, the colour picker once closed or its field once it holds a colour. */
    pickColour(which: TColourField, value: string): void {
        clearTimeout(this.dragTimer);
        this.dragTimer = undefined;
        this.dragged = undefined;
        const hex = hexOf(value);
        this.typed = { ...this.typed, [which]: value };
        if (!hex || hex === this.appearanceS.current.value.custom?.[which]) return;
        this.appearanceS.change({ palette: CUSTOM_PALETTE, custom: { ...this.custom, [which]: hex } });
    }

    /**
     * The colour picker while the person drags in it : it sends a colour many times a second, and drawing the whole
     * panel each time is slow, so the colours queue and the picker jumps after the mouse stops. The field and the
     * picker follow at once ; the panel is drawn with the last colour at most every DRAG_DRAW_MS.
     */
    dragColour(which: TColourField, value: string): void {
        const hex = hexOf(value);
        if (!hex) return;
        this.custom = { ...this.custom, [which]: hex };
        this.typed = { ...this.typed, [which]: hex };
        this.dragged = { which, hex };
        if (!this.dragTimer) this.dragTimer = setTimeout(() => this.drawDragged(), DRAG_DRAW_MS);
    }

    /** Draws the colour the picker left waiting. */
    private drawDragged(): void {
        clearTimeout(this.dragTimer);
        this.dragTimer = undefined;
        const dragged = this.dragged;
        this.dragged = undefined;
        if (!dragged || dragged.hex === this.appearanceS.current.value.custom?.[dragged.which]) return;
        this.appearanceS.change({ palette: CUSTOM_PALETTE, custom: { ...this.custom, [dragged.which]: dragged.hex } });
    }

    /** A field of a colour left with what is no colour : it shows the colour again. */
    restoreTyped(which: TColourField): void {
        if (!hexOf(this.typed[which])) this.typed = { ...this.typed, [which]: this.custom[which] };
    }

    /** The value of the field of an event. */
    valueOf(event: Event): string {
        return (event.target as HTMLInputElement)?.value || '';
    }

    reset(): void {
        this.appearanceS.reset().then();
    }

    trackByKey(_: number, tile: { key: string }): string {
        return tile.key;
    }

    trackBySize(_: number, choice: { size: number }): number {
        return choice.size;
    }

    trackByWeight(_: number, choice: IWeightChoice): number {
        return choice.weight;
    }
}
