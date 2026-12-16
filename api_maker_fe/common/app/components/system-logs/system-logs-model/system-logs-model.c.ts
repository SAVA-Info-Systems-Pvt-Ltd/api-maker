import { ChangeDetectionStrategy, ChangeDetectorRef, Component, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';
import { ISubscription } from 'rxjs-compat/Subscription';
import { ConstantsCS } from '../../../services/constants-c.s';
import { FEStoreCS } from '../../../services/fe-store-c.s';
import { SystemLogsListC } from '../system-logs-list/system-logs-list.c';
import { EventCenterCS } from '../../../services/event-center-c.s';
import { IAmSystemLog } from '../../../interfaces/shared/models/IAmSystemLog';
import { NotificationCS } from '../../../services/notification-c.s';
import { editor } from '../../../../../src/types/monaco/monaco';
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { MonacoEditorProxy } from '../../../interfaces/shared/MonacoEditorProxy';
import { systemLogLook, systemLogPreview } from '../system-log-look';
import { SYSTEM_LOGS_TOKENS } from '../system-logs.styles';
declare let moment: any;

@Component({
    selector: 'app-system-logs-model',
    templateUrl: './system-logs-model.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
    styles: [SYSTEM_LOGS_TOKENS, `
        .sl-header { gap: 12px; min-height: 46px; }
        .sl-title { display: flex; align-items: center; gap: 10px; min-width: 0; flex: 1 1 auto; }
        .sl-title-icon { flex: 0 0 auto; width: 28px; height: 28px; border-radius: 8px; display: inline-flex; align-items: center; justify-content: center; background-image: var(--am-grad-brand); color: var(--content-on-brand); font-size: 13px; box-shadow: 0 2px 8px rgba(var(--am-blue-35-rgb), .35); }
        .sl-title-text { font-weight: 700; white-space: nowrap; color: var(--content-primary); }
        .sl-title-sub { font-size: 12px; font-weight: 500; color: var(--content-tertiary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
        .sl-body { padding: 0 !important; display: flex; height: calc(100vh - 116px); min-height: 0; }
        .sl-left { flex: 0 0 380px; min-width: 0; border-right: 1px solid var(--sl-hair); }
        .sl-viewer { flex: 1 1 auto; min-width: 0; display: flex; flex-direction: column; }
        .sl-viewer-head { display: flex; align-items: center; gap: 14px; padding: 10px 14px; border-bottom: 1px solid var(--sl-hair); background-image: var(--am-grad-brand-tint-08); }
        .sl-viewer-icon { flex: 0 0 auto; width: 40px; height: 40px; border-radius: 12px; display: inline-flex; align-items: center; justify-content: center; font-size: 19px; color: var(--sl-good); background: rgba(var(--sl-good-rgb), .12); border: 1px solid rgba(var(--sl-good-rgb), .3); }
        .sl-viewer-icon.ko { color: var(--sl-bad); background: rgba(var(--sl-bad-rgb), .12); border-color: rgba(var(--sl-bad-rgb), .32); }
        .sl-viewer-title { flex: 1 1 auto; min-width: 0; }
        .sl-viewer-name { display: flex; align-items: center; gap: 9px; }
        .sl-viewer-name b { font-size: 15px; color: var(--content-primary); white-space: nowrap; }
        .sl-viewer-meta { display: flex; flex-wrap: wrap; gap: 4px 16px; margin-top: 3px; font-size: 11.5px; color: var(--content-tertiary); font-variant-numeric: tabular-nums; }
        .sl-viewer-meta i { margin-right: 5px; font-size: 10.5px; opacity: .85; }
        .sl-tools { display: flex; align-items: center; gap: 6px; flex: 0 0 auto; }
        .sl-error { display: flex; align-items: flex-start; gap: 9px; margin: 10px 14px 0; padding: 9px 12px; border-radius: 9px; font-size: 12px; line-height: 1.5; color: var(--sl-bad); background: rgba(var(--sl-bad-rgb), .08); border: 1px solid rgba(var(--sl-bad-rgb), .3); }
        .sl-error i { margin-top: 3px; }
        .sl-error span { font-family: "JetBrains Mono", SFMono-Regular, Menlo, Monaco, Consolas, monospace; font-size: 11.5px; overflow-wrap: anywhere; display: -webkit-box; -webkit-line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; }
        .sl-editor { flex: 1 1 auto; min-height: 0; margin: 10px 14px 14px; border-radius: 10px; border: 1px solid var(--sl-hair); overflow: hidden; }
        .sl-nothing { flex: 1 1 auto; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 6px; padding: 30px; text-align: center; font-size: 12.5px; color: var(--content-tertiary); }
        .sl-nothing-icon { width: 64px; height: 64px; border-radius: 18px; display: inline-flex; align-items: center; justify-content: center; margin-bottom: 8px; font-size: 26px; color: var(--sl-info); background: rgba(var(--sl-info-rgb), .1); border: 1px solid rgba(var(--sl-info-rgb), .25); }
        .sl-nothing b { font-size: 15px; color: var(--content-primary); }
    `],
})
export class SystemLogsModelC implements OnInit, OnDestroy {
    @Input() projectType: string;
    @Input('hostAndPort') hostAndPort: string;
    @Input('modalId') modalId: string;

    loading = { form: false };
    subscriptions: ISubscription[] = [];

    editorSystemLogs: MonacoEditorProxy;
    editorOptionsSystemLogs: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        language: 'plaintext',
        contextmenu: false,
        wordWrap: 'off',
    };

    systemLog: IAmSystemLog;
    /** Which text of the log the editor shows, when it has both. */
    view: 'output' | 'error' = 'output';
    wrap = false;
    stats = {
        lines: 0,
        size: '',
    };

    /** The first message of a failure, above the editor. */
    errorLine = '';

    @ViewChild('systemLogsListC', { static: false }) systemLogsListC: SystemLogsListC;

    constructor(
        private feStoreCS: FEStoreCS,
        private generalS: GeneralCS,
        public constantsCS: ConstantsCS,
        private notificationS: NotificationCS,
        public eventCenterCS: EventCenterCS,
        public cd: ChangeDetectorRef) {
    }

    ngOnInit() {
        this.subscriptions.push(this.eventCenterCS.systemLogs.subscribe((systemLog: IAmSystemLog) => {
            this.systemLog = systemLog || null;
            if (systemLog) {
                // a failure opens on what went wrong when the log has both texts
                this.view = !systemLog.successOfImageBuild && systemLog.errorStr ? 'error' : 'output';
                this.errorLine = systemLog.successOfImageBuild ? '' : systemLogPreview('', systemLog.errorStr, false);
                this.updateEditorLogs();
            } else this.editorSystemLogs = null; // the editor goes with the log it showed
            this.cd.detectChanges();
        }));
    }

    isModalVisible = false;

    showModal(defaultSelect?: any) {
        this.isModalVisible = true;
        this.systemLogsListC.isModalVisible = true;

        if (defaultSelect) this.systemLogsListC.selectedFilter = defaultSelect;
        else this.systemLogsListC.selectedFilter = this.systemLogsListC.filterOptions[0];

        $(`#${this.modalId}`).modal('show');
        if (this.editorSystemLogs) this.editorSystemLogs.setValue('');
        this.systemLogsListC.loadGridDataApiCall().then();
    }

    hideModal() {
        $(`#${this.modalId}`).modal('hide');
        this.isModalVisible = false;
    }

    look(type: string) {
        return systemLogLook(type);
    }

    fromNow(date: Date | string): string {
        return date ? moment(date).fromNow() : '';
    }

    async editorGenerated(editor: MonacoEditorProxy) {
        this.editorSystemLogs = editor;
        this.updateEditorLogs();
    }

    /** The text the editor shows : the output, or the error when that is all there is or when it is picked. */
    private shownText(): string {
        if (!this.systemLog) return '';
        const { logStr, errorStr } = this.systemLog;
        if (this.view === 'error' && errorStr) return errorStr;
        return logStr || errorStr || '';
    }

    private updateEditorLogs() {
        const text = this.shownText();
        this.stats = {
            lines: text ? text.split('\n').length : 0,
            size: this.sizeOf(text),
        };
        if (!this.editorSystemLogs || !this.systemLog) return;
        this.editorSystemLogs.setValue(text);
    }

    private sizeOf(text: string): string {
        const bytes = new Blob([text || '']).size;
        if (bytes < 1024) return `${bytes} B`;
        if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
        return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
    }

    setView(view: 'output' | 'error') {
        this.view = view;
        this.updateEditorLogs();
    }

    toggleWrap() {
        this.wrap = !this.wrap;
        this.editorOptionsSystemLogs = {
            ...this.editorOptionsSystemLogs,
            wordWrap: this.wrap ? 'on' : 'off',
        };
    }

    downloadSystemLogs() {
        if (!this.systemLog) {
            return;
        }

        const element = document.createElement('a');
        element.setAttribute('href', 'data:text/plain;charset=utf-8,' + encodeURIComponent(this.shownText()));
        element.setAttribute('download', `${this.look(this.systemLog.systemLogType).file}-${moment(this.systemLog.createdAt).format('YYYY-MM-DD-HHmmss')}${this.view === 'error' ? '-error' : ''}.txt`);
        element.style.display = 'none';
        document.body.appendChild(element);
        element.click();
        document.body.removeChild(element);
    }

    async copySystemsLogs() {
        if (!this.systemLog) {
            return;
        }

        await navigator.clipboard.writeText(this.shownText());
        this.notificationS.showSuccess('Copied.');
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
