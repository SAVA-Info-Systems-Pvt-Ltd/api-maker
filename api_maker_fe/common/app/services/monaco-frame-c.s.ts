import { Injectable, NgZone } from '@angular/core';
import { ELocalStorage } from '../enums/ELocalStorage';

/**
 * Gives every Monaco editor iframe a copy of its page which asks the server for nothing.
 *
 * The editor lives in an iframe (src/assets/public/monaco-editor/index.html). Loaded by its address, every editor
 * which opens asks the server again for that page, for index.js, for root-styles.css and for the font : none of
 * them has a content hash in its name, so the file servers of the admin panel answer them "no-cache" (one of them
 * without validators, which is a full download every time). Monaco itself comes from the CDN and stays in the
 * browser's cache, so these four small requests were most of the time an editor needed to open.
 *
 * This service reads the files once per page load and builds a "packed" copy of the page : the same HTML, with
 * their addresses replaced by blob URLs of what was read. An iframe which loads the packed copy starts at once.
 * The page is not changed in any other way, and it still works by its own address : that is what an editor loads
 * when the packed copy is not there (files not read yet, a read failed, blob pages not allowed).
 *
 * The page has a second script, for the recorded changes of migration scripts (recorded-changes.js) : it is packed with
 * the others.
 *
 * The font is the only part kept in localStorage : it never changes, and it is the largest of them. The page, its
 * scripts and its style sheet are read again on every page load, so an upgrade or an edit shows at once.
 */
@Injectable({ providedIn: 'root' })
export class MonacoFrameCS {
    /** The page of the editor iframe. Also what an iframe loads when there is no packed copy. */
    static readonly PAGE_URL = '/assets/public/monaco-editor/index.html';

    // The addresses the page names, spelled exactly as in index.html : they are found by their text.
    private static readonly SCRIPT_URL = '/assets/public/monaco-editor/index.js';
    private static readonly RECORDED_CHANGES_URL = '/assets/public/monaco-editor/recorded-changes.js';
    private static readonly STYLE_URL = '/assets/styles/root-styles.css';
    private static readonly FONT_URL = '/assets/styles/fonts/JetBrainsMonoRegular.woff2';

    /** Part of the stored value : change it when the font file is replaced, the stored copy is then read again. */
    private static readonly FONT_VERSION = '1';

    /** Files of Monaco an editor needs sooner or later, relative to the "vs" folder the page loads Monaco from. */
    private static readonly MONACO_FILES = [
        'loader.min.js',
        'editor/editor.main.js',
        'editor/editor.main.css',
        'base/worker/workerMain.js',
        'basic-languages/typescript/typescript.js',
        'language/typescript/tsMode.js',
        'language/typescript/tsWorker.js',
        'language/json/jsonMode.js',
        'language/json/jsonWorker.js',
        'base/browser/ui/codicons/codicon/codicon.ttf',
        // The statements of the recorded changes of a migration script are coloured with these.
        'basic-languages/mysql/mysql.js',
        'basic-languages/pgsql/pgsql.js',
        'basic-languages/sql/sql.js',
    ];

    private packedUrl: string | null = null;
    private packing: Promise<void> | null = null;
    private packingDone: boolean = false;
    private packedCopyRefused: boolean = false;

    constructor(private ngZone: NgZone) {
    }

    /**
     * Starts reading the files, when that has not started yet. Called when the application starts, so the packed
     * copy is ready before the first editor opens; the first editor calls it as well.
     */
    warmUp() {
        if (this.packing) return;
        // Outside the zone : none of this changes anything Angular shows.
        this.ngZone.runOutsideAngular(() => {
            this.packing = this.pack().catch((): string | null => null).then((url) => {
                this.packedUrl = url;
                this.packingDone = true;
            });
        });
    }

    /** The address an editor iframe should load, or null while the packed copy is still being made. */
    getFrameUrl(): string | null {
        if (this.packedCopyRefused) return MonacoFrameCS.PAGE_URL;
        if (this.packingDone) return this.packedUrl || MonacoFrameCS.PAGE_URL;
        return null;
    }

    /**
     * The address an editor iframe should load : the packed copy, or the page itself when the packed copy can not
     * be had within "maxWaitMs". Waiting for a packed copy which is on its way is faster than loading the page by
     * its address : the page would ask the server for its script after it has itself arrived.
     */
    whenFrameUrl(maxWaitMs: number = 1200): Promise<string> {
        this.warmUp();
        return new Promise<string>((resolve) => {
            this.ngZone.runOutsideAngular(() => {
                const timer = setTimeout(() => resolve(MonacoFrameCS.PAGE_URL), maxWaitMs);
                this.packing.then(() => {
                    clearTimeout(timer);
                    resolve(this.getFrameUrl() || MonacoFrameCS.PAGE_URL);
                });
            });
        });
    }

    isPackedCopy(url: string): boolean {
        return url !== MonacoFrameCS.PAGE_URL;
    }

    /**
     * An iframe loaded the packed copy and nothing ran in it (a Content-Security-Policy which does not allow
     * blob pages, for example). Every editor of this page load uses the page's own address from now on.
     */
    packedCopyFailed() {
        this.packedCopyRefused = true;
    }

    private async pack(): Promise<string | null> {
        const [page, script, recordedChanges, style, font] = await Promise.all([
            this.readText(MonacoFrameCS.PAGE_URL),
            this.readText(MonacoFrameCS.SCRIPT_URL),
            this.readText(MonacoFrameCS.RECORDED_CHANGES_URL),
            this.readText(MonacoFrameCS.STYLE_URL),
            this.readFont(),
        ]);
        // What came back must be the editor's files : a server may answer an unknown address with a page of its own.
        if (!page || !script || !recordedChanges || !style) return null;
        if (page.indexOf(MonacoFrameCS.SCRIPT_URL) < 0 || page.indexOf(MonacoFrameCS.RECORDED_CHANGES_URL) < 0
            || page.indexOf('<head>') < 0) return null;
        if (script.indexOf('EDITOR_READY') < 0 || recordedChanges.indexOf('AmRecordedChanges') < 0) return null;

        const pageAddress = new URL(MonacoFrameCS.PAGE_URL, document.baseURI).href;
        // sourceURL : the browser's developer tools and error stacks keep naming a script by its real address.
        const scriptBlobOf = (source: string, url: string) => {
            const address = new URL(url, document.baseURI).href;
            return new Blob([source, `\n//# sourceURL=${address}`], { type: 'text/javascript;charset=utf-8' });
        };
        const styleBlob = new Blob([style], { type: 'text/css;charset=utf-8' });

        let packed = this.replaceAll(page, MonacoFrameCS.SCRIPT_URL, URL.createObjectURL(scriptBlobOf(script, MonacoFrameCS.SCRIPT_URL)));
        packed = this.replaceAll(packed, MonacoFrameCS.RECORDED_CHANGES_URL, URL.createObjectURL(scriptBlobOf(recordedChanges, MonacoFrameCS.RECORDED_CHANGES_URL)));
        packed = this.replaceAll(packed, MonacoFrameCS.STYLE_URL, URL.createObjectURL(styleBlob));
        if (font) packed = this.replaceAll(packed, MonacoFrameCS.FONT_URL, URL.createObjectURL(font));
        // A blob page has no address other addresses could be relative to. With this, whatever was not replaced
        // (the .ttf of old browsers, the type files the editor fetches) resolves as it does in the page itself.
        packed = packed.replace('<head>', () => `<head>\n    <base href="${pageAddress}">`);

        this.prefetchMonaco(page);
        return URL.createObjectURL(new Blob([packed], { type: 'text/html;charset=utf-8' }));
    }

    private replaceAll(text: string, search: string, replacement: string): string {
        return text.split(search).join(replacement);
    }

    private async readText(url: string): Promise<string | null> {
        try {
            // no-cache : always the server's current file (answered 304 when it did not change), whatever the
            // server said about keeping it.
            const response = await fetch(url, { cache: 'no-cache' });
            if (!response.ok) return null;
            return await response.text();
        } catch (e) {
            return null;
        }
    }

    private async readFont(): Promise<Blob | null> {
        const stored = this.getStoredFont();
        if (stored) return stored;
        try {
            const response = await fetch(MonacoFrameCS.FONT_URL);
            if (!response.ok) return null;
            const bytes = new Uint8Array(await response.arrayBuffer());
            if (!this.isWoff2(bytes)) return null;
            this.storeFont(bytes);
            return new Blob([bytes], { type: 'font/woff2' });
        } catch (e) {
            return null;
        }
    }

    private isWoff2(bytes: Uint8Array): boolean {
        // Every WOFF2 file starts with "wOF2".
        return bytes.length > 1024 && bytes[0] === 0x77 && bytes[1] === 0x4F && bytes[2] === 0x46 && bytes[3] === 0x32;
    }

    private getStoredFont(): Blob | null {
        try {
            const stored = localStorage.getItem(ELocalStorage.MONACO_FONT);
            const prefix = `${MonacoFrameCS.FONT_VERSION}:`;
            if (!stored || !stored.startsWith(prefix)) return null;
            const binary = atob(stored.slice(prefix.length));
            const bytes = new Uint8Array(binary.length);
            for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
            if (!this.isWoff2(bytes)) return null;
            return new Blob([bytes], { type: 'font/woff2' });
        } catch (e) {
            return null;
        }
    }

    private storeFont(bytes: Uint8Array) {
        try {
            let binary = '';
            const chunkSize = 0x8000; // String.fromCharCode takes a limited number of arguments.
            for (let i = 0; i < bytes.length; i += chunkSize) {
                binary += String.fromCharCode.apply(null, <any>bytes.subarray(i, i + chunkSize));
            }
            localStorage.setItem(ELocalStorage.MONACO_FONT, `${MonacoFrameCS.FONT_VERSION}:${btoa(binary)}`);
        } catch (e) {
            // localStorage is full or not available : the font is read from the server on the next page load.
        }
    }

    /**
     * Has the browser fetch Monaco itself when it is idle, so the first editor ever opened in this browser does
     * not wait for the download. The CDN marks these files immutable : once cached this asks for nothing.
     *
     * One file at a time, in the order an editor needs them : an editor opened while this runs then shares the
     * line with one download at most, and that one is the file it is itself waiting for or a later one.
     *
     * Once per browser and Monaco version (remembered in localStorage). Asking again for files the browser already
     * has is not free : measured, it made the first two editors of every page load open 5 to 20 ms later (the
     * browser then builds its compiled-code cache of Monaco one open later).
     */
    private prefetchMonaco(page: string) {
        const match = page.match(/paths:\s*\{\s*vs:\s*'([^']+)'/);
        if (!match) return;
        const folder = match[1];
        try {
            if (localStorage.getItem(ELocalStorage.MONACO_PREFETCHED) === folder) return;
        } catch (e) {
            return; // nowhere to remember it : better not at all than on every page load
        }
        const relList = document.createElement('link').relList;
        if (!relList || !relList.supports || !relList.supports('prefetch')) return; // Safari : the editor downloads them itself, as before
        const files = MonacoFrameCS.MONACO_FILES.slice();
        const next = () => {
            const file = files.shift();
            if (!file) {
                try {
                    localStorage.setItem(ELocalStorage.MONACO_PREFETCHED, folder);
                } catch (e) {
                }
                return;
            }
            const link = document.createElement('link');
            let done = false;
            const proceed = (finished: boolean) => {
                if (done) return;
                done = true;
                clearTimeout(timer);
                if (finished) link.remove(); // left in place when it may still be downloading
                next();
            };
            // A browser which sends no event for a prefetch still moves on.
            const timer = setTimeout(() => proceed(false), 20000);
            link.onload = () => proceed(true);
            link.onerror = () => proceed(true);
            link.rel = 'prefetch';
            if (file.endsWith('.ttf')) {
                // A font is always fetched with CORS : asked for in any other way, Firefox refuses the answer.
                link.as = 'font';
                link.crossOrigin = 'anonymous';
            } else link.as = file.endsWith('.css') ? 'style' : 'script';
            link.href = `${folder}/${file}`;
            document.head.appendChild(link);
        };
        if (typeof (<any>window).requestIdleCallback === 'function') (<any>window).requestIdleCallback(next, { timeout: 5000 });
        else setTimeout(next, 2000);
    }
}
