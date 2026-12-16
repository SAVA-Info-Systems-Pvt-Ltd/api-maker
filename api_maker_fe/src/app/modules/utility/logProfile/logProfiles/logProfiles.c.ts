import { Component, EventEmitter, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { EQueryParam } from 'common/app/enums/EQueryParam';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { ISupportedAPI } from 'src/app/interfaces/shared/pages/api-list/ISupportedAPI';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { ERequestMethod, IAPIResponse, IQueryFormat } from 'src/assets/schema-types/types';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IModelBaseProps, ISupportedAPIParamProps } from '../../../../../assets/schema-types/InterfaceProps';
import { ILogApiLevelSettings, ILogProfile, ILogProfile_P, ILogProfile_S } from '../../../../interfaces/shared/models/ILogProfile';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { IPrimeNGTreeBaseItem } from '../../../../interfaces/shared/plugins/primeng/IPrimeNGTreeBaseItem';
import { AmEventS } from '../../../../services/models/am-event.s';
import { FunctionS } from '../../../../services/models/function.s';
import { InstanceS } from '../../../../services/models/instance.s';
import { LogProfileS } from '../../../../services/models/logProfile.s';
import { SchedulerS } from '../../../../services/models/scheduler.s';
import { WebSocketEventsS } from '../../../../services/models/web-socket-events.s';
import { ApiS } from '../../../../services/utils/api.s';
import { LogProfilesFormC } from './logProfiles-form/logProfiles-form.c';

@Component({
    selector: 'app-w-logProfiles',
    templateUrl: './logProfiles.c.html',
    styles: [`
    `],
})
export class LogProfilesC implements OnInit, OnDestroy {
    @ViewChild('logProfilesFormC') logProfilesFormC: LogProfilesFormC;

    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<ILogProfile> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    rows: ILogProfile[] = [];
    rowsMap: { [_id: string]: ILogProfile } = {};
    showAll: boolean = false;
    selectedRows: ILogProfile[] = [];
    gridKey = IModelBaseProps._id;

    constructor(private logProfileS: LogProfileS,
                private generalS: GeneralCS,
                private ns: NotificationCS,
                private navigationCS: NavigationCS,
                private authCS: AuthCS<IUser>,
                public constantsS: ConstantsS,
                public apiS: ApiS,
                private instanceS: InstanceS,
                private functionS: FunctionS,
                private schedulerS: SchedulerS,
                private amEventS: AmEventS,
                private webSocketEventsS: WebSocketEventsS,
                private confirmationService: ConfirmationService,
                public eventCenterS: EventCenterS) {
    }

    ngOnInit(): void {
        this.eventCenterS.group.selectedGroups.next([]);
        this.loadGridData();
        this.subscriptions.push(this.data.eventChannel.subscribe((data: IEventData) => {
            if (data.action === EFormAction.SAVED) {
                this.logProfilesFormC.hideModal();
                this.loadGridData();
            } else if (data.action === EFormAction.UPDATED) {
                this.logProfilesFormC.hideModal();
                this.loadGridData();
            }
        }));
        this.generalS.setNewTitle('Log Profile');
    }

    loadGridData() {
        this.loading.grid = true;
        const query: IQueryFormat = {
            find: <ILogProfile_P>{
                user: this.authCS.getUserId(),
                active: true,
            },
            select: <ILogProfile_S>{
                name: 1,
                active: 1,
                isDefault: 1,
            },
            sort: {
                name: 1,
            },
        };
        if (this.showAll) delete query.find.active;
        this.subscriptions.push(this.logProfileS.query<ILogProfile[]>(query).subscribe(async (res) => {
            if (res.success) {
                this.selectedRows = [];
                this.rows = res.data;
                this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
            }
            let urlProfileId = this.navigationCS.getQueryParam(EQueryParam.log_profile);
            if (!urlProfileId) {
                if (this.rows.length) urlProfileId = this.rows[0]._id;
            } else {
                if (!this.rowsMap[urlProfileId] && this.rows.length) urlProfileId = this.rows[0]._id;
            }

            if (this.rowsMap[urlProfileId]) {
                this.selectedRows = [this.rowsMap[urlProfileId]];
                await this.fillData();
            }
            this.generalS.setNewTitle('Log Profile');
            this.loading.grid = false;
        }));
    }

    add() {
        this.data.formData = undefined;
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.logProfilesFormC.showModal();
    }

    view() {
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.VIEW;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_VIEW_MODE });
        this.logProfilesFormC.showModal();
    }

    edit() {
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.logProfilesFormC.showModal();
    }

    async clone() {
        try {
            if (!this.selectedRows[0]) return;
            const logProfile: ILogProfile = (await this.logProfileS.getById<any>(this.selectedRows[0]._id).toPromise()).data;
            delete logProfile._id;
            delete logProfile.guid;
            delete logProfile.queryParamsMap;
            logProfile.isDefault = false;

            logProfile.name = `${logProfile.name}-clone`;
            const res = await this.logProfileS.post<ILogProfile>(logProfile).toPromise();
            if (res.success) {
                this.ns.showSuccess(this.constantsS.logProfile.cloneSuccess);
                this.loadGridData();
            } else this.ns.showErrorFromResponse(res, this.constantsS.logProfile.cloneError);
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, this.constantsS.logProfile.cloneError);
        }
    }

    async removePermanentDialog() {
        this.confirmationService.confirm({
            message: this.constantsS.logProfile.removePermanentConfirm(this.selectedRows[0]?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        this.loading.grid = true;
        const res = await this.logProfileS.permanentDelete<ILogProfile>(this.selectedRows[0]._id).toPromise();
        this.loading.grid = false;
        if (res.success) {
            this.ns.showSuccess(this.constantsS.logProfile.removePermanent);
            this.resetSelectedRows(); // make it 0 because currently selected row might not available.
            this.loadGridData();
        } else {
            this.ns.showErrorFromResponse(res, this.constantsS.logProfile.removePermanentError);
        }
    }

    resetSelectedRows() {
        this.selectedRows.length = 0;
        this.eventCenterS.group.selectedGroups.next([]);
    }

    async resetDependents() {
        this.eventCenterS.group.selectedGroups.next([]);
        await this.generalS.resetUrlParams([EQueryParam.log_profile, EQueryParam.api_category]);

        this.eventCenterS.apiCategory.selectedApiCategory.next([]);
        this.eventCenterS.group.instanceIds.next([]);
        this.eventCenterS.group.databaseNames.next([]);
        this.eventCenterS.group.collectionNames.next([]);
        this.eventCenterS.group.supportedApiIds.next([]);
        this.eventCenterS.group.customApiIds.next([]);
        this.eventCenterS.group.selectedSystemApis.next([]);
        this.eventCenterS.group.selectedFunctions.next([]);
        this.eventCenterS.group.selectedSupportedAPIs.next([]);
        this.eventCenterS.group.selectedEvents.next([]);
        this.eventCenterS.group.selectedSchedulers.next([]);
        this.eventCenterS.group.selectedWebSocket.next([]);

        this.eventCenterS.group.apisRegex = <any>{};
    }

    async logProfileSelected() {
        this.resetDependents();
        // this.selectedRows = this.generalS.getSelectedRowIds(event, this.gridKey);
        this.fillData();
    }

    async fillData() {
        if (!this.selectedRows.length) {
            this.resetDependents();
            return;
        }

        const group: ILogProfile = (await this.logProfileS.getById<any>(this.selectedRows[0]._id).toPromise()).data;

        if (group && group.queryParams) { // get instances from apis and set in query param
            this.eventCenterS.group.instanceIds.next(
                await this.apiS.getIdArrFromNames(group.queryParams.instanceNames, this.instanceS) || [],
            );

            this.eventCenterS.group.databaseNames.next(group.queryParams.databaseNames || []);
            this.eventCenterS.group.collectionNames.next(group.queryParams.collectionNames || []);
            this.eventCenterS.group.supportedApiIds.next(group.queryParams.supportedApiNames || []);

            this.eventCenterS.group.customApiIds.next(
                await this.apiS.getIdArrFromNames(group.queryParams.customApiNames, this.functionS) || [],
            );

            this.eventCenterS.group.systemApiIds.next(group.queryParams.systemApiNames || []);

            this.eventCenterS.group.eventIds.next(
                await this.apiS.getIdArrFromNames(group.queryParams.eventNames, this.amEventS) || [],
            );
            this.eventCenterS.group.schedulersIds.next(
                await this.apiS.getIdArrFromNames(group.queryParams.schedulerNames, this.schedulerS) || [],
            );

            this.eventCenterS.group.webSocketIds.next(
                await this.apiS.getIdArrFromNamesWebSocketEvents(group.queryParams.webSocketEventNames),
            );
        }

        if (group) {
            this.eventCenterS.group.selectedGroups.next([<any>group]);
            this.eventCenterS.group.apisRegex = group.apisRegex;
            await this.navigationCS.setQueryParam(EQueryParam.log_profile, this.selectedRows[0]._id);
        }

        if (!group?.queryParams) await this.resetDependents();
    }

    async saveLogProfilePermissions(event: Event, logProfile: ILogProfile) {
        event.stopImmediatePropagation();
        const saveMe: ILogProfile = JSON.parse(JSON.stringify(logProfile));
        saveMe.supportedApiLog = this.getApiLogObj(<any>this.eventCenterS.group.selectedSupportedAPIs.value, ISupportedAPIParamProps._id);
        saveMe.functionsLog = this.getApiLogObj(this.eventCenterS.group.selectedFunctions.value, ISupportedAPIParamProps.name);
        saveMe.systemApisLog = this.getApiLogObj(this.eventCenterS.group.selectedSystemApis.value, ISupportedAPIParamProps._id);
        saveMe.eventLog = this.getApiLogObj(this.eventCenterS.group.selectedEvents.value, ISupportedAPIParamProps.name);
        saveMe.schedulersLog = this.getApiLogObj(this.eventCenterS.group.selectedSchedulers.value, ISupportedAPIParamProps.name);
        saveMe.webSocketEventsLog = this.getApiLogObj(this.eventCenterS.group.selectedWebSocket.value, ISupportedAPIParamProps.id);
        saveMe.apisRegex = this.eventCenterS.group.apisRegex;
        saveMe.queryParams = <any>{};
        saveMe.user = this.authCS.getUserId();

        saveMe.queryParams.instanceNames = await this.apiS.getNameArrFromIds(
            this.eventCenterS.group.instanceIds.value,
            this.instanceS,
        );
        saveMe.queryParams.databaseNames = _.uniq(this.eventCenterS.group.databaseNames.value);
        saveMe.queryParams.collectionNames = _.uniq(this.eventCenterS.group.collectionNames.value);
        saveMe.queryParams.supportedApiNames = _.uniq(this.eventCenterS.group.supportedApiIds.value);

        saveMe.queryParams.customApiNames = await this.apiS.getNameArrFromIds(
            this.eventCenterS.group.customApiIds.value,
            this.functionS,
        );

        saveMe.queryParams.systemApiNames = _.uniq(this.eventCenterS.group.systemApiIds.value);

        saveMe.queryParams.eventNames = await this.apiS.getNameArrFromIds(
            this.eventCenterS.group.eventIds.value,
            this.amEventS,
        );
        saveMe.queryParams.schedulerNames = await this.apiS.getNameArrFromIds(
            this.eventCenterS.group.schedulersIds.value,
            this.schedulerS,
        );

        saveMe.queryParams.webSocketEventNames = await this.apiS.getNameArrFromIdsWebSocketEvents(
            this.eventCenterS.group.webSocketIds.value,
        );

        try {
            const res: IAPIResponse<ILogProfile> = await this.logProfileS.put<ILogProfile>(saveMe._id, saveMe, { select: IModelBaseProps._id }).toPromise();
            if (res && res.success) this.ns.showSuccess(this.constantsS.logProfile.editSuccess);
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save log profile.');
        }
    }

    private getApiLogObj(arr: ISupportedAPI[] | IPrimeNGTreeBaseItem[], mapKey: string) {
        const map: { [key: string]: ILogApiLevelSettings } = {};
        for (const item of arr) {
            map[item[mapKey]] = <ILogApiLevelSettings>{};
            if (item.saveResponseInLog) map[item[mapKey]].saveResponseInLog = true;
            if (_.isEmpty(map[item[mapKey]])) delete map[item[mapKey]];
        }
        return map;
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }

    dblClickLogProfile() {
        if (this.selectedRows.length) this.edit();
    }

    protected readonly ERequestMethod = ERequestMethod;
}
