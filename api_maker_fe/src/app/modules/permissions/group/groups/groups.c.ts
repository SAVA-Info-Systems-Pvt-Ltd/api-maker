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
import { ICustomApi } from 'src/app/interfaces/shared/models/ICustomApi';
import { IGroup, IGroup_P, IGroup_S, IGroupPermission } from 'src/app/interfaces/shared/models/IGroup';
import { IApiUser } from 'src/app/interfaces/shared/models/IApiUser';
import { ApiUserS } from 'src/app/services/models/api-user.s';
import { ISupportedAPI } from 'src/app/interfaces/shared/pages/api-list/ISupportedAPI';
import { GroupS } from 'src/app/services/models/group.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { IAPIResponse, IQueryFormat } from 'src/assets/schema-types/types';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import {
    IGroupPermissionProps,
    IModelBaseProps,
    ISupportedAPIParamProps,
} from '../../../../../assets/schema-types/InterfaceProps';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { IWebSocketEvents } from '../../../../interfaces/shared/models/IWebSocketEvents';
import { IPrimeNGTreeBaseItem } from '../../../../interfaces/shared/plugins/primeng/IPrimeNGTreeBaseItem';
import { FunctionS } from '../../../../services/models/function.s';
import { InstanceS } from '../../../../services/models/instance.s';
import { WebSocketEventsS } from '../../../../services/models/web-socket-events.s';
import { ApiS } from '../../../../services/utils/api.s';
import { GroupsFormC } from './groups-form/groups-form.c';

@Component({
    selector: 'app-w-groups',
    templateUrl: './groups.c.html',
    styles: [`
        .copy-cell .copy-icon { opacity: 0; transition: opacity 0.15s ease-in-out; }
        .copy-cell:hover .copy-icon { opacity: 1; }
        .copy-cell .copy-icon:hover { color: var(--am-blue-52); }
    `],
})
export class GroupsC implements OnInit, OnDestroy {
    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<IGroup> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    rows: IGroup[] = [];
    rowsMap: { [_id: string]: IGroup } = {};
    showAll: boolean = false;

    selectedRows: IGroup[] = [];
    gridKey = IModelBaseProps._id;

    @ViewChild('groupsFormC') groupsFormC: GroupsFormC;

    constructor(
        private groupS: GroupS,
        private instanceS: InstanceS,
        private functionS: FunctionS,
        private webSocketEventsS: WebSocketEventsS,
        private generalS: GeneralCS,
        private notificationS: NotificationCS,
        private navigationCS: NavigationCS,
        private authCS: AuthCS<IUser>,
        public constantsS: ConstantsS,
        public apiS: ApiS,
        public eventCenterS: EventCenterS,
        private confirmationService: ConfirmationService,
        private apiUserS: ApiUserS,
    ) {
    }

    ngOnInit(): void {
        this.eventCenterS.group.selectedGroups.next([]);
        this.loadGridData();
        this.subscriptions.push(this.data.eventChannel.subscribe((data: IEventData) => {
            if (data.action === EFormAction.SAVED) {
                this.groupsFormC.hideModal();
                this.loadGridData();
            } else if (data.action === EFormAction.UPDATED) {
                this.groupsFormC.hideModal();
                this.loadGridData();
            }
        }));
        this.generalS.setNewTitle('Groups');
    }

    loadGridData() {
        this.loading.grid = true;
        const query: IQueryFormat = {
            find: <IGroup_P>{
                user: this.authCS.getUserId(),
                active: true,
            },
            select: <IGroup_S>{
                name: 1,
                active: 1,
            },
            sort: {
                name: 1,
            },
        };
        if (this.showAll) delete query.find.active;
        this.subscriptions.push(this.groupS.query<IGroup[]>(query).subscribe(async (res) => {
            if (res.success) {
                this.selectedRows = [];
                this.rows = res.data;
                this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
            }
            const urlGroupId = this.navigationCS.getQueryParam(EQueryParam.group);
            if (this.rowsMap[urlGroupId]) {
                // this.eventCenterS.group.selectedGroups.next([this.rowsMap[urlGroupId]]); // it is not required. fillData does that job and if we enable it, it calls multiple time.
                this.selectedRows.length = 0;
                this.selectedRows.push(this.rowsMap[urlGroupId]);
                await this.fillData();
            }
            this.generalS.setNewTitle('Groups');
            this.loading.grid = false;
            this.loadApiUserCounts();
        }));
    }

    private async loadApiUserCounts() {
        try {
            const res = await this.apiUserS.query<IApiUser[]>({
                find: {
                    active: true,
                    user: this.authCS.getUserId(),
                },
                select: { groupNames: 1 },
            }).toPromise();
            const apiUsers: IApiUser[] = res.data || [];
            for (const group of this.rows) {
                group.apiUsersCount = apiUsers.filter(u => u.groupNames?.includes(group.name)).length;
            }
        } catch (e) {
            for (const group of this.rows) group.apiUsersCount = null;
        }
    }

    add() {
        this.data.formData = undefined;
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.groupsFormC.showModal();
    }

    view() {
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.VIEW;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_VIEW_MODE });
        this.groupsFormC.showModal();
    }

    edit() {
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.groupsFormC.showModal();
    }

    async clone() {
        try {
            if (!this.selectedRows[0]) return;
            const groupObj: IGroup = (await this.groupS.getById<any>(this.selectedRows[0]._id).toPromise()).data;
            delete groupObj._id;
            delete groupObj.guid;
            delete groupObj.queryParamsMap;

            groupObj.name = `${groupObj.name}-clone`;
            const res = await this.groupS.post<IGroup>(groupObj).toPromise();
            if (res.success) {
                this.notificationS.showSuccess(this.constantsS.group.cloneSuccess);
                this.loadGridData();
            } else this.notificationS.showErrorFromResponse(res, this.constantsS.group.cloneError);
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, this.constantsS.group.cloneError);
        }
    }

    async removePermanentDialog() {
        this.confirmationService.confirm({
            message: this.constantsS.group.removePermanentConfirm(this.selectedRows[0]?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        this.loading.grid = true;
        const res = await this.groupS.permanentDelete<IGroup>(this.selectedRows[0]._id).toPromise();
        this.loading.grid = false;
        if (res.success) {
            this.notificationS.showSuccess(this.constantsS.group.removePermanent);
            this.resetSelectedRows(); // make it 0 because currently selected row might not available.
            this.loadGridData();
        } else {
            this.notificationS.showErrorFromResponse(res, this.constantsS.group.removePermanentError);
        }
    }

    resetSelectedRows() {
        this.selectedRows.length = 0;
        this.eventCenterS.group.selectedGroups.next([]);
    }

    async resetDependents() {
        this.eventCenterS.group.selectedGroups.next([]);
        await this.generalS.resetUrlParams([EQueryParam.group, EQueryParam.api_category]);

        this.eventCenterS.apiCategory.selectedApiCategory.next([]);
        this.eventCenterS.group.instanceIds.next([]);
        this.eventCenterS.group.databaseNames.next([]);
        this.eventCenterS.group.collectionNames.next([]);
        this.eventCenterS.group.supportedApiIds.next([]);
        this.eventCenterS.group.fields.next([]);
        this.eventCenterS.group.customApiIds.next([]);
        this.eventCenterS.group.systemApiIds.next([]);
        this.eventCenterS.group.webSocketIds.next([]);

        this.eventCenterS.group.apisRegex = <any>{};
    }

    async groupSelected() {
        await this.resetDependents();
        // this.selectedRows = this.generalS.getSelectedRowIds(event, this.gridKey);
        await this.fillData();
    }

    async fillData() {
        if (!this.selectedRows.length) {
            await this.resetDependents();
            return;
        }

        const group = (await this.groupS.getById<IGroup>(this.selectedRows[0]._id).toPromise()).data;

        if (group && group.queryParams) { // get instances from apis and set in query param
            this.eventCenterS.group.instanceIds.next(
                await this.apiS.getIdArrFromNames(group.queryParams.instanceNames, this.instanceS) || [],
            );

            this.eventCenterS.group.databaseNames.next(group.queryParams.databaseNames || []);
            this.eventCenterS.group.collectionNames.next(group.queryParams.collectionNames || []);
            this.eventCenterS.group.supportedApiIds.next(group.queryParams.supportedApiNames || []);
            this.eventCenterS.group.fields.next(group.queryParams.fields || []);

            this.eventCenterS.group.customApiIds.next(
                await this.apiS.getIdArrFromNames(group.queryParams.customApiNames, this.functionS) || [],
            );

            this.eventCenterS.group.systemApiIds.next(group.queryParams.systemApiNames || []);

            this.eventCenterS.group.webSocketIds.next(
                await this.apiS.getIdArrFromNamesWebSocketEvents(group.queryParams.webSocketEventNames),
            );
        }

        if (group) {
            this.eventCenterS.group.selectedGroups.next([<any>group]);
            this.eventCenterS.group.apisRegex = group.apisRegex;
            await this.navigationCS.setQueryParam(EQueryParam.group, this.selectedRows[0]._id);
        }

        if (!group?.queryParams) this.resetDependents();
    }

    async saveGroupPermissions(event: Event, group: IGroup) {
        event.stopImmediatePropagation();
        const saveMe: IGroup = JSON.parse(JSON.stringify(group));
        // saveMe.apis = this.getPermissionMap(this.eventCenterS.group.supportedAPIs.value, ['id']);
        saveMe.fields = this.getPermissionMap(this.eventCenterS.group.schemaFields.value, ['path', 'allowRead', 'allowWrite']);
        // saveMe.customApiNames = this.getPermissionMapFunctionsAndWSEventAndSysApis(this.eventCenterS.group.functions.value);
        // saveMe.webSocketEventNames = this.getPermissionMapFunctionsAndWSEventAndSysApis(this.eventCenterS.group.webSocket.value);
        // saveMe.systemApiNames = this.getPermissionMapFunctionsAndWSEventAndSysApis(this.eventCenterS.group.systemApis.value);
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
        saveMe.queryParams.fields = _.uniq(this.eventCenterS.group.fields.value);

        saveMe.queryParams.customApiNames = await this.apiS.getNameArrFromIds(
            this.eventCenterS.group.customApiIds.value,
            this.functionS,
        );

        saveMe.queryParams.systemApiNames = _.uniq(this.eventCenterS.group.systemApiIds.value);

        saveMe.queryParams.webSocketEventNames = await this.apiS.getNameArrFromIdsWebSocketEvents(
            this.eventCenterS.group.webSocketIds.value,
        );

        const res: IAPIResponse<IGroup> = await this.groupS.put<IGroup>(saveMe._id, saveMe, { select: IModelBaseProps._id }).toPromise();
        if (res && res.success) this.notificationS.showSuccess(this.constantsS.group.editSuccess);
    }

    private getPermissionMap(arr: ISupportedAPI[] | IPrimeNGTreeBaseItem[], mapKey: string[]): IGroupPermission<any> {
        const newMapKeyArr = mapKey.slice(1); // remove first element from array
        const instanceNameMap: IGroupPermission<string[]> = <any>_.groupBy(arr, IGroupPermissionProps.instanceName);
        for (const instanceName in instanceNameMap) {
            const databaseMap = instanceNameMap[instanceName] = <any>_.groupBy(instanceNameMap[instanceName], IGroupPermissionProps.databaseName);
            for (const databaseName in databaseMap) {
                const collectionMap = databaseMap[databaseName] = <any>_.groupBy(databaseMap[databaseName], IGroupPermissionProps.collectionName);
                for (const collectionName in collectionMap) {
                    if (mapKey.length === 1) {
                        const tempObj = {};
                        for (const item of collectionMap[collectionName]) tempObj[item[mapKey[0]]] = true;
                        collectionMap[collectionName] = tempObj;
                    } else {
                        const tempObj = {};
                        for (const item of collectionMap[collectionName]) tempObj[item[mapKey[0]]] = _.pick(item, newMapKeyArr);
                        collectionMap[collectionName] = tempObj;
                    }
                }
            }
        }
        return instanceNameMap;
    }

    private getPermissionMapFunctionsAndWSEventAndSysApis(arr: ICustomApi[] | IWebSocketEvents[] | ISupportedAPI[]): any {
        const map = {};
        for (const fun of (arr || [])) map[fun._id] = true;
        return map;
    }

    async copyValue(event: MouseEvent, value: string) {
        event.stopPropagation();
        if (!value) return;
        const ok = await this.generalS.copyToClipboard(value);
        if (ok) this.notificationS.showSuccess(`Copied "${value}" to clipboard.`);
        else this.notificationS.showError('Unable to copy to clipboard.');
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }

    dblClickGroups() {
        if (this.selectedRows.length) this.edit();
    }
}
