import { Component, ElementRef, HostListener, NgZone, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { DomSanitizer, SafeResourceUrl, SafeUrl } from '@angular/platform-browser';
import { ActivatedRoute, Router } from '@angular/router';
import { ConfirmationService } from 'primeng/api';
import { GitItemHistoryC } from '../../../../../common/app/components/git-item-history/git-item-history.c';
import { MonacoEditorC } from '../../../../../common/app/components/monaco-editor/monaco-editor.c';
import { GeneralCS } from '../../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../../common/app/services/notification-c.s';
import { environment } from '../../../../environments/environment';
import { EGitSyncType } from '../../../enums/shared/git/EGitSyncType';
import { ISsrCompressDone, ISsrCompressTarget } from '../ssr-compress/ssr-compress.c';
import { ISsrPageTemplate, ISsrProblem, ISsrRoute, ISsrWebsiteDetails } from '../services/ssr.i';
import { isSsrSource, SSR_COMPILER_OPTIONS, ssrEditorLibs, ssrLanguageOf, SsrS } from '../services/ssr.s';
import { formatBytes, isImagePath } from '../services/ssr-images';
import { clampSide, DEVICES, fitScale, isInside, ISsrDevice, movedPath } from '../services/ssr-tree';

/** A file open in the editor. */
interface IOpenFile {
    path: string;
    /** What the editor holds, as it was last read from it. */
    text: string;
    /** What the server has. */
    saved: string;
    language: string;
    /** An image (shown, not edited), or another file which is no text. */
    image?: SafeUrl;
    binary?: boolean;
    /** What the compiler refused. */
    error?: string | null;
    dirty: boolean;
}

type TView = 'code' | 'libraries' | 'routes' | 'settings';
/** Where the preview is : beside the editor, or under the files and the editor, as wide as the page. */
type TDock = 'right' | 'bottom';

/** How the code view is laid out, kept in this browser. */
interface ILayout {
    filesOpen: boolean;
    previewOpen: boolean;
    dock: TDock;
    /** The width of the files, in pixels. */
    filesWidth: number;
    /** The width of the preview beside the editor, and its height under it, in pixels (0 : the default share). */
    previewWidth: number;
    previewHeight: number;
    /** The size of the page of the preview : one of [DEVICES], its sides turned, and the size typed for `custom`. */
    device: string;
    landscape: boolean;
    /** A page larger than the panel is made smaller to fit it ; else it is shown at its size, and the panel scrolls. */
    fit: boolean;
    customWidth: number;
    customHeight: number;
}

const LAYOUT_KEY = 'am-ssr-workspace-layout';
const DEFAULT_LAYOUT: ILayout = {
    filesOpen: true,
    previewOpen: true,
    dock: 'right',
    filesWidth: 250,
    previewWidth: 0,
    previewHeight: 0,
    device: 'fill',
    landscape: false,
    fit: true,
    customWidth: 1024,
    customHeight: 768,
};

const IMAGES = ['png', 'jpg', 'jpeg', 'gif', 'webp', 'avif', 'ico'];

/** The files which are no text : a version of them is put back by a revert, never loaded into the editor. */
const NOT_TEXT = /\.(png|jpe?g|jfif|gif|webp|avif|ico|bmp|tiff?|woff2?|ttf|otf|eot|pdf|zip|gz|mp3|mp4|webm|wasm)$/i;

/** Monaco's keys : `KeyMod.CtrlCmd`, `KeyMod.Alt`, `KeyCode.KeyS`, `KeyCode.Backslash` (monaco-editor 0.52). */
const KEY = { ctrlCmd: 2048, alt: 512, s: 49, backslash: 93 };

/**
 * A website : its files in a tree, the editor (TSX with the types of `am-ssr`), the preview of its pages, its UI
 * libraries, its routes and its settings. A save compiles the file on the server and the preview reloads by itself.
 *
 * Keys : Ctrl+S (⌘S) saves, Ctrl+\ (⌘\) shows or hides the files, Ctrl+Alt+\ (⌘⌥\) the preview — in the editor too.
 */
@Component({
    selector: 'app-ssr-workspace',
    templateUrl: './ssr-workspace.c.html',
    styleUrls: ['../ssr-websites.scss', './ssr-workspace.c.scss'],
})
export class SsrWorkspaceC implements OnInit, OnDestroy {
    @ViewChild(MonacoEditorC) editorC?: MonacoEditorC;
    @ViewChild('code') codeElement?: ElementRef<HTMLElement>;
    /** The history git has of a file, a folder or the website : the dialog of every history of the panel. */
    @ViewChild('history') historyC?: GitItemHistoryC;

    @ViewChild('frameHolder') set frameHolder(holder: ElementRef<HTMLElement> | undefined) {
        this.frameObserver?.disconnect();
        if (!holder) return;
        this.frameObserver = new ResizeObserver(([entry]) => this.ngZone.run(() => {
            this.holderSize = { width: entry.contentRect.width, height: entry.contentRect.height };
        }));
        this.frameObserver.observe(holder.nativeElement);
    }

    id = '';
    website?: ISsrWebsiteDetails;
    view: TView = 'code';
    loading = true;

    // ── Files ─────────────────────────────────────────────────────────────────
    openFiles: IOpenFile[] = [];
    current?: IOpenFile;
    saving = false;
    templates: ISsrPageTemplate[] = [];

    // ── Editor ────────────────────────────────────────────────────────────────
    editorOptions: any = {
        language: 'typescript',
        automaticLayout: true,
        minimap: { enabled: false },
        fontSize: 13,
        tabSize: 4,
        scrollBeyondLastLine: false,
        wordWrap: 'off',
    };
    private proxy: any;
    private editorReady = false;
    /** A change of the editor is compared with what the server has a moment after the typing stops. */
    private changeTimer: any;
    private types = '';
    private sources: Record<string, string> = {};

    // ── Layout and preview ────────────────────────────────────────────────────
    layout: ILayout = { ...DEFAULT_LAYOUT };
    readonly devices = DEVICES;
    previewPath = '/';
    previewSrc?: SafeResourceUrl;
    previewAddress = '';
    /** A page shown before the routes knew it (a new file : the tree opens it while they are read again). */
    private unrouted?: IOpenFile;
    /** The room the page of the preview has. */
    holderSize = { width: 0, height: 0 };
    private frameObserver?: ResizeObserver;
    /** A side of a panel being dragged. */
    resizing: 'files' | 'preview' | null = null;

    // ── Images ────────────────────────────────────────────────────────────────
    /** The images being made smaller : a folder, or one image. */
    compressTarget: ISsrCompressTarget | null = null;
    /** The pixels of the image in the viewer. */
    imageSize: { width: number; height: number } | null = null;
    readonly formatBytes = formatBytes;

    // ── Problems, settings ────────────────────────────────────────────────────
    problemsOpen = false;
    settings = { title: '', description: '', active: true, name: '' };

    readonly mac = /Mac|iPhone|iPad/.test(navigator.platform);

    constructor(
        private route: ActivatedRoute,
        private router: Router,
        private ssrS: SsrS,
        private sanitizer: DomSanitizer,
        private notificationCS: NotificationCS,
        private confirmationService: ConfirmationService,
        private ngZone: NgZone,
        private generalS: GeneralCS,
    ) {
        this.readLayout();
    }

    async ngOnInit() {
        this.id = this.route.snapshot.paramMap.get('id') || '';
        this.generalS.setNewTitle('SSR Websites');
        await this.load();
        // `?file=lib/cart.ts` : the file a link opens the website at.
        const asked = this.route.snapshot.queryParamMap.get('file');
        const first = this.website?.files.find((file) => file.path === asked)
            ?? this.website?.files.find((file) => file.path === 'pages/index.tsx')
            ?? this.website?.files.find((file) => file.path.startsWith('pages/'));
        if (first) await this.openFile(first.path);
        await this.showPreview('/');
        this.ssrS.templates().then((templates) => (this.templates = templates.pages)).catch(() => undefined);
    }

    ngOnDestroy() {
        clearTimeout(this.changeTimer);
        this.frameObserver?.disconnect();
        this.proxy = undefined;
    }

    /** Asks before the page is left with changes which are not saved. */
    @HostListener('window:beforeunload', ['$event'])
    beforeUnload(event: BeforeUnloadEvent) {
        if (this.openFiles.some((file) => file.dirty)) event.returnValue = true;
    }

    /** Ctrl+\ (⌘\) : the files ; Ctrl+Alt+\ (⌘⌥\) : the preview. The editor has its own actions for them. */
    @HostListener('window:keydown', ['$event'])
    keydown(event: KeyboardEvent) {
        if (this.view !== 'code' || !(event.metaKey || event.ctrlKey) || event.code !== 'Backslash') return;
        event.preventDefault();
        if (event.altKey) this.togglePreview();
        else this.toggleFiles();
    }

    async load() {
        this.loading = true;
        try {
            this.website = await this.ssrS.get(this.id);
            this.generalS.setNewTitle(`${this.website.title || this.website.name} · SSR Websites`);
            this.settings = { title: this.website.title, description: this.website.description ?? '', active: this.website.active, name: this.website.name };
            this.ssrS.types().then((types) => {
                this.types = types;
                this.applyTypes();
            }).catch(() => undefined);
            this.loadSources().then();
        } catch (error) {
            this.notificationCS.showErrorMessageFromErrorObject(error);
        } finally {
            this.loading = false;
        }
    }

    get problems(): ISsrProblem[] {
        return this.website?.problems ?? [];
    }

    get basePath(): string {
        return this.website ? this.ssrS.basePath(this.website.name) : '';
    }

    /** The base path a name gives, as the settings type it. */
    ssrBase(name: string): string {
        return this.ssrS.basePath(name.trim().toLowerCase());
    }

    back() {
        this.router.navigate(['/ssr-websites/list']).then();
    }

    /** The address a file answers, for the preview : `pages/blog/index.tsx` is `/blog`, `public/a.png` is `/a.png`. */
    routeOf = (path: string): string | null => {
        const route = this.website?.routes.find((one) => one.file === path);
        if (route) return route.kind === 'page' && !route.path.includes('[') ? route.path : null;
        if (path.startsWith('public/')) return '/' + path.slice('public/'.length);
        return null;
    };

    // ── The layout ────────────────────────────────────────────────────────────

    get shortcutFiles(): string {
        return this.mac ? '⌘\\' : 'Ctrl+\\';
    }

    get shortcutPreview(): string {
        return this.mac ? '⌘⌥\\' : 'Ctrl+Alt+\\';
    }

    toggleFiles() {
        this.layout.filesOpen = !this.layout.filesOpen;
        this.writeLayout();
    }

    togglePreview() {
        this.layout.previewOpen = !this.layout.previewOpen;
        this.writeLayout();
        if (this.layout.previewOpen && !this.previewSrc) this.showPreview().then();
    }

    dock(where: TDock) {
        this.layout.dock = where;
        this.layout.previewOpen = true;
        this.writeLayout();
    }

    /** The sizes of the panels, as the grid of the code view reads them. */
    get gridStyle(): Record<string, string> {
        const style: Record<string, string> = { '--sw-files-w': `${this.layout.filesWidth}px` };
        if (this.layout.previewWidth) style['--sw-preview-w'] = `${this.layout.previewWidth}px`;
        if (this.layout.previewHeight) style['--sw-preview-h'] = `${this.layout.previewHeight}px`;
        return this.kept('grid', style);
    }

    /** The styles the template binds, the same object while they say the same : a binding sees no change then. */
    private styles: Record<string, { key: string; style: Record<string, string> }> = {};

    private kept(name: string, style: Record<string, string>): Record<string, string> {
        const key = JSON.stringify(style);
        if (this.styles[name]?.key !== key) this.styles[name] = { key, style };
        return this.styles[name].style;
    }

    /** Drags the side of the files or of the preview : the pointer is followed until it is let go. */
    startResize(event: PointerEvent, what: 'files' | 'preview') {
        const box = this.codeElement?.nativeElement.getBoundingClientRect();
        if (!box) return;
        event.preventDefault();
        const handle = event.target as HTMLElement;
        handle.setPointerCapture?.(event.pointerId);
        this.resizing = what;
        const move = (moved: PointerEvent) => {
            if (what === 'files') {
                this.layout.filesWidth = Math.round(Math.min(Math.max(moved.clientX - box.left, 160), box.width * 0.45));
            } else if (this.layout.dock === 'right') {
                this.layout.previewWidth = Math.round(Math.min(Math.max(box.right - moved.clientX, 280), box.width * 0.75));
            } else {
                this.layout.previewHeight = Math.round(Math.min(Math.max(box.bottom - moved.clientY, 160), box.height * 0.8));
            }
        };
        const follow = (moved: PointerEvent) => this.ngZone.run(() => move(moved));
        const stop = () => {
            handle.removeEventListener('pointermove', follow);
            handle.removeEventListener('pointerup', stop);
            handle.removeEventListener('pointercancel', stop);
            this.ngZone.run(() => {
                this.resizing = null;
                this.writeLayout();
            });
        };
        this.ngZone.runOutsideAngular(() => {
            handle.addEventListener('pointermove', follow);
            handle.addEventListener('pointerup', stop);
            handle.addEventListener('pointercancel', stop);
        });
    }

    /** The default share of a side again (a double click on it). */
    resetSize(what: 'files' | 'preview') {
        if (what === 'files') this.layout.filesWidth = DEFAULT_LAYOUT.filesWidth;
        else if (this.layout.dock === 'right') this.layout.previewWidth = 0;
        else this.layout.previewHeight = 0;
        this.writeLayout();
    }

    private readLayout() {
        try {
            const kept = JSON.parse(localStorage.getItem(LAYOUT_KEY) ?? '{}');
            this.layout = { ...DEFAULT_LAYOUT, ...(kept && typeof kept === 'object' ? kept : {}) };
        } catch {
            this.layout = { ...DEFAULT_LAYOUT };
        }
        if (!['right', 'bottom'].includes(this.layout.dock)) this.layout.dock = 'right';
        if (!DEVICES.some((device) => device.id === this.layout.device)) this.layout.device = 'fill';
        this.layout.customWidth = clampSide(this.layout.customWidth, DEFAULT_LAYOUT.customWidth);
        this.layout.customHeight = clampSide(this.layout.customHeight, DEFAULT_LAYOUT.customHeight);
    }

    private writeLayout() {
        try {
            localStorage.setItem(LAYOUT_KEY, JSON.stringify(this.layout));
        } catch {
            // Storage closed : the layout stays for this page.
        }
    }

    // ── The size of the page of the preview ──────────────────────────────────

    get device(): ISsrDevice {
        return DEVICES.find((device) => device.id === this.layout.device) ?? DEVICES[0];
    }

    /** The width and the height of the page of the preview ; none for `fill`. */
    get frameSize(): { width: number; height: number } | null {
        const device = this.device;
        if (device.id === 'fill') return null;
        const [width, height] = device.id === 'custom' ? [this.layout.customWidth, this.layout.customHeight] : [device.width, device.height];
        const size = this.layout.landscape ? { width: height, height: width } : { width, height };
        // The same object while the size is the same : the template binds it.
        if (this.sizeKept?.width !== size.width || this.sizeKept?.height !== size.height) this.sizeKept = size;
        return this.sizeKept;
    }

    private sizeKept?: { width: number; height: number };

    /** How much the page is made smaller to fit the panel. */
    get frameScale(): number {
        const size = this.frameSize;
        if (!size || !this.layout.fit) return 1;
        return fitScale(size, this.holderSize);
    }

    get frameStyle(): Record<string, string> {
        const size = this.frameSize;
        if (!size) return this.kept('frame', {});
        return this.kept('frame', { width: `${size.width}px`, height: `${size.height}px`, transform: `scale(${this.frameScale})` });
    }

    /** The room the scaled page takes, so the panel scrolls none and centres it. */
    get frameBoxStyle(): Record<string, string> {
        const size = this.frameSize;
        if (!size) return this.kept('box', {});
        const scale = this.frameScale;
        return this.kept('box', { width: `${Math.round(size.width * scale)}px`, height: `${Math.round(size.height * scale)}px` });
    }

    chooseDevice(id: string) {
        // A size of its own starts from the size shown.
        const shown = this.frameSize;
        if (id === 'custom' && shown) {
            this.layout.customWidth = shown.width;
            this.layout.customHeight = shown.height;
        }
        this.layout.device = id;
        this.layout.landscape = false;
        this.writeLayout();
    }

    /** Fits the page to the panel, or shows it at its size. */
    toggleFit() {
        this.layout.fit = !this.layout.fit;
        this.writeLayout();
    }

    rotate() {
        if (this.layout.device === 'custom') {
            [this.layout.customWidth, this.layout.customHeight] = [this.layout.customHeight, this.layout.customWidth];
        } else {
            this.layout.landscape = !this.layout.landscape;
        }
        this.writeLayout();
    }

    customSide(side: 'customWidth' | 'customHeight', value: unknown) {
        this.layout[side] = clampSide(value, this.layout[side]);
        this.writeLayout();
    }

    // ── Open files ────────────────────────────────────────────────────────────

    async openFile(path: string) {
        const known = this.openFiles.find((file) => file.path === path);
        if (known) {
            await this.activate(known);
            return;
        }
        try {
            const file = await this.ssrS.file(this.id, path);
            const extension = path.slice(path.lastIndexOf('.') + 1).toLowerCase();
            const opened: IOpenFile = {
                path,
                text: file.encoding === 'utf8' ? file.content : '',
                saved: file.encoding === 'utf8' ? file.content : '',
                language: ssrLanguageOf(path),
                error: file.error,
                dirty: false,
            };
            if (file.encoding === 'base64') {
                if (IMAGES.includes(extension)) {
                    const kind = extension === 'jpg' ? 'jpeg' : extension === 'ico' ? 'x-icon' : extension;
                    opened.image = this.sanitizer.bypassSecurityTrustUrl(`data:image/${kind};base64,${file.content}`);
                } else {
                    opened.binary = true;
                }
            }
            this.openFiles.push(opened);
            await this.activate(opened);
        } catch (error) {
            this.notificationCS.showErrorMessageFromErrorObject(error);
        }
    }

    /** Shows a file in the editor : its own model (`file:///pages/index.tsx`), so TSX is read as TSX. */
    async activate(file: IOpenFile) {
        if (this.current === file) return;
        await this.keepEditorText();
        this.current = file;
        this.imageSize = null;
        if (file.image || file.binary) return;
        this.editorOptions = { ...this.editorOptions, language: file.language, _modelUri: 'file:///' + file.path };
        // The options go to the editor with the next pass of change detection : the value after them.
        setTimeout(() => {
            if (this.current === file) {
                this.proxy?.setValue(file.text);
                this.applyTypes();
            }
        });
        const route = this.routeOf(file.path);
        this.unrouted = file.path.startsWith('pages/') && !this.website?.routes.some((one) => one.file === file.path) ? file : undefined;
        if (route && this.layout.previewOpen && route !== this.previewPath && file.path.startsWith('pages/')) await this.showPreview(route);
    }

    /** What the editor holds goes back into the file which is open. */
    private async keepEditorText() {
        if (!this.current || this.current.image || this.current.binary || !this.editorC) return;
        this.current.text = await this.editorC.getIframeValue();
        this.current.dirty = this.current.text !== this.current.saved;
    }

    closeFile(file: IOpenFile, event?: Event) {
        event?.stopPropagation();
        const close = () => {
            const at = this.openFiles.indexOf(file);
            if (at < 0) return;
            this.openFiles.splice(at, 1);
            if (this.current === file) {
                this.current = undefined;
                const next = this.openFiles[Math.min(at, this.openFiles.length - 1)];
                if (next) this.activate(next).then();
            }
        };
        if (!file.dirty) {
            close();
            return;
        }
        this.confirmationService.confirm({
            header: 'Close without saving ?',
            message: `${file.path} has changes which are not saved.`,
            acceptLabel: 'Close',
            rejectLabel: 'Keep it open',
            accept: close,
        });
    }

    onEditor(proxy: any) {
        this.proxy = proxy;
        const run = (action: () => void) => () => this.ngZone.run(action);
        // Ctrl+S / ⌘S saves.
        proxy.addAction({ id: 'ssr-save', label: 'Save the file', keybindings: [KEY.ctrlCmd | KEY.s], run: run(() => this.save()) });
        // The keys of the panels work in the editor as on the page : the editor is a frame of its own, the keys it
        // gets never reach the page.
        proxy.addAction({ id: 'ssr-toggle-files', label: 'Show or hide the files', keybindings: [KEY.ctrlCmd | KEY.backslash], run: run(() => this.toggleFiles()) });
        proxy.addAction({ id: 'ssr-toggle-preview', label: 'Show or hide the preview', keybindings: [KEY.ctrlCmd | KEY.alt | KEY.backslash], run: run(() => this.togglePreview()) });
    }

    onEditorReady() {
        this.editorReady = true;
        // TSX as the server compiles it : JSX kept for the server, `@/` the root of the website.
        this.editorC?.setIframeTsCompilerOptions(SSR_COMPILER_OPTIONS);
        this.applyTypes();
        if (this.current && !this.current.image && !this.current.binary) {
            this.editorOptions = { ...this.editorOptions, language: this.current.language, _modelUri: 'file:///' + this.current.path };
            const file = this.current;
            setTimeout(() => this.proxy?.setValue(file.text));
        }
    }

    /**
     * The editor changed : by typing, or by a value the page set (a file opened). The file is "not saved" when its text
     * differs from what the server has, read a moment after the changes stop.
     */
    onChanged() {
        const file = this.current;
        if (!file || !this.editorC) return;
        clearTimeout(this.changeTimer);
        this.changeTimer = setTimeout(async () => {
            if (this.current !== file || !this.editorC) return;
            const text = await this.editorC.getIframeValue();
            if (this.current !== file) return;
            file.text = text;
            file.dirty = text !== file.saved;
        }, 300);
    }

    /** The declarations of `am-ssr` and the other files of the website : the editor resolves imports with them. */
    private applyTypes() {
        if (!this.editorReady || !this.editorC) return;
        this.editorC.setIframeExtraLibs(ssrEditorLibs(this.types, this.sources, this.current?.path));
    }

    private async loadSources() {
        try {
            this.sources = await this.ssrS.sources(this.id);
            this.applyTypes();
        } catch {
            this.sources = {};
        }
    }

    async save() {
        const file = this.current;
        if (!file || file.image || file.binary || this.saving) return;
        this.saving = true;
        try {
            const text = this.editorC ? await this.editorC.getIframeValue() : file.text;
            const saved = await this.ssrS.saveFile(this.id, file.path, { text });
            file.text = text;
            file.saved = text;
            file.dirty = false;
            file.error = saved.error;
            if (this.website) {
                this.website.problems = saved.problems;
                this.website.version = saved.version;
            }
            if (isSsrSource(file.path)) this.sources[file.path] = text;
            if (saved.error) {
                this.problemsOpen = true;
                this.notificationCS.showError(`${file.path} does not compile : see the problems.`);
            } else {
                this.notificationCS.showSuccess(`${file.path} is saved.`, 1500);
            }
            // A new file, or one whose settings changed : the routes and the tree are read again.
            if (file.path.startsWith('pages/') || file.path === 'site.config.ts' || file.path === 'libraries.json') await this.refreshDetails();
        } catch (error) {
            this.notificationCS.showErrorMessageFromErrorObject(error);
        } finally {
            this.saving = false;
        }
    }

    /** The files, the routes and the problems of the website, read again (after a save, a new file, a move). */
    async refreshDetails() {
        try {
            this.website = await this.ssrS.get(this.id);
        } catch (error) {
            this.notificationCS.showErrorMessageFromErrorObject(error);
            return;
        }
        // The page shown before its route was known (its file came back before the routes) : the preview follows it now
        const waiting = this.unrouted;
        this.unrouted = undefined;
        const route = waiting && waiting === this.current ? this.routeOf(waiting.path) : null;
        if (route && this.layout.previewOpen && route !== this.previewPath) await this.showPreview(route);
    }

    // ── What the files panel did ──────────────────────────────────────────────

    async filesChanged() {
        await this.refreshDetails();
        await this.loadSources();
    }

    /** A file or a folder went to another path : its open files follow it, the editor gets their new models. */
    filesMoved(move: { from: string; to: string }) {
        for (const file of this.openFiles) {
            const moved = movedPath(file.path, move.from, move.to);
            if (moved === null) continue;
            file.path = moved;
            file.language = ssrLanguageOf(moved);
            if (file === this.current && !file.image && !file.binary) {
                this.editorOptions = { ...this.editorOptions, language: file.language, _modelUri: 'file:///' + moved };
                setTimeout(() => this.proxy?.setValue(file.text));
            }
        }
    }

    /** A file or a folder was removed : its open files close, changes or not (the server has them no more). */
    filesRemoved(path: string) {
        this.openFiles = this.openFiles.filter((file) => !isInside(file.path, path));
        for (const source of Object.keys(this.sources)) {
            if (isInside(source, path)) delete this.sources[source];
        }
        if (this.current && !this.openFiles.includes(this.current)) {
            this.current = undefined;
            if (this.openFiles[0]) this.activate(this.openFiles[0]).then();
        }
    }

    // ── Preview ───────────────────────────────────────────────────────────────

    async showPreview(path = this.previewPath) {
        this.previewPath = path.startsWith('/') ? path : '/' + path;
        try {
            const preview = await this.ssrS.previewUrl(this.id, this.previewPath);
            this.previewAddress = preview.public;
            this.previewSrc = this.sanitizer.bypassSecurityTrustResourceUrl(preview.url);
        } catch (error) {
            this.notificationCS.showErrorMessageFromErrorObject(error);
        }
    }

    /** A page in the preview, from the tree : the preview opens for it. */
    previewRoute(path: string) {
        if (!this.layout.previewOpen) {
            this.layout.previewOpen = true;
            this.writeLayout();
        }
        this.showPreview(path).then();
    }

    openPreviewInTab() {
        this.ssrS.previewUrl(this.id, this.previewPath).then((preview) => window.open(preview.url, '_blank', 'noopener')).catch(() => undefined);
    }

    get publicAddress(): string {
        return this.website ? this.ssrS.publicUrl(this.website.name, '/') : '';
    }

    // ── Routes, settings ──────────────────────────────────────────────────────

    openRoute(route: ISsrRoute) {
        this.view = 'code';
        this.openFile(route.file).then();
        if (route.kind === 'page' && !route.path.includes('[')) this.previewRoute(route.path);
    }

    async saveSettings() {
        if (!this.website) return;
        const renamed = this.settings.name !== this.website.name;
        const apply = async () => {
            try {
                const updated = await this.ssrS.update(this.id, { ...this.settings, name: this.settings.name.trim().toLowerCase() });
                Object.assign(this.website!, updated);
                this.notificationCS.showSuccess('The settings of the website are saved.');
                if (renamed) await this.showPreview(this.previewPath);
            } catch (error) {
                this.notificationCS.showErrorMessageFromErrorObject(error);
            }
        };
        if (!renamed) {
            await apply();
            return;
        }
        this.confirmationService.confirm({
            header: 'Rename the website ?',
            message: `Its address becomes ${this.ssrS.basePath(this.settings.name.trim().toLowerCase())}/ : links and reverse proxies to ${this.basePath}/ stop working.`,
            acceptLabel: 'Rename',
            rejectLabel: 'Cancel',
            accept: apply,
        });
    }

    get proxyNginx(): string {
        const base = this.ssrS.basePath(this.website?.name ?? 'my-site');
        const backend = environment.BE_HOST_PORT.replace(/\/$/, '');
        return `server {\n    server_name www.example.com;\n    location / {\n        proxy_pass ${backend}${base}/;\n        proxy_set_header Host $host;\n        proxy_set_header X-Forwarded-Proto $scheme;\n        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;\n    }\n}`;
    }

    get proxyCaddy(): string {
        const base = this.ssrS.basePath(this.website?.name ?? 'my-site');
        const backend = environment.BE_HOST_PORT.replace(/^https?:\/\//, '').replace(/\/$/, '');
        return `www.example.com {\n    rewrite * ${base}{uri}\n    reverse_proxy ${backend} {\n        header_up Host {host}\n    }\n}`;
    }

    copy(text: string) {
        navigator.clipboard?.writeText(text).then(() => this.notificationCS.showSuccess('Copied.', 1200)).catch(() => undefined);
    }

    openProblem(problem: ISsrProblem) {
        this.view = 'code';
        if (this.website?.files.some((file) => file.path === problem.file)) this.openFile(problem.file).then();
    }

    // ── Images, history ───────────────────────────────────────────────────────

    openCompress(target: ISsrCompressTarget) {
        this.compressTarget = target;
    }

    canCompress(path: string): boolean {
        return isImagePath(path);
    }

    /** The size of a file of the website, as it lists it. */
    sizeOf(path: string): number {
        return this.website?.files.find((file) => file.path === path)?.size ?? 0;
    }

    imageLoaded(event: Event) {
        const image = event.target as HTMLImageElement;
        this.imageSize = { width: image.naturalWidth, height: image.naturalHeight };
    }

    /**
     * Images were made smaller : the website is read again, an open image which went to another format follows its
     * new path, and the open files which changed (the images, the texts whose references changed) are read again. A
     * new image made of one is opened.
     */
    async imagesCompressed(done: ISsrCompressDone) {
        const written = done.results.filter((result) => result.written);
        if (!written.length) return;
        await this.filesChanged();
        if (done.created) {
            await this.openFile(done.created);
            return;
        }
        const paths = new Set((this.website?.files ?? []).map((file) => file.path));
        for (const result of written) {
            if (result.newPath !== result.path && !paths.has(result.path)) this.filesMoved({ from: result.path, to: result.newPath });
        }
        const changed = new Set([...written.map((result) => result.newPath), ...done.references.map((reference) => reference.path)]);
        await this.reloadOpenFiles((path) => changed.has(path));
    }

    /** Reads again the open files `which` names, but those whose changes are not saved. */
    private async reloadOpenFiles(which: (path: string) => boolean) {
        for (const file of this.openFiles) {
            if (!which(file.path) || file.dirty) continue;
            try {
                const read = await this.ssrS.file(this.id, file.path);
                const extension = file.path.slice(file.path.lastIndexOf('.') + 1).toLowerCase();
                file.error = read.error;
                if (read.encoding === 'base64') {
                    file.text = '';
                    file.saved = '';
                    if (IMAGES.includes(extension)) {
                        const kind = extension === 'jpg' ? 'jpeg' : extension === 'ico' ? 'x-icon' : extension;
                        file.image = this.sanitizer.bypassSecurityTrustUrl(`data:image/${kind};base64,${read.content}`);
                        file.binary = false;
                    } else {
                        file.image = undefined;
                        file.binary = true;
                    }
                } else {
                    file.image = undefined;
                    file.binary = false;
                    file.text = read.content;
                    file.saved = read.content;
                    if (this.current === file) this.proxy?.setValue(read.content);
                }
            } catch {
                // Gone : it stays open with what it had.
            }
        }
    }

    /**
     * The history git has of a file, a folder or the whole website (`''`) : the dialog of every history of the panel,
     * reading the versions of the files of the website. A version of a text loads into the editor without being
     * saved ; a revert writes the version into the website.
     */
    showHistory(path: string) {
        const website = this.website;
        if (!website || !this.historyC) return;
        const isFolder = !path || website.files.some((file) => file.path.startsWith(path + '/'));
        this.historyC.showModal({
            gitSyncType: EGitSyncType.SSR_WEBSITES,
            itemId: website._id,
            name: path ? `${website.name}/${path}` : website.title || website.name,
            preferredFile: !path ? 'pages/index.tsx' : isFolder ? undefined : path,
            loadHistory: (depth) => this.ssrS.fileHistory(this.id, path, depth),
            revertToVersion: (oid, depth) => this.ssrS.revertFile(this.id, path, oid, depth),
            onRestore: (content, filePath) => this.restoreVersion(filePath, content).then(),
            onReverted: () => this.historyReverted(path),
        });
    }

    /** A version of a text from the history, in the editor : not saved until Save. */
    private async restoreVersion(path: string, content: string) {
        const listed = this.website?.files.find((file) => file.path === path);
        if (listed?.encoding === 'base64' || NOT_TEXT.test(path)) {
            this.notificationCS.showError(`${path} is no text : revert it to bring this version back.`);
            return;
        }
        this.view = 'code';
        if (listed) await this.openFile(path);
        let file = this.openFiles.find((one) => one.path === path);
        if (!file) {
            // A file the website has no more : it is made again by Save.
            file = { path, text: '', saved: '', language: ssrLanguageOf(path), dirty: false };
            this.openFiles.push(file);
            await this.activate(file);
        }
        file.text = content;
        file.dirty = content !== file.saved;
        if (this.current === file) this.proxy?.setValue(content);
    }

    /** A version was put back : the website is read again, and the open files it changed. */
    private async historyReverted(path: string) {
        await this.filesChanged();
        await this.reloadOpenFiles((filePath) => !path || isInside(filePath, path));
    }

    librariesChanged() {
        this.refreshDetails().then();
        // The open libraries.json is read again : the panel wrote it.
        const open = this.openFiles.find((file) => file.path === 'libraries.json');
        if (open && !open.dirty) {
            this.ssrS.file(this.id, 'libraries.json').then((file) => {
                open.text = file.content;
                open.saved = file.content;
                if (this.current === open) this.proxy?.setValue(file.content);
            }).catch(() => undefined);
        }
    }
}
