import { ChangeDetectionStrategy, ChangeDetectorRef, Component, HostListener } from '@angular/core';
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';
import { ConstantsCS } from 'common/app/services/constants-c.s';
import { GeneralCS } from 'common/app/services/general-c.s';
import { MonacoCS } from 'common/app/services/monaco-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { EContentType, EHeader } from '../../../../../../assets/schema-types/types';
import { editor } from '../../../../../../types/monaco/monaco';
import { EAPICategory } from '../../../../../enums/shared/EAPICategory';
import { ILog } from '../../../../../interfaces/shared/models/ILog';
import { LogS } from '../../../../../services/models/log.s';
import { categoryLabel, formatBytes, formatMs, methodClass, statusClassOf } from '../log-explorer.helpers';
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;

declare let moment: any;

type TDetailTab = 'overview' | 'request' | 'response' | 'logs';

/**
 * Slide-over detail of one event.
 *
 * Two things shape this component:
 *
 *  - **The heavy fields are only fetched here.** The table's rows never carry payloads, headers or
 *    console output; opening a row is what goes and gets them, for that one document.
 *  - **The panel is mounted once and then hidden, never destroyed.** Each Monaco editor is an iframe,
 *    so tearing the panel down on close would mean reloading three of them on every open. `mounted`
 *    keeps the first open lazy; after that the panel is kept in the DOM and moved off screen, and the
 *    tab bodies use `[hidden]` for the same reason.
 */
@Component({
    selector: 'app-log-detail',
    templateUrl: './log-detail.c.html',
    styleUrls: ['./log-detail.c.scss'],
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class LogDetailC {
    readonly categoryLabel = categoryLabel;
    readonly methodClass = methodClass;
    readonly statusClassOf = statusClassOf;
    readonly fmtBytes = formatBytes;
    readonly fmtMs = formatMs;

    /** False until the first open, so three Monaco iframes are not created with the page. */
    mounted = false;
    open = false;
    loading = false;
    errorMessage: string = null;

    /** What the table already knew, shown immediately while the full document loads. */
    row: ILog = null;
    log: ILog = null;

    activeTab: TDetailTab = 'overview';
    reqHeaders: { key: string, value: string }[] = [];
    resHeaders: { key: string, value: string }[] = [];

    /**
     * Whether the response body of this call was written to the log.
     *
     * The backend keeps the body only when the log profile has "Log Response" on for the item, and for a
     * failed call (`LogUtils.shouldSaveLog`); every other log is stored without a `resPayload`. It is read
     * from the document and not from the log profile : the profile says what happens to the next call, the
     * document what happened to this one. Without a body the tab shows a message instead of an empty editor.
     */
    responseSaved = false;

    editorQueryParams: MonacoEditorProxy;
    editorReqBody: MonacoEditorProxy;

    /**
     * The response editor, bound through a setter for the same reason as the console one below: the
     * language is chosen from the recorded content type while the iframe may not exist yet, and a
     * `setLanguage` against a missing proxy would leave an HTML or XML body highlighted as JSON.
     */
    private _editorResBody: MonacoEditorProxy;
    private pendingResLanguage: string = null;

    set editorResBody(editor: MonacoEditorProxy) {
        this._editorResBody = editor;
        if (editor && this.pendingResLanguage !== null) {
            this.monacoS.setLanguage(editor, this.pendingResLanguage);
            this.pendingResLanguage = null;
        }
    }

    get editorResBody(): MonacoEditorProxy {
        return this._editorResBody;
    }

    /**
     * The console editor, bound through a setter so its text survives a slow iframe.
     *
     * `setValueInEditor` retries for one second and then gives up. That is enough for the other three,
     * which are filled and then read only once someone clicks through to their tab, but not for this one:
     * it is the editor whose text is set while its iframe is still booting, and a cold Monaco iframe
     * regularly takes longer than a second to hand back its proxy. When it lost that race the console
     * output was dropped with no error — the panel just showed an empty editor.
     *
     * Holding the text in `pendingLogs` and writing it the moment the proxy arrives removes the race
     * instead of widening the window: the value is applied on the readiness signal, however late it is.
     */
    private _editorLogs: MonacoEditorProxy;
    private pendingLogs: string = null;

    set editorLogs(editor: MonacoEditorProxy) {
        this._editorLogs = editor;
        if (editor && this.pendingLogs !== null) {
            editor.setValue(this.pendingLogs);
            this.pendingLogs = null;
        }
    }

    get editorLogs(): MonacoEditorProxy {
        return this._editorLogs;
    }

    readonly editorOptionsJson = <IStandaloneEditorConstructionOptions>{
        readOnly: true,
        language: 'json',
        contextmenu: false,
        minimap: { enabled: false },
    };

    readonly editorOptionsText = <IStandaloneEditorConstructionOptions>{
        readOnly: true,
        language: 'plaintext',
        contextmenu: false,
        minimap: { enabled: false },
    };

    constructor(
        private logS: LogS,
        private monacoS: MonacoCS,
        private notificationS: NotificationCS,
        public generalCS: GeneralCS,
        public constantsCS: ConstantsCS,
        private cd: ChangeDetectorRef,
    ) {
    }

    /**
     * Builds the panel off screen without opening it.
     *
     * The page calls this once its first results are in: the four Monaco editors are iframes, and
     * loading them while someone is reading the table means the first row they open is instant rather
     * than waiting on an iframe boot.
     */
    preMount() {
        if (this.mounted) return;
        this.mounted = true;
        this.cd.detectChanges();
    }

    async show(row: ILog) {
        const wasMounted = this.mounted;
        this.mounted = true;
        this.row = row;
        // On the very first open the element does not exist yet, so setting `.open` in the same tick
        // would place it on screen with no transition to animate from.
        if (wasMounted) this.open = true;
        else {
            setTimeout(() => {
                this.open = true;
                this.cd.detectChanges();
            }, 0);
        }
        this.log = null;
        this.errorMessage = null;
        this.activeTab = 'overview';
        this.loading = true;
        // The tab bodies live inside an `*ngIf` on `loading`, so raising it destroys all four editor
        // iframes and every proxy held here goes stale — a `setValue` on one posts into a dead
        // `contentWindow` and is dropped without error. Dropping the references now is what makes
        // `fillPanels` take its pending branch and replay the text onto the rebuilt editors.
        this._editorLogs = null;
        this.pendingLogs = null;
        this._editorResBody = null;
        this.pendingResLanguage = null;
        this.editorQueryParams = null;
        this.editorReqBody = null;
        this.cd.detectChanges();

        try {
            const full = (await this.logS.explorerDetail(row._id)).data;
            this.log = full;
            this.fillPanels(full);
        } catch (e) {
            this.errorMessage = e?.error?.errors?.[0]?.message || e?.message || 'Unable to load this log.';
        } finally {
            this.loading = false;
            this.cd.detectChanges();
        }
    }

    hide() {
        this.open = false;
        this.cd.detectChanges();
    }

    @HostListener('document:keydown.escape')
    onEscape() {
        if (this.open) this.hide();
    }

    selectTab(tab: TDetailTab) {
        this.activeTab = tab;
        // Monaco only lays out correctly once its container has a size, and the tab bodies are hidden
        // rather than removed, so a newly shown editor is re-formatted on the next tick.
        setTimeout(() => this.formatEditorOf(tab), 0);
    }

    private formatEditorOf(tab: TDetailTab) {
        if (tab === 'request') {
            if (this.editorQueryParams) this.monacoS.formatDocument(this.editorQueryParams);
            if (this.editorReqBody) this.monacoS.formatDocument(this.editorReqBody);
        } else if (tab === 'response') {
            if (this.editorResBody) this.monacoS.formatDocument(this.editorResBody);
        }
        // The console tab is deliberately absent: its content is plain text with nothing to format, and
        // the editor re-measures itself when the tab becomes visible because `automaticLayout` is on.
    }

    private fillPanels(log: ILog) {
        this.reqHeaders = this.toHeaderRows(log?.reqHeaders);
        this.resHeaders = this.toHeaderRows(log?.resHeaders);

        // Indented here : the formatting of Monaco, run when a tab shows, comes too early for an editor still being
        // filled, and the text stayed on one line.
        this.generalCS.setValueInEditor<LogDetailC>(this, 'editorQueryParams', this.indented(log?.queryParams));
        this.generalCS.setValueInEditor<LogDetailC>(this, 'editorReqBody', this.indented(log?.reqPayload));

        // Written straight through the setter above rather than via `setValueInEditor`, so a console
        // editor that is not ready yet keeps the text instead of racing a one second timer for it.
        const logsText = `${log?.logs ?? ''}`;
        if (this._editorLogs) this._editorLogs.setValue(logsText);
        else this.pendingLogs = logsText;

        // No editor is rendered for a body which was not stored, so there is nothing to fill.
        this.responseSaved = log?.resPayload !== undefined && log?.resPayload !== null;
        if (!this.responseSaved) return;

        // The response is shown in whatever language it was actually served as, so an HTML or XML body
        // is readable rather than a wall of escaped JSON.
        const contentType: string = log?.resHeaders?.[EHeader.CONTENT_TYPE] || '';
        const isJson = !contentType || contentType.indexOf(EContentType.JSON) >= 0;
        const body = isJson ? this.indented(log?.resPayload) : `${log?.resPayload ?? ''}`;
        const language = this.languageOf(contentType);
        if (this._editorResBody) this.monacoS.setLanguage(this._editorResBody, language);
        else this.pendingResLanguage = language;
        this.generalCS.setValueInEditor<LogDetailC>(this, 'editorResBody', body === '""' ? '' : body);
    }

    /** JSON, or the text of JSON, indented ; any other text as it is. */
    private indented(value: unknown): string {
        if (value === undefined || value === null || value === '') return '';
        if (typeof value !== 'string') return JSON.stringify(value, null, 2);
        try {
            return JSON.stringify(JSON.parse(value), null, 2);
        } catch {
            return value;
        }
    }

    private languageOf(contentType: string): string {
        if (!contentType) return 'json';
        if (contentType.indexOf(EContentType.JSON) >= 0) return 'json';
        if (contentType.indexOf(EContentType.HTML) >= 0) return 'html';
        if (contentType.indexOf(EContentType.XML) >= 0) return 'xml';
        if (contentType.indexOf(EContentType.YAML) >= 0) return 'yaml';
        return 'plaintext';
    }

    private toHeaderRows(headers: any): { key: string, value: string }[] {
        if (!headers || typeof headers !== 'object') return [];
        return Object.keys(headers).map(key => ({
            key,
            value: typeof headers[key] === 'object' ? JSON.stringify(headers[key]) : `${headers[key]}`,
        }));
    }

    formatTime(value: any): string {
        if (!value) return '';
        return moment(value).format(this.constantsCS.DATETIME_FORMAT_USER_WITH_SECONDS);
    }

    async copy(value: string, what: string) {
        try {
            await navigator.clipboard.writeText(value || '');
            this.notificationS.showSuccess(`${what} copied.`);
        } catch (e) {
            this.notificationS.showError('Your browser refused clipboard access.');
        }
    }

    copyJson() {
        this.copy(JSON.stringify(this.log, null, 2), 'Log JSON');
    }

    /**
     * The call as a cURL command — the quickest way to reproduce a failure outside AM.
     *
     * Built from what was recorded, so it is best effort: the host is the node that served the call and
     * an authorization header is left in place, because a request without it does not reproduce
     * anything. Copy it to a terminal, not to a ticket.
     */
    copyAsCurl() {
        const log = this.log || this.row;
        if (!log) return;

        const method = (log.requestMethod || 'GET').toUpperCase();
        const base = (log.server || '').replace(/\/$/, '');
        const parts = [`curl -X ${method} '${base}${log.url || ''}'`];

        for (const header of this.reqHeaders) {
            if (['host', 'content-length', 'connection'].indexOf(header.key.toLowerCase()) >= 0) continue;
            parts.push(`  -H '${header.key}: ${header.value.replace(/'/g, `'\\''`)}'`);
        }
        if (log.reqPayload) parts.push(`  -d '${`${log.reqPayload}`.replace(/'/g, `'\\''`)}'`);

        this.copy(parts.join(' \\\n'), 'cURL command');
    }

    get errors() {
        return this.log?.apiErrors || [];
    }

    get warnings() {
        return this.log?.warnings || [];
    }

    /** What "Log Response" is switched on for in the log profile, in the words of the message. */
    get responseItemLabel(): string {
        const log = this.log;
        if (log?.category === EAPICategory.SCHEDULERS) return 'this scheduler';
        if (log?.category === EAPICategory.WEB_SOCKET_EVENT) return 'this WebSocket event';
        if (log?.eventName) return 'this event';
        return 'this API';
    }

    /** A scheduler run and a WebSocket delivery keep their response only through the setting, a failed API call always. */
    get failureKeepsResponse(): boolean {
        const category = this.log?.category;
        return category !== EAPICategory.SCHEDULERS && category !== EAPICategory.WEB_SOCKET_EVENT;
    }
}
