import { Component, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ISubscription } from 'rxjs-compat/Subscription';
import { ISystemApiSettings } from 'src/app/interfaces/shared/models/ISystemApiSettings';
import { SystemApiSettingsS } from 'src/app/services/models/system-api-settings-s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EAPIAccessType } from 'src/assets/schema-types/types';
import { InsertCodeModalC } from '../../../../../../../common/app/components/insert-code-modal/insert-code-modal.c';
import { MonacoEditorModalC } from '../../../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.c';
import { EMessageReceivedFor } from '../../../../../../../common/app/enums/EMessageReceivedFor';
import { AuthCS } from '../../../../../../../common/app/services/auth-c.s';
import { MonacoCS } from '../../../../../../../common/app/services/monaco-c.s';
import { IModelBaseProps } from '../../../../../../assets/schema-types/InterfaceProps';
import { environment } from '../../../../../../environments/environment';
import { EAPICategory } from '../../../../../enums/shared/EAPICategory';
import { EMonacoLanguage } from '../../../../../enums/shared/EMonacoLanguage';
import { EComponentNames } from '../../../../../enums/shared/fe/EComponentNames';
import { IUser } from '../../../../../interfaces/shared/models/IUser';
import { EDocsEventType, IDocsEventData } from '../../../../../interfaces/shared/monaco-types/IEditorTypesLoadRequest';
import { IAPIListTab } from '../../../../../interfaces/shared/pages/api-list/IAPIListTab';
import { InstanceS } from '../../../../../services/models/instance.s';
import { editor } from '../../../../../../types/monaco/monaco';
import ICodeEditor = editor.ICodeEditor;
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';
import { EGitSyncType } from 'src/app/enums/shared/git/EGitSyncType';

@Component({
    selector: 'app-w-system-api-form',
    templateUrl: './system-api-form.c.html',
})
export class SystemApiFormC implements OnInit, OnDestroy {
    EGitSyncType = EGitSyncType;
    EAPIAccessType = EAPIAccessType;
    @Input() data: IFormDataInstance<ISystemApiSettings>;
    loading = { form: false };
    EFormMode = EFormMode;
    subscriptions: ISubscription[] = [];
    editorSysApiCode: MonacoEditorProxy;
    editorOptionsSysApi: IStandaloneEditorConstructionOptions = {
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
    BE_HOST_PORT = environment.BE_HOST_PORT;
    @ViewChild('monacoEditorModalC') viewDockerfileModelC: MonacoEditorModalC;
    DOCS_HOST_PORT = environment.DOCS_HOST_PORT;
    @ViewChild('insertCodeModalC') insertCodeModalC: InsertCodeModalC;

    constructor(private ns: NotificationCS,
                private systemApiSettingsS: SystemApiSettingsS,
                private generalS: GeneralCS,
                private monacoS: MonacoCS,
                private instanceS: InstanceS,
                public constantsS: ConstantsS,
                public authCS: AuthCS<IUser>,
                public generalCS: GeneralCS,
    ) {
    }

    ngOnInit(): void {
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE || data.action === EFormAction.OPEN_FORM_IN_VIEW_MODE) {
                if (this.editorSysApiCode) {
                    if (this.data.formData.sysApiSettingCode) {
                        this.generalCS.setValueInEditor<SystemApiFormC>(this, 'editorSysApiCode', this.data.formData.sysApiSettingCode);
                    } else this.loadSysApiCode();
                }
            } else if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE) this.loadSysApiCode();
        }));
    }

    async loadSysApiCode() {
        const res = <any>await this.instanceS.getDefaultContent(this.BE_HOST_PORT, EAPICategory.SYSTEM_APIS).toPromise();
        this.generalCS.setValueInEditor<SystemApiFormC>(this, 'editorSysApiCode', res.data);
    }

    showInsertCodeModel() {
        this.generalCS.messageReceivedFor = EMessageReceivedFor.Settings;
        this.insertCodeModalC.showModal(EComponentNames.SystemApiFormC);
    }

    async editorGenerated(editor) {
        this.editorSysApiCode = editor;
        // The editor holds settings (`typesFor="settings"`) : it asks for its own types, the ones of what settings find.
        this.monacoS.addSaveCodeKeyBinding(editor, (ed: ICodeEditor) => {
            if (this.data.mode !== EFormMode.VIEW) this.save();
        });
        this.monacoS.addInsertCodeKeyBinding(editor, (ed: ICodeEditor) => {
            this.generalCS.messageReceivedFor = EMessageReceivedFor.All;
            if (this.data.mode !== EFormMode.VIEW) this.insertCodeModalC.showModal(EComponentNames.SystemApiFormC);
        });
        this.subscriptions.push(this.generalS.messageReceived.subscribe((eventData: IDocsEventData) => {
            if (eventData.type && eventData.type === EDocsEventType.TEXT_COPIED) {
                this.monacoS.insertAtCursor(editor, eventData.selectedText);
                this.insertCodeModalC.hideModal();
            }
        }));
    }

    showModal() {
        this.lastError = undefined;
        $('#idSystemApiForm').modal('show');
    }

    hideModal() {
        $('#idSystemApiForm').modal('hide');
    }

    async save() {
        const formData: ISystemApiSettings = <any>{};
        formData.user = this.authCS.getUserId();
        formData.sysApiSettingCode = this.editorSysApiCode.getValue();
        formData.apiId = this.data.formData.apiId;
        try {
            this.loading.form = true;
            this.lastError = undefined;
            this.monacoS.clearEditorDecorations(this.editorSysApiCode, this.monacoDecorations);

            let res;
            if (this.data.mode === EFormMode.ADD || !this.data.formData._id) res = await this.systemApiSettingsS.post<ISystemApiSettings>(formData).toPromise();
            else if (this.data.mode === EFormMode.EDIT) res = await this.systemApiSettingsS.replace<ISystemApiSettings>(this.data.formData._id, formData, { select: IModelBaseProps._id }).toPromise();

            if (this.data.mode === EFormMode.ADD) this.ns.showSuccess(this.constantsS.systemApi.addSuccess);
            else this.ns.showSuccess(this.constantsS.systemApi.editSuccess);
            this.data.eventChannel.emit({
                action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
            });

            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save system API.');
            this.lastError = e.error;
            this.tab = this.tab || {};
            this.tab.axiosResponse = { data: e.error };
            this.monacoS.highlightErrorInMonacoEditor(this.editorSysApiCode, <any>this.tab, 'MainSandbox.ts', this.monacoDecorations);
        }
    }

    viewError() {
        this.viewDockerfileModelC.showModal(this.generalS.stringify(this.lastError), EMonacoLanguage.json);
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
