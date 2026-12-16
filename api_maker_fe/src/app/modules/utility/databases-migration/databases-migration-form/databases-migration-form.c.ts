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
import { IDBMigration, IDBMigration_P } from '../../../../interfaces/shared/models/IDBMigration';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { EDocsEventType, IDocsEventData } from '../../../../interfaces/shared/monaco-types/IEditorTypesLoadRequest';
import { IAPIListTab } from '../../../../interfaces/shared/pages/api-list/IAPIListTab';
import { DatabasesMigrationS } from '../../../../services/models/databases-migration.s';
import { InstanceS } from '../../../../services/models/instance.s';
import { UserS } from '../../../../services/models/user.s';
import { EventCenterS } from '../../../../services/utils/event-center.s';
import { editor } from '../../../../../types/monaco/monaco';
import ICodeEditor = editor.ICodeEditor;
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { IRecordedChangeStates, MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';
import { EGitSyncType } from 'src/app/enums/shared/git/EGitSyncType';
import { MigrationRecorderS } from '../../../../services/models/migration-recorder.s';
import { recordedStatesOf } from '../recorded-changes/recorded-changes.c';

@Component({
    selector: 'app-databases-migration-form',
    templateUrl: './databases-migration-form.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class DatabasesMigrationFormC implements OnInit, OnDestroy {
    EGitSyncType = EGitSyncType;
    @Input() data: IFormDataInstance<IDBMigration>;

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
    editorDbM: MonacoEditorProxy;
    editorOptionsDBMigration: IStandaloneEditorConstructionOptions = {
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
        private dbMigrationS: DatabasesMigrationS,
        private authCS: AuthCS<IUser>,
        private monacoS: MonacoCS,
        private instanceS: InstanceS,
        public eventCenterS: EventCenterS,
        public generalCS: GeneralCS,
        private userS: UserS,
        private codeLanguagesS: CodeLanguagesS,
        private recorderS: MigrationRecorderS,
        private cd: ChangeDetectorRef) {
        this.code = this.codeLanguagesS.bind({
            editor: () => this.editorDbM,
            category: EAPICategory.MIGRATION_SCRIPT,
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
                const res = <any>await this.instanceS.getDefaultContent(this.BE_HOST_PORT, EAPICategory.MIGRATION_SCRIPT).toPromise();
                this.editorOptionsDBMigration = { readOnly: false };
                this.generalCS.setValueInEditor<DatabasesMigrationFormC>(this, 'editorDbM', res.data);
                await this.code.load();
                this.cd.detectChanges();
            }
        }));
    }

    async editViewLoadData() {
        const migrationObj: IDBMigration = <any>(await this.dbMigrationS.queryOne({
            find: <IDBMigration>{
                guid: this.data.formData.guid,
                user: this.authCS.gUser._id,
            },
        }));

        this.form.reset();
        this.form.patchValue(migrationObj);
        this.form.get('isScriptExecutedCalculated').setValue(this.data.formData.isScriptExecutedCalculated);
        this.generalCS.setValueInEditor<DatabasesMigrationFormC>(this, 'editorDbM', migrationObj?.dbMigrationScriptCode || '');
        await this.code.load(migrationObj);
        this.showRecordedChanges(migrationObj).then();
    }

    /**
     * A script which holds changes recorded in the panel : what became of each of them on this server shows beside it
     * in the code (a bar, a few words after its id, the whole of it on hover). When the list can not be read, the
     * code shows without it.
     */
    private async showRecordedChanges(script: IDBMigration) {
        const code = script?.dbMigrationScriptCode || '';
        if (!script?.name || code.indexOf('// <am-recorded-changes>') < 0) return;
        let states: IRecordedChangeStates;
        try {
            const data = await this.recorderS.changes(script.name);
            // The server could not read the list : the marks would say every change waits, which is not known.
            if (!data || data.error) return;
            states = recordedStatesOf(data);
        } catch (_e) {
            return;
        }
        // The editor may still be on its way, as for its code (setValueInEditor).
        for (let waited = 0; !this.editorDbM && waited < 3000; waited += 100) await new Promise(done => setTimeout(done, 100));
        this.editorDbM?.setRecordedChanges(states);
    }

    createForm() {
        this.form = this.fb.group(<IDBMigration_P>{
            name: <any>[null, [Validators.required]],
            order: <any>[null, [Validators.required]],
            label: <any>[null, [Validators.required]],
            dbMigrationTimeoutInMinutes: <any>[null, []],
            isScriptExecutedCalculated: <any>[false, []],
            executedMigrationScripts: <any>[false, []],
        });
    }

    showModal() {
        this.lastError = undefined;
        this.shouldLoadMonacoEditor = true;
        setTimeout(() => {
            $('#idDbMigrationForm').modal('show');
        }, 100);
    }

    hideModal() {
        $('#idDbMigrationForm').modal('hide');
    }

    async save() {
        const formData: IDBMigration = this.form.getRawValue();
        let dbMigration: IDBMigration;

        if (this.data.formData && this.data.formData._id) {
            dbMigration = <any>(await this.dbMigrationS.queryOne({
                find: <IDBMigration>{
                    guid: this.data.formData.guid,
                    user: this.authCS.gUser._id,
                },
            }));
        } else dbMigration = <any>{};

        const saveMe = Object.assign({}, dbMigration, formData);
        saveMe.user = this.authCS.getUserId();
        saveMe.dbMigrationScriptCode = this.editorDbM.getValue();
        this.code.save(saveMe);

        const userData: IUser = (await this.userS.getById<IUser>(this.authCS.gUser._id).toPromise()).data;
        const userUpdateObj: IUser = <any>{};
        userUpdateObj._id = userData._id;
        userUpdateObj.executedMigrationScripts = userData.executedMigrationScripts;
        userUpdateObj.executedMigrationScripts = userUpdateObj.executedMigrationScripts || {};
        if (formData.isScriptExecutedCalculated) userUpdateObj.executedMigrationScripts[saveMe.name] = true;
        else userUpdateObj.executedMigrationScripts[saveMe.name] = false;
        await this.userS.put<IUser>(this.authCS.gUser._id, userUpdateObj, { select: IModelBaseProps._id }).toPromise();

        try {
            this.loading.form = true;
            this.lastError = undefined;
            this.monacoS.clearEditorDecorations(this.editorDbM, this.monacoDecorations);
            let res;
            if (this.data.mode === EFormMode.ADD) res = await this.dbMigrationS.post<IDBMigration>(saveMe).toPromise();
            else if (this.data.mode === EFormMode.EDIT) res = await this.dbMigrationS.put<IDBMigration>(saveMe._id, saveMe, { select: IModelBaseProps._id }).toPromise();

            if (this.data.mode === EFormMode.ADD) this.ns.showSuccess(this.constantsS.dbMigration.addSuccess);
            else this.ns.showSuccess(this.constantsS.dbMigration.editSuccess);
            this.data.eventChannel.emit({
                action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
                data: res,
            });
            this.eventCenterS.dbMigrationSavedAndUpdate.next(true);
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save database migration.');
            this.lastError = e.error;
            this.tab = this.tab || {};
            this.tab.axiosResponse = { data: e.error };
            this.monacoS.highlightErrorInMonacoEditor(this.editorDbM, <any>this.tab, 'MainSandbox.ts', this.monacoDecorations);
        }
        this.cd.detectChanges();
    }

    resetForm() {
        this.formData = undefined;
        this.editorDbM?.setRecordedChanges(null);
        if (this.editorDbM && this.editorDbM.getValue()) this.editorDbM.setValue('');
        this.monacoS.clearEditorDecorations(this.editorDbM, this.monacoDecorations);
        this.eventCenterS.dbMigration.detectChangesForm.next(Math.random());
    }

    showInsertCodeModel() {
        this.generalCS.messageReceivedFor = EMessageReceivedFor.All;
        this.insertCodeModalC.showModal(EComponentNames.DatabasesMigrationFormC);
    }

    async editorGenerated(editor) {
        this.editorDbM = editor;
        this.code.applyEditor().then();
        await this.monacoS.loadSchemaEditorSettings(this.BE_HOST_PORT, this.authCS.getUserId(), null);
        this.monacoS.addSaveCodeKeyBinding(editor, (ed: ICodeEditor) => {
            if (this.form.valid) this.save();
        });
        this.monacoS.addInsertCodeKeyBinding(editor, (ed: ICodeEditor) => {
            this.generalCS.messageReceivedFor = EMessageReceivedFor.All;
            if (this.data.mode !== EFormMode.VIEW) this.insertCodeModalC.showModal(EComponentNames.DatabasesMigrationFormC);
        });
        this.subscriptions.push(this.generalS.messageReceived.subscribe((eventData: IDocsEventData) => {
            if (eventData.type && eventData.type === EDocsEventType.TEXT_COPIED && eventData.componentName === EComponentNames.DatabasesMigrationFormC) {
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
        this.eventCenterS.dbMigrationSavedAndUpdate.next(false);
    }
}
