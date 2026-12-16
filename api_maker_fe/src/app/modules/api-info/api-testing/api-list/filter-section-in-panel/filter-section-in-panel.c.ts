import { ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit, Output } from '@angular/core';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EFormAction } from '../../../../../../../common/app/enums/EFormAction';
import { EFormMode } from '../../../../../../../common/app/enums/EFormMode';
import { EQueryParam } from '../../../../../../../common/app/enums/EQueryParam';
import { ApiCS } from '../../../../../../../common/app/services/api-c.s';
import { AuthCS } from '../../../../../../../common/app/services/auth-c.s';
import { GeneralCS } from '../../../../../../../common/app/services/general-c.s';
import { NavigationCS } from '../../../../../../../common/app/services/navigation-c.s';
import { NotificationCS } from '../../../../../../../common/app/services/notification-c.s';
import { IQueryFormat } from '../../../../../../assets/schema-types/types';
import { EAPICategory } from '../../../../../enums/shared/EAPICategory';
import { EApiListResponseFor } from '../../../../../enums/shared/EApiListResponseFor';
import { ICollection } from '../../../../../interfaces/shared/db/ICollection';
import { IDatabase } from '../../../../../interfaces/shared/db/IDatabase';
import { IItemInterface } from '../../../../../interfaces/shared/IItemInterface';
import { IAmEvent, IAmEvent_P, IAmEvent_S } from '../../../../../interfaces/shared/models/IAmEvent';
import { IApiTestingState } from '../../../../../interfaces/shared/models/IApiTestingState';
import { IInstance } from '../../../../../interfaces/shared/models/IInstance';
import { IUser } from '../../../../../interfaces/shared/models/IUser';
import { IAPIListTab } from '../../../../../interfaces/shared/pages/api-list/IAPIListTab';
import { ISupportedAPI } from '../../../../../interfaces/shared/pages/api-list/ISupportedAPI';
import { DataProviderS } from '../../../../../services/data-provider.s';
import { AmEventS } from '../../../../../services/models/am-event.s';
import { DatabasesMigrationS } from '../../../../../services/models/databases-migration.s';
import { DBTokenGeneratorS } from '../../../../../services/models/db-token-generator.s';
import { FunctionS } from '../../../../../services/models/function.s';
import { InstanceS } from '../../../../../services/models/instance.s';
import { ProcessInitializersS } from '../../../../../services/models/process-initializers.s';
import { SchedulerS } from '../../../../../services/models/scheduler.s';
import { WebSocketEventsS } from '../../../../../services/models/web-socket-events.s';
import { EventCenterS } from '../../../../../services/utils/event-center.s';

@Component({
    selector: 'app-filter-section-in-panel',
    templateUrl: './filter-section-in-panel.c.html',
    styleUrls: ['./filter-section-in-panel.c.scss'],
})
export class FilterSectionInPanelC implements OnInit, OnDestroy {
    tab: IAPIListTab;
    selectedRows: string[] = [];

    @Input('tab') set setTab(value: IAPIListTab) {
        if (!value) return;
        this.tab = value;
        (async () => {
            await this.loadApiCategories();
        })();
    };

    @Output() apiCategoryChanged = new EventEmitter<IAPIListTab>();
    @Output() testHookChanged = new EventEmitter<boolean>();

    allApiCategories: IItemInterface[];
    EAPICategory = EAPICategory;
    EFormMode = EFormMode;
    subscriptions: ISubscription[] = [];
    loading = { dropdown: false };

    constructor(
        public generalS: GeneralCS,
        private instanceS: InstanceS,
        private webSocketEventsS: WebSocketEventsS,
        public functionS: FunctionS,
        private amEventS: AmEventS,
        private schedulerS: SchedulerS,
        private databasesMigrationS: DatabasesMigrationS,
        private dbTokenGeneratorS: DBTokenGeneratorS,
        private processInitializersS: ProcessInitializersS,
        private notificationS: NotificationCS,
        private authCS: AuthCS<IUser>,
        private apiS: ApiCS,
        private dataProviderS: DataProviderS,
        public eventCenterS: EventCenterS,
        private navigationCS: NavigationCS,
        public cd: ChangeDetectorRef) {
    }

    ngOnInit(): void {
        this.subscriptions.push(this.eventCenterS.schemaSaved.subscribe(async (res) => {
            if (res) {
                this.loadCollectionsSec(true).then();
                this.apiS.isSchemaSaveUpdateMode = true;
            }
        }));
        this.subscriptions.push(this.eventCenterS.hookTypeChangedInTestingPage.subscribe(async (res) => {
            if (this.tab.apiCategory.id === EAPICategory.INSTANCE_HOOKS) await this.tab.loadInstanceHooks();
            else if (this.tab.apiCategory.id === EAPICategory.DATABASE_HOOKS) await this.tab.loadDatabaseHooks();
            else if (this.tab.apiCategory.id === EAPICategory.COLLECTION_HOOKS) await this.tab.loadCollectionHooks();
        }));
    }

    generateAndEditSchemaClicked(mode: string) {
        const selectedInstance: IInstance[] = [];
        const selectedDatabases: IDatabase[] = [];
        const selectedCollections: ICollection[] = [];
        selectedInstance.push(this.tab.instance);
        selectedDatabases.push(this.tab.database);
        selectedCollections.push(this.tab.collection);
        this.eventCenterS.instance.selectedInstances.next(selectedInstance);
        this.eventCenterS.database.selectedDatabases.next(selectedDatabases);
        this.eventCenterS.collection.selectedCollections.next(selectedCollections);
        setTimeout(() => {
            if (mode === EFormMode.ADD) {
                this.apiS.apiSelectedId = null;
                this.eventCenterS.apiCell.eventChannelSchema.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
            } else if (mode === EFormMode.EDIT) this.eventCenterS.apiCell.eventChannelSchema.emit({ action: EFormAction.OPEN_FORM_IN_DECIDE_MODE });
        }, 500);
    }

    async loadApiCategories() {
        this.allApiCategories = this.dataProviderS.getApiCategoriesForTestingPage();
        const urlParam = this.navigationCS.getQueryParam(EQueryParam.at_category); // if url has value then set in object
        if (urlParam && this.tab) this.tab.apiCategory = _.find(this.allApiCategories, { id: urlParam });
        if (!this.tab.apiCategory) this.tab.apiCategory = this.allApiCategories[0];
        this.apiCategoryChangedEvent(false).then();
        this.categorySelected(false).then(); // if object has value in object then set in url.
    }

    async loadInstances(resetDependents: boolean) {
        this.resetDependentObjects('INSTANCE');
        this.loading.dropdown = true;

        try {
            this.tab.allInstances = ((await this.instanceS.query<IInstance[]>(
                <IQueryFormat>{
                    find: {
                        user: this.authCS.getUserId(),
                        active: 1,
                    },
                    sort: {
                        name: 1,
                    },
                }).toPromise()).data || []);
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
            this.tab.allInstances = [];
        }
        const urlParam = this.navigationCS.getQueryParam(EQueryParam.at_instance);
        if (urlParam) this.tab.instance = _.find(this.tab.allInstances, { _id: urlParam });
        if (!this.tab.instance && this.tab.allInstances.length) this.tab.instance = this.tab.allInstances[0];
        await this.loadDatabases(resetDependents);
        this.loading.dropdown = false;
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

        if (this.tab.apiCategory.id === EAPICategory.INSTANCE_HOOKS) {
            await this.tab.loadInstanceHooks();
        } else {
            try {
                this.tab.allDatabases = <any>(((await this.instanceS.getDatabases<IDatabase[]>([this.tab.instance]).toPromise()).data || [])[0] || []); // it is array of array
            } catch (e) {
                this.notificationS.showErrorMessageFromErrorObject(e);
                this.tab.allDatabases = [];
            }
        }

        const urlParam = this.navigationCS.getQueryParam(EQueryParam.at_database);
        if (urlParam) this.tab.database = _.find(this.tab.allDatabases, { _id: urlParam });
        if (!this.tab.database && this.tab.allDatabases.length) this.tab.database = this.tab.allDatabases[0];
        if (this.tab.apiCategory.id === EAPICategory.INSTANCES
            || this.tab.apiCategory.id === EAPICategory.DATABASE_HOOKS
            || this.tab.apiCategory.id === EAPICategory.COLLECTION_HOOKS) await this.loadCollections(resetDependents);
        this.loading.dropdown = false;
    }

    async loadCollections(resetDependents: boolean) {
        this.loading.dropdown = true;
        this.resetDependentObjects('COLLECTION');
        await this.databaseSelected(resetDependents);
        await this.loadCollectionsSec(resetDependents);
    }

    async loadCollectionsSec(resetDependents) {
        if (!this.tab.instance || !this.tab.database) {
            this.tab.allCollections = [];
            this.tab.apiList = [];
            return;
        }

        if (this.tab.apiCategory.id === EAPICategory.DATABASE_HOOKS) {
            await this.tab.loadDatabaseHooks();
        } else {
            try {
                this.tab.allCollections = <any>(((await this.instanceS.getCollections<ICollection[]>([this.tab.database]).toPromise()).data || [])[0] || []); // it is array of array
            } catch (e) {
                this.notificationS.showErrorMessageFromErrorObject(e);
                this.tab.allCollections = [];
            }
        }

        const urlParam = this.navigationCS.getQueryParam(EQueryParam.at_collection);
        if (urlParam) this.tab.collection = _.find(this.tab.allCollections, { _id: urlParam });
        else this.tab.collection = this.tab.allCollections[0];
        if (this.tab.apiCategory.id === EAPICategory.INSTANCES
            || this.tab.apiCategory.id === EAPICategory.COLLECTION_HOOKS) await this.loadInstanceAPIs(resetDependents);
        this.loading.dropdown = false;
        this.cd.detectChanges();
    }

    async loadInstanceAPIs(resetDependents: boolean) {
        this.loading.dropdown = true;
        await this.collectionSelected(resetDependents);
        if (!this.tab.collection) {
            this.loading.dropdown = false;
            return;
        }

        if (this.tab.apiCategory.id === EAPICategory.COLLECTION_HOOKS) {
            await this.tab.loadCollectionHooks();
        } else {
            try {
                this.apiS.loadInstanceApisSubject.next(this.tab);
            } catch (e) {
                this.notificationS.showErrorMessageFromErrorObject(e);
                this.tab.apiList = [];
            }
        }

        this.loading.dropdown = false;
    }

    async apiCategoryChangedEvent(resetDependents: boolean) {
        this.loading.dropdown = true;
        this.resetDependentObjects('INSTANCE');
        this.categorySelected(resetDependents).then();

        if (this.tab.apiCategory.id === EAPICategory.INSTANCES
            || this.tab.apiCategory.id === EAPICategory.INSTANCE_HOOKS
            || this.tab.apiCategory.id === EAPICategory.DATABASE_HOOKS
            || this.tab.apiCategory.id === EAPICategory.COLLECTION_HOOKS) await this.loadInstances(resetDependents);
        else if (this.tab.apiCategory.id === EAPICategory.CUSTOM_APIS) await this.loadCustomAPIs();
        else if (this.tab.apiCategory.id === EAPICategory.SYSTEM_APIS) await this.loadSystemAPIs();
        else if (this.tab.apiCategory.id === EAPICategory.EVENTS) await this.loadEvents(resetDependents);
        else if (this.tab.apiCategory.id === EAPICategory.SCHEDULERS) await this.loadSchedulers();
        else if (this.tab.apiCategory.id === EAPICategory.MIGRATION_SCRIPT) await this.loadDbMigrationScripts();
        else if (this.tab.apiCategory.id === EAPICategory.PROCESS_INITIALIZER) await this.loadProcessInitializerScripts();
        else if (this.tab.apiCategory.id === EAPICategory.WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE) await this.loadWebSocketEventCanUserConnectCode();
        else if (this.tab.apiCategory.id === EAPICategory.TOKEN_GENERATORS) await this.loadTokenGenerators();

        // dispose editor code. So it will load custom API code in the editor.
        if (this.tab.editorCode) {
            this.tab.editorCode.dispose();
            this.tab.editorCode = undefined;
        }
        this.apiCategoryChanged.emit(this.tab);

        this.loading.dropdown = false;
        this.tab.testHook = false; // reset checkbox so new APIs can show pre hook and post hook tabs accordingly.
        this.setClassInUIForTestHookCheckbox();
    }

    async loadCustomAPIs() {
        this.loading.dropdown = true;

        try {
            const res = await this.functionS.getFunctionsAsAPI(EApiListResponseFor.FE_TESTING).toPromise();
            this.tab.apiList = <any>res.data || [];
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
            this.tab.apiList = [];
        }

        this.apiS.loadInstanceApisSubject.next(this.tab);
        this.loading.dropdown = false;
    }

    async loadEvents(resetDependents: boolean) {
        this.resetDependentObjects('EVENTS');
        this.loading.dropdown = true;

        try {
            const query: IQueryFormat = {
                find: <IAmEvent_P>{
                    user: this.authCS.getUserId(),
                    active: true,
                },
                select: <IAmEvent_S>{
                    name: 1,
                    _id: 1,
                },
                sort: {
                    name: 1,
                },
            };
            const res = await this.amEventS.query<IAmEvent[]>(query).toPromise();
            this.tab.allEvents = <any>res.data || [];
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
            this.tab.allEvents = [];
        }

        this.setEventFromUrlOrFirstOne();
        await this.loadEventsApis(resetDependents);
        this.loading.dropdown = false;
    }

    private setEventFromUrlOrFirstOne() {
        const urlParam = this.navigationCS.getQueryParam(EQueryParam.at_event);
        let selectedEvent = urlParam ? _.find(this.tab.allEvents, { _id: urlParam }) : this.tab.allEvents[0];
        if (!selectedEvent) selectedEvent = this.tab.allEvents[0];
        if (selectedEvent) this.tab.amEvent = selectedEvent;
    }

    async loadEventsApis(resetDependents: boolean) {
        this.loading.dropdown = true;
        await this.eventsSelected(resetDependents);
        if (!this.tab.amEvent) {
            this.loading.dropdown = false;
            return;
        }
        const event = this.tab.amEvent;
        try {
            const listeners = (await this.amEventS.getEventsAsAPI(event).toPromise()).data || [];
            // The listeners of an event chosen before : another one was chosen meanwhile, and its own list is on its
            // way. Taken, the list would show the listeners of one event and send the calls to another.
            if (this.tab.amEvent !== event) return;
            this.tab.apiList = listeners;
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
            this.tab.apiList = [];
        }
        this.apiS.loadInstanceApisSubject.next(this.tab);
        this.loading.dropdown = false;
    }

    async loadSchedulers() {
        this.loading.dropdown = true;
        try {
            const res = await this.schedulerS.getSchedulersAsAPI().toPromise();
            this.tab.apiList = <any>res.data || [];
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
            this.tab.apiList = [];
        }
        this.apiS.loadInstanceApisSubject.next(this.tab);
        this.loading.dropdown = false;
    }

    async loadTokenGenerators() {
        this.loading.dropdown = true;
        try {
            const res = await this.dbTokenGeneratorS.getTokenGeneratorsAsAPI().toPromise();
            this.tab.apiList = <any>res.data || [];
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
            this.tab.apiList = [];
        }
        this.apiS.loadInstanceApisSubject.next(this.tab);
        this.loading.dropdown = false;
    }

    async loadDbMigrationScripts() {
        this.loading.dropdown = true;
        try {
            const res = await this.databasesMigrationS.getDbMigrationsScriptsAsAPI().toPromise();
            this.tab.apiList = res.data || [];
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
            this.tab.apiList = [];
        }
        this.apiS.loadInstanceApisSubject.next(this.tab);
        this.loading.dropdown = false;
    }

    async loadProcessInitializerScripts() {
        this.loading.dropdown = true;
        try {
            const res = await this.processInitializersS.getProcessInitializersScriptsAsAPI().toPromise();
            this.tab.apiList = res.data || [];
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
            this.tab.apiList = [];
        }
        this.apiS.loadInstanceApisSubject.next(this.tab);
        this.loading.dropdown = false;
    }

    async loadWebSocketEventCanUserConnectCode() {
        this.loading.dropdown = true;
        try {
            const res = await this.webSocketEventsS.loadWebSocketEventCanUserConnectCode().toPromise();
            this.tab.apiList = <any>res.data || [];
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
            this.tab.apiList = [];
        }
        this.apiS.loadInstanceApisSubject.next(this.tab);
        this.loading.dropdown = false;
    }

    async loadSystemAPIs() {
        this.loading.dropdown = true;
        try {
            const res = await this.instanceS.systemAPIList<ISupportedAPI[]>().toPromise();
            this.tab.apiList = <any>res.data || [];
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
            this.tab.apiList = [];
        }
        this.apiS.loadInstanceApisSubject.next(this.tab);
        this.loading.dropdown = false;
    }

    async categorySelected(resetDependent: boolean) {
        if (this.tab.apiCategory) {
            await this.navigationCS.setQueryParam(EQueryParam.at_category, this.tab.apiCategory.id);
            if (resetDependent) {
                await this.generalS.resetUrlParams([EQueryParam.at_instance, EQueryParam.at_database, EQueryParam.at_collection, EQueryParam.at_api]);
                await this.generalS.resetUrlParams([EQueryParam.at_event, EQueryParam.at_api]);
            }
        }
    }

    async instanceSelected(resetDependent: boolean) {
        if (this.tab.instance && this.tab.instance._id) {
            await this.navigationCS.setQueryParam(EQueryParam.at_instance, this.tab.instance._id);
            if (resetDependent) await this.generalS.resetUrlParams([EQueryParam.at_database, EQueryParam.at_collection, EQueryParam.at_api]);
        }
    }

    async databaseSelected(resetDependent: boolean) {
        if (this.tab.database && this.tab.database._id) {
            await this.navigationCS.setQueryParam(EQueryParam.at_database, this.tab.database._id);
            if (resetDependent) await this.generalS.resetUrlParams([EQueryParam.at_collection, EQueryParam.at_api]);
        }
    }

    async collectionSelected(resetDependent: boolean) {
        if (this.tab.collection && this.tab.collection._id) {
            await this.navigationCS.setQueryParam(EQueryParam.at_collection, this.tab.collection._id);
            if (resetDependent) await this.generalS.resetUrlParams([EQueryParam.at_api]);
        }
    }

    async eventsSelected(resetDependent: boolean) {
        if (this.tab.amEvent && this.tab.amEvent._id) {
            await this.navigationCS.setQueryParam(EQueryParam.at_event, this.tab.amEvent._id);
            if (resetDependent) await this.generalS.resetUrlParams([EQueryParam.at_api]);
        }
    }

    /**
     * Points the dropdowns of the page at what a recorded state was taken from.
     *
     * The whole cascade is run first with its own defaults, because that is what loads the lists ("allInstances",
     * "allDatabases", ...) which this method then corrects level by level. Correcting rather than replacing keeps
     * every loader in one place: a state only says which names it was recorded against, and the page stays the
     * only thing which knows how to fetch them.
     *
     * Nothing here fails: a level the state names which no longer exists is reported into "notApplied" and the
     * page simply stays on the default it already picked, which is what makes an old state still worth opening.
     */
    public async selectTargetOfState(state: IApiTestingState, notApplied: string[]) {
        const category = _.find(this.allApiCategories, { id: state.apiCategory });
        if (!category) {
            notApplied.push(`The "${state.apiCategory}" category is not on this page any more.`);
            return;
        }

        this.tab.apiCategory = category;
        if (state.insDbColHookType) this.tab.insDbColHookType = <any>state.insDbColHookType;

        await this.apiCategoryChangedEvent(false);

        await this.selectInstanceLevelsOfState(state, notApplied);
        await this.selectEventLevelOfState(state, notApplied);

        // "apiCategoryChangedEvent" clears the checkbox, so the state has the last word on it.
        this.tab.testHook = !!state.testHook;
        this.setClassInUIForTestHookCheckbox();
    }

    /** Instance ▸ database ▸ collection, each one reloading the level below it. */
    private async selectInstanceLevelsOfState(state: IApiTestingState, notApplied: string[]) {
        if (!state.instanceName || !this.tab.allInstances?.length) return;

        const instance = _.find(this.tab.allInstances, { name: state.instanceName });
        if (!instance) {
            notApplied.push(`Instance "${state.instanceName}" does not exist any more.`);
            return;
        }
        if (this.tab.instance !== instance) {
            this.tab.instance = instance;
            await this.loadDatabases(false);
        }

        if (state.databaseName && this.tab.allDatabases?.length) {
            const database = _.find(this.tab.allDatabases, { db: state.databaseName });
            if (!database) {
                notApplied.push(`Database "${state.databaseName}" does not exist any more.`);
                return;
            }
            if (this.tab.database !== database) {
                this.tab.database = database;
                await this.loadCollections(false);
            }
        }

        if (state.collectionName && this.tab.allCollections?.length) {
            const collection = _.find(this.tab.allCollections, { name: state.collectionName });
            if (!collection) {
                notApplied.push(`Collection "${state.collectionName}" does not exist any more.`);
                return;
            }
            if (this.tab.collection !== collection) {
                this.tab.collection = collection;
                await this.loadInstanceAPIs(false);
            }
        }
    }

    private async selectEventLevelOfState(state: IApiTestingState, notApplied: string[]) {
        if (!state.eventName || !this.tab.allEvents?.length) return;

        const amEvent = _.find(this.tab.allEvents, { name: state.eventName });
        if (!amEvent) {
            notApplied.push(`Event "${state.eventName}" does not exist any more.`);
            return;
        }
        if (this.tab.amEvent !== amEvent) {
            this.tab.amEvent = amEvent;
            await this.loadEventsApis(false);
        }
    }

    private resetDependentObjects(level: string) {
        if (level === 'INSTANCE') {
            this.tab.allInstances = this.tab.allDatabases = this.tab.allCollections = this.tab.apiList = [];
            this.tab.instance = this.tab.database = this.tab.collection = this.tab.api = undefined;
        } else if (level === 'DATABASE') {
            this.tab.allDatabases = this.tab.allCollections = this.tab.apiList = [];
            this.tab.database = this.tab.collection = this.tab.api = undefined;
        } else if (level === 'COLLECTION') {
            this.tab.allCollections = this.tab.apiList = [];
            this.tab.collection = this.tab.api = undefined;
        } else if (level === 'EVENTS') {
            this.tab.allEvents = this.tab.apiList = [];
            this.tab.amEvent = this.tab.api = undefined;
        }
    }

    testHookNgModelChange(event) {
        if (this.tab.editorCode) {
            if (this.tab.testHook) {
                // otherwise user changes will lost. so need to set code to proper version of the API.
                if (this.tab.api.selectedVersion) this.tab.api.selectedVersion.apiCodeStr = this.tab.editorCode.getValue();
            } else {
                // need to set selected version code into editor
                if (this.tab.api.selectedVersion) this.tab.editorCode.setValue(this.tab.api.selectedVersion.apiCodeStr);
            }
        }
        this.testHookChanged.emit(this.tab.testHook);

        setTimeout(() => {
            this.apiS.codeVersionChangedHookTesting(<any>this.tab, this.tab.api.selectedVersionHookTesting);
        });
        this.setClassInUIForTestHookCheckbox();
    }

    setClassInUIForTestHookCheckbox() {
        const checkboxElement = $('#idTestHook');
        let changeClass = false;
        if (this.tab.testHook) {
            if (this.tab.apiCategory.id === EAPICategory.INSTANCES) changeClass = true;
        } else {
            if (this.tab.apiCategory.id === EAPICategory.INSTANCES) changeClass = true;
        }

        if (changeClass) {
            checkboxElement.closest('div.api-list').addClass('api-list-test-hook');
            checkboxElement.closest('div.api-list').removeClass('api-list');
        } else {
            checkboxElement.closest('div.api-list-test-hook').addClass('api-list');
            checkboxElement.closest('div.api-list-test-hook').removeClass('api-list-test-hook');
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
