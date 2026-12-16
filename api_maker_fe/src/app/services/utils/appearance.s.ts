import { HttpClient } from '@angular/common/http';
import { Injectable, NgZone } from '@angular/core';
import { BehaviorSubject } from 'rxjs';
import { IAPIResponse } from 'src/assets/schema-types/types';
import { ELocalStorage } from '../../../../common/app/enums/ELocalStorage';
import { EThemeType } from '../../../../common/app/enums/EThemeType';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { ThemeCS } from '../../../../common/app/services/theme-c.s';
import { environment } from '../../../environments/environment';
import { IUser } from '../../interfaces/shared/models/IUser';
import { drawAppearance, keepAppearance, keptAppearance, logoSvg, logoUrl, themeOfMode } from '../../shared/appearance/appearance-dom';
import {
    APPEARANCE_CACHE_KEY,
    IAppearance,
    IAppearanceFull,
    ILogoStyle,
    isPaintableLogo,
    logosOf,
    normalize,
    TAppearanceMode,
} from '../../shared/appearance/appearance-engine';

/** What the routes of the appearance answer. */
export interface IAppearanceAnswer {
    appearance: IAppearance;
}

/** The state of the last save : nothing to say, on its way, done, or refused. */
export type TAppearanceSaving = 'idle' | 'saving' | 'saved' | 'failed';

/** How long the page waits after a change before it saves : a few clicks in a row go in one request. */
const SAVE_AFTER_MS = 450;

/** The logo of the top bar as its files draw it, in each theme. */
export const LOGO_FILES = { dark: 'assets/brand/logo-white.svg', light: 'assets/brand/logo-light.svg' };

/** A logo of the gallery of the Appearance page : its colouring and its picture. */
export interface ILogoChoice {
    key: string;
    name: string;
    src: string;
}

/** The pictures of the logos in the colours drawn now : the top bar's two, and the gallery of the page. */
export interface ILogoPictures {
    /** The logo files can take the colourings : the logo of another brand can not. */
    paintable: boolean;
    dark: string;
    light: string;
    gallery: { dark: ILogoChoice[]; light: ILogoChoice[] };
}

/**
 * The appearance of the panel for the person signed in (`/api/sites/appearance/:apiPath/…`) : read after the sign in,
 * drawn at once on every change, and saved on the server a moment later, so it follows the person to any browser.
 * This browser keeps the last one too, so the next page load starts with it (main.ts). The root user has no path : the
 * server goes by the token.
 */
@Injectable({ providedIn: 'root' })
export class AppearanceS {
    /** What the panel draws now. */
    readonly current = new BehaviorSubject<IAppearanceFull>(normalize(keptAppearance(), this.modeOfTheme()));
    /** The state of the last save. */
    readonly saving = new BehaviorSubject<TAppearanceSaving>('idle');
    /** The logos in the colours drawn now. */
    readonly logos = new BehaviorSubject<ILogoPictures>({
        paintable: false, dark: LOGO_FILES.dark, light: LOGO_FILES.light, gallery: { dark: [], light: [] },
    });
    /** The server answered : what the page shows is the person's. */
    loaded = false;

    /** What the server keeps, as it keeps it (keys the person never chose are missing). */
    private stored: IAppearance = keptAppearance() || {};
    /** Changes not saved yet. */
    private pending: IAppearance = {};
    private timer?: ReturnType<typeof setTimeout>;

    constructor(
        private http: HttpClient,
        private authCS: AuthCS<IUser>,
        private themeCS: ThemeCS,
        private zone: NgZone,
    ) {
        // A person who follows the system sees its light and dark switch with it.
        window.matchMedia?.('(prefers-color-scheme: dark)').addEventListener?.('change', () => this.zone.run(() => {
            if (this.current.value.mode === 'system') this.showMode('system');
        }));
        // The logo of the top bar in the colours this browser kept, before the server answers.
        this.paintLogos(this.current.value).then();
        // Another tab of the panel changed the appearance : this one shows it too, at once.
        window.addEventListener?.('storage', (event: StorageEvent) => {
            if (event.key !== APPEARANCE_CACHE_KEY) return;
            let kept: IAppearance = {};
            try {
                kept = event.newValue ? JSON.parse(event.newValue) : {};
            } catch (e) {
                return;
            }
            this.zone.run(() => {
                this.stored = { ...kept, ...this.pending };
                this.draw(this.stored);
            });
        });
    }

    private page(name: string): string {
        return environment.BE_HOST_PORT_SITES + `/appearance/${this.authCS.getUserPath() || 'root'}/${name}`;
    }

    /** The mode of the theme this browser shows : the mode of a person who never chose one. */
    private modeOfTheme(): TAppearanceMode {
        return (this.themeCS?.theme.value || localStorage.getItem(ELocalStorage.THEME)) === EThemeType.LIGHT ? 'light' : 'dark';
    }

    /** After the sign in, at each page load : reads what the person chose and draws it. A failure changes nothing. */
    async load(): Promise<void> {
        if (!this.authCS.gUser) return;
        try {
            const answer = await this.http.post<IAPIResponse<IAppearanceAnswer>>(this.page('state'), {}).toPromise();
            if (!answer?.success) return;
            // A change made while the answer travelled stays : it is saved after.
            this.stored = { ...(answer.data?.appearance || {}), ...this.pending };
            this.loaded = true;
            this.draw(this.stored);
        } catch (e) {
            console.log(e);
        }
    }

    /** Changes keys of the appearance : drawn at once, saved a moment later with the changes which follow. */
    change(changes: IAppearance): void {
        this.stored = { ...this.stored, ...changes };
        this.pending = { ...this.pending, ...changes };
        this.draw(this.stored);
        clearTimeout(this.timer);
        this.timer = setTimeout(() => this.save().then(), SAVE_AFTER_MS);
    }

    /**
     * The light or dark switch of the top bar. Once the person chose a mode on the Appearance page, the switch changes
     * that mode, saved as any change. Before, the switch stays this browser's own, as it always was.
     */
    toggleTheme(): void {
        const other = this.themeCS.theme.value === EThemeType.DARK ? EThemeType.LIGHT : EThemeType.DARK;
        if (this.stored.mode) {
            this.change({ mode: other === EThemeType.LIGHT ? 'light' : 'dark' });
        } else {
            this.themeCS.setTheme(other).then(() => this.current.next({ ...this.current.value, mode: other === EThemeType.LIGHT ? 'light' : 'dark' }));
        }
    }

    /** Saves the changes waiting. A refusal is said once ; the changes stay drawn and are tried again with the next. */
    async save(): Promise<void> {
        clearTimeout(this.timer);
        const body = this.pending;
        if (!Object.keys(body).length) return;
        this.pending = {};
        this.saving.next('saving');
        try {
            const answer = await this.http.post<IAPIResponse<IAppearanceAnswer>>(this.page('save'), body).toPromise();
            if (!answer?.success) throw answer;
            // What the server kept, with what changed since this save left.
            this.stored = { ...(answer.data?.appearance || {}), ...this.pending };
            keepAppearance(this.stored);
            this.saving.next('saved');
        } catch (e) {
            console.log(e);
            this.pending = { ...body, ...this.pending };
            this.saving.next('failed');
        }
    }

    /** The panel as it comes : colours, font and size. The mode stays what the person chose. */
    async reset(): Promise<void> {
        clearTimeout(this.timer);
        const mode = this.stored.mode;
        this.pending = {};
        this.saving.next('saving');
        try {
            const answer = await this.http.post<IAPIResponse<IAppearanceAnswer>>(this.page('reset'), {}).toPromise();
            if (!answer?.success) throw answer;
            this.stored = {};
            this.draw({});
            // A person who had chosen a mode keeps it : it is saved again.
            if (mode) this.change({ mode });
            else this.saving.next('saved');
        } catch (e) {
            console.log(e);
            this.saving.next('failed');
        }
    }

    /** Draws an appearance as the server keeps it, and keeps it in this browser for the next page load. */
    private draw(appearance: IAppearance): void {
        const full = normalize(appearance, this.modeOfTheme());
        drawAppearance(full);
        keepAppearance(appearance);
        this.showMode(full.mode);
        this.current.next(full);
        this.paintLogos(full).then();
    }

    /** The logo of the top bar in a theme : its file, or its picture in the colours the person chose. */
    logoFor(dark: boolean): string {
        return dark ? this.logos.value.dark : this.logos.value.light;
    }

    /**
     * The pictures of the logos, once the colours of the appearance are on the page : each colouring reads its steps
     * as the page draws them (a palette, flat colours).
     */
    private async paintLogos(full: IAppearanceFull): Promise<void> {
        const svg = await logoSvg();
        if (this.current.value !== full) return; // another appearance came meanwhile : it paints its own
        const paintable = !!svg && isPaintableLogo(svg);
        const pictureOf = (style: ILogoStyle, dark: boolean) =>
            (paintable && style.parts && logoUrl(svg, style)) || (dark ? LOGO_FILES.dark : LOGO_FILES.light);
        const galleryOf = (dark: boolean) => logosOf(dark).map((style) => ({ key: style.key, name: style.name, src: pictureOf(style, dark) }));
        const chosen = (dark: boolean) => logosOf(dark).find((style) => style.key === (dark ? full.logoDark : full.logoLight)) || logosOf(dark)[0];
        this.zone.run(() => this.logos.next({
            paintable,
            dark: pictureOf(chosen(true), true),
            light: pictureOf(chosen(false), false),
            gallery: { dark: galleryOf(true), light: galleryOf(false) },
        }));
    }

    /** The theme of a mode, when the panel shows the other one. */
    private showMode(mode: TAppearanceMode): void {
        const theme = themeOfMode(mode);
        if (this.themeCS.theme.value !== theme) this.themeCS.setTheme(theme).then();
    }
}
