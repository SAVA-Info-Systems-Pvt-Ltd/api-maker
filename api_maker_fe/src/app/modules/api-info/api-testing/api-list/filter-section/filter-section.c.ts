import { ChangeDetectorRef, Component, ElementRef, EventEmitter, Input, OnDestroy, OnInit, Output, ViewChild } from '@angular/core';
import { Router } from '@angular/router';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EFormMode } from '../../../../../../../common/app/enums/EFormMode';
import { EQueryParam } from '../../../../../../../common/app/enums/EQueryParam';
import { ApiCS } from '../../../../../../../common/app/services/api-c.s';
import { AuthCS } from '../../../../../../../common/app/services/auth-c.s';
import { GeneralCS } from '../../../../../../../common/app/services/general-c.s';
import { NavigationCS } from '../../../../../../../common/app/services/navigation-c.s';
import { NotificationCS } from '../../../../../../../common/app/services/notification-c.s';
import { EAPIAccessType, ERequestMethod, IAPIResponse } from '../../../../../../assets/schema-types/types';
import { environment } from '../../../../../../environments/environment';
import { EAPICategory } from '../../../../../enums/shared/EAPICategory';
import { EApiListResponseFor } from '../../../../../enums/shared/EApiListResponseFor';
import { EPanelState } from '../../../../../enums/shared/EPanelState';
import { IApiUser_P } from '../../../../../interfaces/shared/models/IApiUser';
import { ICollectionHooks } from '../../../../../interfaces/shared/models/ICollectionHooks';
import { ICustomApi } from '../../../../../interfaces/shared/models/ICustomApi';
import { IDatabaseHooks } from '../../../../../interfaces/shared/models/IDatabaseHooks';
import { IDBMigration } from '../../../../../interfaces/shared/models/IDBMigration';
import { IInstanceHooks } from '../../../../../interfaces/shared/models/IInstanceHooks';
import { IProcessInitializer } from '../../../../../interfaces/shared/models/IProcessInitializer';
import { IScheduler } from '../../../../../interfaces/shared/models/IScheduler';
import { IApiHook, IApiVersion } from '../../../../../interfaces/shared/models/IApiVersion';
import { IUser } from '../../../../../interfaces/shared/models/IUser';
import { ETabEvents, IAPIListTab, IApiTabEvent } from '../../../../../interfaces/shared/pages/api-list/IAPIListTab';
import { ISupportedAPI } from '../../../../../interfaces/shared/pages/api-list/ISupportedAPI';
import { AmEventS } from '../../../../../services/models/am-event.s';
import { ApiUserS } from '../../../../../services/models/api-user.s';
import { CollectionHooksS } from '../../../../../services/models/collection-hooks-s';
import { DatabaseHooksS } from '../../../../../services/models/database-hooks-s';
import { DatabasesMigrationS } from '../../../../../services/models/databases-migration.s';
import { DBTokenGeneratorS } from '../../../../../services/models/db-token-generator.s';
import { FunctionS } from '../../../../../services/models/function.s';
import { InstanceHooksS } from '../../../../../services/models/instance-hooks-s';
import { InstanceS } from '../../../../../services/models/instance.s';
import { ProcessInitializersS } from '../../../../../services/models/process-initializers.s';
import { SchedulerS } from '../../../../../services/models/scheduler.s';
import { WebSocketEventsS } from '../../../../../services/models/web-socket-events.s';
import { ConstantsS } from '../../../../../services/utils/constants.s';
import { EventCenterS } from '../../../../../services/utils/event-center.s';
import { HookOrderManagerC } from '../hook-order-manager/hook-order-manager.c';
import { ApiS } from '../../../../../services/utils/api.s';
import { holdsCode } from '../../../../../services/utils/code-languages.s';

@Component({
    selector: 'app-filter-section',
    templateUrl: './filter-section.c.html',
    styles: [`
        /* The Send button : one empty line of text (the label line of the dropdowns beside it), then the kit's primary
           .btn-sm button. The column has a fixed height (label line + gap + .btn-sm), so nothing in it can make the
           row grow or shrink, whatever the button does when pressed. */
        .send-request-col {
            display: flex;
            flex-direction: column;
            justify-content: flex-end;
            height: calc(1.3125rem + .25rem + 1.3125rem + .5rem + 2px);
        }

        .send-request-col__label {
            flex: 0 0 auto;
            height: 1.3125rem;
            line-height: 1.5;
            margin-bottom: .25rem;
            overflow: hidden;
        }

        /* The kit's .btn-sm height. The global ".btn:active" moves a pressed button 2px down with margins ;
           margin 0 in every state here, the press is shown with transforms only, which never touch the layout. */
        .send-request-col .send-request-btn,
        .send-request-col .send-request-btn:active {
            flex: 0 0 auto;
            margin: 0;
        }

        .send-request-col .send-request-btn {
            position: relative;
            overflow: hidden;
            height: calc(1.3125rem + .5rem + 2px);
            display: flex;
            align-items: center;
            justify-content: center;
            letter-spacing: .04em;
            transition: transform .18s cubic-bezier(.34, 1.56, .64, 1), filter .18s ease;
        }

        /* Held down : the button sinks into the page (smaller, a little darker) and springs back on release. */
        .send-request-col .send-request-btn:not(:disabled):active {
            transform: scale(.95);
            filter: brightness(.9);
            transition: transform .06s ease-out, filter .06s ease-out;
        }

        /* Clicked : a wave of light from where it was pressed (from the middle when sent from the keyboard). */
        .send-request-col .send-request-btn::after {
            content: '';
            position: absolute;
            left: var(--send-fx-x, 50%);
            top: var(--send-fx-y, 50%);
            width: var(--send-fx-size, 200px);
            height: var(--send-fx-size, 200px);
            border-radius: 50%;
            background: var(--am-slate-100);
            opacity: 0;
            transform: translate(-50%, -50%) scale(0);
            pointer-events: none;
        }

        .send-request-col .send-request-btn.send-fx::after {
            animation: send-request-wave .55s ease-out;
        }

        /* ... and the arrow flies off to the right, then slides back in from the left : the request is on its way. */
        .send-request-col .send-request-btn .send-request-arrow {
            display: inline-block;
        }

        .send-request-col .send-request-btn.send-fx .send-request-arrow {
            animation: send-request-fly .5s cubic-bezier(.5, 0, .3, 1);
        }

        @keyframes send-request-wave {
            0% { opacity: .35; transform: translate(-50%, -50%) scale(0); }
            100% { opacity: 0; transform: translate(-50%, -50%) scale(1); }
        }

        @keyframes send-request-fly {
            0% { transform: translateX(0); opacity: 1; }
            45% { transform: translateX(1.25rem); opacity: 0; }
            46% { transform: translateX(-1rem); opacity: 0; }
            100% { transform: translateX(0); opacity: 1; }
        }

        @media (prefers-reduced-motion: reduce) {
            .send-request-col .send-request-btn.send-fx::after,
            .send-request-col .send-request-btn.send-fx .send-request-arrow { animation: none; }
        }
    `],
})
export class FilterSectionC implements OnInit, OnDestroy {
    @Input() events: EventEmitter<IApiTabEvent>;
    @ViewChild('hookOrderManagerC') hookOrderManagerC: HookOrderManagerC;
    @ViewChild('sendRequestBtn') sendRequestBtn: ElementRef<HTMLButtonElement>;
    @Input() panelState: EPanelState;

    tab: IAPIListTab;

    @Input('tab') set setTab(value: IAPIListTab) {
        if (!value) return;
        this.tab = value;
        value.loadDbMigrationScripts = <any>this.loadDbMigrationScripts.bind(this);
        value.loadProcessInitializerScripts = <any>this.loadProcessInitializerScripts.bind(this);
        value.loadTokenGenerators = <any>this.loadTokenGenerators.bind(this);
        value.loadSchedulers = <any>this.loadSchedulers.bind(this);
        value.loadCustomAPIs = <any>this.loadCustomAPIs.bind(this);
        value.loadInstanceHooks = <any>this.loadInstanceHooks.bind(this);
        value.loadDatabaseHooks = <any>this.loadDatabaseHooks.bind(this);
        value.loadCollectionHooks = <any>this.loadCollectionHooks.bind(this);
    };

    @Output() apiList_NgModelChange = new EventEmitter<ISupportedAPI>();
    @Output() sendRequest = new EventEmitter<IAPIListTab>();
    @Output() authDBUsersLoaded = new EventEmitter<any>();
    @Output() addEditDelete = new EventEmitter<any>();

    EAPICategory = EAPICategory;
    ERequestMethod = ERequestMethod;
    holdsCode = holdsCode;
    EFormMode = EFormMode;
    EPanelState = EPanelState;
    EAPIAccessType = EAPIAccessType;
    subscriptions: ISubscription[] = [];
    loading = { dropdown: false };

    /** The kinds of code which are not called over HTTP : the API dropdown shows no method and no path for them. */
    private static readonly NO_METHOD_AND_PATH = new Set<string>([
        EAPICategory.EVENTS,
        EAPICategory.SCHEDULERS,
        EAPICategory.MIGRATION_SCRIPT,
        EAPICategory.INSTANCE_HOOKS,
        EAPICategory.DATABASE_HOOKS,
        EAPICategory.COLLECTION_HOOKS,
        EAPICategory.WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE,
        EAPICategory.PROCESS_INITIALIZER,
        EAPICategory.TOKEN_GENERATORS,
    ]);

    /** True when the APIs of the tab are called over HTTP, so each one has a method (GET, POST...) and a path. */
    get showsMethodAndPath(): boolean {
        return !!this.tab?.apiCategory && !FilterSectionC.NO_METHOD_AND_PATH.has(this.tab.apiCategory.id);
    }

    /** The CSS class of the badge of a request method : get, post, put or delete. */
    methodClass(method: string): string {
        return (method || '').toLowerCase();
    }

    /** True for the row of the API which is picked now : it gets a check mark at its end. */
    isPickedApi(api: any): boolean {
        const picked: any = this.tab?.api;
        if (!picked || !api) return false;
        if (picked === api) return true;
        const pickedId = picked.id || picked._id;
        const apiId = api.id || api._id;
        return !!pickedId && pickedId === apiId;
    }

    constructor(
        public generalS: GeneralCS,
        public router: Router,
        private instanceS: InstanceS,
        private webSocketEventsS: WebSocketEventsS,
        private apiUserS: ApiUserS,
        public functionS: FunctionS,
        private amEventS: AmEventS,
        private cs: ConstantsS,
        private schedulerS: SchedulerS,
        private instanceHooksS: InstanceHooksS,
        private databaseHooksS: DatabaseHooksS,
        private collectionHooksS: CollectionHooksS,
        private databasesMigrationS: DatabasesMigrationS,
        private dbTokenGeneratorS: DBTokenGeneratorS,
        private processInitializersS: ProcessInitializersS,
        private notificationS: NotificationCS,
        private confirmationService: ConfirmationService,
        private authCS: AuthCS<IUser>,
        private apiCS: ApiCS,
        private apiS: ApiS,
        public eventCenterS: EventCenterS,
        private navigationCS: NavigationCS,
        public cd: ChangeDetectorRef) {
    }

    ngOnInit(): void {
        this.subscriptions.push(this.eventCenterS.apiList.testCurrentCode.subscribe(() => {
            this.sendRequestButtonClick();
        }));

        this.subscriptions.push(this.apiCS.loadInstanceApisSubject.subscribe(data => {
            this.tab = data;
            this.loadInstanceApisSubjectSubscriber(true); // when schema updated, if we pass true, it reset current api selection // keep it true otherwise API reset is not properly working.
        }));
    }

    async loadInstanceApisSubjectSubscriber(resetDependents: boolean) {
        this.loading.dropdown = true;

        if (this.tab.apiCategory.id === EAPICategory.INSTANCES) await this.loadInstanceAPIs(resetDependents);
        else if (this.tab.apiCategory.id === EAPICategory.CUSTOM_APIS
            || this.tab.apiCategory.id === EAPICategory.EVENTS
            || this.tab.apiCategory.id === EAPICategory.SCHEDULERS
            || this.tab.apiCategory.id === EAPICategory.SYSTEM_APIS
            || this.tab.apiCategory.id === EAPICategory.MIGRATION_SCRIPT
            || this.tab.apiCategory.id === EAPICategory.WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE
            || this.tab.apiCategory.id === EAPICategory.PROCESS_INITIALIZER
            || this.tab.apiCategory.id === EAPICategory.TOKEN_GENERATORS) await this.setApiFromUrlOrFirstOne();

        this.loading.dropdown = false;
    }

    async loadInstanceAPIs(resetDependents: boolean) {
        this.loading.dropdown = true;
        // this.collectionSelected(resetDependents);
        if (!this.tab.collection) {
            this.loading.dropdown = false;
            return;
        }

        try {
            this.tab.apiList = ((await this.instanceS.instanceAPIList<ISupportedAPI[]>([this.tab.collection], undefined)).data || []);
            this.setApiFromUrlOrFirstOne();
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
            this.tab.apiList = [];
        }

        this.loading.dropdown = false;
    }

    /** The selection of the API after the last reload of the list, resolved once setApi() is done with it. */
    public setApiPending: Promise<void> = Promise.resolve();

    private setApiFromUrlOrFirstOne() {
        const urlParam = this.navigationCS.getQueryParam(EQueryParam.at_api);
        // The url param is the caller's intent (Test API buttons redirect here with it), so it always wins.
        let tempApi = urlParam
            ? _.find(this.tab.apiList, (o) => {
                return o._id === urlParam || o.id === urlParam;
            })
            : undefined;

        // A token generator record is exploded into sub-function entries keyed `{generatorId}:{subKey}`,
        // so the Test button on the Auth Providers grid sends the parent id. Resolve it to its first sub-function.
        if (!tempApi && urlParam) {
            tempApi = _.find(this.tab.apiList, (o: any) => {
                return o.tokenGeneratorId === urlParam || o.tokenGeneratorGuid === urlParam;
            });
        }

        // After a schema save the api `_id` (hash of url & id) can change, so fall back to the last selected api.
        if (!tempApi && this.apiCS.isSchemaSaveUpdateMode && this.apiCS.apiSelectedId) {
            tempApi = <any>_.find(this.tab.apiList, (o: any) => {
                return o.id === this.apiCS.apiSelectedId;
            });
        }
        if (!tempApi) tempApi = this.tab.apiList[0];

        // Always clear it, even when there is no api to select, otherwise it stays on for the next page visit
        // and hijacks the selection there.
        this.apiCS.isSchemaSaveUpdateMode = false;
        this.tab.api = tempApi;
        // Kept as a promise : setApi replaces tab.api with a freshly loaded object once the server answers, and
        // whoever fills the request in right after a reload (a state being applied) has to wait for that first.
        this.setApiPending = this.setApi().catch(() => undefined);
        this.setTitle();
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
        this.setApiFromUrlOrFirstOne();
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
        this.setApiFromUrlOrFirstOne();
        this.loading.dropdown = false;
    }

    async loadInstanceHooks() {
        if (!this.tab.instance?.name) return;
        this.loading.dropdown = true;
        try {
            const res = await this.instanceHooksS.getInstanceHooksAsAPI(this.tab.insDbColHookType, this.tab.instance.name);
            this.tab.apiList = <any>res.data || [];
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
            this.tab.apiList = [];
        }
        this.setApiFromUrlOrFirstOne();
        this.loading.dropdown = false;
    }

    async loadDatabaseHooks() {
        if (!this.tab.database?.db) return;
        this.loading.dropdown = true;
        try {
            const res = await this.databaseHooksS.getDatabaseHooksAsAPI(this.tab.insDbColHookType, this.tab.instance.name, this.tab.database.db);
            this.tab.apiList = <any>res.data || [];
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
            this.tab.apiList = [];
        }
        this.setApiFromUrlOrFirstOne();
        this.loading.dropdown = false;
    }

    async loadCollectionHooks() {
        if (!this.tab.instance?.name) return;
        this.loading.dropdown = true;
        try {
            const res = await this.collectionHooksS.getCollectionHooksAsAPI(this.tab.insDbColHookType, this.tab.instance.name, this.tab.database.db, this.tab.collection.name);
            this.tab.apiList = <any>res.data || [];
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
            this.tab.apiList = [];
        }
        this.setApiFromUrlOrFirstOne();
        this.loading.dropdown = false;
    }

    async loadDbMigrationScripts() {
        this.loading.dropdown = true;
        try {
            const res = await this.databasesMigrationS.getDbMigrationsScriptsAsAPI().toPromise();
            this.tab.apiList = <any>res.data || [];
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
            this.tab.apiList = [];
        }
        this.setApiFromUrlOrFirstOne();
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
        this.setApiFromUrlOrFirstOne();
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
        this.setApiFromUrlOrFirstOne();
        this.loading.dropdown = false;
    }

    public async setApi() {
        const api = this.tab.api;
        if (api?.id) {
            this.apiCS.apiSelectedId = api.id;
            const setApi = await this.setLatestContentInApi(api);
            if (setApi) this.tab.api = setApi;
            this.tab.api.codeVersions = this.tab.api.codeVersions || [];

            const activeVersion = _.find(this.tab.api.codeVersions, { isActive: true });
            if (activeVersion) this.tab.api.code = activeVersion.apiCodeStr;

            this.tab.api.requestBodyType = this.tab.api.requestBodyTypeSupported?.[0]; // set default value for request body type
            this.tab.api.isCodeTabSet = false;
            if (this.tab.api && (this.tab.api._id || this.tab.api.id)) {
                await this.navigationCS.setQueryParam(EQueryParam.at_api, (this.tab.api._id || this.tab.api.id));
            }
            this.apiList_NgModelChange.emit(this.tab.api);
            this.events.emit({
                type: ETabEvents.API_CHANGED,
                tab: this.tab,
            });
            await this.apiS.getUserAuthorizationUserList(api, this.tab);
            this.setTitle();
            this.apiCS.isSchemaSaveUpdateMode = false;
        }
    }

    setTitle() {
        setTimeout(() => {
            if (this.tab?.api?.name) this.generalS.setNewTitle(this.tab.api.name, this.tab.apiCategory.id);
        }, 1000);
    }

    async setLatestContentInApi(api: ISupportedAPI) {
        let res;
        if (this.tab.apiCategory.id === EAPICategory.CUSTOM_APIS) res = await this.functionS.getFunctionsAsAPI(EApiListResponseFor.FE_TESTING).toPromise();
        else if (this.tab.apiCategory.id === EAPICategory.SCHEDULERS) res = await this.schedulerS.getSchedulersAsAPI().toPromise();
        else if (this.tab.apiCategory.id === EAPICategory.MIGRATION_SCRIPT) res = await this.databasesMigrationS.getDbMigrationsScriptsAsAPI().toPromise();
        else if (this.tab.apiCategory.id === EAPICategory.PROCESS_INITIALIZER) res = await this.processInitializersS.getProcessInitializersScriptsAsAPI().toPromise();
        else if (this.tab.apiCategory.id === EAPICategory.SYSTEM_APIS) res = await this.instanceS.systemAPIList<ISupportedAPI[]>().toPromise();
        else if (this.tab.apiCategory.id === EAPICategory.EVENTS) res = await this.amEventS.getEventsAsAPI(this.tab.amEvent).toPromise();
        else if (this.tab.apiCategory.id === EAPICategory.INSTANCES) res = await this.instanceS.instanceAPIList<ISupportedAPI[]>([this.tab.collection], undefined);
        else if (this.tab.apiCategory.id === EAPICategory.INSTANCE_HOOKS) res = await this.instanceHooksS.getInstanceHooksAsAPI(this.tab.insDbColHookType, this.tab.instance.name);
        else if (this.tab.apiCategory.id === EAPICategory.DATABASE_HOOKS) res = await this.databaseHooksS.getDatabaseHooksAsAPI(this.tab.insDbColHookType, this.tab.instance.name, this.tab.database.db);
        else if (this.tab.apiCategory.id === EAPICategory.COLLECTION_HOOKS) res = await this.collectionHooksS.getCollectionHooksAsAPI(this.tab.insDbColHookType, this.tab.instance.name, this.tab.database.db, this.tab.collection.name);
        else if (this.tab.apiCategory.id === EAPICategory.WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE) res = await this.webSocketEventsS.loadWebSocketEventCanUserConnectCode().toPromise();
        else if (this.tab.apiCategory.id === EAPICategory.TOKEN_GENERATORS) res = await this.dbTokenGeneratorS.getTokenGeneratorsAsAPI().toPromise();
        if (!res) return;
        for (const item of <ISupportedAPI[]>res.data || []) {
            /**
             * do not compare with _id because it will be changed when local client is used.
             * Need to compare with name also because guid is same for 2 event listeners
             */
            if (api && item && api.guid === item.guid && api.name === item.name) {
                Object.assign(api, item);
                return api;
            }
        }
    }

    public async hookValueChanged(hook: IApiHook) {
        this.tab.api.selectedVersionHook = hook;
        this.apiCS.hookValueChanged(<any>this.tab);
    }

    codeVersionChangedHookTesting() {
        const codeVersion: IApiVersion = this.tab.api.selectedVersionHookTesting;
        this.apiCS.codeVersionChangedHookTesting(<any>this.tab, codeVersion);
        if (!this.tab.api.selectedVersionHook) {
            if (codeVersion.preHooks && codeVersion.preHooks.length) this.tab.api.selectedVersionHook = codeVersion.preHooks[0];
            else if (codeVersion.postHooks && codeVersion.postHooks.length) this.tab.api.selectedVersionHook = codeVersion.postHooks[0];
        }
    }

    async addEditDeleteAPI(apiCategory: string, mode: string, generatorType?: string) {
        this.addEditDelete.emit({
            apiCategory,
            mode,
            generatorType,
        });
    }

    sendRequestButtonClick(event?: MouseEvent) {
        this.playSendEffect(event);
        this.tab.editorResponse?.setValue('');
        this.sendRequest.emit(this.tab);
    }

    /** Shows that SEND was clicked : a wave from where it was pressed (the middle when the send came from the keyboard)
     *  and the arrow flying off. CSS animations of transforms and opacity only, so the button keeps its size. */
    private playSendEffect(event?: MouseEvent) {
        const btn = this.sendRequestBtn?.nativeElement;
        if (!btn) return;
        const box = btn.getBoundingClientRect();
        const fromPointer = !!event && event.detail > 0; // detail 0 : a click from Enter / Space, not from the pointer
        const x = fromPointer ? event.clientX - box.left : box.width / 2;
        const y = fromPointer ? event.clientY - box.top : box.height / 2;
        // Big enough to cover the far corner from the point pressed.
        const size = 2 * Math.hypot(Math.max(x, box.width - x), Math.max(y, box.height - y));
        btn.style.setProperty('--send-fx-x', `${x}px`);
        btn.style.setProperty('--send-fx-y', `${y}px`);
        btn.style.setProperty('--send-fx-size', `${size}px`);
        // Take the class off and put it back after a reflow, so a quick second click plays the effect again.
        btn.classList.remove('send-fx');
        void btn.offsetWidth;
        btn.classList.add('send-fx');
    }

    async deleteFunSchAndMig(apiCategory: string) {
        if (apiCategory === EAPICategory.CUSTOM_APIS) await this.customApiRemovePermanentDialog();
        else if (apiCategory === EAPICategory.SCHEDULERS) await this.schedulersRemovePermanentDialog();
        else if (apiCategory === EAPICategory.MIGRATION_SCRIPT) await this.dbMigrationRemovePermanentDialog();
        else if (apiCategory === EAPICategory.PROCESS_INITIALIZER) await this.processInitializerRemovePermanentDialog();
        else if (apiCategory === EAPICategory.TOKEN_GENERATORS) await this.tokenGeneratorRemovePermanentDialog();
        else if (apiCategory === EAPICategory.INSTANCE_HOOKS) await this.instanceHookRemovePermanentDialog();
        else if (apiCategory === EAPICategory.DATABASE_HOOKS) await this.databaseHookRemovePermanentDialog();
        else if (apiCategory === EAPICategory.COLLECTION_HOOKS) await this.collectionHookRemovePermanentDialog();
    }

    async tokenGeneratorRemovePermanentDialog() {
        this.confirmationService.confirm({
            message: this.cs.tokenGenerator.removePermanentConfirm(),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanentTokenGenerator();
            },
        });
    }

    async removePermanentTokenGenerator() {
        const apiAny: any = this.tab.api;
        // Prefer explicit field; fall back to parsing composite guid `{generatorGuid}:{subKey}`.
        let generatorGuid: string = apiAny?.tokenGeneratorGuid;
        if (!generatorGuid) {
            const compositeGuid: string = apiAny?.guid || '';
            const sep = compositeGuid.lastIndexOf(':');
            generatorGuid = sep > 0 ? compositeGuid.substring(0, sep) : compositeGuid;
        }
        const guidPlusUser = `${generatorGuid}:${this.authCS.gUser._id}`;
        try {
            const res = await this.dbTokenGeneratorS.permanentDelete<any>(guidPlusUser).toPromise();
            if (res.success) {
                this.notificationS.showSuccess('Deleted successfully.');
                await this.loadTokenGenerators();
            } else {
                this.notificationS.showErrorFromResponse(res, 'Unable to delete token generator.');
            }
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
        }
    }

    async customApiRemovePermanentDialog() {
        this.confirmationService.confirm({
            message: this.cs.functions.removePermanentConfirm(this.tab.api?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanentCustomAPI();
            },
        });
    }

    async removePermanentCustomAPI() {
        const guidPlusUser = `${this.tab.api.guid}:${this.authCS.gUser._id}`;
        const res = await this.functionS.permanentDelete<ICustomApi>(guidPlusUser).toPromise();
        if (res.success) {
            this.notificationS.showSuccess(this.cs.functions.removePermanent);
            await this.loadCustomAPIs();
        } else {
            this.notificationS.showErrorFromResponse(res, this.cs.functions.removePermanentError);
        }
    }

    async schedulersRemovePermanentDialog() {
        this.confirmationService.confirm({
            message: this.cs.schedulers.removePermanentConfirm(this.tab.api?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanentScheduler();
            },
        });
    }

    async removePermanentScheduler() {
        const guidPlusUser = `${this.tab.api.guid}:${this.authCS.gUser._id}`;
        const res = await this.schedulerS.permanentDelete<IScheduler>(guidPlusUser).toPromise();
        if (res.success) {
            this.notificationS.showSuccess(this.cs.schedulers.removePermanent);
            await this.loadSchedulers();
        } else {
            this.notificationS.showErrorFromResponse(res, this.cs.schedulers.removePermanentError);
        }
    }

    async dbMigrationRemovePermanentDialog() {
        this.confirmationService.confirm({
            message: this.cs.dbMigration.removePermanentConfirm(this.tab.api?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanentDbMigration();
            },
        });
    }

    async removePermanentDbMigration() {
        const guidPlusUser = `${this.tab.api.guid}:${this.authCS.gUser._id}`;
        const res = await this.databasesMigrationS.permanentDelete<IDBMigration>(guidPlusUser).toPromise();
        if (res.success) {
            this.notificationS.showSuccess(this.cs.dbMigration.removePermanent);
            await this.loadDbMigrationScripts();
        } else {
            this.notificationS.showErrorFromResponse(res, this.cs.dbMigration.removePermanentError);
        }
    }

    async processInitializerRemovePermanentDialog() {
        this.confirmationService.confirm({
            message: this.cs.processInitializer.removePermanentConfirm(this.tab.api?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanentProcessInitializer();
            },
        });
    }

    async removePermanentProcessInitializer() {
        const guidPlusUser = `${this.tab.api.guid}:${this.authCS.gUser._id}`;
        const res = await this.processInitializersS.permanentDelete<IProcessInitializer>(guidPlusUser).toPromise();
        if (res.success) {
            this.notificationS.showSuccess(this.cs.processInitializer.removePermanent);
            await this.loadDbMigrationScripts();
        } else {
            this.notificationS.showErrorFromResponse(res, this.cs.processInitializer.removePermanentError);
        }
    }

    async instanceHookRemovePermanentDialog() {
        this.confirmationService.confirm({
            message: this.cs.instanceHook.removePermanentConfirm(this.tab.api?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanentInstanceHook();
            },
        });
    }

    async removePermanentInstanceHook() {
        const guidPlusUser = `${this.tab.api.guid}:${this.authCS.gUser._id}`;
        const hookObj = (await this.instanceHooksS.getById<IInstanceHooks>(guidPlusUser).toPromise()).data;
        _.pullAllBy(hookObj.preHooks, [this.tab.api], '_id');
        _.pullAllBy(hookObj.postHooks, [this.tab.api], '_id');

        let res: IAPIResponse<IInstanceHooks>;
        if (!hookObj.preHooks?.length && !hookObj.postHooks?.length) {
            res = await this.instanceHooksS.permanentDelete<IInstanceHooks>(guidPlusUser).toPromise();
        } else res = await this.instanceHooksS.put<IInstanceHooks>(guidPlusUser, hookObj).toPromise();

        if (res.success) {
            this.notificationS.showSuccess(this.cs.instanceHook.removePermanent);
            await this.loadInstanceHooks();
        } else {
            this.notificationS.showErrorFromResponse(res, this.cs.instanceHook.removePermanentError);
        }
    }

    async databaseHookRemovePermanentDialog() {
        this.confirmationService.confirm({
            message: this.cs.databaseHook.removePermanentConfirm(this.tab.api?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanentDatabaseHook();
            },
        });
    }

    async removePermanentDatabaseHook() {
        const guidPlusUser = `${this.tab.api.guid}:${this.authCS.gUser._id}`;
        const hookObj = (await this.databaseHooksS.getById<IDatabaseHooks>(guidPlusUser).toPromise()).data;
        _.pullAllBy(hookObj.preHooks, [this.tab.api], '_id');
        _.pullAllBy(hookObj.postHooks, [this.tab.api], '_id');

        let res: IAPIResponse<IDatabaseHooks>;
        if (!hookObj.preHooks?.length && !hookObj.postHooks?.length) {
            res = await this.databaseHooksS.permanentDelete<IDatabaseHooks>(guidPlusUser).toPromise();
        } else res = await this.databaseHooksS.put<IDatabaseHooks>(guidPlusUser, hookObj).toPromise();

        if (res.success) {
            this.notificationS.showSuccess(this.cs.databaseHook.removePermanent);
            await this.loadDatabaseHooks();
        } else {
            this.notificationS.showErrorFromResponse(res, this.cs.databaseHook.removePermanentError);
        }
    }

    async collectionHookRemovePermanentDialog() {
        this.confirmationService.confirm({
            message: this.cs.collectionHook.removePermanentConfirm(this.tab.api?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanentCollectionHook();
            },
        });
    }

    async removePermanentCollectionHook() {
        const guidPlusUser = `${this.tab.api.guid}:${this.authCS.gUser._id}`;
        const hookObj = (await this.collectionHooksS.getById<ICollectionHooks>(guidPlusUser).toPromise()).data;
        _.pullAllBy(hookObj.preHooks, [this.tab.api], '_id');
        _.pullAllBy(hookObj.postHooks, [this.tab.api], '_id');

        let res: IAPIResponse<ICollectionHooks>;
        if (!hookObj.preHooks?.length && !hookObj.postHooks?.length) {
            res = await this.collectionHooksS.permanentDelete<ICollectionHooks>(guidPlusUser).toPromise();
        } else res = await this.collectionHooksS.put<ICollectionHooks>(guidPlusUser, hookObj).toPromise();

        if (res.success) {
            this.notificationS.showSuccess(this.cs.collectionHook.removePermanent);
            await this.loadCollectionHooks();
        } else {
            this.notificationS.showErrorFromResponse(res, this.cs.collectionHook.removePermanentError);
        }
    }

    hookTypeChanged() {
        setTimeout(() => {
            this.eventCenterS.hookTypeChangedInTestingPage.next(null);
        });
    }

    showHookOrderManager() {
        this.hookOrderManagerC.showModal(this.tab);
    }

    hookUpdated() {
        if (this.tab.apiCategory.id === EAPICategory.INSTANCE_HOOKS) this.loadInstanceHooks();
        else if (this.tab.apiCategory.id === EAPICategory.DATABASE_HOOKS) this.loadDatabaseHooks();
        else if (this.tab.apiCategory.id === EAPICategory.COLLECTION_HOOKS) this.loadCollectionHooks();
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
