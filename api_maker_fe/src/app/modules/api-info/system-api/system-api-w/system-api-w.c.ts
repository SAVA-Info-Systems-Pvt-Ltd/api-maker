import { ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { Router } from '@angular/router';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { EQueryParam } from 'common/app/enums/EQueryParam';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EAPICategory } from 'src/app/enums/shared/EAPICategory';
import { IGroup } from 'src/app/interfaces/shared/models/IGroup';
import { ISystemApiSettings } from 'src/app/interfaces/shared/models/ISystemApiSettings';
import { ISupportedAPI } from 'src/app/interfaces/shared/pages/api-list/ISupportedAPI';
import { InstanceS } from 'src/app/services/models/instance.s';
import { SystemApiSettingsS } from 'src/app/services/models/system-api-settings-s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IModelBaseProps, ISupportedAPIParamProps } from '../../../../../assets/schema-types/InterfaceProps';
import { ERequestMethod, IQueryFormat } from '../../../../../assets/schema-types/types';
import { EAPIId } from '../../../../enums/shared/EAPIId';
import { EUserType } from '../../../../enums/shared/EUserType';
import { ILogApiLevelSettings, ILogProfile } from '../../../../interfaces/shared/models/ILogProfile';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { SystemApiFormC } from './system-api-form/system-api-form.c';

@Component({
    selector: 'app-system-api-w',
    templateUrl: './system-api-w.c.html',
})
export class SystemApiWC implements OnInit, OnDestroy {
    @Input('IsReadOnly') isReadOnly = false;
    @Input('showCheckbox') showCheckbox = true;
    @Input('IsDependentOnGroup') isDependentOnGroup = false;
    @Input('isLPM') isLPM = false;
    @Input('isFilterLogTable') isFilterLogTable = false;
    @Input('metaKeySelection') metaKeySelection = true;

    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    rows: ISupportedAPI[] = [];
    rowsMap: { [_id: string]: ISupportedAPI } = {};
    rowsMapName: { [name: string]: ISupportedAPI } = {};
    data: IFormDataInstance<ISystemApiSettings> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    selectedRows: ISupportedAPI[] = [];
    gridKey = IModelBaseProps._id;
    EUserType = EUserType;
    EAPICategory = EAPICategory;

    @ViewChild('systemApiFormC') systemApiFormC: SystemApiFormC;

    constructor(
        private systemApiSettingsS: SystemApiSettingsS,
        private instanceS: InstanceS,
        public generalS: GeneralCS,
        private notificationS: NotificationCS,
        private confirmationService: ConfirmationService,
        private navigationCS: NavigationCS,
        public authCS: AuthCS<IUser>,
        public constantsS: ConstantsS,
        public eventCenterS: EventCenterS,
        public cd: ChangeDetectorRef,
        public router: Router,
    ) {
    }

    /** The standalone page shows every column; the group / log-profile panes embed this as a narrow picker. */
    get isFullView(): boolean {
        return !this.isDependentOnGroup && !this.isLPM && !this.isFilterLogTable;
    }


    get emptyColSpan(): number {
        let count = 2; // name + url
        if (this.showCheckbox) count++;
        if (this.isFullView) count += 3; // index + access + actions
        if (this.isLPM) count++;
        return count;
    }

    ngOnInit(): void {
        this.loadGridData();

        this.subscriptions.push(this.data.eventChannel.subscribe((data: IEventData) => {
            if (data.action === EFormAction.SAVED || data.action === EFormAction.UPDATED) {
                this.systemApiFormC.hideModal();
                this.loadGridData();
            }
        }));

        if (this.isDependentOnGroup) {
            this.subscriptions.push(this.eventCenterS.group.selectedGroups.subscribe(async (group: IGroup[]) => {
                if (!group.length) return;
                await this.loadGridData();
            }));
        }

        if (this.isFilterLogTable || this.isLPM) {
            this.subscriptions.push(this.eventCenterS.filterInLog.refreshGrid.subscribe((data: any) => {
                if (!data) return;
                this.loadGridData();
            }));
        }
        this.generalS.setNewTitle('System APIs');
    }

    loadGridData() {
        if (this.isDependentOnGroup && this.eventCenterS.group.selectedGroups.value.length === 0) {
            this.resetGridAndUrl();
            return;
        }

        this.loading.grid = true;

        this.subscriptions.push(this.instanceS.systemAPIList().subscribe(async (res) => {
            if (res.success) {
                const systemApis: ISupportedAPI[] = <any>res.data;
                this.selectedRows = [];
                this.rows = systemApis;
                this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
                this.rowsMapName = _.keyBy(this.rows, ISupportedAPIParamProps.id);
            } else this.resetGridAndUrl();

            const queryParam: string = this.navigationCS.getQueryParam(EQueryParam.system_api)
                || (this.isFilterLogTable ? this.eventCenterS.filterInLog.systemApiIds.value.join(',') : this.eventCenterS.group.systemApiIds.value.join(','))
                || (this.isDependentOnGroup && this.eventCenterS.group.selectedGroups.value[0]?.queryParams?.systemApiNames ? this.eventCenterS.group.selectedGroups.value[0].queryParams.systemApiNames.join(',') : '');
            if (queryParam) {
                const urlArr = queryParam.split(',');
                const newSelectionArray = _.intersection(_.keys(this.rowsMap), urlArr); // intersection to remove current checked which are no longer useful because of parent value check

                const selectedApis: ISupportedAPI[] = [];
                for (const urlCollection of newSelectionArray) if (this.rowsMap[urlCollection]) selectedApis.push(this.rowsMap[urlCollection]);
                this.selectedRows = selectedApis;
                this.eventCenterS.group.systemApiIds.next(newSelectionArray);
                this.eventCenterS.group.systemApis.next(this.selectedRows);
                this.eventCenterS.filterInLog.systemApiIds.next(newSelectionArray);
            }
            if (this.isLPM) {
                if (this.eventCenterS.group.selectedGroups.value[0]?.queryParams?.systemApiNames?.length) {
                    const logProfile: ILogProfile = <any>this.eventCenterS.group.selectedGroups.value[0];
                    for (const eventName of logProfile?.queryParams?.systemApiNames) {
                        if (this.rowsMapName[eventName]) {
                            this.rowsMapName[eventName].saveResponseInLog = (<ILogApiLevelSettings>logProfile.systemApisLog?.[eventName])?.saveResponseInLog || false;
                        }
                    }
                    this.setResDataInEventCenter();
                }
            }
            this.loading.grid = false;
            this.cd.detectChanges();
        }));
    }

    async view() {
        const systemApiSettings = await this.getSystemApiSetting();
        if (systemApiSettings._id) this.data.formData = systemApiSettings;
        else this.data.formData = <ISystemApiSettings>{ apiId: this.selectedRows[0]._id };
        this.data.mode = EFormMode.VIEW;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_VIEW_MODE });
        this.systemApiFormC.showModal();
    }

    async add(dataItem: ISupportedAPI) {
        this.selectedRows = [dataItem];
        const systemApiSettings = await this.getSystemApiSetting();
        if (systemApiSettings._id) this.data.formData = systemApiSettings;
        else {
            this.data.formData = <ISystemApiSettings>{
                apiId: dataItem.id,
                hideEnableCachingCheckbox: dataItem.hideEnableCachingCheckbox,
            };
        }
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.systemApiFormC.showModal();
    }

    async edit(dataItem: ISupportedAPI) {
        this.selectedRows = [dataItem];
        const systemApiSettings = await this.getSystemApiSetting();
        if (systemApiSettings._id) this.data.formData = systemApiSettings;
        else {
            this.data.formData = <ISystemApiSettings>{
                apiId: dataItem.id,
                hideEnableCachingCheckbox: dataItem.hideEnableCachingCheckbox,
            };
        }
        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.systemApiFormC.showModal();
    }

    async getSystemApiSetting() {
        try {
            const arr = (await this.systemApiSettingsS.query<ISystemApiSettings>(<IQueryFormat>{
                find: <ISystemApiSettings>{
                    user: this.authCS.getUserId(),
                    apiId: this.selectedRows[0]._id,
                },
            }).toPromise()).data;
            return (arr || [])[0] || <ISystemApiSettings>{ apiId: this.selectedRows?.[0]?._id };
        } catch (e) {
            return <ISystemApiSettings>{ apiId: this.selectedRows?.[0]?._id };
        }
    }

    async resetDependents() {
        await this.navigationCS.setQueryParam(EQueryParam.system_api, null);
    }

    async apiSelected() {
        await this.resetDependents();
        await this.fillData();
        if (this.selectedRows?.[0]) this.generalS.setNewTitle(this.selectedRows[0].name, EAPICategory.SYSTEM_APIS);
        else this.generalS.setNewTitle('System APIs');
    }

    private resetGridAndUrl() {
        this.rows = [];
        this.selectedRows = [];
        this.rowsMap = {};
        this.rowsMapName = {};
    }

    async fillData() {
        if (!this.selectedRows.length) {
            await this.navigationCS.setQueryParam(EQueryParam.system_api, null);
            this.eventCenterS.group.systemApis.next([]);
            this.eventCenterS.group.systemApiIds.next([]);
            this.eventCenterS.filterInLog.systemApiIds.next([]);
            this.eventCenterS.filterInLog.systemApis.next([]);
            return;
        }
        if (!this.isDependentOnGroup && !this.isFilterLogTable) {
            await this.navigationCS.setQueryParam(EQueryParam.system_api, this.selectedRows[0]._id);

            const systemApiSettings = await this.getSystemApiSetting();
            if (systemApiSettings._id) this.data.formData = systemApiSettings;
            else this.data.formData = <ISystemApiSettings>{ apiId: this.selectedRows[0]._id };
        } else {
            this.eventCenterS.group.systemApiIds.next(_.map(this.selectedRows, '_id'));
            this.eventCenterS.group.systemApis.next(this.selectedRows);
            if (this.isFilterLogTable) {
                this.eventCenterS.filterInLog.systemApiIds.next(_.map(this.selectedRows, '_id'));
                this.eventCenterS.filterInLog.systemApis.next(this.selectedRows);
            }
        }
    }

    private setResDataInEventCenter() {
        if (this.isDependentOnGroup) {
            this.eventCenterS.group.systemApis.next(this.selectedRows);
            this.eventCenterS.group.selectedSystemApis.next(this.selectedRows);
        }
        if (this.isFilterLogTable) this.eventCenterS.filterInLog.systemApis.next(this.selectedRows);
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }

    // async redirectToApiTestingPage(event: any, testApi: ISupportedAPI) {
    //     this.selectedRows = [testApi];
    //     event.stopPropagation();
    //     await this.router.navigate(['/api-info/api-testing/testing'], {
    //         queryParams: {
    //             [EQueryParam.at_category]: EAPICategory.SYSTEM_APIS,
    //             [EQueryParam.at_user]: this.authCS.getUserId(),
    //             [EQueryParam.at_api]: testApi.id,
    //         },
    //     });
    // }

    async removePermanentDialog(dataItem: ISupportedAPI) {
        this.selectedRows = [dataItem];
        this.confirmationService.confirm({
            message: this.constantsS.systemApi.removePermanentConfirm(dataItem?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent(dataItem);
            },
        });
        this.cd.detectChanges();
    }

    async removePermanent(dataItem: ISupportedAPI) {
        this.loading.grid = true;
        const res = await this.systemApiSettingsS.permanentDelete<ISystemApiSettings>(dataItem.systemApiSettings).toPromise();
        this.loading.grid = false;
        if (res) {
            this.notificationS.showSuccess(this.constantsS.systemApi.removePermanent);
            this.resetGridAndUrl(); // make it 0 because currently selected row might not available.
            this.loadGridData();
            await this.getSystemApiSetting();
            this.cd.detectChanges();
        } else {
            this.notificationS.showErrorFromResponse(<any>res, this.constantsS.systemApi.removePermanentError);
        }
    }

    dblClickSystemAPIs() {
        if (this.isDependentOnGroup || this.isLPM) return;
        const dataItem = this.selectedRows[0];
        if (this.selectedRows.length && dataItem.systemApiSettings) this.edit(dataItem);
        else if (this.selectedRows.length && !dataItem.systemApiSettings) this.add(dataItem);
    }

    protected readonly ERequestMethod = ERequestMethod;
}
