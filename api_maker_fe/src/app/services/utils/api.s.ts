import { Injectable } from '@angular/core';
import * as _ from 'lodash';
import { EFormMode } from '../../../../common/app/enums/EFormMode';
import { ApiCS } from '../../../../common/app/services/api-c.s';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { GeneralCS } from '../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../common/app/services/notification-c.s';
import { IInstanceProps, IModelBaseProps, IWebSocketEventsProps } from '../../../assets/schema-types/InterfaceProps';
import { EAPICategory } from '../../enums/shared/EAPICategory';
import { IAmEvent, IAmEvent_P, IAmEventListener } from '../../interfaces/shared/models/IAmEvent';
import { ICustomApi, ICustomApi_P } from '../../interfaces/shared/models/ICustomApi';
import { IInstance, IInstance_P, IInstance_S } from '../../interfaces/shared/models/IInstance';
import { IInstanceApiHooks, IInstanceApiHooks_P } from '../../interfaces/shared/models/IInstanceApiHooks';
import { IScheduler, IScheduler_P } from '../../interfaces/shared/models/IScheduler';
import { ISystemApiHooks, ISystemApiHooks_P } from '../../interfaces/shared/models/ISystemApiHooks';
import { IApiVersion } from '../../interfaces/shared/models/IApiVersion';
import { IUser } from '../../interfaces/shared/models/IUser';
import { IWebSocketEvents, IWebSocketEvents_P } from '../../interfaces/shared/models/IWebSocketEvents';
import { IAPIListTab } from '../../interfaces/shared/pages/api-list/IAPIListTab';
import { AmEventS } from '../models/am-event.s';
import { BaseServiceS } from '../models/base-service.s';
import { FunctionS } from '../models/function.s';
import { InstanceApiHooksS } from '../models/instance-api-hooks-s';
import { InstanceS } from '../models/instance.s';
import { SchedulerS } from '../models/scheduler.s';
import { SystemApiHooksS } from '../models/system-api-hooks-s';
import { WebSocketEventsS } from '../models/web-socket-events.s';
import { ISupportedAPI } from '../../interfaces/shared/pages/api-list/ISupportedAPI';
import { IApiUser_P } from '../../interfaces/shared/models/IApiUser';
import { environment } from '../../../environments/environment';
import { ApiUserS } from '../models/api-user.s';
import { EHeader, ISupportedAPIParam } from '../../../assets/schema-types/types';

@Injectable({
    providedIn: 'root',
})
export class ApiS {
    constructor(
        public authCS: AuthCS<IUser>,
        public apiCS: ApiCS,
        public functionS: FunctionS,
        public webSocketEventsS: WebSocketEventsS,
        public generalCS: GeneralCS,
        public notificationS: NotificationCS,
        public apiUserS: ApiUserS,
        public amEvents: AmEventS,
        public instanceApiHooksS: InstanceApiHooksS,
        public instanceS: InstanceS,
        public systemApiHooksS: SystemApiHooksS,
        public schedulerS: SchedulerS,
    ) {
    }

    async saveVersionCode(eventData: { tabTemp: IAPIListTab; savingHook?: boolean; }) {
        // console.log('saveVersionCode');
        const tabTemp: IAPIListTab = eventData.tabTemp;
        const savingHook: boolean = eventData.savingHook;
        this.apiCS.lastError = undefined;

        const active: IApiVersion = _.find(tabTemp.api.codeVersions, { isActive: true });

        if (savingHook) {
            tabTemp.api.selectedVersionHook.hookCode = tabTemp.editorCode.getValue();
        } else this.apiCS.setCodeToAppropriateVersion(<any>tabTemp);

        if (tabTemp.apiCategory.id === EAPICategory.CUSTOM_APIS) {
            try {
                // const fun: ICustomApi = <any>(await this.functionS.getById(tabTemp.api.customApiId).toPromise()).data;
                const fun: ICustomApi = <any>(await this.functionS.queryOne({
                    find: <ICustomApi_P>{
                        guid: tabTemp.api.guid,
                        user: this.authCS.gUser._id,
                    },
                }));

                fun.functionCode = active.apiCodeStr;
                fun.versions = tabTemp.api.codeVersions;
                fun.apiDocs = tabTemp.api.apiDocs;
                await this.functionS.put(fun._id, fun, { select: IModelBaseProps._id }).toPromise();
                this.notificationS.showSuccess('Changes saved.');
            } catch (e) {
                this.notificationS.showErrorMessageFromErrorObject(e);
                this.apiCS.lastError = e.error;
            }
        } else if (tabTemp.apiCategory.id === EAPICategory.EVENTS) {
            // const amEvent: IAmEvent = <any>(await this.amEvents.getById(tabTemp.api.eventId).toPromise()).data;
            const amEvent: IAmEvent = <any>(await this.amEvents.queryOne({
                find: <IAmEvent_P>{
                    guid: tabTemp.api.guid,
                    user: this.authCS.gUser._id,
                },
            }));

            const eventListener: IAmEventListener = <any>_.find(amEvent.eventListeners, { _id: tabTemp.api.eventListenerId });
            if (eventListener) {
                eventListener.apiCodeStr = active.apiCodeStr;
                eventListener.versions = tabTemp.api.codeVersions;
                try {
                    await this.amEvents.put(amEvent._id, amEvent, { select: IModelBaseProps._id }).toPromise();
                    this.notificationS.showSuccess('Changes saved.');
                } catch (e) {
                    this.notificationS.showErrorMessageFromErrorObject(e);
                    this.apiCS.lastError = e.error;
                }
            } else {
                this.notificationS.showError('This event listener is already removed from the system.');
            }
        } else if (tabTemp.apiCategory.id === EAPICategory.SCHEDULERS) {
            try {
                // const scheduler: IScheduler = <any>(await this.schedulerS.getById(tabTemp.api.id).toPromise()).data;
                const scheduler: IScheduler = <any>(await this.schedulerS.queryOne({
                    find: <IScheduler_P>{
                        guid: tabTemp.api.guid,
                        user: this.authCS.gUser._id,
                    },
                }));

                scheduler.schedulerCode = active.apiCodeStr;
                scheduler.versions = tabTemp.api.codeVersions;
                await this.schedulerS.put(scheduler._id, scheduler, { select: IModelBaseProps._id }).toPromise();
                this.notificationS.showSuccess('Changes saved.');
            } catch (e) {
                this.notificationS.showErrorMessageFromErrorObject(e);
                this.apiCS.lastError = e.error;
            }
        } else if (tabTemp.apiCategory.id === EAPICategory.WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE) {
            try {
                // const webSocketEvent: IWebSocketEvents = <any>(await this.webSocketEventsS.getById(tabTemp.api.id).toPromise()).data;
                const webSocketEvent: IWebSocketEvents = <any>(await this.webSocketEventsS.queryOne({
                    find: <IWebSocketEvents_P>{
                        guid: tabTemp.api.guid,
                        user: this.authCS.gUser._id,
                    },
                }));

                webSocketEvent.canUserConnectViaWSCode = active.apiCodeStr;
                webSocketEvent.versions = tabTemp.api.codeVersions;
                await this.webSocketEventsS.put(webSocketEvent._id, webSocketEvent, { select: IModelBaseProps._id }).toPromise();
                this.notificationS.showSuccess('Changes saved.');
            } catch (e) {
                this.notificationS.showErrorMessageFromErrorObject(e);
                this.apiCS.lastError = e.error;
            }
        } else if (tabTemp.apiCategory.id === EAPICategory.INSTANCES) {
            if (tabTemp.api.instanceApiHooksGuid) {
                // const instanceApiHooks: IInstanceApiHooks = <any>(await this.instanceApiHooksS.getById(tabTemp.api.instanceApiHooks).toPromise()).data;
                const instanceApiHooks: IInstanceApiHooks = <any>(await this.instanceApiHooksS.queryOne({
                    find: <IInstanceApiHooks_P>{
                        guid: tabTemp.api.instanceApiHooksGuid,
                        user: this.authCS.gUser._id,
                    },
                }));

                if (tabTemp.api?.selectedVersion?.preHooks) instanceApiHooks.preHooks = tabTemp.api.selectedVersion.preHooks;
                if (tabTemp.api?.selectedVersion?.postHooks) instanceApiHooks.postHooks = tabTemp.api.selectedVersion.postHooks;

                await this.instanceApiHooksS.put(instanceApiHooks._id, instanceApiHooks, { select: IModelBaseProps._id }).toPromise();
                if (tabTemp.hookFormData.mode === EFormMode.ADD) this.notificationS.showSuccess('Changes saved.');
                else if (tabTemp.hookFormData.mode === EFormMode.DELETE) this.notificationS.showSuccess('Changes saved.');
                else this.notificationS.showSuccess('Changes saved.');
            } else {
                const instanceApiHooks: IInstanceApiHooks = (<any>await this.instanceApiHooksS.post<IInstanceApiHooks>({
                    instanceName: <any>tabTemp.api.instanceName,
                    databaseName: <any>tabTemp.api.databaseName,
                    collectionName: <any>tabTemp.api.collectionName,
                    apiId: <any>tabTemp.api.id,
                    preHooks: tabTemp.api?.selectedVersionPreHook?.preHooks || undefined,
                    postHooks: tabTemp.api?.selectedVersionPostHook?.postHooks || undefined,
                    user: <any>this.authCS.getUserId(),
                    active: true,
                }).toPromise()).data;
                tabTemp.api.instanceApiHooksGuid = instanceApiHooks.guid;
                this.notificationS.showSuccess('Changes saved.');
            }
        } else if (tabTemp.apiCategory.id === EAPICategory.SYSTEM_APIS) {
            // The hooks of a system API are one document, found by the id of the API. It was looked up by
            // "guid: tabTemp.api.guid", which is not the guid of that document : nothing was found, the save threw
            // without a message, and a hook removed, edited or switched off in the grid stayed as it was on the server.
            let systemApiHooks: ISystemApiHooks;
            if (tabTemp.api.systemApiHooks) {
                systemApiHooks = <any>(await this.systemApiHooksS.queryOne({
                    find: <ISystemApiHooks_P>{
                        apiId: <any>tabTemp.api.id,
                        user: this.authCS.gUser._id,
                    },
                }));
            }
            if (systemApiHooks) {
                if (tabTemp.api?.selectedVersion?.preHooks) systemApiHooks.preHooks = tabTemp.api.selectedVersion.preHooks;
                if (tabTemp.api?.selectedVersion?.postHooks) systemApiHooks.postHooks = tabTemp.api.selectedVersion.postHooks;
                await this.systemApiHooksS.put(systemApiHooks._id, systemApiHooks, { select: IModelBaseProps._id }).toPromise();
                this.notificationS.showSuccess('Changes saved.');
            } else {
                const created: ISystemApiHooks = (<any>await this.systemApiHooksS.post<ISystemApiHooks>({
                    apiId: <any>tabTemp.api.id,
                    preHooks: tabTemp.api?.selectedVersion?.preHooks || undefined,
                    postHooks: tabTemp.api?.selectedVersion?.postHooks || undefined,
                    user: <any>this.authCS.getUserId(),
                    active: true,
                }).toPromise()).data;
                tabTemp.api.systemApiHooks = created._id;
                this.notificationS.showSuccess('Changes saved.');
            }
        }
    }

    async getNameArrFromIds(idArr: string[], service: BaseServiceS) {
        if (!idArr.length) return [];
        const mongodbIds = [];
        for (const id of idArr) {
            if (this.generalCS.isValidMongodbID(id)) mongodbIds.push(id);
        }

        const dbItems: (IInstance | ICustomApi_P)[] = <any>(await service.query({
            find: <IInstance_P>{
                _id: <any>{ $in: mongodbIds },
                user: this.authCS.getUserId(),
            },
            select: <IInstance_S>{
                name: 1,
            },
        }).toPromise()).data;
        const idMap: { [_id: string]: IInstance_P | ICustomApi_P } = <any>_.keyBy(dbItems, IInstanceProps._id);
        const nameArr = [];
        for (const id of idArr) nameArr.push(idMap[id]?.name || id);
        return _.uniq(nameArr);
    }

    async getIdArrFromNames(nameArr: string[], service: BaseServiceS) {
        if (!nameArr?.length) return [];
        const findQuery = <IInstance_P | ICustomApi_P>{
            name: <any>{ $in: nameArr },
            user: this.authCS.getUserId(),
        };

        const dbItems: (IInstance | ICustomApi_P)[] = <any>(await service.query({
            find: findQuery,
            select: <IInstance_S | ICustomApi_P>{
                name: 1,
            },
        }).toPromise()).data;
        const nameMap: { [name: string]: IInstance_P | ICustomApi_P } = <any>_.keyBy(dbItems, IInstanceProps.name);

        const idArr = [];
        for (const name of nameArr) {
            idArr.push(nameMap[name]?._id || name);
        }
        return _.uniq(idArr);
    }

    async getNameArrFromIdsWebSocketEvents(idArr: string[]) {
        if (!idArr.length) return [];
        const onlyMongoDBIdArr = this.generalCS.getValidMongoDBIdArr(idArr);
        if(!onlyMongoDBIdArr.length) return [];

        const dbItems: (IInstance | ICustomApi_P)[] = <any>(await this.webSocketEventsS.getWSEventKGrid({
            find: <IInstance_P>{
                _id: <any>{ $in: onlyMongoDBIdArr },
                user: this.authCS.getUserId(),
            },
        }).toPromise()).data;
        const idMap: { [_id: string]: IWebSocketEvents } = <any>_.keyBy(dbItems, IModelBaseProps._id);
        const nameArr = [];
        for (const id of onlyMongoDBIdArr) {
            nameArr.push(idMap[id]?.id || id);
        }
        return _.uniq(nameArr);
    }

    async getIdArrFromNamesWebSocketEvents(nameArr: string[]) {
        if (!nameArr?.length) return [];

        const dbItems: (IInstance | ICustomApi_P)[] = <any>(await this.webSocketEventsS.getWSEventKGrid({}).toPromise()).data;
        const idMap: { [_id: string]: IWebSocketEvents } = <any>_.keyBy(dbItems, IWebSocketEventsProps.id);
        const idArr = [];
        for (const id of nameArr) {
            idArr.push(idMap[id]?._id || id);
        }
        return _.uniq(idArr);
    }

    public async getUserAuthorizationUserList(api: ISupportedAPI, tab: IAPIListTab) {
        if (!api || !api?.apiUser) return;
        let data: { users: { name: string; }[] };
        try {
            const reqData: IApiUser_P = {
                time: new Date(),
                isPrvTknReq: true,
                adminUserId: this.authCS.getUserId(),
                apiPath: this.authCS.getUserPath(),
                apiCategory: tab.apiCategory.id,
                api,
                apiUserId: api.apiUser._id,
                headers: api.headers, // in backend we will pass request headers so send them separately and we will not sue api.header sin backend.
            };
            const body = { data: reqData }; // inside the encrypted channel of the panel
            data = <any>(await this.apiUserS.getUserAuthorizationUsersList<string>(body).toPromise()).data;
            return data.users;
        } catch (e) {
            console.log(e);
            this.notificationS.showErrorFromResponse(e.error, 'Request Failed of get users authorization user list.');
            return [];
        }
    }
}
