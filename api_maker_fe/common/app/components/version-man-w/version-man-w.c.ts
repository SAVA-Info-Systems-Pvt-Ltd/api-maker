import { ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit, Output, ViewChild } from '@angular/core';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { IModelBaseProps } from '../../../assets/schema-types/InterfaceProps';
import { EApiRequestBodyType } from '../../../assets/schema-types/types';
import { EFormAction } from '../../enums/EFormAction';
import { EFormMode } from '../../enums/EFormMode';
import { IEventData, IFormDataInstance } from '../../enums/IFormDataInstance';
import { EAPICategory } from '../../enums/shared/EAPICategory';
import { EMonacoLanguage } from '../../enums/shared/EMonacoLanguage';
import { IApiVersion } from '../../interfaces/shared/models/IApiVersion';
import { IUser } from '../../interfaces/shared/models/IUser';
import { IUtilityClasses } from '../../interfaces/shared/models/IUtilityClasses';
import { IAPIListTab } from '../../interfaces/shared/pages/api-list/IAPIListTab';
import { ApiCS } from '../../services/api-c.s';
import { AuthCS } from '../../services/auth-c.s';
import { ConstantsCS } from '../../services/constants-c.s';
import { EventCenterCS } from '../../services/event-center-c.s';
import { FEStoreCS } from '../../services/fe-store-c.s';
import { GeneralCS } from '../../services/general-c.s';
import { NotificationCS } from '../../services/notification-c.s';
import { MonacoEditorModalC } from '../monaco-editor-modal/monaco-editor-modal.c';
import { VersionsModalC } from '../versions-modal/versions-modal.c';
import { editor } from '../../../../src/types/monaco/monaco';
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;

@Component({
    selector: 'app-version-man-w',
    templateUrl: './version-man-w.c.html',
})
export class VersionManWC implements OnInit, OnDestroy {
    tab: IAPIListTab;

    @Input('tab') set setTab(value: IAPIListTab) {
        if (!value) return;
        this.tab = value;
        value.saveVersionCode = <any>this.saveVersionCode.bind(this);
    }

    @Input('modalId') modalId: string;
    @Input('isModel') isModel: boolean;
    @Input('isFromUtilityClass') isFromUtilityClass: boolean;
    @Input('projectType') projectType: string;
    @Input('hostAndPort') hostAndPort: string;
    @Input('docsHostAndPort') docsHostAndPort: string;
    @Input() editorOptionsVersions: IStandaloneEditorConstructionOptions;
    @Output('saveVersionCode') saveVersionCodeEvent = new EventEmitter<{ tabTemp: IAPIListTab; savingHook?: boolean; }>();
    @Output() insertCodeModelEvent = new EventEmitter<boolean>();
    @Output() utilityClassModalClosed = new EventEmitter<boolean>();

    subscriptions: ISubscription[] = [];
    EAPICategory = EAPICategory;
    isModelOpen: boolean = false;

    data: IFormDataInstance<any> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    editorOptionsMonacoEditorModal: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        language: 'json',
        contextmenu: true,
    };


    @ViewChild('versionsModelC') VersionsModelC: VersionsModalC;
    @ViewChild('monacoEditorModalC') viewDockerfileModelC: MonacoEditorModalC;

    constructor(public generalS: GeneralCS,
                private notificationCS: NotificationCS,
                public eventCenterCS: EventCenterCS,
                public feStoreCS: FEStoreCS,
                public constantsCS: ConstantsCS,
                public apiCS: ApiCS,
                private authCS: AuthCS<IUser>,
                public cd: ChangeDetectorRef,
                private confirmationService: ConfirmationService,
    ) {
    }

    ngOnInit(): void {
        this.subscriptions.push(this.data.eventChannel.subscribe((data: IEventData) => {
            if (!data) return;
            if (data.action === EFormAction.SAVED) {
                const dataItem = <any>data.data;
                dataItem.apiCodeStr = (this.tab.editorCode?.getValue() || '');
                if (dataItem.isActive) for (const v of this.tab.api.codeVersions) v.isActive = false;
                this.tab.api.codeVersions.push(this.tab.api.selectedVersion = dataItem);
            } else if (data.action === EFormAction.UPDATED) {
                const dataItem = <any>data.data;
                if (dataItem.isActive) {
                    for (const v of this.tab.api.codeVersions) {
                        v.isActive = false;
                        if (dataItem.version === v.version) v.isActive = true;
                    }
                }
                this.tab.api.selectedVersion = dataItem;
            }
            this.VersionsModelC.hideModal();
        }));
    }

    async addNewVersion() {
        this.data.formData = undefined;
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.VersionsModelC.showModal(this.tab.api.name);
    }

    async editVersion() {
        this.data.formData = this.tab.api.selectedVersion;
        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.VersionsModelC.showModal(null);
    }

    async deleteVersionDialog() {
        this.confirmationService.confirm({
            message: this.constantsCS.version.removePermanentConfirm(this.tab.api.selectedVersion?.name || this.tab.api.selectedVersion?.version),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.deleteVersion();
            },
        });
    }

    async deleteVersion() {
        if (this.tab.api.selectedVersion.version === '-1') {
            this.notificationCS.showWarning('You can not remove original version.');
            return;
        }
        this.tab.api.codeVersions.splice(this.tab.api.codeVersions.indexOf(this.tab.api.selectedVersion), 1);
        this.tab.api.selectedVersion = this.tab.api.selectedVersionHookTesting = _.find(this.tab.api.codeVersions || [], { isActive: true });
        this.tab.editorCode?.setValue(this.tab.api.selectedVersion.apiCodeStr || '');
        this.tab.saveVersionCode(this.tab);
        this.cd.detectChanges();
    }

    async makeActive() {
        for (const v of this.tab.api.codeVersions) v.isActive = false;
        this.tab.api.selectedVersion.isActive = true;
        this.tab.saveVersionCode(this.tab);
    }

    async takeBackupOfCurrentMonacoValue(newVersion: IApiVersion) {
        this.apiCS.setCodeToAppropriateVersion(this.tab); // this.tab.api.selectedVersion still have old version so take backup.

        // console.log(`OLD: ${this.tab.api.selectedVersion.version}`);
        // console.log(this.tab.api.selectedVersion.apiCodeStr);
        this.tab.api.selectedVersion = newVersion;

        // console.log(`New: ${this.tab.api.selectedVersion.version}`);
        // console.log(this.tab.api.selectedVersion.apiCodeStr);
        await this.codeVersionChanged();
    }

    async codeVersionChanged() {
        const version = this.tab.api.selectedVersion;

        if (this.tab.testHook) {
            console.log('Code version is changed in test hook mode.');
        } else {
            // custom API then
            if (this.tab.apiCategory.id === EAPICategory.CUSTOM_APIS
                || this.tab.apiCategory.id === EAPICategory.EVENTS
                || this.tab.apiCategory.id === EAPICategory.SCHEDULERS
                || this.tab.apiCategory.id === EAPICategory.WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE
                || this.tab.apiCategory.id === EAPICategory.UTILITY_CLASS
            ) {
                this.tab.editorCode?.setValue(version.apiCodeStr || ''); // the tab has no editor while Monaco is still loading
            }
        }
    }

    async saveVersionCode(tabTemp: IAPIListTab, savingHook?: boolean) {
        if (this.isFromUtilityClass) {
            const active: IApiVersion = _.find(tabTemp.api.codeVersions, { isActive: true });
            if (savingHook) {
                tabTemp.api.selectedVersionHook.hookCode = tabTemp.editorCode.getValue();
            } else this.apiCS.setCodeToAppropriateVersion(this.tab);
            if (tabTemp.api.id) {
                const utilityClass: IUtilityClasses = <any>{};
                utilityClass.utilityClassCode = active.apiCodeStr;
                utilityClass.versions = tabTemp.api.codeVersions;
                utilityClass.name = this.eventCenterCS.utilityClasses.name;
                utilityClass.active = true;
                utilityClass.utilityClassCode = tabTemp.api.selectedVersion.apiCodeStr;
                utilityClass._id = tabTemp.api.id;
                utilityClass.guid = tabTemp.api.guid;
                utilityClass.user = this.authCS.gUser._id;

                try {
                    await this.feStoreCS.putUtilityClasses(this.hostAndPort, utilityClass._id, utilityClass, { select: IModelBaseProps._id }).toPromise();
                    this.eventCenterCS.utilityClasses.saveUtility.next(utilityClass);
                    this.notificationCS.showSuccess('Changes saved.');
                    this.eventCenterCS.utilityClasses.removeRevertSave.next(null);
                } catch (e) {
                    this.notificationCS.showErrorMessageFromErrorObject(e);
                    this.eventCenterCS.lastUtilityClassError = e.error;
                    this.eventCenterCS.utilityClasses.detectChangesForm.next(Math.random());
                }
            } else {
                const utilityClass: IUtilityClasses = <any>{};
                utilityClass.utilityClassCode = active.apiCodeStr;
                utilityClass.versions = tabTemp.api.codeVersions;
                utilityClass.user = this.authCS.getUserId();
                utilityClass.name = this.eventCenterCS.utilityClasses.name;

                try {
                    const res = await this.feStoreCS.postUtilityClasses(this.hostAndPort, utilityClass).toPromise();

                    this.notificationCS.showSuccess('Changes saved.');
                    if (res.success) await this.eventCenterCS.utilityClasses.refreshGrid.next(null);
                } catch (e) {
                    this.notificationCS.showErrorMessageFromErrorObject(e);
                }
            }
        } else {
            this.saveVersionCodeEvent.emit({
                tabTemp,
                savingHook,
            });
        }
    }

    viewError() {
        this.viewDockerfileModelC.showModal(this.generalS.stringify(this.apiCS.lastError), EMonacoLanguage.json);
    }

    ngOnDestroy(): void {
        for (const sub of this.subscriptions) sub.unsubscribe();
    }

    protected readonly EApiRequestBodyType = EApiRequestBodyType;
}
