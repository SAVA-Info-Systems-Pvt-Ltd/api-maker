import { AfterViewInit, ChangeDetectionStrategy, ChangeDetectorRef, Component, ElementRef, EventEmitter, HostListener, Input, NgZone, OnDestroy, OnInit, Output, ViewChild } from '@angular/core';
import { EThemeType } from 'common/app/enums/EThemeType';
import { AuthCS } from 'common/app/services/auth-c.s';
import { EditorTypesCS, IEditorTypesChange } from 'common/app/services/editor-types-c.s';
import { GeneralCS } from 'common/app/services/general-c.s';
import { MonacoCS } from 'common/app/services/monaco-c.s';
import { MonacoFrameCS } from 'common/app/services/monaco-frame-c.s';
import { ThemeCS } from 'common/app/services/theme-c.s';
import { ISubscription } from 'rxjs-compat/Subscription';
import { ELocalStorage } from '../../enums/ELocalStorage';
import { EMonacoIframeCmd, EMonacoTypesFor, IMonacoIframeDiffPayload, IMonacoIframeMessage, MonacoEditorProxy } from '../../interfaces/shared/MonacoEditorProxy';
import { editor } from '../../../../src/types/monaco/monaco';
import { environment } from '../../../../src/environments/environment';
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;

/**
 * The size of the text the person chose on the Appearance page (`AM_APPEARANCE`, which the panel keeps in this browser) :
 * the size of code until the person zooms an editor. 0 when it chose none.
 */
export function appearanceTextSize(): number {
    try {
        const size = Number((JSON.parse(localStorage.getItem('AM_APPEARANCE') || '{}') || {}).textSize);
        return size >= 10 && size <= 20 ? size : 0;
    } catch (e) {
        return 0;
    }
}

/**
 * The font of the code the person chose on the Appearance page (`AM_EDITOR_FONT`, which the panel keeps in this browser
 * for the editors, appearance-dom.ts) : its `fontFamily` and `fontWeight`. Nothing : JetBrains Mono, regular.
 */
export function appearanceEditorFont(): { family: string; weight: number } | null {
    try {
        const font = JSON.parse(localStorage.getItem('AM_EDITOR_FONT') || 'null');
        return font && typeof font.family === 'string' && font.family ? font : null;
    } catch (e) {
        return null;
    }
}

// noinspection AngularMissingOrInvalidDeclarationInModule
@Component({
    selector: 'app-monaco-editor',
    templateUrl: './monaco-editor.c.html',
    styleUrls: ['./monaco-editor.c.scss'],
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class MonacoEditorC implements OnInit, AfterViewInit, OnDestroy {
    /** Same text as TYPES_FRAME_ATTRIBUTE in src/assets/public/monaco-editor/index.js. */
    private static readonly TYPES_FRAME_ATTRIBUTE = 'data-am-monaco-types';
    @ViewChild('idMonacoIframe', { static: true }) idMonacoIframe!: ElementRef<HTMLIFrameElement>;

    // ── Inputs ────────────────────────────────────────────────────────────────

    @Input() set editorOptions(options: IStandaloneEditorConstructionOptions) {
        const prevLanguage = this.options?.language;
        this.options = Object.assign({}, this.getDefaultOptions(), options);
        // Preserve the language from the previous options if the new update omits it.
        // Consumers often update only readOnly/contextmenu without repeating the language.
        if (!this.options.language && prevLanguage) {
            this.options.language = prevLanguage;
        }
        if (this.proxy && this.iframeReady) {
            this.sendEditorOptionsToIframe(this.options);
            this.pendingEditorOptions = null;
        } else {
            this.pendingEditorOptions = this.options;
        }
    }

    @Input() shouldReplaceValueFunction: boolean = true; // kept for API compat
    @Input() isSchemaEditor: boolean = false; // kept for API compat
    /**
     * What the editor holds, for the types it is given. `settings` : the TypeScript which describes an item and which
     * API Maker runs itself when it is saved (a Basic Info tab, the settings of APIs, a schema, the texts of an
     * account, a secret). Such code has no package of npm and nothing of Node.js but a few names : the editor is
     * given what settings find, offers that, and marks what is not there. It asks for its types itself : a form
     * calls nothing for it.
     */
    @Input() typesFor: EMonacoTypesFor = 'code';
    @Input() useIframeMonaco: boolean = true; // kept for API compat — always true
    // ── Outputs ───────────────────────────────────────────────────────────────

    /** Emits a MonacoEditorProxy (compatible with IStandaloneCodeEditor) once the iframe is ready. */
    @Output() editorGenerated = new EventEmitter<any>();
    @Output() editorBlur = new EventEmitter<string>();
    @Output() onDidChangeModelContent = new EventEmitter<void>();
    @Output() iframeEditorReady = new EventEmitter<void>();

    // ── State ─────────────────────────────────────────────────────────────────

    options: IStandaloneEditorConstructionOptions = {};
    subscriptions: ISubscription[] = [];
    iframeReady: boolean = false;
    typesLoading: boolean = false;
    proxy: MonacoEditorProxy | null = null;
    isZoomed: boolean = false;
    /** The page of the editor was asked for types : the Types button asks for all of them again. */
    typesRequested: boolean = false;
    private pendingEditorOptions: IStandaloneEditorConstructionOptions | null = null;
    private originalBodyOverflow: string = '';

    private iframeMessageHandler!: (event: MessageEvent) => void;
    private pendingValueCallbacks: Map<string, (value: string) => void> = new Map();
    private _diffOriginalText: string = '';
    private destroyed: boolean = false;
    /** The page inside the iframe has sent something : it is running. */
    private iframeAnswered: boolean = false;
    private packedCopyCheckTimer: any = null;

    private getModelExtension(language?: string): string {
        if (!language) return 'txt';
        if (language === 'typescript') return 'ts';
        if (language === 'javascript') return 'js';
        if (language === 'json') return 'json';
        if (language === 'css') return 'css';
        if (language === 'scss') return 'scss';
        if (language === 'less') return 'less';
        if (language === 'html') return 'html';
        return language;
    }

    constructor(
        private generalS: GeneralCS,
        private ngZone: NgZone,
        private themeCS: ThemeCS,
        private monacoS: MonacoCS,
        private monacoFrameCS: MonacoFrameCS,
        private authCS: AuthCS<any>,
        private cd: ChangeDetectorRef,
        private editorTypesCS: EditorTypesCS,
    ) {}

    ngOnInit() {
        this.options = this.getDefaultOptions();
        this.setupIframeMessageListener();
        this.loadIframe();

        this.subscriptions.push(this.themeCS.theme.subscribe((themeType: EThemeType) => {
            if (this.proxy && this.iframeReady) {
                this.sendToIframe({
                    type: EMonacoIframeCmd.SET_OPTIONS,
                    payload: { theme: this.getTheme() },
                });
                // also flip the iframe's own chrome (body bg, reload-types button) for light/dark
                this.sendToIframe(<any>{
                    type: 'SET_THEME',
                    payload: { theme: themeType },
                });
            }
        }));
        // A utility class saved, here or elsewhere : the editor takes its new types, whatever page it is on.
        if (this.editorTypesCS) this.subscriptions.push(this.editorTypesCS.changed$.subscribe(change => this.refreshTypes(change)));
    }

    ngAfterViewInit() {
        // Iframe handles its own initialisation; nothing to do here.
    }

    // ── Iframe page ───────────────────────────────────────────────────────────

    /**
     * Points the iframe at the editor page : the packed copy MonacoFrameCS holds, which needs nothing from the
     * server, or the page's own address when there is no packed copy (see MonacoFrameCS).
     */
    private loadIframe() {
        const url = this.monacoFrameCS.getFrameUrl();
        if (url) {
            this.setIframeUrl(url);
            return;
        }
        // The packed copy is being made (an editor on the first page shown) : it is there within one answer of
        // the server, sooner than the page's own address would have its script.
        this.monacoFrameCS.whenFrameUrl().then((urlWhenKnown) => {
            if (!this.destroyed) this.setIframeUrl(urlWhenKnown);
        });
    }

    private setIframeUrl(url: string) {
        const iframe = this.idMonacoIframe?.nativeElement;
        if (!iframe) return;
        // The page reads this attribute when it starts : an editor which will ask for types takes the ones the last
        // editor of its kind used before it shows up, so its TypeScript never runs without them (index.js,
        // preloadLastTypes). An editor of settings says so : it never starts with the types of code.
        if (this.isSchemaEditor) iframe.setAttribute(MonacoEditorC.TYPES_FRAME_ATTRIBUTE, this.isSettingsEditor ? 'settings' : '');

        if (this.monacoFrameCS.isPackedCopy(url)) {
            // The page says FRAME_BOOT with its first line of script. A packed copy which has loaded and said
            // nothing was not allowed to run (a Content-Security-Policy without blob pages) : the page's own
            // address is loaded in its place, and the packed copy is given up for this page load.
            const checkIn = (ms: number) => {
                if (this.packedCopyCheckTimer) clearTimeout(this.packedCopyCheckTimer);
                this.packedCopyCheckTimer = setTimeout(() => {
                    this.packedCopyCheckTimer = null;
                    if (this.destroyed || this.iframeAnswered) return;
                    this.monacoFrameCS.packedCopyFailed();
                    iframe.src = MonacoFrameCS.PAGE_URL;
                }, ms);
            };
            this.ngZone.runOutsideAngular(() => {
                // "load" comes after the page's own scripts ran. The long wait is for a browser which sends no
                // "load" for a page it refused.
                iframe.addEventListener('load', () => checkIn(1000), { once: true });
                checkIn(6000);
            });
        }
        iframe.src = url;
    }

    // ── postMessage ───────────────────────────────────────────────────────────

    private setupIframeMessageListener() {
        this.iframeMessageHandler = (event: MessageEvent) => {
            // Only handle messages from our own iframe — ignore sibling editor iframes.
            if (event.source !== this.idMonacoIframe?.nativeElement?.contentWindow) return;
            this.iframeAnswered = true;
            const msg: IMonacoIframeMessage = event.data;
            if (!msg?.type) return;

            switch (msg.type) {
            case EMonacoIframeCmd.EDITOR_READY:
                this.iframeReady = true;
                // Create (or reset) proxy and send pending options
                this.proxy = new MonacoEditorProxy((m) => this.sendToIframe(m));
                // Only route TypeScript type loading into schema/type-aware editors.
                // Non-schema editors (e.g. read-only modals) must not overwrite the channel.
                // Nor an editor of settings : what a form sends for its code (the packages of a group of sandboxes)
                // is not for it, and it asks for its own types below.
                if (this.isSchemaEditor && !this.isSettingsEditor) {
                    this.monacoS.registerIframeTypescriptChannel({
                        setExtraLibs: (libs) => this.sendToIframe({
                            type: EMonacoIframeCmd.SET_EXTRA_LIBS,
                            payload: { libs },
                        }),
                        setCompilerOptions: (opts) => this.sendToIframe({
                            type: EMonacoIframeCmd.SET_TS_COMPILER_OPTIONS,
                            payload: opts,
                        }),
                        setDiagnosticsOptions: (opts) => this.sendToIframe({
                            type: EMonacoIframeCmd.SET_TS_DIAGNOSTICS_OPTIONS,
                            payload: opts,
                        }),
                        loadTypes: (params) => this.sendToIframe({
                            type: EMonacoIframeCmd.LOAD_TYPES,
                            payload: {
                                ...params,
                                token: this.authCS.getAccessToken(),
                            },
                        }),
                    });
                }
                if (this.isSchemaEditor) {
                    // Before the options below make the code a TypeScript model : its TypeScript worker starts
                    // with that model, and has to start over when these options come later, with the types.
                    this.sendToIframe({
                        type: EMonacoIframeCmd.SET_TS_COMPILER_OPTIONS,
                        payload: this.monacoS.getSchemaCompilerOptions(),
                    });
                    this.sendToIframe({
                        type: EMonacoIframeCmd.SET_TS_DIAGNOSTICS_OPTIONS,
                        payload: this.monacoS.getSchemaDiagnosticsOptions(),
                    });
                }
                this.monacoS.addToggleZoomKeyBinding(this.proxy, () => this.toggleZoom());
                this.flushPendingEditorOptions();
                if (this.isSettingsEditor) this.loadSettingsTypes();
                this.ngZone.run(() => {
                    // The loading cover goes with this pass of change detection, also in a page which listens to
                    // none of the outputs (only that case used to wait, for a 300 ms timer).
                    this.cd.markForCheck();
                    this.editorGenerated.emit(this.proxy);
                    this.iframeEditorReady.emit();
                });
                break;

            case EMonacoIframeCmd.CONTENT_CHANGED:
                // Value is sent inline — update cache BEFORE emitting outputs so getValue() is current.
                if (this.proxy && msg.payload?.value !== undefined) {
                    this.proxy._onValueResponse(msg.payload.value);
                }
                if (this.proxy) this.proxy._onContentChanged();
                this.ngZone.run(() => this.onDidChangeModelContent.emit());
                break;

            case EMonacoIframeCmd.BLUR:
                // Update cache BEFORE emitting so getValue() inside blur handlers returns the current value.
                if (this.proxy) this.proxy._onBlur(msg.payload?.value ?? '');
                this.ngZone.run(() => this.editorBlur.emit(msg.payload?.value ?? ''));
                break;

            case EMonacoIframeCmd.VALUE_RESPONSE:
                if (msg.requestId === '__content_changed__') {
                    if (this.proxy) this.proxy._onValueResponse(msg.payload?.value ?? '');
                } else if (msg.requestId && this.pendingValueCallbacks.has(msg.requestId)) {
                    const cb = this.pendingValueCallbacks.get(msg.requestId)!;
                    this.pendingValueCallbacks.delete(msg.requestId);
                    // eslint-disable-next-line n/no-callback-literal
                    cb(msg.payload?.value ?? '');
                    if (this.proxy) this.proxy._onValueResponse(msg.payload?.value ?? '');
                }
                break;

            case EMonacoIframeCmd.CURSOR_POSITION_CHANGED:
                if (this.proxy && msg.payload?.position) {
                    this.proxy._onCursorPositionChanged(msg.payload.position);
                }
                break;

            case EMonacoIframeCmd.CURSOR_SELECTION_CHANGED:
                if (this.proxy && msg.payload?.selection) {
                    this.proxy._onCursorSelectionChanged(msg.payload.selection);
                }
                break;

            case EMonacoIframeCmd.ACTION_TRIGGERED:
                if (this.proxy && msg.payload?.actionId) {
                    this.ngZone.run(() => this.proxy?._onActionTriggered(msg.payload.actionId));
                }
                break;

            case EMonacoIframeCmd.FONT_SIZE_CHANGED:
                if (msg.payload?.fontSize != null) {
                    localStorage.setItem(ELocalStorage.MONACO_FONT_SIZE, msg.payload.fontSize);
                }
                break;

            case EMonacoIframeCmd.TYPES_LOADING:
                this.ngZone.run(() => {
                    this.typesLoading = true;
                    this.cd.detectChanges();
                });
                break;

            case EMonacoIframeCmd.TYPES_LOADED:
                this.ngZone.run(() => {
                    this.typesLoading = false;
                    this.cd.detectChanges();
                });
                break;

            case EMonacoIframeCmd.POINTER_DOWN:
                this.repeatClickOnIframe();
                break;
            }
        };
        window.addEventListener('message', this.iframeMessageHandler);
    }

    /**
     * A click inside the iframe stays in the iframe's own document : the dropdowns, menus and overlays of the
     * page never hear of it and stay open. The click is repeated here on the iframe element, from where it
     * goes up to the document as a click on any other part of the page does. An editor which is itself inside
     * an overlay keeps that overlay open : the iframe element is inside of it.
     */
    private repeatClickOnIframe() {
        const iframe = this.idMonacoIframe?.nativeElement;
        if (!iframe) return;
        // Bootstrap and most PrimeNG overlays close on "click", the PrimeNG calendar on "mousedown".
        for (const type of ['mousedown', 'mouseup', 'click']) {
            iframe.dispatchEvent(new MouseEvent(type, {
                bubbles: true,
                cancelable: true,
                view: window,
                button: 0,
            }));
        }
    }

    sendToIframe(msg: IMonacoIframeMessage) {
        if (msg.type === EMonacoIframeCmd.LOAD_TYPES && !this.typesRequested) {
            this.typesRequested = true;
            this.cd.markForCheck();
        }
        const win = this.idMonacoIframe?.nativeElement?.contentWindow;
        if (win) win.postMessage(msg, '*');
    }

    /** The Types button : every type file of the editor is asked for again, nothing kept is trusted. */
    reloadTypes() {
        if (this.typesLoading) return;
        this.sendToIframe({ type: EMonacoIframeCmd.RELOAD_TYPES });
    }

    /**
     * Something the types are made of was saved (a utility class) : the page of the editor asks for those type files again,
     * once for all the editors of the panel, and keeps the rest. An editor which was never given types has none to refresh.
     */
    private refreshTypes(change: IEditorTypesChange) {
        if (!this.typesRequested || !this.iframeReady) return;
        this.sendToIframe({
            type: EMonacoIframeCmd.REFRESH_TYPES,
            payload: {
                since: change.at,
                sources: change.sources,
            },
        });
    }

    // ── Public helper methods (convenience wrappers) ──────────────────────────

    setIframeValue(value: string) {
        this.proxy?.setValue(value);
    }

    getIframeValue(): Promise<string> {
        return new Promise((resolve) => {
            const requestId = Math.random().toString(36).slice(2);
            this.pendingValueCallbacks.set(requestId, resolve);
            this.sendToIframe({
                type: EMonacoIframeCmd.GET_VALUE,
                requestId,
            });
        });
    }

    /** Whether the editor holds settings, and is given their types. */
    private get isSettingsEditor(): boolean {
        return this.isSchemaEditor && this.typesFor === 'settings';
    }

    /**
     * Asks for the types of settings : `types`, what settings find when API Maker runs them, the utility classes of
     * the account and its tables. They are the same in every form, so the editor asks by itself, once it is ready.
     */
    private loadSettingsTypes() {
        this.sendToIframe({
            type: EMonacoIframeCmd.LOAD_TYPES,
            payload: {
                hostAndPort: environment.BE_HOST_PORT,
                adminId: this.authCS.getUserId(),
                typesRequestBody: {},
                typesUrl: this.monacoS.typesURL,
                typesFor: 'settings',
                token: this.authCS.getAccessToken(),
            },
        });
    }

    setIframeLanguage(language: string) {
        this.sendToIframe({
            type: EMonacoIframeCmd.SET_LANGUAGE,
            payload: { language },
        });
    }

    private sendEditorOptionsToIframe(options: IStandaloneEditorConstructionOptions) {
        this.sendToIframe({
            type: EMonacoIframeCmd.SET_OPTIONS,
            payload: options,
        });
        if (options.language) {
            this.sendToIframe({
                type: EMonacoIframeCmd.SET_LANGUAGE,
                payload: { language: options.language },
            });
        }
    }

    private flushPendingEditorOptions() {
        if (!this.proxy || !this.iframeReady) return;

        const optionsToSend = this.pendingEditorOptions || this.options;
        if (!optionsToSend) return;

        const iframeOpts: any = { ...optionsToSend };
        if (this.isSchemaEditor) {
            const extension = this.getModelExtension(optionsToSend.language);
            iframeOpts._modelUri = `file:///${Math.round(Math.random() * 1e9)}_Main.${extension}`;
        }

        this.sendEditorOptionsToIframe(iframeOpts);
        this.pendingEditorOptions = null;
    }

    formatIframeDocument() {
        this.sendToIframe({ type: EMonacoIframeCmd.FORMAT_DOCUMENT });
    }

    insertIframeAtCursor(text: string) {
        this.sendToIframe({
            type: EMonacoIframeCmd.INSERT_AT_CURSOR,
            payload: { text },
        });
    }

    setIframeExtraLibs(libs: { content: string; filePath?: string }[]) {
        this.sendToIframe({
            type: EMonacoIframeCmd.SET_EXTRA_LIBS,
            payload: { libs },
        });
    }

    setIframeTsCompilerOptions(options: object) {
        this.sendToIframe({
            type: EMonacoIframeCmd.SET_TS_COMPILER_OPTIONS,
            payload: options,
        });
    }

    initIframeDiffEditor(payload: IMonacoIframeDiffPayload) {
        this.sendToIframe({
            type: EMonacoIframeCmd.INIT_DIFF,
            payload,
        });
    }

    /**
     * Kept for backward compat — forwards to iframe diff editor.
     * Pass renderSideBySide = false to get the two sides inlined in one single editor instead of two.
     */
    initDiffEditor(text: string, editedText: string, language: string, isEditable: boolean, isReadOnly: boolean, renderSideBySide: boolean = true) {
        this._diffOriginalText = text;
        // The value of the editor is its right side : this text, until the iframe tells of a change of it.
        this.proxy?._onValueResponse(editedText);
        this.initIframeDiffEditor({
            text,
            editedText,
            language,
            isEditable,
            isReadOnly,
            renderSideBySide,
        });
    }

    /**
     * Backward-compat: recreates the normal editor (exits diff mode) with an optional initial value.
     * Equivalent to calling resetIframeEditor() then setIframeValue().
     */
    createEditor(defaultText?: string) {
        this.iframeReady = false;
        this.sendToIframe({
            type: EMonacoIframeCmd.RESET,
            payload: this.options || {},
        });
        if (defaultText != null) {
            // RESET fires EDITOR_READY in the iframe, which triggers proxy re-creation.
            // Queue the setValue so it runs after the iframe reinitialises.
            const iframeWin = this.idMonacoIframe?.nativeElement?.contentWindow;
            const setAfterReady = (event: MessageEvent) => {
                if (event.source !== iframeWin) return;
                if (event.data?.type === EMonacoIframeCmd.EDITOR_READY) {
                    window.removeEventListener('message', setAfterReady);
                    this.sendToIframe({
                        type: EMonacoIframeCmd.SET_VALUE,
                        payload: { value: defaultText },
                    });
                }
            };
            window.addEventListener('message', setAfterReady);
        }
    }

    // ── Backward-compat accessors ─────────────────────────────────────────────

    /** Returns the proxy, typed loosely so callers that expect IStandaloneCodeEditor still compile. */
    get editor(): any { return this.proxy; }

    /**
     * Stub that satisfies callers doing `editorNative.editorDiff.getModel().original.getValue()`.
     * The original text is cached when initDiffEditor() is called.
     */
    get editorDiff(): any {
        const originalText = this._diffOriginalText;
        return {
            getModel: () => ({
                original: { getValue: () => originalText },
                modified: { getValue: () => this.proxy?.getValue() ?? '' },
            }),
        };
    }

    resetIframeEditor(options?: IStandaloneEditorConstructionOptions) {
        this.iframeReady = false;
        this.sendToIframe({
            type: EMonacoIframeCmd.RESET,
            payload: options || {},
        });
    }

    // ── Options helpers ───────────────────────────────────────────────────────

    getDefaultOptions(): IStandaloneEditorConstructionOptions {
        const localStorageFontSize = Number(localStorage.getItem(ELocalStorage.MONACO_FONT_SIZE) || 0);
        const chosenFont = appearanceEditorFont();
        return {
            automaticLayout: true,
            minimap: { enabled: false },
            theme: this.getTheme(),
            // A size the person zoomed to, else the size of the text of the panel (Appearance page), else 14. Keep it the
            // same as getLocalFontSize() of src/assets/public/monaco-editor/index.js.
            fontSize: localStorageFontSize || appearanceTextSize() || 14,
            // Keep identical to getDefaultOptions() in
            // src/assets/public/monaco-editor/index.js. JetBrains Mono is the web
            // font the iframe page declares (index.html), the rest is what shows
            // until it has arrived or when it can not be loaded. These component
            // options are sent to the iframe via SET_OPTIONS after EDITOR_READY and
            // override the iframe's own default : a different text here, even for
            // the same fonts, makes Monaco measure every character again. The font
            // the person chose on the Appearance page comes first, and its weight.
            fontFamily: chosenFont ? chosenFont.family : '"JetBrains Mono", "MonoLisa", "Cascadia Code", "Cascadia Mono", '
                + 'ui-monospace, "SF Mono", "SFMono-Regular", Menlo, Monaco, Consolas, '
                + '"DejaVu Sans Mono", "Liberation Mono", "Courier New", monospace',
            fontWeight: chosenFont ? String(chosenFont.weight) : 'normal',
            wordWrap: 'off',
            wrappingIndent: 'indent',
            stickyScroll: { enabled: false } as any,
        };
    }

    getTheme() {
        return this.themeCS.theme.value === EThemeType.LIGHT ? 'vscode-light-plus' : 'vscode-dark-plus';
    }

    /**
     * Re-registers this editor's iframe as the active IMonacoIframeTypescriptChannel.
     * Call this right before loading types when multiple schema editors exist on the
     * same page (e.g. utility-classes-modal alongside api-list editors).
     */
    activateAsTypescriptChannel() {
        if (!this.isSchemaEditor || this.isSettingsEditor) return;
        this.monacoS.registerIframeTypescriptChannel({
            setExtraLibs: (libs) => this.sendToIframe({
                type: EMonacoIframeCmd.SET_EXTRA_LIBS,
                payload: { libs },
            }),
            setCompilerOptions: (opts) => this.sendToIframe({
                type: EMonacoIframeCmd.SET_TS_COMPILER_OPTIONS,
                payload: opts,
            }),
            setDiagnosticsOptions: (opts) => this.sendToIframe({
                type: EMonacoIframeCmd.SET_TS_DIAGNOSTICS_OPTIONS,
                payload: opts,
            }),
            loadTypes: (params) => this.sendToIframe({
                type: EMonacoIframeCmd.LOAD_TYPES,
                payload: {
                    ...params,
                    token: this.authCS.getAccessToken(),
                },
            }),
        });
    }

    toggleZoom() {
        this.isZoomed ? this.restoreEditorSize() : this.zoomEditor();
        this.cd.detectChanges();
    }

    private zoomEditor() {
        this.originalBodyOverflow = document.body.style.overflow;
        document.body.style.overflow = 'hidden';
        this.isZoomed = true;
        this.focusEditorSoon();
    }

    restoreEditorSize() {
        document.body.style.overflow = this.originalBodyOverflow;
        this.isZoomed = false;
        this.focusEditorSoon();
    }

    @HostListener('document:keydown.escape')
    onEscapeKey() {
        if (this.isZoomed) this.restoreEditorSize();
    }

    private focusEditorSoon() {
        setTimeout(() => this.proxy?.focus(), 0);
    }

    // ── Lifecycle ─────────────────────────────────────────────────────────────

    ngOnDestroy() {
        this.destroyed = true;
        if (this.packedCopyCheckTimer) clearTimeout(this.packedCopyCheckTimer);
        if (this.isZoomed) this.restoreEditorSize();
        this.proxy?.dispose();
        this.proxy = null;
        // An editor of settings never was the channel : the one of an editor of code next to it stays.
        if (this.isSchemaEditor && !this.isSettingsEditor) {
            this.monacoS.clearIframeTypescriptChannel();
        }
        window.removeEventListener('message', this.iframeMessageHandler);
        this.pendingValueCallbacks.clear();
        this.generalS.unsubscribe(this.subscriptions);
    }
}
