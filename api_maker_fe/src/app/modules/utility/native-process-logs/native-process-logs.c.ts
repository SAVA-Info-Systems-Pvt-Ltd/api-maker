import { Component, OnDestroy, OnInit } from '@angular/core';
import { NotificationCS } from '../../../../../common/app/services/notification-c.s';
import { IAPIResponse } from '../../../../assets/schema-types/types';
import { IItemInterface } from '../../../interfaces/shared/IItemInterface';
import { InstanceS } from '../../../services/models/instance.s';

import { editor } from '../../../../types/monaco/monaco';
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';
import { GeneralCS } from 'common/app/services/general-c.s';

declare const _: any;

@Component({
    selector: 'app-native-process-logs',
    templateUrl: './native-process-logs.c.html',
    styles: [`
        /* Brand navy surface + brand-blue hairline (was flat grey #3F3F3F / #4b4a4a). */
        table {
            background-color: var(--am-slate-12);
        }
        td {
            border-color: rgba(var(--am-blue-66-rgb), .22) !important;
            padding: 10px;
        }
        :host-context(html.LIGHT) table { background-color: var(--am-slate-100); }
        :host-context(html.LIGHT) td { border-color: rgba(var(--am-blue-35-rgb), .18) !important; }

        /* ════════════════════ Toolbar layout (single horizontal row) ════════════════════ */
        .log-toolbar {
            display: flex;
            align-items: center;
            gap: 10px;
            flex-wrap: nowrap;
        }
        .server-select {
            flex: 0 0 280px;
            max-width: 280px;
        }
        /* Match the dropdown's height to the control pills so the row reads as one line. */
        .server-select ::ng-deep .p-dropdown {
            height: 34px;
            display: flex;
            align-items: center;
        }
        .clear-all {
            margin-left: auto; /* push to the far right */
            flex: 0 0 auto;
            white-space: nowrap;
        }

        /* Controls cluster — stays on one line, centered with the dropdown. */
        .toolbar-controls {
            display: flex;
            align-items: center;
            gap: 10px;
            flex-wrap: nowrap;
        }

        /* Icon-button group (reload / clear) — matching pill so it reads as one cluster. */
        .ctl-group {
            display: inline-flex;
            align-items: center;
            gap: 2px;
            padding: 2px 4px;
            border-radius: 8px;
            background-color: var(--am-slate-12);
            border: 1px solid rgba(var(--am-blue-66-rgb), .18);
        }
        .ctl-icon {
            background-color: transparent;
            border: none;
            border-radius: 6px;
            padding: 4px 9px;
            line-height: 1;
        }
        .ctl-icon:hover:not(:disabled) { background-color: rgba(var(--am-blue-66-rgb), .12); }
        .ctl-icon:disabled { opacity: 0.5; }

        /* ════════════════════ Auto-reload control pill ════════════════════ */
        .auto-reload-bar {
            display: inline-flex;
            align-items: center;
            gap: 8px;
            padding: 4px 10px;
            border-radius: 8px;
            background-color: var(--am-slate-12);
            border: 1px solid rgba(var(--am-blue-66-rgb), .18);
            vertical-align: middle;
        }
        .auto-reload-bar > i { font-size: 0.9rem; opacity: 0.9; }
        .auto-reload-bar label {
            color: var(--am-slate-74);
            font-weight: 500;
            margin: 0;
            font-size: 0.82rem;
            white-space: nowrap;
        }
        .auto-reload-bar .interval-input {
            width: 58px;
            background-color: var(--am-slate-10);
            border: 1px solid rgba(var(--am-blue-66-rgb), .3);
            color: var(--am-slate-86);
            border-radius: 6px;
            padding: 2px 8px;
            font-size: 0.85rem;
            text-align: center;
        }
        .auto-reload-bar .interval-input:focus { outline: none; border-color: var(--am-blue-66); }
        /* Hide number spinners for a cleaner look. */
        .auto-reload-bar .interval-input::-webkit-outer-spin-button,
        .auto-reload-bar .interval-input::-webkit-inner-spin-button { -webkit-appearance: none; margin: 0; }
        .auto-reload-bar .interval-input { -moz-appearance: textfield; }
        .auto-reload-bar .auto-toggle {
            display: inline-flex;
            align-items: center;
            gap: 5px;
            white-space: nowrap;
        }

        .last-updated {
            color: var(--am-slate-51);
            font-size: 0.78rem;
            white-space: nowrap;
        }

        /* Says out loud that the editor holds the tail only, so a missing older line is never a mystery. */
        .tail-notice {
            color: var(--am-orange-61);
            font-size: 0.78rem;
            white-space: nowrap;
            cursor: help;
        }

        /* ════════════════════ LIGHT THEME ════════════════════ */
        :host-context(html.LIGHT) .ctl-group {
            background-color: var(--am-slate-100);
            border-color: rgba(var(--am-blue-35-rgb), .16);
        }
        :host-context(html.LIGHT) .ctl-icon:hover:not(:disabled) { background-color: rgba(var(--am-blue-35-rgb), .08); }
        :host-context(html.LIGHT) .auto-reload-bar {
            background-color: var(--am-slate-100);
            border-color: rgba(var(--am-blue-35-rgb), .16);
        }
        :host-context(html.LIGHT) .auto-reload-bar label { color: var(--am-slate-43); }
        :host-context(html.LIGHT) .auto-reload-bar .interval-input {
            background-color: var(--am-slate-95);
            border-color: rgba(var(--am-blue-35-rgb), .22);
            color: var(--am-slate-21);
        }
        :host-context(html.LIGHT) .auto-reload-bar .interval-input:focus { border-color: var(--am-blue-35); }
        :host-context(html.LIGHT) .last-updated { color: var(--am-slate-59); }
        :host-context(html.LIGHT) .tail-notice { color: var(--am-amber-35); }
    `],
})
export class NativeProcessLogsC implements OnInit, OnDestroy {
    servers: IItemInterface[] = [];
    selectedServer: string = null;
    loading = {
        grid: false,
        download: false,
    };

    editor: MonacoEditorProxy;
    logsText = '';

    /**
     * The viewer only ever loads the tail. Log files grow without bound and asking for the whole file
     * is what made this page hang; the Download button streams the complete file from the server instead.
     */
    readonly MAX_LINES = 100000;
    logsTruncated = false;
    logsTotalBytes = 0;
    logsReturnedBytes = 0;

    // ── Auto-reload ─────────────────────────────────────────────────────────
    readonly MIN_INTERVAL_SEC = 5;
    autoReload = false;
    intervalSec = 5;
    lastUpdated: number = null;
    private reloadTimer: any = null;
    private silentBusy = false; // guards overlapping silent ticks

    editorReady: Promise<void>;
    private editorReadyResolver: (() => void) | null = null;

    editorOptionsLogs: IStandaloneEditorConstructionOptions = {
        readOnly: false,
        language: 'plaintext',
        contextmenu: false,
    };

    constructor(
        private instanceS: InstanceS,
        private ns: NotificationCS,
        public generalS: GeneralCS,
    ) {
        this.editorReady = new Promise((resolve) => {
            this.editorReadyResolver = resolve;
        });
    }

    async ngOnInit() {
        this.generalS.setNewTitle('Native Process Logs');
        await this.loadAllServers();
        if (this.servers && this.servers.length) {
            this.selectedServer = this.servers[0]._id;
        }
    }

    async clearAllLogs() {
        try {
            (await this.instanceS.clearServerLogs(null).toPromise()).data;
            this.getLogsOfOneServer().then();
            this.ns.showSuccess('All native process log files are cleared from all servers.');
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to clear server logs.');
        }
    }

    async clearLogsOfOneServer() {
        try {
            (await this.instanceS.clearServerLogs(this.selectedServer).toPromise()).data;
            this.getLogsOfOneServer().then();
            this.ns.showSuccess(`Native process log file is cleared from ${this.selectedServer}.`);
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to clear server logs.');
        }
    }

    /**
     * @param silent  Auto-reload tick: no spinner, follow the log tail (scroll to newest),
     *                stay quiet on transient errors. Manual/dropdown load: false.
     */
    async getLogsOfOneServer(silent = false) {
        if (!this.selectedServer) {
            return;
        }

        if (!silent) this.loading.grid = true;

        try {
            const logResp: IProcessBasedCodeExecution[] = <any>(await this.instanceS.getAllNativeProcessLogs(this.selectedServer, this.MAX_LINES).toPromise()).data;
            this.logsText = logResp?.[0]?.nativeProcessLogsText || '';
            this.logsTruncated = !!logResp?.[0]?.nativeProcessLogsTruncated;
            this.logsTotalBytes = logResp?.[0]?.nativeProcessLogsTotalBytes || 0;
            this.logsReturnedBytes = logResp?.[0]?.nativeProcessLogsReturnedBytes || 0;
            await this.waitForEditor();
            this.updateEditorLogs();
            this.lastUpdated = new Date().getTime();
            // On a silent auto-reload, follow the tail so newest logs stay in view.
            // (The Monaco proxy can't read the current scroll, so we always tail on auto.)
            if (silent && this.editor?.setScrollTop) this.editor.setScrollTop(Number.MAX_SAFE_INTEGER);
        } catch (e) {
            if (!silent) this.ns.showErrorFromResponse(e.error || e, 'Unable to load logs.');
        }
        if (!silent) this.loading.grid = false;
    }

    /**
     * Hands the whole log file to the browser as a normal download : a plain authorized API call that
     * comes back as a blob, which is then saved through a temporary link. Nothing goes through Monaco.
     */
    async downloadLogsOfOneServer() {
        if (!this.selectedServer || this.loading.download) {
            return;
        }

        this.loading.download = true;
        try {
            const resp = await this.instanceS.downloadNativeProcessLogs(this.selectedServer).toPromise();
            // The server names the file : it carries the serverId and the moment of the download.
            const fileName = resp.headers.get('content-filename') || `native-process-logs-${this.selectedServer}.log`;

            const url = URL.createObjectURL(resp.body);
            const link = document.createElement('a');
            link.href = url;
            link.download = fileName;
            link.click();
            URL.revokeObjectURL(url);

            this.ns.showSuccess('Log file downloaded.');
        } catch (e) {
            // The response is a blob, so a failure arrives as a blob as well : read the JSON envelope
            // back out of it, otherwise the notification would have nothing to show.
            let error = e?.error;
            if (error instanceof Blob) {
                try {
                    error = JSON.parse(await error.text());
                } catch (parseError) {
                    error = e;
                }
            }
            this.ns.showErrorFromResponse(error || e, 'Unable to download the logs.');
        }
        this.loading.download = false;
    }

    /** Human readable size for the "showing the last N lines of X" hint in the toolbar. */
    formatBytes(bytes: number): string {
        if (!bytes || bytes < 0) return '0 B';
        const units = ['B', 'KB', 'MB', 'GB', 'TB'];
        let value = bytes;
        let unitIndex = 0;
        while (value >= 1024 && unitIndex < units.length - 1) {
            value = value / 1024;
            unitIndex++;
        }
        return `${unitIndex === 0 ? value : value.toFixed(1)} ${units[unitIndex]}`;
    }

    // ── Auto-reload controls ─────────────────────────────────────────────────
    toggleAutoReload() {
        this.autoReload = !this.autoReload;
        if (this.autoReload) this.startAutoReload();
        else this.stopAutoReload();
    }

    /** Clamp to the 5s minimum and, if running, restart the timer with the new period. */
    onIntervalChange() {
        if (this.intervalSec == null || isNaN(this.intervalSec) || this.intervalSec < this.MIN_INTERVAL_SEC) {
            this.intervalSec = this.MIN_INTERVAL_SEC;
        }
        if (this.autoReload) this.startAutoReload();
    }

    private startAutoReload() {
        this.stopAutoReload();
        this.reloadTimer = setInterval(() => {
            // Silent tick: no spinner. Skip if a previous request is still in flight or no server selected.
            if (!this.silentBusy && this.selectedServer) {
                this.silentBusy = true;
                this.getLogsOfOneServer(true).finally(() => { this.silentBusy = false; });
            }
        }, Math.max(this.intervalSec, this.MIN_INTERVAL_SEC) * 1000);
    }

    private stopAutoReload() {
        if (this.reloadTimer) {
            clearInterval(this.reloadTimer);
            this.reloadTimer = null;
        }
    }

    private async waitForEditor() {
        if (this.editor) {
            return;
        }
        await this.editorReady;
    }

    private updateEditorLogs() {
        if (!this.editor) {
            return;
        }

        this.editor.setValue(this.logsText || '');
    }

    async loadAllServers() {
        this.loading.grid = true;
        this.servers = [];

        try {
            this.servers = <any>(await this.instanceS.getAllConnectedServers().toPromise()).data;
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to load server list.');
        }
        this.loading.grid = false;
    }

    editorGenerated(editor: MonacoEditorProxy) {
        this.editor = editor;
        if (this.editorReadyResolver) {
            this.editorReadyResolver();
            this.editorReadyResolver = null;
        }
        this.updateEditorLogs();
    }

    ngOnDestroy(): void {
        this.stopAutoReload();
    }
}

export interface IProcessBasedCodeExecution {
    userId?: string;
    operationType: EProcessBasedCodeExecutionType;
    error?: any;

    processId?: string;
    serverId?: string;

    // d2 install
    d2InstallOutput?: IAPIResponse<any>;

    // native process logs — only the tail of the file, see nativeProcessLogsTruncated.
    nativeProcessLogsText?: string;
    nativeProcessLogsMaxLines?: number;
    nativeProcessLogsTotalBytes?: number; // size of the whole log file on that server.
    nativeProcessLogsReturnedBytes?: number; // how much of it came back in nativeProcessLogsText.
    nativeProcessLogsTruncated?: boolean; // true when older lines were left out.
}

export enum EProcessBasedCodeExecutionType {
    INSTALL_D2_LIBRARY = 'INSTALL_D2_LIBRARY',
    SHARE_NATIVE_PROCESS_LOGS = 'SHARE_NATIVE_PROCESS_LOGS',
}
