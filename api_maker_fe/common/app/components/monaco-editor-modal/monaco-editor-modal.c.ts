import { ChangeDetectionStrategy, ChangeDetectorRef, Component, Input, OnInit } from '@angular/core';
import { EMonacoLanguage } from '../../enums/shared/EMonacoLanguage';
import { GeneralCS } from '../../services/general-c.s';
import { MonacoCS } from '../../services/monaco-c.s';
import { editor } from '../../../../src/types/monaco/monaco';

import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { MonacoEditorProxy } from '../../interfaces/shared/MonacoEditorProxy';

@Component({
    selector: 'app-monaco-editor-modal',
    templateUrl: './monaco-editor-modal.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class MonacoEditorModalC implements OnInit {
    @Input() editorOptionsMonacoEditorModal: IStandaloneEditorConstructionOptions;
    @Input() modalTitle: string;
    @Input('modalId') modalId: string;

    loading = false;
    monacoEditor: MonacoEditorProxy;
    /** The text was just copied : the button shows a tick for a moment. */
    copied = false;

    constructor(
        private monacoCS: MonacoCS,
        private generalCS: GeneralCS,
        private cd: ChangeDetectorRef,
    ) {
    }

    async copy() {
        this.copied = await this.generalCS.copyToClipboard(this.monacoEditor?.getValue() || '');
        this.cd.markForCheck();
        setTimeout(() => {
            this.copied = false;
            this.cd.markForCheck();
        }, 1500);
    }

    async ngOnInit() {
    }

    showModal(dataItem, language: EMonacoLanguage) {
        $(`#${this.modalId}`).modal('show');
        this.monacoEditor.setValue(dataItem);
        this.monacoCS.setLanguage(this.monacoEditor, language);
    }

    hideModal() {
        $(`#${this.modalId}`).modal('hide');
    }

    async editorGenerated(editor) {
        this.monacoEditor = editor;
    }
}
