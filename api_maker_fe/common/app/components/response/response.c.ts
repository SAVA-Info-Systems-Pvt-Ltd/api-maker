import {
    ChangeDetectionStrategy,
    ChangeDetectorRef,
    Component,
    ElementRef,
    HostListener,
    Input,
    NgZone,
    OnDestroy,
    OnInit,
    ViewChild,
} from '@angular/core';
import { DomSanitizer, SafeResourceUrl } from '@angular/platform-browser';
import { EContentType, EHeader } from '../../../assets/schema-types/types';
import { ELocalStorage } from '../../enums/ELocalStorage';
import { EAPICategory } from '../../enums/shared/EAPICategory';
import { EInstanceType } from '../../enums/shared/EInstanceType';
import { IAPIListTab } from '../../interfaces/shared/pages/api-list/IAPIListTab';
import { MonacoCS } from '../../services/monaco-c.s';
import { NotificationCS } from '../../services/notification-c.s';
import { PojoGenC } from '../pojo-gen/pojo-gen.c';
import { GeneralCS } from '../../services/general-c.s';
import { MonacoEditorProxy } from '../../interfaces/shared/MonacoEditorProxy';
import { EventCenterS } from '../../../../src/app/services/utils/event-center.s';
import { ThemeCS } from '../../services/theme-c.s';
import { Subscription } from 'rxjs';
import { holdTabEditor, releaseTabEditor } from './tab-editors';

/** Commands exchanged with the table-viewer iframe (must mirror index.js CMD object). */
const TV_CMD = {
    INIT: 'TV_INIT', // parent → iframe: { data, updateUrl, updateMethod, keyField }
    CLEAR: 'TV_CLEAR', // parent → iframe: clears the grid
    READY: 'TV_READY',
    DATA_LOADED: 'TV_DATA_LOADED',
    ROW_UPDATED: 'TV_ROW_UPDATED',
    ERROR: 'TV_ERROR',
    SET_THEME: 'SET_THEME', // parent → iframe: { theme: 'LIGHT' | 'DARK' }
} as const;

@Component({
    selector: 'app-response',
    templateUrl: './response.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
    styles: [`
        /* The time of the answer keeps one width (its digits too) : a time of another length does not move the status
           and the source of the answer beside it on every Send. */
        .resp-time {
            min-width: 5.5em;
            text-align: right;
            white-space: nowrap;
            font-variant-numeric: tabular-nums;
        }
    `],
})
export class ResponseC implements OnInit, OnDestroy {
    @ViewChild('idTableIframe') idTableIframe: ElementRef<HTMLIFrameElement>;

    editor: MonacoEditorProxy;
    tab: IAPIListTab;
    @Input('tab') set setTab(value) {
        if (!value) return;
        this.tab = value;
        // A response shown twice (the page, the panel of its IDE) : the tab writes into the one which came last.
        if (this.editor) holdTabEditor(this.tab, 'editorResponse', this.editor);
        // Push fresh data to iframe whenever the tab changes while table view is active.
        if (this.isTableView && this.tableIframeReady) {
            this.sendConfigToIframe();
        }
    };

    @Input() editorOptionsResponse;
    @Input('pojoGenC') pojoGenC: PojoGenC;

    EAPICategory = EAPICategory;
    EHeader = EHeader;
    isJsonSelected: boolean = true;

    // ── Table view state ─────────────────────────────────────────────────────
    isTableView: boolean = false;
    isTableZoomed: boolean = false;
    tableIframeReady: boolean = false;
    tableIframeSrc: SafeResourceUrl;

    private iframeMessageHandler: (event: MessageEvent) => void;
    private originalBodyOverflow = '';
    private themeSubscription: Subscription | null = null;

    constructor(
        private notificationS: NotificationCS,
        private monacoS: MonacoCS,
        public cd: ChangeDetectorRef,
        private generalS: GeneralCS,
        private sanitizer: DomSanitizer,
        private ngZone: NgZone,
        private themeCS: ThemeCS,
    ) {}

    ngOnInit() {
        this.tableIframeSrc = this.sanitizer.bypassSecurityTrustResourceUrl(
            '/assets/public/table-viewer/index.html',
        );
        this.setupIframeMessageListener();
        // live-switch the table-viewer iframe theme when the app theme toggles
        this.themeSubscription = this.themeCS.theme.subscribe(() => this.sendThemeToIframe());
    }

    private sendThemeToIframe() {
        const iframeWin = this.idTableIframe?.nativeElement?.contentWindow;
        if (this.tableIframeReady && iframeWin) {
            iframeWin.postMessage({
                type: TV_CMD.SET_THEME,
                payload: { theme: this.themeCS.theme.value },
            }, '*');
        }
    }

    ngOnDestroy() {
        window.removeEventListener('message', this.iframeMessageHandler);
        this.themeSubscription?.unsubscribe();
        if (this.isTableZoomed) this.exitTableZoom();
        // The response of the page shows the tab's response again (the panel of an IDE closes).
        releaseTabEditor(this.tab, 'editorResponse', this.editor, this.tab?.response);
    }

    // ── Monaco editor callback ────────────────────────────────────────────────

    editorGenerated(editor: MonacoEditorProxy) {
        const originalSetValue = editor.setValue.bind(editor);
        editor.setValue = (value: string) => {
            originalSetValue(value);
            // A new response starts at its first line : the scroll of a longer one before it would show only its end.
            editor.setScrollTop(0);
            // Push fresh data to the table viewer on every new response.
            // Empty-string calls come from clearResponse() — skip those.
            if (value && this.isTableView && this.tableIframeReady) {
                // tab.axiosResponse is already updated by the time setValue is called,
                // but use setTimeout(0) to let any remaining synchronous updates settle.
                setTimeout(() => this.sendConfigToIframe(), 0);
            }
            // The status and the time of the response above it are the ones of this response.
            this.cd.markForCheck();
        };
        holdTabEditor(this.tab, 'editorResponse', editor, this.editor);
        this.editor = editor;
        // Coming back from the table view builds a new editor : it shows the response the tab already has.
        if (this.tab.response) originalSetValue(this.tab.response);
    }

    /** The status of the answer : the statusCode of a JSON answer, else the HTTP status (an HTML page, a file ...). */
    statusCode(tab: IAPIListTab): string {
        const res = tab?.axiosResponse;
        return (res?.data?.statusCode || res?.status || '').toString();
    }

    // ── Response actions ──────────────────────────────────────────────────────

    clearResponse(tab: IAPIListTab) {
        if (tab.editorResponse) tab.editorResponse.setValue(tab.response = '');
        if (tab.editorLogs) tab.editorLogs.setValue(tab.log = '');
        // Clear the table viewer grid if it's active and ready
        const iframeWin = this.idTableIframe?.nativeElement?.contentWindow;
        if (this.isTableView && this.tableIframeReady && iframeWin) {
            iframeWin.postMessage({ type: TV_CMD.CLEAR }, '*');
        }
    }

    async copyToClipboard(tab: IAPIListTab, mode: 'res' | 'log') {
        if (!this.tab.response.length) return;
        if (mode === 'res') await navigator.clipboard.writeText(tab.editorResponse.getValue());
        else if (mode === 'log') await navigator.clipboard.writeText(tab.editorLogs.getValue());
        this.notificationS.showSuccess('Copied.');
    }

    downloadResponse(tab: IAPIListTab, mode: 'res' | 'log') {
        if (!this.tab.response.length) return;
        const data = tab.editorResponse.getValue();
        if (mode === 'res') {
            if (tab.responseContentType === EContentType.TEXT) this.generalS.downloadFile(data, tab.api.name + '.txt');
            else if (tab.responseContentType === EContentType.JSON) this.generalS.downloadFile(data, tab.api.name + '.json');
            else if (tab.responseContentType === EContentType.XML) this.generalS.downloadFile(data, tab.api.name + '.xml');
            else if (tab.responseContentType === EContentType.YAML) this.generalS.downloadFile(data, tab.api.name + '.yaml');
            else this.generalS.downloadFile(data, tab.api.name + '.txt');
        } else if (mode === 'log') {
            this.generalS.downloadFile(data, tab.api.name + '.txt');
        }
    }

    /**
     * The model of the selected JSON ; with nothing selected, of the data of the answer (its first row when it is a
     * list), which is the model a client needs. A selection which is not a JSON object falls back to an example.
     */
    async copyInterface(tab: IAPIListTab) {
        if (!this.tab.response.length) return;
        const selection = (this.monacoS.getSelectedText(tab.editorResponse) || '').trim();
        let json: any;
        try {
            json = JSON.parse(selection || tab.editorResponse.getValue());
            if (!selection && json && typeof json === 'object' && !Array.isArray(json) && 'data' in json) json = json.data;
            if (Array.isArray(json)) json = json[0];
            if (!json || typeof json !== 'object') throw new Error('Not a JSON object.');
        } catch (e) {
            json = { property1: 'value1' };
            this.notificationS.showInfo('Please select valid JSON object. Taking some initial value.');
        }
        this.pojoGenC.showModal(json, tab.api.collectionName);
    }

    async wrapContent(tab: IAPIListTab) {
        if (!tab?.editorResponse) return;
        let wordWrapSetting = localStorage.getItem(ELocalStorage.MONACO_WORD_WRAP_RESPONSE_EDITOR) || 'on';
        wordWrapSetting = wordWrapSetting === 'on' ? 'off' : 'on';
        localStorage.setItem(ELocalStorage.MONACO_WORD_WRAP_RESPONSE_EDITOR, wordWrapSetting);
        tab.editorResponse.updateOptions({
            wordWrap: wordWrapSetting as any,
            wrappingIndent: 'indent',
        });
    }

    // ── Table view ────────────────────────────────────────────────────────────

    toggleTableView() {
        this.isTableView = !this.isTableView;

        if (this.isTableView) {
            // Reset ready flag: each *ngIf toggle creates a fresh iframe.
            this.tableIframeReady = false;
            this.cd.detectChanges();
            // sendConfigToIframe() is called from the TV_READY handler once the iframe boots.
        } else {
            if (this.isTableZoomed) this.exitTableZoom();
            this.tableIframeReady = false;
            this.cd.detectChanges();
        }
    }

    toggleTableZoom() {
        this.isTableZoomed ? this.exitTableZoom() : this.enterTableZoom();
        this.cd.detectChanges();
    }

    @HostListener('document:keydown.escape')
    onEscapeKey() {
        if (this.isTableZoomed) this.exitTableZoom();
    }

    private enterTableZoom() {
        this.originalBodyOverflow = document.body.style.overflow;
        document.body.style.overflow = 'hidden';
        this.isTableZoomed = true;
    }

    private exitTableZoom() {
        document.body.style.overflow = this.originalBodyOverflow;
        this.isTableZoomed = false;
    }

    // ── Iframe messaging ──────────────────────────────────────────────────────

    private setupIframeMessageListener() {
        this.iframeMessageHandler = (event: MessageEvent) => {
            const iframeWin = this.idTableIframe?.nativeElement?.contentWindow;

            // Only handle messages from our specific iframe
            if (iframeWin && event.source !== iframeWin) return;
            // Also accept when iframe not yet in ViewChild (first READY before ref resolves)
            if (!iframeWin && event.data?.type !== TV_CMD.READY) return;

            const msg = event.data;
            if (!msg?.type) return;

            switch (msg.type) {
            case TV_CMD.READY:
                this.tableIframeReady = true;
                this.sendThemeToIframe();
                if (this.isTableView) {
                    // Small delay ensures the iframe's AG Grid is fully initialised.
                    setTimeout(() => this.sendConfigToIframe(), 80);
                }
                this.ngZone.run(() => this.cd.detectChanges());
                break;

            case TV_CMD.DATA_LOADED:
                this.ngZone.run(() => this.cd.detectChanges());
                break;

            case TV_CMD.ROW_UPDATED:
                if (msg.payload?.errors?.length === 0) {
                    this.ngZone.run(() => {
                        this.notificationS.showSuccess(`${msg.payload.count} row(s) updated.`);
                    });
                } else if (msg.payload?.errors?.length > 0) {
                    this.ngZone.run(() => {
                        this.notificationS.showError(msg.payload.errors[0]);
                    });
                }
                break;

            case TV_CMD.ERROR:
                this.ngZone.run(() => {
                    this.notificationS.showError(msg.payload?.message || 'Table viewer error.');
                });
                break;
            }
        };
        window.addEventListener('message', this.iframeMessageHandler);
    }

    /**
     * Builds the init payload from the current tab's API config + response data
     * and sends it to the iframe.
     *
     * Inline editing (save via update-by-id) is ONLY enabled for Instance APIs
     * (EAPICategory.INSTANCES) which expose the standard schema/gen CRUD endpoints.
     */
    private sendConfigToIframe() {
        if (!this.tab) return;

        const api = this.tab.api;
        const axiosRes = this.tab.axiosResponse;

        // Extract the data array (API Maker envelope: { statusCode, data })
        let responseData: any = null;
        if (axiosRes?.data !== undefined) {
            const body = axiosRes.data;
            responseData = body?.data !== undefined ? body.data : body;
        }

        // Build auth/header map for update calls.
        // Start with the actual headers Axios sent on the GET request so that
        // auth tokens etc. are forwarded to update-by-id as well.
        // Static API headers (api.headers) are merged last so they take precedence.
        const headers: Record<string, string> = {};
        const sentHeaders = axiosRes?.config?.headers;
        if (sentHeaders) {
            Object.entries(sentHeaders).forEach(([k, v]) => {
                if (k && v != null) headers[k] = String(v);
            });
        }
        if (api?.headers?.length) {
            api.headers
                .filter((h: any) => h.key && h.value && h.enabled !== false)
                .forEach((h: any) => { headers[h.key] = h.value; });
        }

        // ── Instance API detection ──────────────────────────────────────────
        // Only INSTANCES category (schema / gen collection APIs) support update-by-id.
        const isInstanceApi = this.tab.apiCategory?.id === EAPICategory.INSTANCES;

        // ── Non-MongoDB restriction ─────────────────────────────────────────
        // MongoDB always has _id so no explicit primary key is needed.
        // For non-MongoDB, an explicit schemaPrimaryKey must be set in the schema.
        // If the instance type is unknown (tab.instance not set), treat as MongoDB.
        const instanceType = this.tab.instance?.type;
        const isMongoDb = !instanceType || instanceType === EInstanceType.MONGO_DB;
        let hasSchemaPrimaryKey = !!this.tab.api.schemaPrimaryKey;
        let keyField: string | null = this.tab.api.schemaPrimaryKey;
        if (isMongoDb && !hasSchemaPrimaryKey) {
            keyField = '_id';
            hasSchemaPrimaryKey = true;
        }

        // ── Update URL construction ─────────────────────────────────────────
        // Inline editing is enabled only when the actual request URL matches one of:
        //   /api/schema/admin/{db}/{col}
        //   /api/schema/admin/{db}/{col}/(stream|query|query-stream)
        //   /api/gen/admin/{db}/{col}
        //   /api/gen/admin/{db}/{col}/(stream|query|query-stream)
        // Group 1 captures the collection base; anything after (suffix / query string) is ignored.
        const EDITABLE_URL_RE = /^(https?:\/\/.+?\/api\/(?:schema|gen)\/[^/?]+\/[^/?]+\/[^/?]+\/[^/?]+)(?:\/(?:query-stream|stream|query))?(?:[/?].*)?$/;
        let updateUrl: string | null = null;
        let isEditable = false;
        if (isInstanceApi && hasSchemaPrimaryKey) {
            const requestUrl = axiosRes?.config?.url || api?.url || '';
            const m = EDITABLE_URL_RE.exec(requestUrl);
            if (m) {
                isEditable = true;
                updateUrl = `${m[1]}/update-by-id/{id}`;
            }
        }

        const payload = {
            // Data is always pushed from Angular — no fetch inside iframe
            data: responseData,

            // Editing/save is only allowed for instance (schema/gen) APIs
            isEditable,

            // Update endpoint — null means read-only grid
            updateUrl,
            updateMethod: 'PUT',
            headers,

            // Key field: null → auto-detect inside iframe (_id → id → guid → uuid).
            // For non-MongoDB with a schema the primary key is passed explicitly.
            keyField,
        };

        const iframeWin = this.idTableIframe?.nativeElement?.contentWindow;
        if (iframeWin) {
            iframeWin.postMessage({
                type: TV_CMD.INIT,
                payload,
            }, '*');
        }
    }
}
