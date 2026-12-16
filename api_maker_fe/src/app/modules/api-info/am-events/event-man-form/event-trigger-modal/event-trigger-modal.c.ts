import { ChangeDetectionStrategy, ChangeDetectorRef, Component, EventEmitter, Input, OnInit, Output, ViewChild } from '@angular/core';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EQueryParam } from '../../../../../../../common/app/enums/EQueryParam';
import { IFormDataInstance } from '../../../../../../../common/app/enums/IFormDataInstance';
import { AuthCS } from '../../../../../../../common/app/services/auth-c.s';
import { GeneralCS } from '../../../../../../../common/app/services/general-c.s';
import { NavigationCS } from '../../../../../../../common/app/services/navigation-c.s';
import { NotificationCS } from '../../../../../../../common/app/services/notification-c.s';
import { EAPICategory, EAPICategoryNames } from '../../../../../enums/shared/EAPICategory';
import { EApiListResponseFor } from '../../../../../enums/shared/EApiListResponseFor';
import { EAPIIdToName } from '../../../../../enums/shared/EAPIId';
import { IEventTrigger } from '../../../../../interfaces/pages/am-events/IEventTrigger';
import { ICollection } from '../../../../../interfaces/shared/db/ICollection';
import { IDatabase } from '../../../../../interfaces/shared/db/IDatabase';
import { IItemInterface } from '../../../../../interfaces/shared/IItemInterface';
import { ITriggerOnApi } from '../../../../../interfaces/shared/models/IAmEvent';
import { IInstance, IInstance_P, IInstance_S } from '../../../../../interfaces/shared/models/IInstance';
import { IUser } from '../../../../../interfaces/shared/models/IUser';
import { DataProviderS } from '../../../../../services/data-provider.s';
import { FunctionS } from '../../../../../services/models/function.s';
import { InstanceS } from '../../../../../services/models/instance.s';
import { WebSocketEventsS } from '../../../../../services/models/web-socket-events.s';
import { EventCenterS } from '../../../../../services/utils/event-center.s';
import { ApiGridC } from './api-grid/api-grid.c';
import { ISupportedAPI } from '../../../../../interfaces/shared/pages/api-list/ISupportedAPI';

@Component({
    selector: 'app-event-trigger-modal',
    templateUrl: './event-trigger-modal.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class EventTriggerModalC implements OnInit {
    @Input() dataItem: IFormDataInstance<any>;
    subscriptions: ISubscription[] = [];
    tab: IEventTrigger = <any>{};
    apiCategories: IItemInterface[];
    loading = { dropdown: true };
    EAPICategory = EAPICategory;
    @ViewChild('apiDropdownGridC') apiDropdownGridC: ApiGridC;
    EAPICategoryNames = EAPICategoryNames;
    /** The APIs chosen so far, from any kind and any collection : all of them are added at once. */
    apiGridsRows: ISupportedAPI[] = [];
    @Output() apiGridSendData = new EventEmitter<any>();
    idCounter = 0;
    /** Narrows the list of the APIs which can be chosen (name or path). */
    filterText = '';
    private listOrder = new Map<string, number>();

    /** The tile of each kind of API. */
    readonly categoryLook: { [category: string]: { icon: string; sub: string } } = {
        [EAPICategory.INSTANCES]: {
            icon: 'fas fa-database',
            sub: 'Of your collections',
        },
        [EAPICategory.CUSTOM_APIS]: {
            icon: 'fas fa-code',
            sub: 'Your own code',
        },
        [EAPICategory.SYSTEM_APIS]: {
            icon: 'fas fa-cogs',
            sub: 'Built in',
        },
    };

    constructor(public generalS: GeneralCS,
                private navigationCS: NavigationCS,
                private ns: NotificationCS,
                private authCS: AuthCS<IUser>,
                private instanceS: InstanceS,
                private webSocketEventsS: WebSocketEventsS,
                public ec: EventCenterS,
                public functionS: FunctionS,
                public dataProviderS: DataProviderS,
                public cd: ChangeDetectorRef) {
    }

    async ngOnInit() {
        this.subscriptions.push(this.dataItem.eventChannel.subscribe(async (data: ITriggerOnApi) => {
            if (!data) return;
            this.apiGridsRows = [];
            this.filterText = '';
            await this.loadApiCategories();
            this.cd.detectChanges();
        }));
        await this.loadApiCategories();
    }

    /**
     * The choice of the dialog is written in the address only while it shows : the dialog is mounted, hidden, on every
     * page with the form of an event (the Log Profile page too), and it wrote its first instance, database and table
     * there (at_instance, at_database=mariadb:information_schema…).
     */
    private shown = false;

    showModal() {
        this.shown = true;
        $('#idEventTriggerModal').modal('show');
        this.writeChoiceInUrl();
    }

    hideModal() {
        this.shown = false;
        $('#idEventTriggerModal').modal('hide');
        this.generalS.resetUrlParams([EQueryParam.at_category, EQueryParam.at_instance, EQueryParam.at_database, EQueryParam.at_collection, EQueryParam.at_api]);
    }

    async loadApiCategories() {
        const arr = this.dataProviderS.getApiCategories();
        this.apiCategories = arr.filter(
            (item) => item.id !== EAPICategory.SCHEDULERS
            && item.id !== EAPICategory.EVENTS
            && item.id !== EAPICategory.MIGRATION_SCRIPT
            && item.id !== EAPICategory.WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE
            && item.id !== EAPICategory.PROCESS_INITIALIZER
            && item.id !== EAPICategory.UTILITY_CLASS,
        );
        const urlParam = this.navigationCS.getQueryParam(EQueryParam.at_category); // if url has value then set in object
        if (urlParam && this.tab) this.tab.apiCategory = _.find(this.apiCategories, { id: urlParam });
        if (!this.tab.apiCategory) this.tab.apiCategory = this.apiCategories[0];
        this.apiCategoryChangedEvent(false);
        this.categorySelected(false); // if object has value in object then set in url.
    }

    async apiCategoryChangedEvent(resetDependents: boolean) {
        this.loading.dropdown = true;
        this.resetDependentObjects('INSTANCE');
        this.categorySelected(resetDependents);
        this.filterText = '';
        if (this.tab.apiCategory.id === EAPICategory.INSTANCES) await this.loadInstances(resetDependents);
        else if (this.tab.apiCategory.id === EAPICategory.CUSTOM_APIS) await this.loadCustomAPIs(resetDependents);
        else if (this.tab.apiCategory.id === EAPICategory.SYSTEM_APIS) await this.loadSystemAPIs(resetDependents);
        else if (this.tab.apiCategory.id === EAPICategory.WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE) await this.loadWebSocketEventCanUserConnectCode(resetDependents);
        if (this.apiDropdownGridC) {
            this.apiDropdownGridC.rows = [];
            this.apiDropdownGridC.cd.detectChanges();
        }
    }

    async loadInstances(resetDependents: boolean) {
        this.resetDependentObjects('INSTANCE');
        await this.categorySelected(resetDependents);
        this.loading.dropdown = true;
        try {
            this.tab.allInstances = ((await this.instanceS.query<IInstance[]>({
                find: {
                    user: this.authCS.getUserId(),
                    active: 1,
                },
                select: <IInstance_S>{
                    name: 1,
                    active: 1,
                    user: 1,
                },
                sort: {
                    name: 1,
                },
            }).toPromise()).data || []);
        } catch (e) {
            this.ns.showErrorMessageFromErrorObject(e);
            this.tab.allInstances = [];
        }
        const urlParam = this.navigationCS.getQueryParam(EQueryParam.at_instance);
        if (urlParam) this.tab.instance = _.find(this.tab.allInstances, { _id: urlParam });
        if (!this.tab.instance && this.tab.allInstances.length) this.tab.instance = this.tab.allInstances[0];
        await this.loadDatabases(resetDependents);
        this.loading.dropdown = false;
        this.cd.detectChanges();
    }

    async loadDatabases(resetDependents: boolean) {
        this.loading.dropdown = true;
        this.resetDependentObjects('DATABASE');
        await this.instanceSelected(resetDependents);
        if (!this.tab.instance) {
            this.tab.allDatabases = [];
            this.tab.allCollections = [];
            this.tab.apiList = [];
            return;
        }
        try {
            this.tab.allDatabases = <any>(((await this.instanceS.getDatabases<IDatabase[]>([this.tab.instance]).toPromise()).data || [])[0] || []); // it is array of array
        } catch (e) {
            this.ns.showErrorMessageFromErrorObject(e);
            this.tab.allDatabases = [];
        }
        const urlParam = this.navigationCS.getQueryParam(EQueryParam.at_database);
        if (urlParam) this.tab.database = _.find(this.tab.allDatabases, { _id: urlParam });
        if (!this.tab.database && this.tab.allDatabases.length) this.tab.database = this.tab.allDatabases[0];
        await this.loadCollections(resetDependents);
        this.loading.dropdown = false;
    }

    async loadCollections(resetDependents: boolean) {
        this.loading.dropdown = true;
        this.resetDependentObjects('COLLECTION');
        await this.databaseSelected(resetDependents);
        if (!this.tab.instance || !this.tab.database) {
            this.tab.allCollections = [];
            this.tab.apiList = [];
            return;
        }
        try {
            this.tab.allCollections = <any>(((await this.instanceS.getCollections<ICollection[]>([this.tab.database]).toPromise()).data || [])[0] || []); // it is array of array
        } catch (e) {
            this.ns.showErrorMessageFromErrorObject(e);
            this.tab.allCollections = [];
        }
        const urlParam = this.navigationCS.getQueryParam(EQueryParam.at_collection);
        if (urlParam) this.tab.collection = _.find(this.tab.allCollections, { _id: urlParam });
        else this.tab.collection = this.tab.allCollections[0];
        await this.loadInstanceAPIs(resetDependents);
        this.loading.dropdown = false;
        this.cd.detectChanges();
    }

    async loadInstanceAPIs(resetDependents: boolean) {
        this.loading.dropdown = true;
        await this.collectionSelected(resetDependents);
        if (!this.tab.instance || !this.tab.database || !this.tab.collection) {
            this.tab.apiList = [];
            this.loading.dropdown = false;
            return;
        }
        try {
            this.tab.apiList = ((await this.instanceS.instanceAPIList<ISupportedAPI[]>([this.tab.collection], undefined)).data || []);
        } catch (e) {
            this.ns.showErrorMessageFromErrorObject(e);
            this.tab.apiList = [];
        }
        const urlParam = this.navigationCS.getQueryParam(EQueryParam.at_api);
        await this.apiCommon(urlParam);
    }

    async loadCustomAPIs(resetDependents: boolean) {
        this.loading.dropdown = true;
        const res = await this.functionS.getFunctionsAsAPI(EApiListResponseFor.FE_DROPDOWN).toPromise();
        for (const c of res.data) c._id = <any>this.idCounter++;
        if (res.success && res.data && res.data.length) this.tab.apiList = <any>res.data || [];
        const urlParam = this.navigationCS.getQueryParam(EQueryParam.custom_api);
        await this.apiCommon(urlParam);
    }

    async loadSystemAPIs(resetDependents: boolean) {
        this.loading.dropdown = true;
        const res = await this.instanceS.systemAPIList<ISupportedAPI[]>().toPromise();
        if (res?.data?.length) this.tab.apiList = <any>res.data || [];
        const urlParam = this.navigationCS.getQueryParam(EQueryParam.system_api);
        await this.apiCommon(urlParam);
    }

    // WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE
    async loadWebSocketEventCanUserConnectCode(resetDependents: boolean) {
        this.loading.dropdown = true;
        const res = await this.webSocketEventsS.loadWebSocketEventCanUserConnectCode<ISupportedAPI[]>().toPromise();
        if (res?.data?.length) this.tab.apiList = <any>res.data || [];
        const urlParam = this.navigationCS.getQueryParam(EQueryParam.web_socket_user_can_connect_api_list);
        await this.apiCommon(urlParam);
    }

    async apiCommon(urlParam?: any) {
        // the place of each API in its list : a removed choice goes back where it was
        this.listOrder = new Map((this.tab.apiList || []).map((api, index) => [this.apiKey(api, this.tab.apiCategory?.id), index]));
        // what is chosen already is not offered a second time
        const chosen = new Set(this.apiGridsRows.map(row => this.apiKey(row)));
        this.tab.apiList = (this.tab.apiList || []).filter(api => !chosen.has(this.apiKey(api, this.tab.apiCategory?.id)));
        this.loading.dropdown = false;
        this.cd.detectChanges();
    }

    /** One API, whatever list it is in : kind + where it lives + which one. (The ids of custom APIs are made up on each load.) */
    apiKey(api: ISupportedAPI, category = api.apiCategory): string {
        return [category, api.instanceName, api.databaseName, api.collectionName, api.customApiName, api.id, api.name].join('|');
    }

    trackApi = (index: number, api: ISupportedAPI) => this.apiKey(api, api.apiCategory || this.tab.apiCategory?.id);

    /** The APIs of the list which the filter lets through. */
    get visibleApis(): ISupportedAPI[] {
        const list = this.tab.apiList || [];
        const text = (this.filterText || '').trim().toLowerCase();
        if (!text) return list;
        return list.filter(api => (api.name || '').toLowerCase().includes(text) || (api.url || api.path || '').toLowerCase().includes(text));
    }

    /** Some APIs of the source on screen are chosen already (an empty list then means "all of them are chosen"). */
    get pickedHere(): boolean {
        return this.apiGridsRows.some(row => this.isFromCurrentSource(row));
    }

    chosenCount(category: string): number {
        return this.apiGridsRows.filter(row => row.apiCategory === category).length;
    }

    async pickCategory(category: IItemInterface) {
        if (this.tab.apiCategory?.id === category.id) return;
        this.tab.apiCategory = category;
        await this.apiCategoryChangedEvent(true);
    }

    addApi(api: ISupportedAPI) {
        api.apiCategory = this.tab.apiCategory.id;
        this.apiGridsRows = [...this.apiGridsRows, api];
        this.tab.apiList = this.tab.apiList.filter(item => item !== api);
    }

    /** Enter in the filter : the first API it shows. */
    addFirstVisible() {
        if (!this.filterText || !this.visibleApis.length) return;
        this.addApi(this.visibleApis[0]);
        // the filter found nothing more : the whole list again
        if (!this.visibleApis.length) this.filterText = '';
    }

    addVisible() {
        for (const api of this.visibleApis) this.addApi(api);
        this.filterText = '';
    }

    removeApi(row: ISupportedAPI) {
        this.apiGridsRows = this.apiGridsRows.filter(item => item !== row);
        // back in the list it came from, if that list is the one on screen
        if (this.isFromCurrentSource(row)) {
            const place = (api: ISupportedAPI) => this.listOrder.get(this.apiKey(api, row.apiCategory)) ?? Number.MAX_SAFE_INTEGER;
            this.tab.apiList = [...this.tab.apiList, row].sort((a, b) => place(a) - place(b));
        }
    }

    removeAll() {
        for (const row of [...this.apiGridsRows]) this.removeApi(row);
    }

    /** The API belongs to the list on screen : same kind, and for instance APIs the same collection. */
    isFromCurrentSource(dataItem: ISupportedAPI): boolean {
        const category = this.tab.apiCategory?.id;
        if (dataItem.apiCategory !== category) return false;
        if (category === EAPICategory.INSTANCES) {
            return dataItem.instanceName === (<IInstance_P>this.tab.instance)?.name
                && dataItem.databaseName === this.tab.database?.db
                && dataItem.collectionName === this.tab.collection?.name;
        }
        return true;
    }

    private async writeChoiceInUrl() {
        await this.categorySelected(false);
        await this.instanceSelected(false);
        await this.databaseSelected(false);
        await this.collectionSelected(false);
    }

    async categorySelected(resetDependent: boolean) {
        if (!this.shown) return;
        if (this.tab.apiCategory) {
            await this.navigationCS.setQueryParam(EQueryParam.at_category, this.tab.apiCategory.id);
            if (resetDependent) await this.generalS.resetUrlParams([EQueryParam.at_instance, EQueryParam.at_database, EQueryParam.at_collection, EQueryParam.at_api]);
        }
    }

    public resetDependentObjects(level: string) {
        if (level === 'INSTANCE') {
            this.tab.allInstances = this.tab.allDatabases = this.tab.allCollections = this.tab.apiList = [];
            this.tab.instance = this.tab.database = this.tab.collection = this.tab.api = undefined;
        } else if (level === 'DATABASE') {
            this.tab.allDatabases = this.tab.allCollections = this.tab.apiList = [];
            this.tab.database = this.tab.collection = this.tab.api = undefined;
        } else if (level === 'COLLECTION') {
            this.tab.allCollections = this.tab.apiList = [];
            this.tab.collection = this.tab.api = undefined;
        }
    }

    async instanceSelected(resetDependent: boolean) {
        if (!this.shown) return;
        if (this.tab.instance && this.tab.instance._id) {
            await this.navigationCS.setQueryParam(EQueryParam.at_instance, this.tab.instance._id);
            if (resetDependent) await this.generalS.resetUrlParams([EQueryParam.at_database, EQueryParam.at_collection, EQueryParam.at_api]);
        }
    }

    async databaseSelected(resetDependent: boolean) {
        if (!this.shown) return;
        if (this.tab.database && this.tab.database._id) {
            await this.navigationCS.setQueryParam(EQueryParam.at_database, this.tab.database._id);
            if (resetDependent) await this.generalS.resetUrlParams([EQueryParam.at_collection, EQueryParam.at_api]);
        }
    }

    async collectionSelected(resetDependent: boolean) {
        if (!this.shown) return;
        if (this.tab.collection && this.tab.collection._id) {
            await this.navigationCS.setQueryParam(EQueryParam.at_collection, this.tab.collection._id);
            if (resetDependent) await this.generalS.resetUrlParams([EQueryParam.at_api]);
        }
    }

    apiGridSend() {
        const arr: ITriggerOnApi[] = [];
        for (const item of this.apiGridsRows) {
            // the APIs may come from several kinds : each one is saved as the kind it was chosen from
            if (item.apiCategory === EAPICategory.INSTANCES) {
                arr.push({
                    apiCategory: EAPICategory.INSTANCES,
                    instanceName: item.instanceName,
                    databaseName: item.databaseName,
                    collectionName: item.collectionName,
                    instanceApiName: item.id,
                    nameUI: EAPIIdToName[item.id],
                    _id: this.generalS.generateMongoObjectId(),
                });
            } else if (item.apiCategory === EAPICategory.CUSTOM_APIS) {
                arr.push({
                    apiCategory: EAPICategory.CUSTOM_APIS,
                    customApiName: item.customApiName,
                    _id: this.generalS.generateMongoObjectId(),
                });
            } else if (item.apiCategory === EAPICategory.SYSTEM_APIS) {
                arr.push({
                    apiCategory: EAPICategory.SYSTEM_APIS,
                    systemApiName: item.id,
                    _id: this.generalS.generateMongoObjectId(),
                });
            }
        }
        this.apiGridSendData.emit(arr);
        this.hideModal();
    }
}
