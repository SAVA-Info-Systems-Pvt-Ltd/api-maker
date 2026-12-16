import { ChangeDetectionStrategy, ChangeDetectorRef, Component, EventEmitter, OnDestroy, OnInit, Output } from '@angular/core';
import { FormBuilder, FormGroup } from '@angular/forms';
import { EFormMode } from 'common/app/enums/EFormMode';
import { EAPICategory } from 'common/app/enums/shared/EAPICategory';
import { EApiListResponseFor } from 'src/app/enums/shared/EApiListResponseFor';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EQueryParam } from '../../../../../../common/app/enums/EQueryParam';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IDatabaseProps, IGeneralProps } from '../../../../../assets/schema-types/InterfaceProps';
import { IQueryFormat } from '../../../../../assets/schema-types/types';
import { IEventTrigger } from '../../../../interfaces/pages/am-events/IEventTrigger';
import { ICollection } from '../../../../interfaces/shared/db/ICollection';
import { IDatabase } from '../../../../interfaces/shared/db/IDatabase';
import { IItemInterface } from '../../../../interfaces/shared/IItemInterface';
import { IAmTestCase_P } from '../../../../interfaces/shared/models/IAmTestCase';
import { IInstance, IInstance_S } from '../../../../interfaces/shared/models/IInstance';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { ISupportedAPI } from '../../../../interfaces/shared/pages/api-list/ISupportedAPI';
import { DataProviderS } from '../../../../services/data-provider.s';
import { FunctionS } from '../../../../services/models/function.s';
import { InstanceS } from '../../../../services/models/instance.s';
import { WebSocketEventsS } from '../../../../services/models/web-socket-events.s';

@Component({
    selector: 'app-web-socket-events-form-second',
    templateUrl: './web-socket-events-form-second.c.html',
})
export class WebSocketEventsFormSecondC implements OnInit, OnDestroy {
    @Output() apiSelected = new EventEmitter<void>(); // parent fills default value of name when api of tab is selected.
    EFormMode = EFormMode;
    form: FormGroup;
    subscriptions: ISubscription[] = [];
    tab: IEventTrigger = <any>{};
    apiCategories: IItemInterface[];
    loading = { dropdown: true };
    EAPICategory = EAPICategory;
    apiCategoriesMap: { [id: string]: IItemInterface } = {};
    dbIdMap: { [_id: string]: IDatabase } = {};
    colIdMap: { [_id: string]: ICollection } = {};
    private loadCascadePromise: Promise<void>;

    constructor(
        private fb: FormBuilder,
        public generalS: GeneralCS,
        private webSocketEventsS: WebSocketEventsS,
        private ns: NotificationCS,
        public constantsS: ConstantsS,
        private authCS: AuthCS<IUser>,
        private instanceS: InstanceS,
        private navigationCS: NavigationCS,
        public functionS: FunctionS,
        public dataProviderS: DataProviderS,
        public cd: ChangeDetectorRef) {
    }

    ngOnInit() {
        // Cascade is driven by the parent (WebSocketEventsManFormC.showModal()), it must run only after the url params
        // of the record being edited are set. Loading it here too would race with that and blank out the dropdowns.
    }

    /**
     * Loads the whole category -> ... -> api cascade. Calls are serialized because every level mutates the same
     * `tab` object and the same url params, so two overlapping runs leave the dropdowns half filled.
     */
    async loadApiCategories(): Promise<void> {
        this.loadCascadePromise = (this.loadCascadePromise || Promise.resolve()).catch(() => undefined).then(() => this.loadApiCategoriesInternal());
        return this.loadCascadePromise;
    }

    private async loadApiCategoriesInternal() {
        const arr = this.dataProviderS.getApiCategoriesForWebSocketAndGroup();
        this.apiCategories = arr.filter((item) => item.id !== EAPICategory.SCHEDULERS && item.id !== EAPICategory.EVENTS);
        this.apiCategoriesMap = _.keyBy(this.apiCategories, IGeneralProps.id);
        const urlParam = this.navigationCS.getQueryParam(EQueryParam.at_category); // if url has value then set in object
        if (urlParam && this.tab) this.tab.apiCategory = _.find(this.apiCategories, { id: urlParam });
        if (!this.tab.apiCategory) this.tab.apiCategory = this.apiCategories[0];
        await this.apiCategoryChangedEvent(false);
        await this.categorySelected(false); // if object has value in object then set in url.
        this.cd.detectChanges();
    }

    async apiCategoryChangedEvent(resetDependents: boolean) {
        this.loading.dropdown = true;
        this.resetDependentObjects('INSTANCE');
        await this.categorySelected(resetDependents);
        if (this.tab.apiCategory.id === EAPICategory.INSTANCES) await this.loadInstances(resetDependents);
        else if (this.tab.apiCategory.id === EAPICategory.CUSTOM_APIS) await this.loadCustomAPIs(resetDependents);
        else if (this.tab.apiCategory.id === EAPICategory.SYSTEM_APIS) await this.loadSystemAPIs(resetDependents);
        this.loading.dropdown = false;
    }

    async loadInstances(resetDependents: boolean) {
        this.resetDependentObjects('INSTANCE');
        await this.categorySelected(resetDependents);
        this.loading.dropdown = true;
        try {
            const queryIns: IQueryFormat = {
                find: <IAmTestCase_P>{
                    user: this.authCS.getUserId(),
                    active: true,
                },
                select: <IInstance_S>{
                    name: 1,
                    active: 1,
                    user: 1,
                },
                sort: {
                    name: 1,
                },
            };
            this.tab.allInstances = ((await this.instanceS.query<IInstance[]>(queryIns).toPromise()).data || []);
        } catch (e) {
            this.ns.showErrorMessageFromErrorObject(e);
            this.tab.allInstances = [];
        }
        const urlParam = this.navigationCS.getQueryParam(EQueryParam.at_instance);
        if (urlParam) this.tab.instance = _.find(this.tab.allInstances, { name: urlParam });
        if (!this.tab.instance && this.tab.allInstances.length) this.tab.instance = this.tab.allInstances[0];
        await this.loadDatabases(resetDependents);
        this.loading.dropdown = false;
        this.cd.detectChanges();
    }

    async loadDatabases(resetDependents: boolean) {
        this.loading.dropdown = true;
        this.resetDependentObjects('DATABASE');
        await this.setInstanceInURL(resetDependents);
        if (!this.tab.instance) {
            this.tab.allDatabases = [];
            this.tab.allCollections = [];
            this.tab.apiList = [];
            this.loading.dropdown = false;
            return;
        }
        try {
            this.tab.allDatabases = <any>(((await this.instanceS.getDatabases<IDatabase[]>([this.tab.instance]).toPromise()).data || [])[0] || []); // it is array of array
            this.dbIdMap = _.keyBy(this.tab.allDatabases, IDatabaseProps.db);
        } catch (e) {
            this.ns.showErrorMessageFromErrorObject(e);
            this.tab.allDatabases = [];
        }
        const urlParam = this.navigationCS.getQueryParam(EQueryParam.at_database);
        if (urlParam) this.tab.database = _.find(this.tab.allDatabases, { db: urlParam });
        if (!this.tab.database && this.tab.allDatabases.length) this.tab.database = this.tab.allDatabases[0];
        await this.loadCollections(resetDependents);
        this.loading.dropdown = false;
    }

    async loadCollections(resetDependents: boolean) {
        this.loading.dropdown = true;
        this.resetDependentObjects('COLLECTION');
        await this.setDatabaseInURL(resetDependents);
        if (!this.tab.instance || !this.tab.database) {
            this.tab.allCollections = [];
            this.tab.apiList = [];
            this.loading.dropdown = false;
            return;
        }
        try {
            this.tab.allCollections = <any>(((await this.instanceS.getCollections<ICollection[]>([this.tab.database]).toPromise()).data || [])[0] || []); // it is array of array
            this.colIdMap = _.keyBy(this.tab.allCollections, IGeneralProps.name);
        } catch (e) {
            this.ns.showErrorMessageFromErrorObject(e);
            this.tab.allCollections = [];
        }
        const urlParam = this.navigationCS.getQueryParam(EQueryParam.at_collection);
        if (urlParam) this.tab.collection = _.find(this.tab.allCollections, { name: urlParam });
        if (!this.tab.collection && this.tab.allCollections.length) this.tab.collection = this.tab.allCollections[0];
        await this.loadInstanceAPIs(resetDependents);
        this.loading.dropdown = false;
        this.cd.detectChanges();
    }

    async loadInstanceAPIs(resetDependents: boolean) {
        this.loading.dropdown = true;
        await this.setCollectionInURL(resetDependents);
        if (!this.tab.instance || !this.tab.database || !this.tab.collection) {
            this.tab.apiList = [];
            this.loading.dropdown = false;
            return;
        }
        try {
            const collection: ICollection = this.tab.collection;
            collection.removeStreamApisInResponse = true;

            this.tab.apiList = ((await this.instanceS.instanceAPIList<ISupportedAPI[]>([collection], undefined)).data || []);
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
        if (res.success && res.data && res.data.length) this.tab.apiList = <any>res.data || [];
        const urlParam = this.navigationCS.getQueryParam(EQueryParam.at_api);
        await this.apiCommon(urlParam);
    }

    async loadSystemAPIs(resetDependents: boolean) {
        this.loading.dropdown = true;
        const res = await this.instanceS.systemAPIList<ISupportedAPI[]>().toPromise();
        if (res?.data?.length) this.tab.apiList = <any>res.data || [];
        const urlParam = this.navigationCS.getQueryParam(EQueryParam.at_api);
        await this.apiCommon(urlParam);
    }

    async apiCommon(urlParam?: any) {
        this.loading.dropdown = true;
        if (urlParam) {
            // Edit mode seeds at_api from whichever field the record stores for its category, so try them all.
            this.tab.api = _.find(this.tab.apiList, { id: urlParam })
                || _.find(this.tab.apiList, { name: urlParam })
                || _.find(this.tab.apiList, <any>{ customApiName: urlParam })
                || _.find(this.tab.apiList, <any>{ systemApiId: urlParam });
        }
        if (!this.tab.api) this.tab.api = this.tab.apiList?.[0];
        await this.setApiInURL();
        this.loading.dropdown = false;
    }

    async categorySelected(resetDependent: boolean) {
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

    // The url params below are written with names and not with _id, because a websocket event stores its target as
    // names (instanceName / databaseName / collectionName) and edit mode seeds these params from the record.
    // Every loader above also looks the selection up by name, so writing _id here would break the next cascade run.
    async setInstanceInURL(resetDependent: boolean) {
        if (this.tab.instance && (<IInstance>this.tab.instance).name) {
            await this.navigationCS.setQueryParam(EQueryParam.at_instance, (<IInstance>this.tab.instance).name);
            if (resetDependent) await this.generalS.resetUrlParams([EQueryParam.at_database, EQueryParam.at_collection, EQueryParam.at_api]);
        }
    }

    async setDatabaseInURL(resetDependent: boolean) {
        if (this.tab.database && this.tab.database.db) {
            await this.navigationCS.setQueryParam(EQueryParam.at_database, this.tab.database.db);
            if (resetDependent) await this.generalS.resetUrlParams([EQueryParam.at_collection, EQueryParam.at_api]);
        }
    }

    async setCollectionInURL(resetDependent: boolean) {
        if (this.tab.collection && this.tab.collection.name) {
            await this.navigationCS.setQueryParam(EQueryParam.at_collection, this.tab.collection.name);
            if (resetDependent) await this.generalS.resetUrlParams([EQueryParam.at_api]);
        }
    }

    async setApiInURL() {
        if (this.tab?.api?.id) await this.navigationCS.setQueryParam(EQueryParam.at_api, this.tab.api.id);
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
