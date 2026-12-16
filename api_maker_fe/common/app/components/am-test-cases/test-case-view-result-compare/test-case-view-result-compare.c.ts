import { ChangeDetectionStrategy, ChangeDetectorRef, Component, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';
import { ISubscription } from 'rxjs-compat/Subscription';
import { ITestCaseFail } from '../../../../assets/schema-types/types';
import { MonacoCS } from '../../../services/monaco-c.s';
import { MonacoEditorC } from '../../monaco-editor/monaco-editor.c';
import { editor } from '../../../../../src/types/monaco/monaco';
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { MonacoEditorProxy } from '../../../interfaces/shared/MonacoEditorProxy';

@Component({
    selector: 'app-test-case-view-result-compare',
    templateUrl: './test-case-view-result-compare.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class TestCaseViewResultCompareC implements OnInit, OnDestroy {
    subscriptions: ISubscription[] = [];
    modalTitle: string = 'Compare';
    @Input('modalId') modalId: string;
    /** The names of the two sides, the left one first : when a page names them itself. */
    @Input() sides: [string, string] | null = null;

    loading = { form: false };
    editorOptionsAnalysisTestCase: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        language: 'json',
        contextmenu: false,
    };

    @ViewChild('editorTestResultCompareNative') public editorTestResultCompareNative: MonacoEditorC;
    editorAnalysisTestCase: MonacoEditorProxy;

    constructor(public generalCS: GeneralCS,
                public monacoCS: MonacoCS,
                public cd: ChangeDetectorRef) {
    }

    ngOnInit() {
    }

    showModal() {
        $(`#${this.modalId}`).modal('show');
    }

    hideModal() {
        $(`#${this.modalId}`).modal('hide');
    }

    filePath;

    async compareData(dataItem: ITestCaseFail, fileType?) {
        this.loading.form = true;
        if (typeof dataItem.actual !== 'undefined' && typeof dataItem.expected !== 'undefined') {
            // show  in compare mode.
            this.modalTitle = 'Compare';
            this.filePath = dataItem.name;
            await this.editorTestResultCompareNative.initDiffEditor((dataItem.actual || '').toString(), (dataItem.expected || '').toString(), fileType, false, true);
        } else {
            // show normal monaco editor with full dataItem.
            this.modalTitle = 'Error info';
            this.filePath = dataItem.name;
            this.editorTestResultCompareNative.createEditor('');
            this.generalCS.setValueInEditor<TestCaseViewResultCompareC>(this, 'editorAnalysisTestCase', this.generalCS.stringify(dataItem));
        }

        this.loading.form = false;
        this.cd.detectChanges();
    }

    // it is only used in git
    async compareDataOneFile(dataItem: ITestCaseFail, language: string) {
        this.loading.form = true;
        this.modalTitle = dataItem.name;
        const setValueInEditor = dataItem.actual || dataItem.expected || '';
        this.editorTestResultCompareNative.createEditor(setValueInEditor);
        this.generalCS.setValueInEditor<TestCaseViewResultCompareC>(this, 'editorAnalysisTestCase', setValueInEditor);
        this.monacoCS.setLanguage(this.editorTestResultCompareNative.editor, language);

        this.loading.form = false;
        this.cd.detectChanges();
    }

    ngOnDestroy(): void {
        this.generalCS.unsubscribe(this.subscriptions);
    }
}
