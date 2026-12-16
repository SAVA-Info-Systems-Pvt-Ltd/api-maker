import { ChangeDetectionStrategy, ChangeDetectorRef, Component, Input, OnDestroy, OnInit } from '@angular/core';
import { EAPICategory } from '../../enums/shared/EAPICategory';
import { IAPIListTab } from '../../interfaces/shared/pages/api-list/IAPIListTab';
import { NotificationCS } from '../../services/notification-c.s';
import { GeneralCS } from '../../services/general-c.s';
import { MonacoEditorProxy } from '../../interfaces/shared/MonacoEditorProxy';
import { holdTabEditor, releaseTabEditor } from '../response/tab-editors';

@Component({
    selector: 'app-logs',
    templateUrl: './logs.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class LogsC implements OnInit, OnDestroy {
    @Input('tab') set setTab(value) {
        if (!value) return;
        this.tab = value;
        // Logs shown twice (the page, the panel of its IDE) : the tab writes into the editor which came last.
        if (this.editor) holdTabEditor(this.tab, 'editorLogs', this.editor);
    };

    @Input() editorOptionsLogs;

    editor: MonacoEditorProxy;
    tab: IAPIListTab; // selected tab from tabsList
    EAPICategory = EAPICategory;

    constructor(private notificationS: NotificationCS,
                private generalS: GeneralCS,
                public cd: ChangeDetectorRef,
    ) {
    }

    ngOnInit() {
    }

    ngOnDestroy() {
        // The logs of the page show the tab's logs again (the panel of an IDE closes).
        releaseTabEditor(this.tab, 'editorLogs', this.editor, this.tab?.log);
    }

    clearResponse(tab: IAPIListTab) {
        if (tab.editorResponse) tab.editorResponse.setValue(tab.response = '');
        if (tab.editorLogs) tab.editorLogs.setValue(tab.log = '');
    }

    async copyToClipboard(tab: IAPIListTab, mode: 'res' | 'log') {
        if (!tab.log) return;
        if (mode === 'res') await navigator.clipboard.writeText(tab.editorResponse.getValue());
        else if (mode === 'log') await navigator.clipboard.writeText(tab.editorLogs.getValue());
        this.notificationS.showSuccess('Copied.');
    }

    downloadResponse(tab: IAPIListTab, mode: 'res' | 'log') {
        if (!tab.log) return;
        if (mode === 'res') {
            this.generalS.downloadFile(tab.editorResponse.getValue(), tab.api.name + '.json');
        } else if (mode === 'log') {
            this.generalS.downloadFile(tab.editorLogs.getValue(), tab.api.name + '.txt');
        }
    }

    editorGenerated(editor: MonacoEditorProxy) {
        const setValue = editor.setValue.bind(editor);
        editor.setValue = (value: string) => {
            setValue(value);
            // The status and the time above the logs are the ones of this run.
            this.cd.markForCheck();
        };
        holdTabEditor(this.tab, 'editorLogs', editor, this.editor);
        this.editor = editor;
        // A second editor of the logs (the panel of an IDE) shows the logs the tab has already.
        if (this.tab.log) setValue(this.tab.log);
    }
}
