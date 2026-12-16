import { ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit, Output, ViewChild } from '@angular/core';
import { IAPIListTab } from '../../interfaces/shared/pages/api-list/IAPIListTab';
import { UtilityClassesFormC } from '../utility-classes-form/utility-classes-form.c';
import { GeneralCS } from '../../services/general-c.s';
import { UtilityClassesListC } from '../utility-classes-list/utility-classes-list.c';
import { editor } from '../../../../src/types/monaco/monaco';
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;

@Component({
    selector: 'app-utility-classes-modal',
    templateUrl: './utility-classes-modal.c.html',
})
export class UtilityClassesModalC implements OnInit, OnDestroy {
    @Input('modalId') modalId: string;
    @Input('hostAndPort') hostAndPort: string;
    @Input('docsHostAndPort') docsHostAndPort: string;
    @Input('isModel') isModel: boolean;
    @Input('projectType') projectType: string;
    @Input() editorOptionsVersions: IStandaloneEditorConstructionOptions;
    @Output('saveVersionCode') saveVersionCodeEvent = new EventEmitter<{ tabTemp: IAPIListTab; savingHook?: boolean; }>();
    loading = {
        form: false,
        response: false,
    };

    @Output() hideUtilityModelEvent = new EventEmitter<boolean>();
    @ViewChild('utilityClassesFormC') utilityClassesFormC: UtilityClassesFormC; // do not give, { static: true } it is causing issue in testing environment modal.
    @ViewChild('utilityClassesListC') utilityClassesListC: UtilityClassesListC;

    isResponseCollapsed:boolean = false;

    constructor(public cd: ChangeDetectorRef,
                public generalS: GeneralCS) {
    }

    ngOnInit(): void {
        setTimeout(async () => {
            if (this.utilityClassesFormC) {
                this.utilityClassesFormC.layout = this;
                this.utilityClassesFormC.heightClass = 'height-modal';
                this.utilityClassesListC.utilityClassesForm = this.utilityClassesFormC;
                await this.utilityClassesListC.init();
                await this.utilityClassesFormC.init();
                this.utilityClassesFormC.cd.detectChanges();
            }
        }, 1000);
    }

    showModal() {
        setTimeout(() => {
            $(`#${this.modalId}`).modal('show');
            this.cd.detectChanges();
        }, 110);
    }

    /**
     * The dialog is opened next to code of a language (`codeLanguage`, TypeScript when empty) on a runtime (`codeRuntime`,
     * the one of the sandbox settings when empty) : it shows the utility classes that code uses. Another language can be
     * chosen in it.
     */
    showClassesOf(codeLanguage?: string, codeRuntime?: string) {
        this.utilityClassesListC?.showClassesOf(codeLanguage, codeRuntime);
    }

    /** The dialog is opened next to an API which has no code of its own : it shows every class. */
    showEveryClass() {
        this.utilityClassesListC?.showEveryClass();
    }

    hideModal() {
        $(`#${this.modalId}`).modal('hide');
    }

    saveVersionCode(eventData: { tabTemp: IAPIListTab; savingHook?: boolean; }) {
        this.saveVersionCodeEvent.emit(eventData);
    }

    hideModalEvent() {
        if (this?.utilityClassesFormC?.callFromList) this.generalS.setNewTitle(this.utilityClassesFormC.callFromList);
        this.hideUtilityModelEvent.emit(true);
    }

    ngOnDestroy(): void {
    }
}
