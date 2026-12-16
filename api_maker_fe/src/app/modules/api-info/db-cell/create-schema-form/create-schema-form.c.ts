import { ChangeDetectorRef, Component, OnDestroy, OnInit, ViewChild, ViewEncapsulation } from '@angular/core';
import { FormBuilder } from '@angular/forms';
import { MonacoEditorC } from 'common/app/components/monaco-editor/monaco-editor.c';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { IEventData } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { MonacoCS } from 'common/app/services/monaco-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EBSONType } from 'src/app/enums/shared/EBSONType';
import { ICollection } from 'src/app/interfaces/shared/db/ICollection';
import { IDatabase } from 'src/app/interfaces/shared/db/IDatabase';
import { IInstance } from 'src/app/interfaces/shared/models/IInstance';
import { ISchema, ISchema_P } from 'src/app/interfaces/shared/models/ISchema';
import { IMongoSchemaRes } from 'src/app/interfaces/shared/plugins/mongodb-schema/IMongoSchemaRes';
import { InstanceS } from 'src/app/services/models/instance.s';
import { SchemaS } from 'src/app/services/models/schema.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { IAPIResponse, IResponseError } from 'src/assets/schema-types/types';
import { InsertCodeModalC } from '../../../../../../common/app/components/insert-code-modal/insert-code-modal.c';
import { MonacoEditorModalC } from '../../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.c';
import { EMessageReceivedFor } from '../../../../../../common/app/enums/EMessageReceivedFor';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { environment } from '../../../../../environments/environment';
import { EMonacoLanguage } from '../../../../enums/shared/EMonacoLanguage';
import { EComponentNames } from '../../../../enums/shared/fe/EComponentNames';
import { IApiVersion } from '../../../../interfaces/shared/models/IApiVersion';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { EDocsEventType, IDocsEventData } from '../../../../interfaces/shared/monaco-types/IEditorTypesLoadRequest';
import { IAPIListTab } from '../../../../interfaces/shared/pages/api-list/IAPIListTab';
import { EGitSyncType } from '../../../../enums/shared/git/EGitSyncType';
import { DbCellCommonS } from '../services/db-cell-common-s.service';

import { editor } from '../../../../../types/monaco/monaco';
import ICodeEditor = editor.ICodeEditor;
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';

@Component({
    selector: 'app-create-schema-form',
    templateUrl: './create-schema-form.c.html',
    encapsulation: ViewEncapsulation.None,
})
export class CreateSchemaFormC implements OnInit, OnDestroy {
    EGitSyncType = EGitSyncType;
    mode: EFormMode = EFormMode.ADD;
    loading = { form: false };
    EFormMode = EFormMode;
    subscriptions: ISubscription[] = [];

    analysisData: IMongoSchemaRes = <any><Partial<IMongoSchemaRes>>{ fields: [] };
    analysisDataDiff: IMongoSchemaRes = <any><Partial<IMongoSchemaRes>>{ fields: [] };
    schemaData: ISchema = <any><ISchema_P>{ properties: {} };
    bsonTypes: string[] = [];

    editorOptionsAnalysis: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        language: 'json',
        contextmenu: false,
    };

    editorOptionsSchema: IStandaloneEditorConstructionOptions = {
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

    @ViewChild('editorSchemaNative') public editorSchemaNative: MonacoEditorC;
    @ViewChild('monacoEditorModalC') viewDockerfileModelC: MonacoEditorModalC;

    shouldLoadMonacoEditor = false;
    /** The tab on screen : the dialog opens on the schema, whatever tab it was closed on. */
    activeTab = 0;
    /** Whether the tab Data Analysis holds the analysis of this table : a new schema loads it when the dialog opens,
     *  a saved one the first time the tab is opened. */
    analysisShown = false;

    monacoDecorations = [];
    tab: IAPIListTab;

    // non db properties
    editorSchema: MonacoEditorProxy;
    editorAnalysis: MonacoEditorProxy;
    isDiffEditorEnable: boolean = false;
    BE_HOST_PORT = environment.BE_HOST_PORT;
    codeVersions?: IApiVersion[];
    modalTitle: string;

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        private schemaS: SchemaS,
        private instanceS: InstanceS,
        public generalS: GeneralCS,
        private authCS: AuthCS<IUser>,
        public eventCenterS: EventCenterS,
        private validationS: DbCellCommonS,
        private monacoS: MonacoCS,
        public constantsS: ConstantsS,
        private cd: ChangeDetectorRef,
        private notificationS: NotificationCS,
        private confirmationService: ConfirmationService,
        public generalCS: GeneralCS,
    ) {
    }

    ngOnInit(): void {
        this.subscriptions.push(this.eventCenterS.apiCell.eventChannelSchema.subscribe(async (data: IEventData) => {
            if (!data) return;
            if (data.action === EFormAction.OPEN_FORM_IN_DECIDE_MODE) {
                this.loading.form = true;

                const instanceName: string = this.eventCenterS.instance.selectedInstances.value?.[0]?.name;
                const databaseName: string = this.eventCenterS.database.selectedDatabases.value?.[0]?.db;
                const collectionName: string = this.eventCenterS.collection.selectedCollections.value?.[0]?.name;

                const currentSchema: ISchema = await this.schemaS.getSchemaFromIDC(instanceName, databaseName, collectionName);
                if (currentSchema) {
                    this.eventCenterS.apiCell.eventChannelSchema.emit({
                        action: EFormAction.OPEN_FORM_IN_EDIT_MODE,
                        data: currentSchema,
                    });
                } else this.eventCenterS.apiCell.eventChannelSchema.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
                setTimeout(async () => {
                    if (data.isOpen === 'compareMode') await this.syncSchema();
                }, 500);
                this.loading.form = false;
            } else if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE) {
                this.mode = EFormMode.EDIT;
                this.schemaData = data.data;
                this.showModal();
                this.patchForm(this.schemaData);
            } else if (data.action === EFormAction.OPEN_FORM_IN_VIEW_MODE) {
                this.mode = EFormMode.VIEW;
                // this.form.patchValue(this.data.formData);
                // this.form.disable();
                this.showModal();
            } else if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE) {
                this.mode = EFormMode.ADD;
                this.loading.form = true;
                this.resetForm();
                this.showModal();
                this.analysisData = await this.loadAnalysisData();
                this.analysisShown = true;
                setTimeout(() => {
                    this.generalCS.setValueInEditor<CreateSchemaFormC>(this, 'editorSchema', this.analysisData.fieldsString);
                    this.generalCS.setValueInEditor<CreateSchemaFormC>(this, 'editorAnalysis', this.generalS.stringify(this.analysisData.fields));
                }, 500);
                this.loading.form = false;
            }
        }));
        for (const key of _.keys(EBSONType)) this.bsonTypes.push(key);
    }

    @ViewChild('insertCodeModalC') insertCodeModalC: InsertCodeModalC;
    /** Puts a version of the code into the editor. Nothing is saved, the user reviews it & updates the schema. */
    loadVersionIntoEditor(code: string) {
        if (this.isDiffEditorEnable) this.resetSchemaSyncEditor();
        this.generalCS.setValueInEditor<CreateSchemaFormC>(this, 'editorSchema', code);
    }

    /** The revert replaced the row in the database, so the form is put back on what is stored now. */
    async reloadSchemaAfterRevert() {
        const reverted: ISchema = await this.schemaS.getSchemaFromIDC(this.schemaData.instanceName, this.schemaData.databaseName, this.schemaData.collectionName);
        if (!reverted) return;

        this.schemaData = reverted;
        if (this.isDiffEditorEnable) this.resetSchemaSyncEditor();
        this.patchForm(this.schemaData);
        this.eventCenterS.schemaSaved.next(true);
    }

    showInsertCodeModel() {
        this.generalCS.messageReceivedFor = EMessageReceivedFor.Schema;
        this.insertCodeModalC.showModal(EComponentNames.CreateSchemaFormC);
    }

    async editorGenerated(editor) {
        this.editorSchema = editor;
        // The editor holds settings (`typesFor="settings"`) : it asks for its own types, the ones of what settings find.
        this.monacoS.addSaveCodeKeyBinding(editor, (ed: ICodeEditor) => {
            if (!this.isDiffEditorEnable) this.save(false);
        });
        this.monacoS.addInsertCodeKeyBinding(editor, (ed: ICodeEditor) => {
            this.generalCS.messageReceivedFor = EMessageReceivedFor.Schema;
            this.insertCodeModalC.showModal(EComponentNames.CreateSchemaFormC);
        });
        this.subscriptions.push(this.generalS.messageReceived.subscribe((eventData: IDocsEventData) => {
            if (eventData.type && eventData.type === EDocsEventType.TEXT_COPIED && eventData.componentName === EComponentNames.CreateSchemaFormC) {
                this.monacoS.insertAtCursor(editor, eventData.selectedText);
                this.insertCodeModalC.hideModal();
            }
        }));
    }

    resetForm() {
        this.schemaData = <any><ISchema_P>{ properties: {} };
        if (this.editorSchema) this.editorSchema.setValue('');
        if (this.editorAnalysis) this.editorAnalysis.setValue('');
    }

    patchForm(data: ISchema) {
        setTimeout(() => {
            if (this.editorSchema) this.editorSchema.setValue(data.propertiesCode);
            if (this.editorAnalysis) this.editorAnalysis.setValue('');
        }, 500);
    }

    async loadAnalysisData() {
        const instances: IInstance [] = this.eventCenterS.instance.selectedInstances.value;
        const databases: IDatabase [] = this.eventCenterS.database.selectedDatabases.value;
        const collections: ICollection [] = this.eventCenterS.collection.selectedCollections.value;
        try {
            const resp: IAPIResponse<any> = await this.instanceS.getSchema<IMongoSchemaRes>(instances[0], databases[0].db, collections[0].name).toPromise();
            for (const warning of resp.warnings || []) this.notificationS.showWarning(warning.message);
            return resp.data;
        } catch (e) {
            return <any><Partial<IMongoSchemaRes>>{ fields: [] };
        }
    }

    // if any change in this section, please do in backend in generateSchemaAndSave
    async validateAndSetBeforeSave() {
        this.schemaData.instanceName = <any>this.eventCenterS.instance.selectedInstances.value[0].name;
        this.schemaData.collectionName = this.schemaData.collectionName = this.eventCenterS.collection.selectedCollections.value[0].name;
        this.schemaData.databaseName = this.eventCenterS.database.selectedDatabases.value[0].db;
        this.schemaData.propertiesCode = this.editorSchema.getValue();
        this.schemaData.user = <any>this.authCS.getUserId();
        // "name" is inside propertiesCode, backend picks it up from there. It is folder name of the schema in git.
    }

    async save(shouldClose: boolean) {
        try {
            const valid = this.validateAndSetBeforeSave();
            if (!valid) return;
            this.loading.form = true;
            this.lastError = undefined;
            this.monacoS.clearEditorDecorations(this.editorSchema, this.monacoDecorations);
            let res: IAPIResponse<ISchema>;
            if (this.mode === EFormMode.ADD) res = await this.schemaS.post<ISchema>(this.schemaData).toPromise();
            else if (this.mode === EFormMode.EDIT) res = await this.schemaS.put<ISchema>(this.schemaData._id, this.schemaData, { select: IModelBaseProps._id }).toPromise();

            this.ns.showSuccess(`Schema ${this.mode === EFormMode.ADD ? 'added' : 'updated'} successfully.`);
            if (res.warnings?.length) {
                // Saved, but a relation names a table or a column that is not there : say it, not only behind a link
                for (const warning of res.warnings) this.notificationS.showWarning((<any>warning).message);
                this.lastError = <any>res.warnings;
                this.modalTitle = 'Warnings';
            } else {
                if (shouldClose) this.hideModal();
            }

            this.eventCenterS.apiCell.eventChannelSchema.emit({
                action: this.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
            });
            this.eventCenterS.schemaSaved.next(true);
            this.eventCenterS.database.selectedDatabases.next([...this.eventCenterS.database.selectedDatabases.value]);
            // this.eventCenterS.collection.selectedCollections.next(this.eventCenterS.collection.selectedCollections.value);
            // this.eventCenterS.apiCell.checkIsHavingSchemaAPI.next(++this.eventCenterS.eventCounter);
            this.loading.form = false;
        } catch (e) {
            const errors: IResponseError[] = e?.error?.errors || [];
            if (errors.length) this.notificationS.showError(errors[0].message);
            this.loading.form = false;
            this.lastError = e.error;
            this.modalTitle = 'Error info';
            this.tab = this.tab || {};
            this.tab.axiosResponse = { data: e.error };
            this.monacoS.highlightErrorInMonacoEditor(this.editorSchema, <any>this.tab, 'MainSandbox.ts', this.monacoDecorations);
        }
    }

    async removePermanentDialog() {
        this.confirmationService.confirm({
            message: this.constantsS.schema.removePermanentConfirm(this.schemaData?.collectionName),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        this.loading.form = true;
        const res = await this.schemaS.permanentDelete<ISchema>(this.schemaData._id).toPromise();
        this.loading.form = false;
        if (res.success) {
            this.notificationS.showSuccess(this.constantsS.schema.removePermanent);
            this.hideModal();
            this.eventCenterS.schemaSaved.next(true);
            // this.eventCenterS.apiCell.checkIsHavingSchemaAPI.next(++this.eventCenterS.eventCounter);
        } else {
            this.notificationS.showErrorFromResponse(res, this.constantsS.schema.removePermanentError);
        }
    }

    showModal() {
        this.lastError = undefined;
        this.activeTab = 0;
        this.analysisShown = false;
        this.shouldLoadMonacoEditor = true;
        setTimeout(() => {
            this.editorSchemaNative.createEditor();
            this.isDiffEditorEnable = false;
            $('#idCreateSchemaForm').modal('show');
        }, 100);
    }

    hideModal() {
        $('#idCreateSchemaForm').modal('hide');
    }

    /** A tab opened. The analysis of a saved schema is read the first time its tab is : the editor of that tab was empty. */
    async tabChanged(index: number) {
        this.activeTab = index;
        if (index !== 1 || this.analysisShown || this.mode === EFormMode.ADD) return;
        this.analysisShown = true;
        this.loading.form = true;
        this.cd.detectChanges();
        this.analysisData = await this.loadAnalysisData();
        this.generalCS.setValueInEditor<CreateSchemaFormC>(this, 'editorAnalysis', this.generalS.stringify(this.analysisData.fields));
        this.loading.form = false;
        this.cd.detectChanges();
    }

    async syncSchema() {
        this.loading.form = true;
        this.isDiffEditorEnable = true;
        this.analysisDataDiff = await this.loadAnalysisData();
        await this.editorSchemaNative.initDiffEditor(this.editorSchema.getValue(), this.analysisDataDiff.fieldsString, 'typescript', true, true);
        this.loading.form = false;
    }

    async resetSchemaSyncEditor() {
        this.isDiffEditorEnable = false;
        const changedString = this.editorSchemaNative.editorDiff.getModel().original.getValue();
        this.editorSchemaNative.createEditor(changedString);
    }

    viewError() {
        this.viewDockerfileModelC.showModal(this.generalS.stringify(this.lastError), EMonacoLanguage.json);
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
