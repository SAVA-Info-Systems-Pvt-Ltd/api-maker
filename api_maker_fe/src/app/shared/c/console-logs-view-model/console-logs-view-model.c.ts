import { ChangeDetectionStrategy, ChangeDetectorRef, Component, OnDestroy, OnInit } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';
import { ISubscription } from 'rxjs-compat/Subscription';
import { AuthCS } from '../../../../../common/app/services/auth-c.s';
import { NotificationCS } from '../../../../../common/app/services/notification-c.s';
import { EMonacoLanguage } from '../../../enums/shared/EMonacoLanguage';
import { EUserType } from '../../../enums/shared/EUserType';
import { InstanceS } from '../../../services/models/instance.s';
import { ELocalStorage } from '../../../../../common/app/enums/ELocalStorage';
import { editor } from '../../../../types/monaco/monaco';
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';

@Component({
    selector: 'app-console-logs-view-model',
    templateUrl: './console-logs-view-model.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
    styles: [`
    /* Header becomes a flex row: title on the left, control cluster on the right. */
    .logs-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        flex-wrap: nowrap;
    }
    .logs-toolbar {
        display: flex;
        align-items: center;
        gap: 10px;
        flex-wrap: nowrap;
        margin-right: 2rem; /* leave room for the corner close button */
    }

    /* Auto-refresh pill */
    .auto-refresh-bar {
        display: inline-flex;
        align-items: center;
        gap: 8px;
        padding: 4px 10px;
        border-radius: 8px;
        background-color: var(--am-slate-12);
        border: 1px solid rgba(var(--am-blue-66-rgb), .18);
    }
    .auto-refresh-bar > i { font-size: 0.9rem; opacity: 0.9; }
    .auto-refresh-bar label {
        color: var(--am-slate-74);
        font-weight: 500;
        margin: 0;
        font-size: 0.82rem;
        white-space: nowrap;
    }
    .auto-refresh-bar .interval-input {
        width: 58px;
        background-color: var(--am-slate-10);
        border: 1px solid rgba(var(--am-blue-66-rgb), .3);
        color: var(--am-slate-86);
        border-radius: 6px;
        padding: 2px 8px;
        font-size: 0.85rem;
        text-align: center;
    }
    .auto-refresh-bar .interval-input:focus { outline: none; border-color: var(--am-blue-66); }
    .auto-refresh-bar .interval-input::-webkit-outer-spin-button,
    .auto-refresh-bar .interval-input::-webkit-inner-spin-button { -webkit-appearance: none; margin: 0; }
    .auto-refresh-bar .interval-input { -moz-appearance: textfield; }

    /* On/off state chip — red when off, green when on. */
    .auto-state {
        font-size: 0.78rem;
        white-space: nowrap;
        color: var(--am-slate-51);
    }
    .auto-state i { font-size: 0.55rem; vertical-align: middle; color: var(--am-red-65); margin-right: 2px; }
    .auto-state.on { color: var(--am-lime-62); }
    .auto-state.on i { color: var(--am-green-58); }

    /* Icon-button group (refresh / clear) */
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

    /* ════════════════════ LIGHT THEME ════════════════════ */
    :host-context(html.LIGHT) .auto-refresh-bar,
    :host-context(html.LIGHT) .ctl-group {
        background-color: var(--am-slate-100);
        border-color: rgba(var(--am-blue-35-rgb), .16);
    }
    :host-context(html.LIGHT) .auto-refresh-bar label { color: var(--am-slate-43); }
    :host-context(html.LIGHT) .auto-refresh-bar .interval-input {
        background-color: var(--am-slate-95);
        border-color: rgba(var(--am-blue-35-rgb), .22);
        color: var(--am-slate-21);
    }
    :host-context(html.LIGHT) .auto-refresh-bar .interval-input:focus { border-color: var(--am-blue-35); }
    :host-context(html.LIGHT) .ctl-icon:hover:not(:disabled) { background-color: rgba(var(--am-blue-35-rgb), .08); }
    `],
})
export class ConsoleLogsViewModelC implements OnInit, OnDestroy {
    loading = { form: false };
    subscriptions: ISubscription[] = [];
    refreshTime: number = null;
    interval: any;

    editorConsoleLogs: MonacoEditorProxy;
    editorOptionsConsoleLogs: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        language: EMonacoLanguage.plaintext,
        contextmenu: false,
    };

    constructor(
        private generalS: GeneralCS,
        private ns: NotificationCS,
        private instanceS: InstanceS,
        public authCS: AuthCS<any>,
        public cd: ChangeDetectorRef,
    ) {
    }

    async ngOnInit() {
        setTimeout(() => {
            this.loadConsoleLogsView();
        }, 5000);
    }

    async inputBlur() {
        if (!this.refreshTime) {
            clearInterval(this.interval);
            this.interval = null;
            this.refreshTime = null;
            localStorage.removeItem(ELocalStorage.CONSOLE_LOG_REFRESH_TIME);
            this.cd.detectChanges();
            return;
        }
        if (this.refreshTime < 5) {
            this.refreshTime = Number(localStorage.getItem(ELocalStorage.CONSOLE_LOG_REFRESH_TIME)) || null;
            this.cd.detectChanges();
            return this.ns.showError('Refresh interval should be >= 5');
        }
        clearInterval(this.interval);
        localStorage.setItem(ELocalStorage.CONSOLE_LOG_REFRESH_TIME, this.refreshTime.toString());
        this.interval = setInterval(async () => {
            await this.loadConsoleLogsView();
        }, Number(this.refreshTime) * 1000);
        this.cd.detectChanges();
    }

    async loadConsoleLogsView() {
        if (!this.editorConsoleLogs) return;
        const userType = this.authCS.getUserType();
        if (userType === EUserType.ROOT) return;
        try {
            this.loading.form = true;
            const res = <any>await this.instanceS.getConsoleLogs();
            if (res) this.editorConsoleLogs.setValue(res.data || '');
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to load console logs.');
        }
        this.cd.detectChanges();
    }

    async showModal() {
        $(`#consoleLogsView`).modal('show');
        const localStorageValue = localStorage.getItem(ELocalStorage.CONSOLE_LOG_REFRESH_TIME);
        const localStorageNum = Number(localStorageValue);
        if (!isNaN(localStorageNum)) {
            this.refreshTime = localStorageNum || null;
        } else {
            this.refreshTime = null;
        }
        await this.loadConsoleLogsView();
        if (this.refreshTime) await this.inputBlur();
    }

    hideModal() {
        clearInterval(this.interval);
        this.interval = null;
        $(`#consoleLogsView`).modal('hide');
    }

    async editorGenerated(editor) {
        this.editorConsoleLogs = editor;
    }

    async refreshConsoleLogs() {
        await this.loadConsoleLogsView();
    }

    async clearAllConsoleLogs() {
        try {
            this.loading.form = true;
            const res = await this.instanceS.clearConsoleLogs();
            if (res && this.editorConsoleLogs) this.editorConsoleLogs.setValue('');
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to clear all console logs.');
        }
        this.cd.detectChanges();
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
