import { ChangeDetectionStrategy, ChangeDetectorRef, Component, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { CodeLanguageBinding, CodeLanguagesS } from '../../../../services/utils/code-languages.s';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ISubscription } from 'rxjs-compat/Subscription';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { InsertCodeModalC } from '../../../../../../common/app/components/insert-code-modal/insert-code-modal.c';
import { MonacoEditorModalC } from '../../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.c';
import { EFormAction } from '../../../../../../common/app/enums/EFormAction';
import { EFormMode } from '../../../../../../common/app/enums/EFormMode';
import { EMessageReceivedFor } from '../../../../../../common/app/enums/EMessageReceivedFor';
import { IEventData, IFormDataInstance } from '../../../../../../common/app/enums/IFormDataInstance';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { MonacoCS } from '../../../../../../common/app/services/monaco-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { environment } from '../../../../../environments/environment';
import { EAPICategory } from '../../../../enums/shared/EAPICategory';
import { EMonacoLanguage } from '../../../../enums/shared/EMonacoLanguage';
import { EComponentNames } from '../../../../enums/shared/fe/EComponentNames';
import { IBaseDropdown } from '../../../../interfaces/shared/IBaseDropdown';
import { IProcessInitializer, IProcessInitializer_P } from '../../../../interfaces/shared/models/IProcessInitializer';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { EDocsEventType, IDocsEventData } from '../../../../interfaces/shared/monaco-types/IEditorTypesLoadRequest';
import { IAPIListTab } from '../../../../interfaces/shared/pages/api-list/IAPIListTab';
import { InstanceS } from '../../../../services/models/instance.s';
import { ProcessInitializersS } from '../../../../services/models/process-initializers.s';
import { UserS } from '../../../../services/models/user.s';
import { EventCenterS } from '../../../../services/utils/event-center.s';
import { editor } from '../../../../../types/monaco/monaco';
import ICodeEditor = editor.ICodeEditor;
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';
import { EGitSyncType } from 'src/app/enums/shared/git/EGitSyncType';

@Component({
    selector: 'app-process-initializers-form',
    templateUrl: './process-initializers-form.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ProcessInitializersFormC implements OnInit, OnDestroy {
    EGitSyncType = EGitSyncType;
    @Input() data: IFormDataInstance<IProcessInitializer>;

    loading = { form: false };
    EFormMode = EFormMode;
    form: FormGroup;
    subscriptions: ISubscription[] = [];
    formData: IEventData;
    IEventData = EFormAction;
    id: string;

    BE_HOST_PORT = environment.BE_HOST_PORT;
    DOCS_HOST_PORT = environment.DOCS_HOST_PORT;
    instances: IBaseDropdown[] = [];

    /** The language the code is written in, and the runtime which runs it. */
    code: CodeLanguageBinding;

    // monaco editor variables
    editorPI: MonacoEditorProxy;
    editorOptionsProcessInitializer: IStandaloneEditorConstructionOptions = {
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

    @ViewChild('insertCodeModalC') insertCodeModalC: InsertCodeModalC;
    @ViewChild('monacoEditorModalC') viewDockerfileModelC: MonacoEditorModalC;

    shouldLoadMonacoEditor = false;
    monacoDecorations = [];
    tab: IAPIListTab;

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        public generalS: GeneralCS,
        public constantsS: ConstantsS,
        private processInitializersS: ProcessInitializersS,
        private authCS: AuthCS<IUser>,
        private monacoS: MonacoCS,
        private instanceS: InstanceS,
        public eventCenterS: EventCenterS,
        public generalCS: GeneralCS,
        private userS: UserS,
        private codeLanguagesS: CodeLanguagesS,
        private cd: ChangeDetectorRef) {
        this.code = this.codeLanguagesS.bind({
            editor: () => this.editorPI,
            category: EAPICategory.PROCESS_INITIALIZER,
            changed: () => this.cd.detectChanges(),
        });
    }

    async ngOnInit() {
        this.createForm();
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            this.form.enable();
            if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE) {
                await this.editViewLoadData();
                this.form.get('name').disable();
                this.cd.detectChanges();
            } else if (data.action === EFormAction.OPEN_FORM_IN_VIEW_MODE) {
                await this.editViewLoadData();
                this.form.disable();
                this.cd.detectChanges();
            } else if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE) {
                this.form.reset();
                this.form.patchValue(data.data || {});
                const res = <any>await this.instanceS.getDefaultContent(this.BE_HOST_PORT, EAPICategory.PROCESS_INITIALIZER).toPromise();
                this.editorOptionsProcessInitializer = { readOnly: false };
                this.generalCS.setValueInEditor<ProcessInitializersFormC>(this, 'editorPI', res.data);
                await this.code.load();
                this.cd.detectChanges();
            }
        }));
    }

    async editViewLoadData() {
        const processInitializer: IProcessInitializer = <any>(await this.processInitializersS.queryOne({
            find: <IProcessInitializer>{
                guid: this.data.formData.guid,
                user: this.authCS.gUser._id,
            },
        }));

        this.form.reset();
        this.form.patchValue(processInitializer);
        this.generalCS.setValueInEditor<ProcessInitializersFormC>(this, 'editorPI', processInitializer?.processInitializerCode || '');
        await this.code.load(processInitializer);
    }

    createForm() {
        this.form = this.fb.group(<IProcessInitializer_P>{
            name: <any>[null, [Validators.required]],
            order: <any>[null, [Validators.required]],
            processInitializerTimeoutInMinutes: <any>[null, []],
        });
    }

    showModal() {
        this.lastError = undefined;
        this.shouldLoadMonacoEditor = true;
        setTimeout(() => {
            $('#idProcessInitializerForm').modal('show');
        }, 100);
    }

    hideModal() {
        $('#idProcessInitializerForm').modal('hide');
    }

    async save() {
        const formData: IProcessInitializer = this.form.getRawValue();
        let processInitializer: IProcessInitializer;

        if (this.data.formData && this.data.formData._id) {
            processInitializer = <any>(await this.processInitializersS.queryOne({
                find: <IProcessInitializer>{
                    guid: this.data.formData.guid,
                    user: this.authCS.gUser._id,
                },
            }));
        } else processInitializer = <any>{};

        const saveMe = Object.assign({}, processInitializer, formData);
        saveMe.user = this.authCS.getUserId();
        saveMe.processInitializerCode = this.editorPI.getValue();
        this.code.save(saveMe);

        try {
            this.loading.form = true;
            this.lastError = undefined;
            this.monacoS.clearEditorDecorations(this.editorPI, this.monacoDecorations);
            let res;
            if (this.data.mode === EFormMode.ADD) res = await this.processInitializersS.post<IProcessInitializer>(saveMe).toPromise();
            else if (this.data.mode === EFormMode.EDIT) res = await this.processInitializersS.put<IProcessInitializer>(saveMe._id, saveMe, { select: IModelBaseProps._id }).toPromise();

            if (this.data.mode === EFormMode.ADD) this.ns.showSuccess(this.constantsS.processInitializer.addSuccess);
            else this.ns.showSuccess(this.constantsS.processInitializer.editSuccess);
            this.data.eventChannel.emit({
                action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
                data: res,
            });
            this.eventCenterS.processInitializersSavedAndUpdate.next(true);
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save process initializer.');
            this.lastError = e.error;
            this.tab = this.tab || {};
            this.tab.axiosResponse = { data: e.error };
            this.monacoS.highlightErrorInMonacoEditor(this.editorPI, <any>this.tab, 'MainSandbox.ts', this.monacoDecorations);
        }
        this.cd.detectChanges();
    }

    showInsertCodeModel() {
        this.generalCS.messageReceivedFor = EMessageReceivedFor.All;
        this.insertCodeModalC.showModal(EComponentNames.ProcessInitializersFormC).then();
    }

    async editorGenerated(editor) {
        this.editorPI = editor;
        this.code.applyEditor().then();
        await this.monacoS.loadSchemaEditorSettings(this.BE_HOST_PORT, this.authCS.getUserId(), null);
        this.monacoS.addSaveCodeKeyBinding(editor, (ed: ICodeEditor) => {
            if (this.form.valid) this.save();
        });
        this.monacoS.addInsertCodeKeyBinding(editor, (ed: ICodeEditor) => {
            this.generalCS.messageReceivedFor = EMessageReceivedFor.All;
            if (this.data.mode !== EFormMode.VIEW) this.insertCodeModalC.showModal(EComponentNames.ProcessInitializersFormC);
        });
        this.subscriptions.push(this.generalS.messageReceived.subscribe((eventData: IDocsEventData) => {
            if (eventData.type && eventData.type === EDocsEventType.TEXT_COPIED
                && eventData.componentName === EComponentNames.ProcessInitializersFormC
            ) {
                this.monacoS.insertAtCursor(editor, eventData.selectedText);
                this.insertCodeModalC.hideModal();
            }
        }));
    }

    viewError() {
        this.viewDockerfileModelC.showModal(this.generalS.stringify(this.lastError), EMonacoLanguage.json);
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
        this.eventCenterS.processInitializersSavedAndUpdate.next(false);
    }
}
