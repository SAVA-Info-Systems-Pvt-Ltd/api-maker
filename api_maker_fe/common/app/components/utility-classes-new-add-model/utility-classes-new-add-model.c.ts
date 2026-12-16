import { ChangeDetectorRef, Component, Input, OnDestroy, OnInit } from '@angular/core';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { ISubscription } from 'rxjs-compat/Subscription';
import { IUtilityClassesProps } from '../../../assets/schema-types/InterfaceProps';
import { EFormAction } from '../../enums/EFormAction';
import { EFormMode } from '../../enums/EFormMode';
import { IEventData, IFormDataInstance } from '../../enums/IFormDataInstance';
import { GeneralCS } from '../../services/general-c.s';
import { NotificationCS } from '../../services/notification-c.s';
import { ConstantsCS } from '../../services/constants-c.s';
import { AuthCS } from '../../services/auth-c.s';
import { FEStoreCS } from '../../services/fe-store-c.s';
import { IAPIListTab } from '../../interfaces/shared/pages/api-list/IAPIListTab';
import { IUser } from '../../interfaces/shared/models/IUser';
import { IUtilityClasses } from '../../interfaces/shared/models/IUtilityClasses';
import { EAPICategory } from '../../enums/shared/EAPICategory';
import { CodeLanguagesS, DEFAULT_CODE_LANGUAGE, ICodeLanguage } from '../../../../src/app/services/utils/code-languages.s';

@Component({
    selector: 'app-utility-classes-new-add-model',
    templateUrl: './utility-classes-new-add-model.c.html',
})
export class UtilityClassesNewAddModelC implements OnInit, OnDestroy {
    @Input() data: IFormDataInstance<any>;
    @Input('modalId') modalId: string;

    loading = { form: false };
    EFormMode = EFormMode;
    form: FormGroup;
    subscriptions: ISubscription[] = [];
    tab: IAPIListTab;

    @Input() projectType: string;
    @Input('hostAndPort') hostAndPort: string;

    /** The languages a class can be written in : the ones the backend runs. Only TypeScript until they are known. */
    languages: ICodeLanguage[] = [];

    constructor(private fb: FormBuilder,
                private ns: NotificationCS,
                private cd: ChangeDetectorRef,
                public generalS: GeneralCS,
                public constantsCS: ConstantsCS,
                private authCS: AuthCS<IUser>,
                public feStoreCS: FEStoreCS,
                private codeLanguagesS: CodeLanguagesS) {
    }

    /** The language of the class of the form. */
    get language(): string {
        return (this.form?.get('codeLanguage')?.value || DEFAULT_CODE_LANGUAGE).toLowerCase();
    }

    /** How the other code names the class : the same in a sandbox and in the Git repository. */
    get importHint(): string {
        const name = this.form.get('name').value || 'Name';
        const folder = this.form.get('folderPath').value || 'utils/';
        return `${folder}${name}`;
    }

    /** What the name of a class has to be. */
    get nameHint(): string {
        return 'The name of the class : unique, starting with a capital letter.';
    }

    async ngOnInit() {
        this.createForm();
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            this.form.enable();
            if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE) {
                this.form.reset();
                this.form.get(IUtilityClassesProps.folderPath).setValue('utils/');
                // The language of the classes the list shows, when it shows the ones of a language.
                this.form.get('codeLanguage').setValue((data.data?.codeLanguage || DEFAULT_CODE_LANGUAGE).toLowerCase());
            }
        }));
        // The other languages are the ones API Maker runs : another project has TypeScript only.
        if (this.projectType === 'AM') {
            this.codeLanguagesS.languages().then((languages) => {
                this.languages = languages;
                this.cd.detectChanges();
            }).catch(() => undefined);
        }
    }

    /** The code a class of another language starts as : how it is imported is said with its own name. */
    private async defaultCodeIn(language: string, name: string, folderPath: string): Promise<string> {
        return this.codeLanguagesS.defaultCode(EAPICategory.UTILITY_CLASS, language, {
            className: name,
            folderPath,
        });
    }

    saveLoadData() {
        const utilityClassCode = [
            `class ${this.form.get('name').value} {`,
            '',
            '    add(x: number, y: number) {',
            '        return x + y;',
            '    }',
            '',
            '    multi(x: number, y: number) {',
            '        return x * y;',
            '    }',
            '',
            '}',
            '',
            `let temp = new ${this.form.get('name').value}();`,
            'export = temp;',
        ].join('\n');
        return utilityClassCode;
    }

    createForm() {
        this.form = this.fb.group(<Partial<IUtilityClasses>>{
            name: <any>[null, [Validators.required]],
            folderPath: <any>[null, [Validators.required]],
            codeLanguage: <any>[DEFAULT_CODE_LANGUAGE],
        });
    }

    editData: IUtilityClasses;

    showModal(isEditData?) {
        $(`#${this.modalId}`).modal('show');
        if (isEditData?.name) {
            this.editData = isEditData;
            this.data.mode = EFormMode.EDIT;
            this.form.get('name').setValue(isEditData.name);
            this.form.get('folderPath').setValue(isEditData.folderPath);
            // The language of a class is chosen when it is added : here it is only shown.
            this.form.get('codeLanguage').setValue((isEditData.codeLanguage || DEFAULT_CODE_LANGUAGE).toLowerCase());
            this.form.get('codeLanguage').disable();
        } else {
            this.form.get('codeLanguage').enable();
        }
        this.cd.detectChanges();
    }

    hideModal() {
        $(`#${this.modalId}`).modal('hide');
    }

    async folderPathBlur() {
        const control = this.form.get('folderPath');
        let folderPath: string = control.value;
        if (folderPath.startsWith('/')) folderPath = folderPath.replace('/', '');
        if (!folderPath.endsWith('/')) folderPath = folderPath + '/';
        if (folderPath === '/') folderPath = 'utils/';
        control.setValue(folderPath);
    }

    async save() {
        const formData: IUtilityClasses = this.form.value;
        formData.user = this.authCS.getUserId();
        try {
            this.loading.form = true;
            if (this.data.mode === EFormMode.ADD) {
                const language = this.language;
                const code = language === DEFAULT_CODE_LANGUAGE ? this.saveLoadData() : await this.defaultCodeIn(language, formData.name, formData.folderPath);
                formData.codeLanguage = language;
                formData.utilityClassCode = code;
                formData.versions = [{
                    version: '-1',
                    name: 'Original',
                    isActive: true,
                    apiCodeStr: code,
                }];
            }
            let res;
            if (this.data.mode === EFormMode.ADD) {
                res = await this.feStoreCS.postUtilityClasses<IUtilityClasses>(this.hostAndPort, formData).toPromise();

                this.ns.showSuccess(this.constantsCS.utilityClassesS.addSuccess);
            } else {
                const utilityClass: IUtilityClasses = <any>{};
                utilityClass.name = formData.name;
                utilityClass.folderPath = formData.folderPath;
                utilityClass._id = this.editData._id;
                utilityClass.guid = this.editData.guid;
                utilityClass.user = this.editData.user;

                res = await this.feStoreCS.putUtilityClasses(this.hostAndPort, utilityClass._id, utilityClass, {}).toPromise();
                this.ns.showSuccess(this.constantsCS.utilityClassesS.editSuccess);
            }
            this.data.eventChannel.emit({
                action: EFormAction.SAVED,
                data: res,
            });
            if (res.success) this.hideModal();
            this.loading.form = false;
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save utility class.');
            this.loading.form = false;
        }
        this.cd.detectChanges();
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
