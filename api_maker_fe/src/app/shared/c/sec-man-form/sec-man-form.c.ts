import { Component, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { MonacoCS } from 'common/app/services/monaco-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ISubscription } from 'rxjs-compat/Subscription';
import { ISecret, ISecret_P } from 'src/app/interfaces/shared/models/ISecret';
import { SecretS } from 'src/app/services/models/secret.s';
import { InsertCodeModalC } from '../../../../../common/app/components/insert-code-modal/insert-code-modal.c';
import { MonacoEditorModalC } from '../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.c';
import { EMessageReceivedFor } from '../../../../../common/app/enums/EMessageReceivedFor';
import { AuthCS } from '../../../../../common/app/services/auth-c.s';
import { ConstantsCS } from '../../../../../common/app/services/constants-c.s';
import { IModelBaseProps } from '../../../../assets/schema-types/InterfaceProps';
import { environment } from '../../../../environments/environment';
import { EAPICategory } from '../../../enums/shared/EAPICategory';
import { EMonacoLanguage } from '../../../enums/shared/EMonacoLanguage';
import { EComponentNames } from '../../../enums/shared/fe/EComponentNames';
import { IUser } from '../../../interfaces/shared/models/IUser';
import { EDocsEventType, IDocsEventData } from '../../../interfaces/shared/monaco-types/IEditorTypesLoadRequest';
import { IAPIListTab } from '../../../interfaces/shared/pages/api-list/IAPIListTab';
import { InstanceS } from '../../../services/models/instance.s';
import { editor } from '../../../../types/monaco/monaco';

import ICodeEditor = editor.ICodeEditor;
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';

@Component({
    selector: 'app-w-sec-man-form',
    templateUrl: './sec-man-form.c.html',
})
export class SecManFormC implements OnInit, OnDestroy {
    @Input() data: IFormDataInstance<ISecret>;
    zIndex = 1050;
    private zIndexOriginal = 1050;

    loading = { form: false };
    EFormMode = EFormMode;
    form: FormGroup;
    subscriptions: ISubscription[] = [];

    // monaco editor variables
    editorSecret: MonacoEditorProxy;
    editorOptionsSecret: IStandaloneEditorConstructionOptions = {
        readOnly: false,
        language: 'typescript',
        contextmenu: true,
    };

    lastError: Error;
    editorOptionsMonacoEditorModal: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        language: 'json',
        contextmenu: true,
    };

    monacoDecorations = [];
    tab: IAPIListTab;
    formData: ISecret;

    DOCS_HOST_PORT = environment.DOCS_HOST_PORT;
    BE_HOST_PORT = environment.BE_HOST_PORT;
    @ViewChild('monacoEditorModalC') viewDockerfileModelC: MonacoEditorModalC;
    @ViewChild('insertCodeModalC') insertCodeModalC: InsertCodeModalC;

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        private secretS: SecretS,
        private generalCS: GeneralCS,
        public constantsCS: ConstantsCS,
        private authCS: AuthCS<IUser>,
        private monacoS: MonacoCS,
        public instanceS: InstanceS,
    ) {
    }

    ngOnInit(): void {
        this.createForm();
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            this.form.enable();
            if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE) {
                const res = await this.secretS.getById<ISecret>(this.data.formData._id).toPromise();
                this.formData = res.data;
                this.form.reset();
                this.form.patchValue(res.data);
                this.generalCS.setValueInEditor<SecManFormC>(this, 'editorSecret', res.data.keysCode || '');
            } else if (data.action === EFormAction.OPEN_FORM_IN_VIEW_MODE) {
                const res = await this.secretS.getById<ISecret>(this.data.formData._id).toPromise();
                this.formData = res.data;
                this.form.reset();
                this.form.patchValue(res.data);
                this.generalCS.setValueInEditor<SecManFormC>(this, 'editorSecret', res.data.keysCode || '');
                this.form.disable();
            } else if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE) {
                this.form.reset();
                const res = <any>await this.instanceS.getDefaultContent(this.BE_HOST_PORT, EAPICategory.SECRET_JSON).toPromise();
                this.generalCS.setValueInEditor<SecManFormC>(this, 'editorSecret', res.data || '');
            }
        }));
    }

    createForm() {
        this.form = this.fb.group(<ISecret_P>{
            name: <any>[null, [Validators.required]],
            isDefault: <any>[null, []],
        });
    }

    showModal() {
        this.lastError = undefined;
        $('#idApiSecretForm').modal('show');
    }

    hideModal() {
        $('#idApiSecretForm').modal('hide');
        this.zIndex = this.zIndexOriginal;
    }

    async save() {
        const formData: ISecret = this.form.getRawValue();
        formData.user = this.authCS.getUserId();
        formData.keysCode = this.editorSecret.getValue();
        try {
            this.loading.form = true;
            this.lastError = undefined;
            this.monacoS.clearEditorDecorations(this.editorSecret, this.monacoDecorations);

            let res;
            if (this.data.mode === EFormMode.ADD) res = await this.secretS.post<ISecret>(formData).toPromise();
            else if (this.data.mode === EFormMode.EDIT) res = await this.secretS.put<ISecret>(this.data.formData._id, formData, { select: IModelBaseProps._id }).toPromise();

            if (this.data.mode === EFormMode.ADD) this.ns.showSuccess(this.constantsCS.secret.addSuccess);
            else this.ns.showSuccess(this.constantsCS.secret.editSuccess);
            this.data.eventChannel.emit({
                action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
            });
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save.');
            this.lastError = e.error;
            this.tab = this.tab || {};
            this.tab.axiosResponse = { data: e.error };
            this.monacoS.highlightErrorInMonacoEditor(this.editorSecret, <any>this.tab, 'MainSandbox.ts', this.monacoDecorations);
        }
    }

    async editorGenerated(editor) {
        this.editorSecret = editor;
        // The editor holds settings (`typesFor="settings"`) : it asks for its own types, the ones of what settings find.
        this.monacoS.addSaveCodeKeyBinding(editor, (ed: ICodeEditor) => {
            if (this.form.valid) this.save();
        });

        this.monacoS.addInsertCodeKeyBinding(editor, (ed: ICodeEditor) => {
            this.generalCS.messageReceivedFor = EMessageReceivedFor.Settings;
            if (this.data.mode !== EFormMode.VIEW) this.insertCodeModalC.showModal(EComponentNames.SecManFormC);
        });
        this.subscriptions.push(this.generalCS.messageReceived.subscribe((eventData: IDocsEventData) => {
            if (eventData.type && eventData.type === EDocsEventType.TEXT_COPIED && eventData.componentName === EComponentNames.SecManFormC) {
                this.monacoS.insertAtCursor(editor, eventData.selectedText);
                this.insertCodeModalC.hideModal();
            }
        }));
    }

    showInsertCodeModel() {
        this.generalCS.messageReceivedFor = EMessageReceivedFor.Settings;
        this.insertCodeModalC.showModal(EComponentNames.SecManFormC);
    }

    viewError() {
        this.viewDockerfileModelC.showModal(this.generalCS.stringify(this.lastError), EMonacoLanguage.json);
    }

    ngOnDestroy(): void {
        this.generalCS.unsubscribe(this.subscriptions);
    }
}
