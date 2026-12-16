import { ChangeDetectorRef, Component, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { debounceTime } from 'rxjs/operators';
import { EInstanceApiWidgetMode } from 'src/app/enums/pages/api-settings/EInstanceApiWidgetMode';
import { ICollection } from 'src/app/interfaces/shared/db/ICollection';
import { IInstanceApiSettings } from 'src/app/interfaces/shared/models/IInstanceApiSettings';
import { ISupportedAPI } from 'src/app/interfaces/shared/pages/api-list/ISupportedAPI';
import { GroupS } from 'src/app/services/models/group.s';
import { InstanceApiSettingsS } from 'src/app/services/models/instance-api-settings-s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { NavigationS } from 'src/app/services/utils/navigation.s';
import { EAPIAccessType, IAPIResponse } from 'src/assets/schema-types/types';
import { IDefaultContent, IDefaultContentQuery_P } from 'src/app/interfaces/shared/IDefaultContent';
import { InsertCodeModalC } from '../../../../../../common/app/components/insert-code-modal/insert-code-modal.c';
import { MonacoEditorModalC } from '../../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.c';
import { EMessageReceivedFor } from '../../../../../../common/app/enums/EMessageReceivedFor';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { MonacoCS } from '../../../../../../common/app/services/monaco-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { environment } from '../../../../../environments/environment';
import { EAPICategory } from '../../../../enums/shared/EAPICategory';
import { EAPIId } from '../../../../enums/shared/EAPIId';
import { EMonacoLanguage } from '../../../../enums/shared/EMonacoLanguage';
import { EComponentNames } from '../../../../enums/shared/fe/EComponentNames';
import { IDatabase } from '../../../../interfaces/shared/db/IDatabase';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { EDocsEventType, IDocsEventData } from '../../../../interfaces/shared/monaco-types/IEditorTypesLoadRequest';
import { IAPIListTab } from '../../../../interfaces/shared/pages/api-list/IAPIListTab';
import { InstanceS } from '../../../../services/models/instance.s';
import { editor } from '../../../../../types/monaco/monaco';
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import ICodeEditor = editor.ICodeEditor;
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';
import { EGitSyncType } from 'src/app/enums/shared/git/EGitSyncType';

@Component({
    selector: 'app-w-instance-api-settings',
    templateUrl: './instance-api-settings.c.html',
    styles: [`
    `],
})
export class InstanceApiSettingsC implements OnInit, OnDestroy {
    EGitSyncType = EGitSyncType;
    @Input() mode: EInstanceApiWidgetMode = EInstanceApiWidgetMode.API;
    @Input() insertCodeModalC: InsertCodeModalC;

    loading = { form: false };
    subscriptions: ISubscription[] = [];
    data: { selectedItem: ISupportedAPI | ICollection | IDatabase } = <any>{};
    EInstanceApiWidgetMode = EInstanceApiWidgetMode;
    EAPIAccessType = EAPIAccessType;
    editorInsApiSettingApiCode: MonacoEditorProxy;
    editorOptionsInsApiSettingApi: IStandaloneEditorConstructionOptions = {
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

    insApiSetting: IInstanceApiSettings = <any>{};
    /**
     * What the editor was last given, or what it saved : the item and its code. A save, here or in the card next to
     * this one, makes the lists above load again, and the same item is read again a moment later (sometimes twice) :
     * when the server still holds that very code the editor is left alone, so what was typed since is not replaced.
     */
    private editorHolds: { id: string; code: string } | null = null;
    /** Counts the loads and the saves : a load which a newer load or a save overtook is dropped when its answer comes. */
    private loadSeq = 0;
    BE_HOST_PORT = environment.BE_HOST_PORT;
    monacoDecorations = [];
    tab: IAPIListTab;
    modalId: string;

    @ViewChild('monacoEditorModalC') viewDockerfileModelC: MonacoEditorModalC;

    constructor(private groupS: GroupS,
                private navigationS: NavigationS,
                private ns: NotificationCS,
                private instanceS: InstanceS,
                private authCS: AuthCS<IUser>,
                public eventCenterS: EventCenterS,
                public constantsS: ConstantsS,
                private monacoS: MonacoCS,
                public generalCS: GeneralCS,
                public instanceApiSettingsS: InstanceApiSettingsS,
                private confirmationService: ConfirmationService,
                public cd: ChangeDetectorRef,
    ) {
    }

    ngOnInit(): void {
        if (this.mode === EInstanceApiWidgetMode.API) {
            this.subscriptions.push(this.eventCenterS.colApi.selectedApi.pipe(debounceTime(300)).subscribe(async (api: ISupportedAPI) => {
                // eslint-disable-next-line no-return-assign
                if (!api) return this.data.selectedItem = undefined;
                this.data.selectedItem = api;
                await this.setDataInForm(this.data.selectedItem);
                this.cd.detectChanges();
            }));
            this.modalId = 'idMonacoEditorModalInInsApiSettings';
        } else if (this.mode === EInstanceApiWidgetMode.Collection) {
            this.subscriptions.push(this.eventCenterS.collection.selectedCollections.pipe(debounceTime(300)).subscribe(async (collections: ICollection[]) => {
                // eslint-disable-next-line no-return-assign
                if (!collections || collections.length === 0) return this.data.selectedItem = undefined;
                this.data.selectedItem = collections[0];
                this.lastError = undefined;
                await this.setDataInForm(this.data.selectedItem);
                this.cd.detectChanges();
            }));
            this.modalId = 'idMonacoEditorModalInColSettings';
        } else if (this.mode === EInstanceApiWidgetMode.Database) {
            this.subscriptions.push(this.eventCenterS.database.selectedDatabases.pipe(debounceTime(300)).subscribe(async (databases: IDatabase[]) => {
                // eslint-disable-next-line no-return-assign
                if (!databases || databases.length === 0) return this.data.selectedItem = undefined;
                this.data.selectedItem = databases[0];
                this.lastError = undefined;
                await this.setDataInForm(this.data.selectedItem);
                this.cd.detectChanges();
            }));
            this.modalId = 'idMonacoEditorModalInDatabaseSettings';
        }
    }

    async setDataInForm(data: ISupportedAPI | ICollection | IDatabase) {
        const seq = ++this.loadSeq;
        this.loading.form = true;
        this.lastError = undefined;
        const settings = (await this.instanceApiSettingsS.getSettings(data, this.mode)) || <any>{};
        if (seq !== this.loadSeq) return; // overtaken : the newer load, or the save, shows what is true now.
        this.insApiSetting = settings;
        if (this.mode === EInstanceApiWidgetMode.API) this.setDataInFormCommon(seq);
        else if (this.mode === EInstanceApiWidgetMode.Collection) this.setDataInFormCommon(seq);
        else if (this.mode === EInstanceApiWidgetMode.Database) this.setDataInFormCommon(seq);
        this.loading.form = false;
    }

    async setDataInFormCommon(seq: number) {
        if (this.insApiSetting._id) {
            this.showInEditor(`${this.insApiSetting._id}`, this.insApiSetting.instanceApiSettingCode);
        } else if (!this.insApiSetting._id) {
            let apiCategory: EAPICategory;
            if (this.mode === EInstanceApiWidgetMode.API) apiCategory = EAPICategory.INSTANCE_API_SETTINGS_JSON;
            else if (this.mode === EInstanceApiWidgetMode.Database) apiCategory = EAPICategory.DATABASE_SETTINGS_JSON;
            else if (this.mode === EInstanceApiWidgetMode.Collection) apiCategory = EAPICategory.COLLECTION_SETTINGS_JSON;

            if (apiCategory) {
                // "name" is inside the code also, so it gets saved when user saves the code.
                const nameParams = this.getNameParams();
                const res = <IAPIResponse<IDefaultContent>>await this.instanceS.getDefaultContent<IDefaultContent>(this.BE_HOST_PORT, apiCategory, nameParams).toPromise();
                if (seq !== this.loadSeq) return; // settings were saved, or another item was picked, meanwhile.
                this.showInEditor(`default:${JSON.stringify(nameParams)}`, res.data?.code); // this string is used in backend also, change that place also.
            }
        }
        this.cd.detectChanges();
    }

    /** Gives the code to the editor, unless the editor was already given that code for that item (see editorHolds). */
    private showInEditor(id: string, code: string) {
        const isShownAlready = !!this.editorHolds && this.editorHolds.id === id && this.editorHolds.code === code;
        this.editorHolds = {
            id,
            code,
        };
        if (!isShownAlready) this.generalCS.setValueInEditor<InstanceApiSettingsC>(this, 'editorInsApiSettingApiCode', code);
    }

    /**
     * Parameters used by backend to generate default value of "name", which is folder name in git.
     */
    private getNameParams(): IDefaultContentQuery_P {
        if (!this.data.selectedItem) return {};

        const nameParams: IDefaultContentQuery_P = {
            user: this.authCS.getUserId(),
            instanceName: this.data.selectedItem.instanceName,
        };

        if (this.mode === EInstanceApiWidgetMode.API) {
            const tempSelectedItem: ISupportedAPI = <any>this.data.selectedItem;
            nameParams.databaseName = tempSelectedItem.databaseName;
            nameParams.collectionName = tempSelectedItem.collectionName;
            nameParams.apiId = tempSelectedItem.id;
        } else if (this.mode === EInstanceApiWidgetMode.Collection) {
            const tempSelectedItem: ICollection = <any>this.data.selectedItem;
            nameParams.databaseName = tempSelectedItem.databaseName;
            nameParams.collectionName = tempSelectedItem.name;
        } else if (this.mode === EInstanceApiWidgetMode.Database) {
            const tempSelectedItem: IDatabase = <any>this.data.selectedItem;
            nameParams.databaseName = tempSelectedItem.db;
        }
        return nameParams;
    }

    async editorGenerated(editor: MonacoEditorProxy) {
        this.editorInsApiSettingApiCode = editor;
        // The editor holds settings (`typesFor="settings"`) : it asks for its own types, the ones of what settings find.
        this.monacoS.addSaveCodeKeyBinding(editor, (ed: ICodeEditor) => {
            if (this.insApiSetting._id) this.save();
        });
        this.monacoS.addInsertCodeKeyBinding(editor, (ed: ICodeEditor) => {
            this.defineEditor();
            this.insertCodeModalC.showModal(EComponentNames.InstanceApiSettingsC);
        });
        this.subscriptions.push(this.generalCS.messageReceived.subscribe((eventData: IDocsEventData) => {
            if (eventData.type && eventData.type === EDocsEventType.TEXT_COPIED && eventData.componentName === EComponentNames.InstanceApiSettingsC) {
                if (
                    (this.generalCS.messageReceivedFor === EMessageReceivedFor.DatabaseSettings && this.mode === EInstanceApiWidgetMode.Database)
                    || (this.generalCS.messageReceivedFor === EMessageReceivedFor.CollectionSettings && this.mode === EInstanceApiWidgetMode.Collection)
                    || (this.generalCS.messageReceivedFor === EMessageReceivedFor.APISettings && this.mode === EInstanceApiWidgetMode.API)
                ) {
                    this.monacoS.insertAtCursor(editor, eventData.selectedText);
                    this.insertCodeModalC.hideModal();
                }
            }
        }));
    }

    defineEditor() {
        if (this.mode === EInstanceApiWidgetMode.Database) this.generalCS.messageReceivedFor = EMessageReceivedFor.DatabaseSettings;
        else if (this.mode === EInstanceApiWidgetMode.Collection) this.generalCS.messageReceivedFor = EMessageReceivedFor.CollectionSettings;
        else if (this.mode === EInstanceApiWidgetMode.API) this.generalCS.messageReceivedFor = EMessageReceivedFor.APISettings;
    }

    showInsertCodeModel() {
        this.defineEditor();
        this.insertCodeModalC.showModal(EComponentNames.InstanceApiSettingsC);
    }

    async save() {
        let formData: IInstanceApiSettings = <any>{};
        if (!this.data.selectedItem) return;

        let databaseName;
        if (this.mode === EInstanceApiWidgetMode.API) {
            databaseName = (<ISupportedAPI | ICollection>this.data.selectedItem).databaseName;
        } else if (this.mode === EInstanceApiWidgetMode.Collection) {
            databaseName = (<ISupportedAPI | ICollection>this.data.selectedItem).databaseName;
        } else if (this.mode === EInstanceApiWidgetMode.Database) {
            databaseName = (<IDatabase>this.data.selectedItem).db;
        }

        formData.instanceName = this.data.selectedItem.instanceName;
        formData.databaseName = databaseName;

        if (this.mode === EInstanceApiWidgetMode.API) {
            const tempSelectedItem: ISupportedAPI = <any>this.data.selectedItem;
            formData.collectionName = tempSelectedItem.collectionName;
            formData.apiId = tempSelectedItem.id;
            formData.instanceApiSettingCode = this.editorInsApiSettingApiCode.getValue();
        } else if (this.mode === EInstanceApiWidgetMode.Collection) {
            const tempSelectedItem: ICollection = <any>this.data.selectedItem;
            formData.collectionName = tempSelectedItem.name;
            formData.apiId = EAPIId.__COLLECTION_SETTINGS__;
            formData.instanceApiSettingCode = this.editorInsApiSettingApiCode.getValue();
        } else if (this.mode === EInstanceApiWidgetMode.Database) {
            const tempSelectedItem: IDatabase = <any>this.data.selectedItem;
            formData.collectionName = EAPIId.__DATABASE_SETTINGS__;
            formData.apiId = EAPIId.__DATABASE_SETTINGS__;
            formData.instanceApiSettingCode = this.editorInsApiSettingApiCode.getValue();
        }

        formData.user = this.authCS.getUserId();
        formData = Object.assign({}, this.insApiSetting || {}, formData);

        try {
            this.loading.form = true;
            this.lastError = undefined;
            this.monacoS.clearEditorDecorations(this.editorInsApiSettingApiCode, this.monacoDecorations);
            let res: IAPIResponse<IInstanceApiSettings>;
            if (!this.insApiSetting._id) {
                res = await this.instanceApiSettingsS.post<IInstanceApiSettings>(formData).toPromise();
                this.insApiSetting = res.data;
            } else if (this.insApiSetting._id) res = await this.instanceApiSettingsS.replace<IInstanceApiSettings>(this.insApiSetting._id, formData, { select: IModelBaseProps._id }).toPromise();
            this.ns.showSuccess('Settings saved successfully.');
            this.loadSeq++; // a load which began before this save answers with what was there before it.
            this.editorHolds = {
                id: `${this.insApiSetting._id}`,
                code: formData.instanceApiSettingCode,
            };

            const collection = this.eventCenterS.collection.selectedCollections.value[0];
            const db = this.eventCenterS.database.selectedDatabases.value[0];
            const instance = this.eventCenterS.instance.selectedInstances.value[0];

            if (this.mode === EInstanceApiWidgetMode.API) this.eventCenterS.collection.selectedCollections.next([collection]);
            else if (this.mode === EInstanceApiWidgetMode.Collection) this.eventCenterS.database.selectedDatabases.next([db]);
            else if (this.mode === EInstanceApiWidgetMode.Database) this.eventCenterS.instance.selectedInstances.next([instance]);

            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save instance.');
            this.lastError = e.error;
            this.tab = this.tab || {};
            this.tab.axiosResponse = { data: e.error };
            this.monacoS.highlightErrorInMonacoEditor(this.editorInsApiSettingApiCode, <any>this.tab, 'MainSandbox.ts', this.monacoDecorations);
        }
    }

    confirmMessage: string = '';
    async removePermanentDialog(mode: string) {
        if (mode === EInstanceApiWidgetMode.API) {
            this.confirmMessage = this.constantsS.instanceApiSettings.removePermanentConfirm;
            this.removePermanentDialogCommonCode(mode);
        } else if (mode === EInstanceApiWidgetMode.Collection) {
            this.confirmMessage = this.constantsS.instanceCollectionSettings.removePermanentConfirm;
            this.removePermanentDialogCommonCode(mode);
        } else if (mode === EInstanceApiWidgetMode.Database) {
            this.confirmMessage = this.constantsS.instanceDatabaseSettings.removePermanentConfirm;
            this.removePermanentDialogCommonCode(mode);
        }
    }

    removePermanentDialogCommonCode(mode: string) {
        this.confirmationService.confirm({
            message: this.confirmMessage,
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent(mode);
            },
        });
    }

    async removePermanent(mode: string) {
        this.loading.form = true;
        const res = await this.instanceApiSettingsS.permanentDelete<IInstanceApiSettings>(this.insApiSetting._id).toPromise();
        this.loading.form = false;
        if (mode === EInstanceApiWidgetMode.API) {
            if (res) {
                this.ns.showSuccess(this.constantsS.instanceApiSettings.removePermanent);
                this.eventCenterS.collection.selectedCollections.next([this.eventCenterS.collection.selectedCollections.value[0]]);
                this.resetObj();
            } else {
                this.ns.showErrorFromResponse(res, this.constantsS.instanceApiSettings.removePermanentError);
            }
        } else if (mode === EInstanceApiWidgetMode.Collection) {
            if (res) {
                this.ns.showSuccess(this.constantsS.instanceCollectionSettings.removePermanent);
                this.eventCenterS.database.selectedDatabases.next([this.eventCenterS.database.selectedDatabases.value[0]]);
                this.resetObj();
            } else {
                this.ns.showErrorFromResponse(res, this.constantsS.instanceCollectionSettings.removePermanentError);
            }
        } else if (mode === EInstanceApiWidgetMode.Database) {
            if (res) {
                this.ns.showSuccess(this.constantsS.instanceDatabaseSettings.removePermanent);
                this.eventCenterS.instance.selectedInstances.next([this.eventCenterS.instance.selectedInstances.value[0]]);
                this.resetObj();
            } else {
                this.ns.showErrorFromResponse(res, this.constantsS.instanceDatabaseSettings.removePermanentError);
            }
        }
    }

    resetObj() {
        this.insApiSetting = <any>{};
        this.cd.detectChanges();
    }

    viewError() {
        this.viewDockerfileModelC.showModal(this.generalCS.stringify(this.lastError), EMonacoLanguage.json);
    }

    ngOnDestroy(): void {
        this.generalCS.unsubscribe(this.subscriptions);
    }
}
