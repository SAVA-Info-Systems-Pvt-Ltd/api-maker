import { Injectable } from '@angular/core';
import { EThemeType } from '../enums/EThemeType';
import { ELocalStorage } from '../enums/ELocalStorage';
import { BehaviorSubject } from 'rxjs';
import { environment } from '../../../src/environments/environment';

/** The docs site : docs.apimaker.dev, and the host of environment.DOCS_HOST_PORT (a local docs server). */
function isDocsUrl(url: URL): boolean {
    if (url.hostname === 'docs.apimaker.dev') return true;
    try { return url.host === new URL(environment.DOCS_HOST_PORT).host; } catch (e) { return false; }
}

/** The theme of the panel as the docs name it : `light` or `dark`. */
function docsTheme(): 'light' | 'dark' {
    const theme = localStorage.getItem(ELocalStorage.THEME) || EThemeType.DARK;
    return theme === EThemeType.LIGHT ? 'light' : 'dark';
}

/**
 * A link to the docs opens them in the theme of the panel : `?theme=light|dark` (the docs read it in
 * theme_overrides/main.html). Any other URL comes back as it is.
 */
export function docsUrlWithTheme(href: string): string {
    if (!href) return href;
    try {
        const url = new URL(href, location.href);
        if (!isDocsUrl(url)) return href;
        url.searchParams.set('theme', docsTheme());
        return url.toString();
    } catch (e) {
        return href;
    }
}

@Injectable({ providedIn: 'root' })
export class ThemeCS {
    public theme = new BehaviorSubject<EThemeType>(undefined);

    constructor() {
        // Every link to the docs (73 of them, in many pages) takes the theme just before it opens.
        const onLink = (event: Event) => {
            const link = (event.target as Element)?.closest?.('a[href]') as HTMLAnchorElement;
            if (!link) return;
            const href = docsUrlWithTheme(link.href);
            if (href !== link.href) link.href = href;
        };
        for (const type of ['pointerdown', 'click', 'auxclick', 'keydown', 'contextmenu']) {
            document.addEventListener(type, onLink, true);
        }
    }

    async setTheme(newTheme: EThemeType) {
        if (this.theme.value !== newTheme) {
            if (newTheme === EThemeType.DARK) {
                await this.applyDarkTheme();
            } else if (newTheme === EThemeType.LIGHT) {
                await this.applyLightTheme();
            }
        }
        this.theme.next(newTheme);
        localStorage.setItem(ELocalStorage.THEME, newTheme);

        const body = $('html').removeClass(`${EThemeType.LIGHT} ${EThemeType.DARK}`);
        body.addClass(this.theme.value);

        // The docs open in a frame change with the panel (docs/assets/ts/utils.ts, message THEME).
        document.querySelectorAll('iframe').forEach((frame) => {
            try {
                if (frame.src && isDocsUrl(new URL(frame.src, location.href))) {
                    frame.contentWindow?.postMessage({ type: 'THEME', theme: docsTheme() }, '*');
                }
            } catch (e) {
            }
        });
    }

    private async applyLightTheme() {
        return new Promise<void>(async (resolve) => {
            const files = [
                'https://cdnjs.cloudflare.com/ajax/libs/bootswatch/4.3.1/cerulean/bootstrap.min.css',
                '/colors-light.css',
            ];

            for (const file of files) {
                await this.getFile(file);
            }

            $('#idLinkBootstrapCss').attr('href', files[0]);
            $('#idLinkColorsCss').attr('href', files[1]);

            setTimeout(() => {
                resolve();
            }, 100);
        });
    }

    private async applyDarkTheme() {
        return new Promise<void>(async (resolve) => {
            const files = [
                'https://cdnjs.cloudflare.com/ajax/libs/bootswatch/4.3.1/slate/bootstrap.min.css',
                '/colors-dark.css',
            ];

            for (const file of files) {
                await this.getFile(file);
            }

            $('#idLinkBootstrapCss').attr('href', files[0]);
            $('#idLinkColorsCss').attr('href', files[1]);
            setTimeout(() => {
                resolve();
            }, 100);
        });
    }

    private async getFile(file: string) {
        return new Promise<void>((resolve) => {
            const myRequest = new XMLHttpRequest();
            myRequest.open('GET', file);
            myRequest.onreadystatechange = function() {
                if (myRequest.readyState === 4) {
                    resolve();
                }
            };
            myRequest.send();
        });
    }
}
