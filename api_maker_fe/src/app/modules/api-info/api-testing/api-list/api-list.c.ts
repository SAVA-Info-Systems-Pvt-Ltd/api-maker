import { ChangeDetectorRef, Component, ElementRef, EventEmitter, Input, NgZone, OnDestroy, OnInit, Output, ViewChild, ViewEncapsulation } from '@angular/core';
import { EFormMode } from 'common/app/enums/EFormMode';
import { GeneralCS } from 'common/app/services/general-c.s';
import { MonacoCS } from 'common/app/services/monaco-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ThemeCS } from 'common/app/services/theme-c.s';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EAPICategory } from 'src/app/enums/shared/EAPICategory';
import { EHookType } from 'src/app/enums/shared/EHookType';
import { hooksCount } from './hooks/level-hooks';
import { clampShare, keptShare, requestFlex, shareAt, SPLIT_DEFAULT, SPLIT_KEY } from './request-response-split';
import { RESPONSE_TABS, showsCode } from './response-tabs';
import { IItemInterface } from 'src/app/interfaces/shared/IItemInterface';
import { IApiUser, IApiUser_P, IApiUser_S } from 'src/app/interfaces/shared/models/IApiUser';
import { IApiHook } from 'src/app/interfaces/shared/models/IApiVersion';
import { ISupportedAPI } from 'src/app/interfaces/shared/pages/api-list/ISupportedAPI';
import { DataProviderS } from 'src/app/services/data-provider.s';
import { AmEventS } from 'src/app/services/models/am-event.s';
import { ApiUserS } from 'src/app/services/models/api-user.s';
import { GroupS } from 'src/app/services/models/group.s';
import { InstanceApiSettingsS } from 'src/app/services/models/instance-api-settings-s';
import { SchemaS } from 'src/app/services/models/schema.s';
import { SystemApiSettingsS } from 'src/app/services/models/system-api-settings-s';
import { FunctionS } from 'src/app/services/models/function.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { BulkEditGeneratorC } from '../../../../../../common/app/components/bulk-edit-generator/bulk-edit-generator.c';
import { InsertCodeModalC } from '../../../../../../common/app/components/insert-code-modal/insert-code-modal.c';
import { LogsC } from '../../../../../../common/app/components/logs/logs.c';
import { MonacoEditorModalC } from '../../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.c';
import { UtilityClassesModalC } from '../../../../../../common/app/components/utility-classes-modal/utility-classes-modal.c';
import { ParamFillerC } from '../../../../../../common/app/components/param-filler/param-filler.c';
import { QuillEditorC } from '../../../../../../common/app/components/quill-editor/quill-editor.c';
import { EFormAction } from '../../../../../../common/app/enums/EFormAction';
import { ELocalStorage } from '../../../../../../common/app/enums/ELocalStorage';
import { EMessageReceivedFor } from '../../../../../../common/app/enums/EMessageReceivedFor';
import { IFormDataInstance } from '../../../../../../common/app/enums/IFormDataInstance';
import { ApiCS } from '../../../../../../common/app/services/api-c.s';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { EventCenterCS } from '../../../../../../common/app/services/event-center-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { EApiRequestBodyType, EHeader, IQueryFormat } from '../../../../../assets/schema-types/types';
import { environment } from '../../../../../environments/environment';
import { EMonacoLanguage } from '../../../../enums/shared/EMonacoLanguage';
import { EPanelState } from '../../../../enums/shared/EPanelState';
import { EUserType } from '../../../../enums/shared/EUserType';
import { EComponentNames } from '../../../../enums/shared/fe/EComponentNames';
import { ECtrlPlusSCallFrom } from '../../../../enums/shared/fe/ECtrlPlusSCallFrom';
import { ICollectionHooks, ICollectionHooks_P } from '../../../../interfaces/shared/models/ICollectionHooks';
import { ICustomApi } from '../../../../interfaces/shared/models/ICustomApi';
import { IDatabaseHooks, IDatabaseHooks_P } from '../../../../interfaces/shared/models/IDatabaseHooks';
import { IAuthProvider, IAuthProvider_P, ETokenGeneratorType } from '../../../../interfaces/shared/models/IAuthProvider';
import { DBTokenGeneratorS } from '../../../../services/models/db-token-generator.s';
import { IDBMigration, IDBMigration_P } from '../../../../interfaces/shared/models/IDBMigration';
import { IInstanceHooks, IInstanceHooks_P } from '../../../../interfaces/shared/models/IInstanceHooks';
import { IProcessInitializer, IProcessInitializer_P } from '../../../../interfaces/shared/models/IProcessInitializer';
import { IScheduler } from '../../../../interfaces/shared/models/IScheduler';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { IName } from '../../../../interfaces/shared/models/IUtilityInterfaces';
import { EDocsEventType, IDocsEventData } from '../../../../interfaces/shared/monaco-types/IEditorTypesLoadRequest';
import { ETabEvents, IAPIListTab, IApiTabEvent } from '../../../../interfaces/shared/pages/api-list/IAPIListTab';
import { CollectionHooksS } from '../../../../services/models/collection-hooks-s';
import { DatabaseHooksS } from '../../../../services/models/database-hooks-s';
import { DatabasesMigrationS } from '../../../../services/models/databases-migration.s';
import { InstanceHooksS } from '../../../../services/models/instance-hooks-s';
import { ProcessInitializersS } from '../../../../services/models/process-initializers.s';
import { CustomTokenGeneratorFormC } from '../../../permissions/db-token-generator/custom-token-generator-form/custom-token-generator-form.c';
import { DBTokenGeneratorFormC } from '../../../permissions/db-token-generator/db-token-generator-form/db-token-generator-form.c';
import { SchedulerS } from '../../../../services/models/scheduler.s';
import { ApiS } from '../../../../services/utils/api.s';
import { DatabasesMigrationFormC } from '../../../utility/databases-migration/databases-migration-form/databases-migration-form.c';
import { FunManFormC } from '../../function-man/fun-man-form/fun-man-form.c';
import { ProcessInitializersFormC } from '../../process-initializers/process-initializers-form/process-initializers-form.c';
import { SchedulerManFormC } from '../../scheduler-man/scheduler-man-w/scheduler-man-form/scheduler-man-form.c';
import { WebSocketClientCS } from '../../../../../../common/app/services/web-socket-client-c.s';
import { EGitSyncType } from '../../../../enums/shared/git/EGitSyncType';
import { LocalClientSyncUtilsS } from '../../../../services/utils/local-client-sync-utils.s';
import { editor } from '../../../../../types/monaco/monaco';
import { IntegrationsC } from './integrations/integrations.c';
import { EBackendType } from '../../../../enums/shared/EBackendType';
import { getGitHistoryOfTab, IGitHistoryTabTarget } from 'src/app/services/utils/git-history-tab';
import { IApiTestingState } from '../../../../interfaces/shared/models/IApiTestingState';
import { ApiTestingStateUtilsS } from '../../../../services/utils/api-testing-state-utils.s';
import { holdsCode } from '../../../../services/utils/code-languages.s';
import { FilterSectionInPanelC } from './filter-section-in-panel/filter-section-in-panel.c';
import { FilterSectionC } from './filter-section/filter-section.c';
import ICodeEditor = editor.ICodeEditor;
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;

declare let monaco: any;
declare let moment: any;
declare let Prism: any;
declare let axios: any;

@Component({
    selector: 'app-w-api-list',
    templateUrl: './api-list.c.html',
    encapsulation: ViewEncapsulation.None,
    styleUrls: ['./api-list.c.scss'],
})
export class ApiListC implements OnInit, OnDestroy {
    BE_HOST_PORT = environment.BE_HOST_PORT;
    DOCS_HOST_PORT = environment.DOCS_HOST_PORT;
    projectType = 'AM';

    loading = {
        grid: false,
        response: false,
    };

    subscriptions: ISubscription[] = [];
    EPanelState = EPanelState;
    tab: IAPIListTab; // selected tab from tabsList
    EAPICategory = EAPICategory;
    holdsCode = holdsCode;
    showsCode = showsCode;

    /** The item the header history icon opens, shared with the hook dialog the tab opens, so both land on the same item. */
    get gitHistoryOfTab(): IGitHistoryTabTarget {
        return getGitHistoryOfTab(this.tab);
    }

    EApiRequestBodyType = EApiRequestBodyType;
    user_authorizations: IName[] = [];
    reqActiveIndex = 0;
    /** The tab of the response chosen. */
    respActiveIndex = RESPONSE_TABS.response;

    allApiCategories: IItemInterface[] = [];
    EHookType = EHookType;
    panelState: EPanelState = EPanelState.restore;
    maximizeApiTitle = '';
    am_authorizations: IApiUser[] = [];
    versionModalId = 'idVersionFormInApiList';

    tabIndexReq = {
        header: 0,
        params: 1,
        queryParams: 2,
        body: 3,
        code: 4,
        hooksPre: 5,
        hooksPost: 6,
        integrations: 7,
        bulk: 8,
    };

    tabIndexEvent = {
        header: 0,
        body: 1,
        code: 2,
    };

    tabIndexResp = RESPONSE_TABS;

    /** A response came while another tab was shown : the Response tab says so. */
    responseUnseen = false;

    /** The share of the width the request takes beside the response, dragged by the line between them. */
    requestShare = keptShare(typeof localStorage === 'undefined' ? null : localStorage);
    resizingSplit = false;
    /** The response is narrow : its tabs say the name of the one shown alone. */
    responseCompact = false;
    private paneObserver: ResizeObserver | null = null;
    @ViewChild('requestResponse') requestResponse: ElementRef<HTMLElement>;

    /** The pane of the response, observed for its width. */
    @ViewChild('responsePane') set responsePane(pane: ElementRef<HTMLElement> | undefined) {
        this.paneObserver?.disconnect();
        this.paneObserver = null;
        const element = pane?.nativeElement;
        if (!element || typeof ResizeObserver !== 'function') return;
        this.paneObserver = new ResizeObserver(entries => {
            const compact = (entries[0]?.contentRect.width || element.clientWidth) < 600;
            if (compact === this.responseCompact) return;
            this.ngZone.run(() => {
                this.responseCompact = compact;
                this.cd.detectChanges();
            });
        });
        this.paneObserver.observe(element);
    }

    get requestFlex(): string {
        return requestFlex(this.requestShare, this.isResponseCollapsed);
    }

    editorOptionsResponse: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        language: 'json',
        contextmenu: false,
        wordWrap: <any>localStorage.getItem(ELocalStorage.MONACO_WORD_WRAP_RESPONSE_EDITOR) || 'on',
    };

    editorOptionsLogs: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        language: 'plaintext',
        contextmenu: false,
    };

    editorOptionsVersions: IStandaloneEditorConstructionOptions = {
        readOnly: false,
        language: 'typescript',
        contextmenu: true,
    };

    dataItem: IFormDataInstance<ICustomApi> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    schDataItem: IFormDataInstance<IScheduler> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    dbMDataItem: IFormDataInstance<IDBMigration> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    PIDataItem: IFormDataInstance<IProcessInitializer> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    tokenGenDataItem: IFormDataInstance<IAuthProvider> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    dbmLastError: Error;
    editorOptionsMonacoEditorModal: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        language: 'json',
        contextmenu: true,
    };

    modalId: string = 'idVersionFormInApiList1';
    @Input('isModel') isModel: boolean;
    @ViewChild('funManFormC') FunManFormC: FunManFormC;
    @ViewChild('schedulerManFormC') schedulerManFormC: SchedulerManFormC;
    @ViewChild('databasesMigrationFormC') databasesMigrationFormC: DatabasesMigrationFormC;
    @ViewChild('processInitializersFormC') processInitializersFormC: ProcessInitializersFormC;
    @ViewChild('dbTokenGeneratorFormC') dbTokenGeneratorFormC: DBTokenGeneratorFormC;
    @ViewChild('customTokenGeneratorFormC') customTokenGeneratorFormC: CustomTokenGeneratorFormC;
    @ViewChild('insertCodeModalC') insertCodeModalC: InsertCodeModalC;

    @ViewChild('bulkEditGeneratorC') public bulkEditGeneratorC: BulkEditGeneratorC;
    @ViewChild('integrationsC') public integrationsC: IntegrationsC;

    // Applying a recorded state drives both filter components: the one in the panel header owns the category and
    // the instance ▸ database ▸ collection dropdowns, the one in the body owns selecting the API itself.
    @ViewChild(FilterSectionInPanelC) filterSectionInPanelC: FilterSectionInPanelC;
    @ViewChild(FilterSectionC) filterSectionC: FilterSectionC;

    // @ViewChild('pojoGenC', {static: true}) pojoGenC: PojoGenC; // it is just there in page.
    @ViewChild('monacoEditorModalC') viewDockerfileModelC: MonacoEditorModalC;
    @ViewChild('utilityClassesModalC') utilityClassesModalC: UtilityClassesModalC;

    @ViewChild('QuillEditorC') QuillEditorC: QuillEditorC;
    @ViewChild('logsC') logsC: LogsC;

    @Output() utilityClassModalClosed = new EventEmitter<boolean>();
    @Output() insertCodeModelEvent = new EventEmitter<boolean>();

    events = new EventEmitter<IApiTabEvent>();
    EUserType = EUserType;
    subscriptionResponse: ISubscription; // It is used inside interface.

    // showLoadingTypes: boolean;

    constructor(
        public generalS: GeneralCS,
        private notificationCS: NotificationCS,
        public authCS: AuthCS<IUser>,
        public constantsS: ConstantsS,
        public eventCenterS: EventCenterS,
        private dataProviderS: DataProviderS,
        private themeS: ThemeCS,
        private groupS: GroupS,
        private apiS: ApiS,
        public apiCS: ApiCS,
        private ngZone: NgZone,
        private instanceHooksS: InstanceHooksS,
        private databaseHooksS: DatabaseHooksS,
        private collectionHooksS: CollectionHooksS,
        private schemaS: SchemaS,
        private schedulerS: SchedulerS,
        private dbMigrationS: DatabasesMigrationS,
        private processInitializersS: ProcessInitializersS,
        private dbTokenGeneratorS: DBTokenGeneratorS,
        private apiUserS: ApiUserS,
        private amEvents: AmEventS,
        private functionS: FunctionS,
        private instanceApiSettingsS: InstanceApiSettingsS,
        private systemApiSettingsS: SystemApiSettingsS,
        private monacoS: MonacoCS,
        public generalCS: GeneralCS,
        public cd: ChangeDetectorRef,
        public eventCenterCS: EventCenterCS,
        public notificationS: NotificationCS,
        public localClientSyncUtilsS: LocalClientSyncUtilsS,
        public webSocketClientCS: WebSocketClientCS,
        public apiTestingStateUtilsS: ApiTestingStateUtilsS,
    ) {
        this.allApiCategories = this.dataProviderS.getApiCategories();
    }

    ngOnInit() {
        this.init().then();
        this.eventCenterCS.header.ctrlSCallbackFrom = ECtrlPlusSCallFrom.HEADER;
        this.eventCenterCS.header.ctrlSCallback = this.saveApiCode.bind(this);

        this.subscriptions.push(this.eventCenterS.customApiSavedAndUpdate.subscribe(async (res) => {
            if (res) {
                this.FunManFormC.hideModal();
                await this.tab.loadCustomAPIs();
            }
        }));

        this.subscriptions.push(this.eventCenterS.schedulerSavedAndUpdate.subscribe(async (res) => {
            if (res) {
                this.schedulerManFormC.hideModal();
                await this.tab.loadSchedulers();
            }
        }));

        this.subscriptions.push(this.eventCenterS.dbMigrationSavedAndUpdate.subscribe(async (res) => {
            if (res) {
                this.databasesMigrationFormC.hideModal();
                await this.tab.loadDbMigrationScripts();
            }
        }));

        this.subscriptions.push(this.eventCenterS.processInitializersSavedAndUpdate.subscribe(async (res) => {
            if (res) {
                this.processInitializersFormC.hideModal();
                await this.tab.loadProcessInitializerScripts();
            }
        }));

        // Token Generator forms emit a SAVED/UPDATED action through their own eventChannel.
        this.subscriptions.push(this.tokenGenDataItem.eventChannel.subscribe(async (eventData: any) => {
            if (!eventData) return;
            if (eventData.action === EFormAction.SAVED || eventData.action === EFormAction.UPDATED) {
                this.dbTokenGeneratorFormC?.hideModal();
                this.customTokenGeneratorFormC?.hideModal();
                if (this.tab.loadTokenGenerators) await this.tab.loadTokenGenerators();
            }
        }));

        this.subscriptions.push(this.eventCenterCS.dataChangedInDatabase.subscribe(async (res) => {
            if (res) {
                // console.log('data changed ', res);
                // console.log('this.tab.apiCategory ', this.tab.apiCategory);
                // console.log('this.tab.api ', this.tab.api);
                // console.log('this.tab ', this.tab);

                // The other files of the same change : a hook is a folder of its own, its YAML says which hook it is.
                const readText = (path: string) => {
                    const file = <any>res[path];
                    return file?.content !== undefined ? this.generalCS.getUtf8FromBase64String(file.content) : undefined;
                };
                for (const filePath in res) {
                    const gitSyncCategory: EGitSyncType = this.webSocketClientCS.getCategoryOfPath(filePath);
                    const contentObj: { encoding: 'base64', content: string } = <any>res[filePath];
                    const utf8Content = this.generalCS.getUtf8FromBase64String(contentObj.content);

                    if (gitSyncCategory === EGitSyncType.CUSTOM_APIS) {
                        this.localClientSyncUtilsS.dataChangedInDBCustomAPIs(filePath, this.tab, utf8Content);
                    } else if (gitSyncCategory === EGitSyncType.DB_MIGRATIONS) { // Versions are not supported in it
                        this.localClientSyncUtilsS.dataChangedInDBMigrations(filePath, this.tab, utf8Content);
                    } else if (gitSyncCategory === EGitSyncType.PROCESS_INITIALIZERS) {
                        this.localClientSyncUtilsS.dataChangedInProcessInitializers(filePath, this.tab, utf8Content);
                    } else if (gitSyncCategory === EGitSyncType.EVENTS) {
                        this.localClientSyncUtilsS.dataChangedInEvents(filePath, this.tab, utf8Content);
                    } else if (gitSyncCategory === EGitSyncType.API_TESTING_STATES) {
                        // Browser sync not required. The states dialog reads them fresh every time it is opened,
                        // and nothing on the page behind it is driven by them.
                    } else if (gitSyncCategory === EGitSyncType.INSTANCE_API_HOOKS) {
                        this.localClientSyncUtilsS.dataChangedInInstanceApiHooks(filePath, this.tab, utf8Content, readText);
                    } else if (gitSyncCategory === EGitSyncType.SYSTEM_API_HOOKS) {
                        this.localClientSyncUtilsS.dataChangedInSystemApiHooks(filePath, this.tab, utf8Content, readText);
                    } else if (gitSyncCategory === EGitSyncType.INSTANCE_HOOKS) {
                        this.localClientSyncUtilsS.dataChangedInInstanceHooks(filePath, this.tab, utf8Content, readText);
                    } else if (gitSyncCategory === EGitSyncType.DATABASE_HOOKS) {
                        this.localClientSyncUtilsS.dataChangedInDatabaseHooks(filePath, this.tab, utf8Content, readText);
                    } else if (gitSyncCategory === EGitSyncType.COLLECTION_HOOKS) {
                        this.localClientSyncUtilsS.dataChangedInCollectionHooks(filePath, this.tab, utf8Content, readText);
                    } else if (gitSyncCategory === EGitSyncType.INSTANCE_API_SETTINGS) {
                        // Browser sync not required.
                    } else if (gitSyncCategory === EGitSyncType.SCHEDULERS) {
                        this.localClientSyncUtilsS.dataChangedInSchedulers(filePath, this.tab, utf8Content);
                    } else if (gitSyncCategory === EGitSyncType.SCHEMAS) {
                        // Browser sync not required.
                    } else if (gitSyncCategory === EGitSyncType.SYSTEM_API_SETTINGS) {
                        // Browser sync not required.
                    } else if (gitSyncCategory === EGitSyncType.TEST_CASES) {
                        // It is handled from test-case-form.c
                    } else if (gitSyncCategory === EGitSyncType.UTILITY_CLASSES) {
                        // Implemented in it's own page
                    } else if (gitSyncCategory === EGitSyncType.EVENTS_WS) {
                        this.localClientSyncUtilsS.dataChangedInWebSocketEventValidationCode(filePath, this.tab, utf8Content);
                    }
                }
            }
        }));
    }

    isModelOpen: boolean = false;

    showUtilityClassesModal() {
        this.isModelOpen = true;
        this.eventCenterCS.lastUtilityClassError = undefined;
        // The classes the code of the editor uses : the ones of its language, on its runtime (another language at will). An
        // API without code of its own shows every class.
        const api = this.tab?.api;
        if (api && holdsCode(this.tab.apiCategory?.id)) this.utilityClassesModalC?.showClassesOf(api.codeLanguage, api.codeRuntime);
        else this.utilityClassesModalC?.showEveryClass();
        setTimeout(() => {
            $(`#${this.modalId}Layout`).modal('show');
        }, 100);
    }

    utilityClassModalIsHidden(data: boolean) {
        this.isModelOpen = false;
        $(`#${this.modalId}Layout`).modal('hide');
        this.utilityClassModalClosed.emit();
    }

    insetCode() {
        this.generalCS.messageReceivedFor = EMessageReceivedFor.All;
        this.insertCodeModalC.showModal(EComponentNames.ApiListC);
    }

    async saveApiCode() {
        await this.saveVersionCode({
            tabTemp: this.tab,
            savingHook: this.tab.testHook,
        });
    }

    async init() {
        this.loadApiUsers().then();
        this.subscriptions.push(this.events.subscribe(async (data: IApiTabEvent) => {
            if (data.type === ETabEvents.HOOK_SAVED
                || data.type === ETabEvents.HOOK_UPDATED
                || data.type === ETabEvents.HOOK_DELETED) {
                if (this.tab.apiCategory.id === EAPICategory.INSTANCE_HOOKS
                    || this.tab.apiCategory.id === EAPICategory.DATABASE_HOOKS
                    || this.tab.apiCategory.id === EAPICategory.COLLECTION_HOOKS) {
                    if (data.type === ETabEvents.HOOK_UPDATED) await this.updateIDCHookInDatabase(data.data);
                    else {
                        await this.saveIDCHookInDatabase(data.data);
                    }
                } else {
                    this.tab.saveVersionCode(data.tab);
                }
            }
        }));

        await this.addTab();
    }

    async saveIDCHookInDatabase(data: IApiHook) {
        if (this.tab.apiCategory.id === EAPICategory.INSTANCE_HOOKS) {
            this.loading.grid = true;
            try {
                const newHook: IInstanceHooks_P = {
                    instanceName: this.tab.instance.name,
                    preHooks: this.tab.insDbColHookType === 'pre' ? [data] : [],
                    postHooks: this.tab.insDbColHookType === 'post' ? [data] : [],
                    user: this.authCS.getUserId(),
                };
                const existingHook: IInstanceHooks = (await this.instanceHooksS.query({
                    limit: 1,
                    find: <IInstanceHooks_P>{
                        instanceName: this.tab.instance.name,
                        user: this.authCS.getUserId(),
                    },
                }).toPromise()).data?.[0];

                if (existingHook) {
                    existingHook.preHooks = existingHook.preHooks || [];
                    existingHook.postHooks = existingHook.postHooks || [];
                    if (this.tab.insDbColHookType === 'pre') existingHook.preHooks.push(data);
                    else if (this.tab.insDbColHookType === 'post') existingHook.postHooks.push(data);

                    const updateBody: IInstanceHooks_P = {
                        preHooks: existingHook.preHooks,
                        postHooks: existingHook.postHooks,
                    };
                    await this.instanceHooksS.put(existingHook._id, updateBody, { select: IModelBaseProps._id }).toPromise();
                } else {
                    await this.instanceHooksS.post(newHook).toPromise();
                }

                this.notificationCS.showSuccess('Instance hook saved successfully.');
                this.hideHookAddOrEditForm();
                this.tab.loadInstanceHooks();
            } catch (e) {
                this.notificationCS.showErrorMessageFromErrorObject(e);
                this.dbmLastError = e.error;
            }
            this.loading.grid = false;
        } else if (this.tab.apiCategory.id === EAPICategory.DATABASE_HOOKS) {
            this.loading.grid = true;
            try {
                const newHook: IDatabaseHooks_P = {
                    instanceName: this.tab.instance.name,
                    databaseName: this.tab.database.db,
                    preHooks: this.tab.insDbColHookType === 'pre' ? [data] : [],
                    postHooks: this.tab.insDbColHookType === 'post' ? [data] : [],
                    user: this.authCS.getUserId(),
                };

                const existingHook: IDatabaseHooks = (await this.databaseHooksS.query({
                    limit: 1,
                    find: <IDatabaseHooks_P>{
                        instanceName: this.tab.instance.name,
                        databaseName: this.tab.database.db,
                        user: this.authCS.getUserId(),
                    },
                }).toPromise()).data?.[0];

                if (existingHook) {
                    existingHook.preHooks = existingHook.preHooks || [];
                    existingHook.postHooks = existingHook.postHooks || [];
                    if (this.tab.insDbColHookType === 'pre') existingHook.preHooks.push(data);
                    else if (this.tab.insDbColHookType === 'post') existingHook.postHooks.push(data);

                    const updateBody: IDatabaseHooks_P = {
                        preHooks: existingHook.preHooks,
                        postHooks: existingHook.postHooks,
                    };
                    await this.databaseHooksS.put(existingHook._id, updateBody, { select: IModelBaseProps._id }).toPromise();
                } else {
                    await this.databaseHooksS.post(newHook).toPromise();
                }

                this.notificationCS.showSuccess('Database hook saved successfully.');
                this.hideHookAddOrEditForm();
                this.tab.loadDatabaseHooks();
            } catch (e) {
                this.notificationCS.showErrorMessageFromErrorObject(e);
                this.dbmLastError = e.error;
            }
            this.loading.grid = false;
        } else if (this.tab.apiCategory.id === EAPICategory.COLLECTION_HOOKS) {
            this.loading.grid = true;
            try {
                const newHook: ICollectionHooks_P = {
                    instanceName: this.tab.instance.name,
                    databaseName: this.tab.database.db,
                    collectionName: this.tab.collection.name,
                    preHooks: this.tab.insDbColHookType === 'pre' ? [data] : [],
                    postHooks: this.tab.insDbColHookType === 'post' ? [data] : [],
                    user: this.authCS.getUserId(),
                };

                const existingHook: ICollectionHooks = (await this.collectionHooksS.query({
                    limit: 1,
                    find: <ICollectionHooks_P>{
                        instanceName: this.tab.instance.name,
                        databaseName: this.tab.database.db,
                        collectionName: this.tab.collection.name,
                        user: this.authCS.getUserId(),
                    },
                }).toPromise()).data?.[0];

                if (existingHook) {
                    existingHook.preHooks = existingHook.preHooks || [];
                    existingHook.postHooks = existingHook.postHooks || [];
                    if (this.tab.insDbColHookType === 'pre') existingHook.preHooks.push(data);
                    else if (this.tab.insDbColHookType === 'post') existingHook.postHooks.push(data);

                    const updateBody: ICollectionHooks_P = {
                        preHooks: existingHook.preHooks,
                        postHooks: existingHook.postHooks,
                    };
                    await this.collectionHooksS.put(existingHook._id, updateBody, { select: IModelBaseProps._id }).toPromise();
                } else {
                    await this.collectionHooksS.post(newHook).toPromise();
                }
                this.notificationCS.showSuccess('Collection hook saved successfully.');
                this.hideHookAddOrEditForm();
                this.tab.loadCollectionHooks();
            } catch (e) {
                this.notificationCS.showErrorMessageFromErrorObject(e);
                this.dbmLastError = e.error;
            }
            this.loading.grid = false;
        }
    }

    async updateIDCHookInDatabase(data: IApiHook) {
        if (this.tab.apiCategory.id === EAPICategory.INSTANCE_HOOKS) {
            this.loading.grid = true;
            try {
                const existingHook: IInstanceHooks = (await this.instanceHooksS.query({
                    limit: 1,
                    find: <IInstanceHooks_P>{
                        _id: this.tab.api.id,
                    },
                }).toPromise()).data?.[0];

                const preOrPostHook = _.find(existingHook.preHooks || [], o => o._id === this.tab.api._id) || _.find(existingHook.postHooks || [], o => o._id === this.tab.api._id);
                Object.assign(preOrPostHook, data);
                await this.instanceHooksS.put(existingHook._id, existingHook, { select: IModelBaseProps._id }).toPromise();

                this.notificationCS.showSuccess('Instance hook updated successfully.');
                this.hideHookAddOrEditForm();
                this.tab.loadInstanceHooks();
            } catch (e) {
                this.notificationCS.showErrorMessageFromErrorObject(e);
                this.dbmLastError = e.error;
            }
            this.loading.grid = false;
        } else if (this.tab.apiCategory.id === EAPICategory.DATABASE_HOOKS) {
            this.loading.grid = true;
            try {
                const existingHook: IDatabaseHooks = (await this.databaseHooksS.query({
                    limit: 1,
                    find: <IDatabaseHooks_P>{
                        _id: this.tab.api.id,
                    },
                }).toPromise()).data?.[0];

                const preOrPostHook = _.find(existingHook.preHooks || [], o => o._id === this.tab.api._id) || _.find(existingHook.postHooks || [], o => o._id === this.tab.api._id);
                Object.assign(preOrPostHook, data);
                await this.databaseHooksS.put(existingHook._id, existingHook, { select: IModelBaseProps._id }).toPromise();

                this.notificationCS.showSuccess('Database hook updated successfully.');
                this.hideHookAddOrEditForm();
                this.tab.loadDatabaseHooks();
            } catch (e) {
                this.notificationCS.showErrorMessageFromErrorObject(e);
                this.dbmLastError = e.error;
            }
            this.loading.grid = false;
        } else if (this.tab.apiCategory.id === EAPICategory.COLLECTION_HOOKS) {
            this.loading.grid = true;
            try {
                const existingHook: ICollectionHooks = (await this.collectionHooksS.query({
                    limit: 1,
                    find: <ICollectionHooks_P>{
                        _id: this.tab.api.id,
                    },
                }).toPromise()).data?.[0];

                const preOrPostHook = _.find(existingHook.preHooks || [], o => o._id === this.tab.api._id) || _.find(existingHook.postHooks || [], o => o._id === this.tab.api._id);
                Object.assign(preOrPostHook, data);
                await this.collectionHooksS.put(existingHook._id, existingHook, { select: IModelBaseProps._id }).toPromise();

                this.notificationCS.showSuccess('Collection hook updated successfully.');
                this.hideHookAddOrEditForm();
                this.tab.loadCollectionHooks();
            } catch (e) {
                this.notificationCS.showErrorMessageFromErrorObject(e);
                this.dbmLastError = e.error;
            }
            this.loading.grid = false;
        }
    }

    async requestTabSelected() {
        if (this.reqActiveIndex === this.tabIndexReq.body) await this.bodyTabSelected();
        else if (this.reqActiveIndex === this.tabIndexReq.code) await this.codeTabSelected();
        else if (this.reqActiveIndex === this.tabIndexReq.integrations) await this.integrationTabSelected();
        else if (this.reqActiveIndex === this.tabIndexReq.hooksPre) {
            await this.codeTabSelected();
            this.events.emit({
                tab: this.tab,
                type: ETabEvents.TAB_SELECTED_PRE_HOOK,
            });
        } else if (this.reqActiveIndex === this.tabIndexReq.hooksPost) {
            await this.codeTabSelected();
            this.events.emit({
                tab: this.tab,
                type: ETabEvents.TAB_SELECTED_POST_HOOK,
            });
        }
    }

    /** The API Docs typed : a save takes them. */
    apiDocsTyped(text: string) {
        if (this.tab?.api) this.tab.api.apiDocs = text;
    }

    async responseTabSelected() {
        if (this.respActiveIndex === this.tabIndexResp.response) this.responseUnseen = false;
        if (this.respActiveIndex === this.tabIndexResp.apiDocs) {
            if (this.QuillEditorC) this.QuillEditorC.setValue(this.tab.api.apiDocs || '');
        }
    }

    async addTab() {
        const tabItem: IAPIListTab = {
            id: 1,
            isHavingSchemaAPI: false,
            response: '',
            apiCategory: this.allApiCategories[0],
            hookFormData: <IFormDataInstance<IApiHook>>{
                mode: EFormMode.ADD,
                eventChannel: undefined, // do not use this channel. use events instead.
                formData: undefined,
            },
            docsFrameId: 'docs_frame_',
            insDbColHookType: 'pre',
        };
        this.tab = tabItem;
    }

    /**
     * How many hooks the tab of the pre hooks (or of the post hooks) of the API counts : the hooks of the API (of the
     * version picked in that tab once it is open, else of the version of the API), and, for an API of a table, the
     * hooks of its instance, its database and its table, which run for it too.
     */
    hooksCountOf(tab: IAPIListTab, hookType: EHookType, isOpen: boolean): number {
        const api = tab?.api;
        const own = hookType === EHookType.POST_REQUEST
            ? (isOpen ? api?.selectedVersionPostHook : api?.selectedVersion)?.postHooks
            : (isOpen ? api?.selectedVersionPreHook : api?.selectedVersion)?.preHooks;
        return hooksCount(own, api?.levelHooks, hookType);
    }

    async apiList_NgModelChange(api: ISupportedAPI) {
        // this.setAuthorizationHeaderTokenValue();
        await this.setDefaultValuesInApi(api);
        await this.setDataInCodeTab(); // to load versions, useful in hook testing.
        this.setDataInIntegrationsTab();
        // this.reloadTypes(); // useful to load dynamic types of custom API.
    }

    private async bodyTabSelected() {
        if (!this.tab.api) return;
    }

    private async integrationTabSelected() {
        if (!this.tab.api) return;
        // await this.IntegrationsC.integrationLangChange(this.tab.api.integrationLang);
        // await this.integrationLangChange(this.tab.api.integrationLang);
    }

    private async codeTabSelected() {
        if (!this.tab.api) return;
        await this.setDataInCodeTab();
    }

    async setDataInCodeTab() {
        const api: ISupportedAPI = this.tab.api;
        if (!api) return;
        this.apiCS.lastError = undefined;
        this.dbmLastError = undefined;
        // once all code versions are loaded then return.
        if (this.tab.api.isCodeTabSet) {
            if (this.tab.editorCode && !this.tab.editorCode.getValue()) {
                if (this.tab.testHook) this.apiCS.codeVersionChangedHookTesting(<any>this.tab, <any>api.selectedVersionHookTesting);
                else {
                    const activeVersion = _.find(api.codeVersions, { isActive: true });
                    if (activeVersion) this.tab.editorCode.setValue(activeVersion.apiCodeStr || '');
                }
            }
            this.apiCS.applyCodeLanguage(<any>this.tab);
            return;
        } // if this line removed it will reset selection and data from editor

        // set active code version for apis which doesn't have any version.
        const activeVersion = _.find(api.codeVersions, { isActive: true });
        if (!api.codeVersions[0] || api.codeVersions[0].version !== '-1') {
            api.codeVersions.unshift({
                version: '-1',
                name: 'Original',
                apiCodeStr: api.code,
                isActive: true,
            }); // this default is also being saved by backend for instance apis and system apis.
            api.selectedVersion = api.selectedVersionHookTesting = api.codeVersions[0];
        } else api.selectedVersion = api.selectedVersionHookTesting = activeVersion;

        if (!api.selectedVersionHookTesting) {
            api.selectedVersionHookTesting = activeVersion;
        } else {
            const hookIndex = api.codeVersions.indexOf(api.selectedVersionHookTesting);
            if (hookIndex === -1) {
                if (api.codeVersions.length) api.selectedVersionHookTesting = api.codeVersions[0];
                else api.selectedVersionHookTesting = undefined;
            }
        }
        this.apiCS.codeVersionChangedHookTesting(<any>this.tab, api.selectedVersionHookTesting);

        if (this.tab.editorCode) {
            if (!this.tab.testHook) this.tab.editorCode.setValue(api.code || '');
            this.apiCS.applyCodeLanguage(<any>this.tab);
        } else { // it will wait for editor to load and then it will set code in it.
            setTimeout(() => {
                if (this.tab.editorCode) this.tab.editorCode.setValue(api.code || '');
                this.apiCS.applyCodeLanguage(<any>this.tab);
            }, 1000); // 300 works but keep 1000 for safety.
        }

        this.tab.api.isCodeTabSet = true;
    }

    private async waitForIntegrationsReady(maxRetries = 10, intervalMs = 200) {
        for (let attempt = 0; attempt < maxRetries; attempt += 1) {
            if (!this.tab?.api) return false; // the tab lost its API while waiting - the component is being torn down.
            if (this.integrationsC?.allLanguages?.length) {
                return true;
            }
            await new Promise<void>((resolve) => setTimeout(() => resolve(), intervalMs));
        }
        return false;
    }

    setDataInIntegrationsTab() {
        setTimeout(async () => {
            const ready = await this.waitForIntegrationsReady();
            if (!ready) return;
            // re-checked after the wait: changing instance/database/collection clears the API and destroys the
            // integrations component, so by now both can be gone even though they were there when we started.
            if (!this.tab?.api || !this.integrationsC) return;
            if (!this.tab.integrationLang) this.tab.integrationLang = this.integrationsC.allLanguages[0];
            await this.integrationsC.integrationLangChange(this.tab.integrationLang);
            this.integrationsC.cd.detectChanges();
        }, 500);
    }

    async reqBodyTypeChanged(type: EApiRequestBodyType) {
        // await this.getDefaultJsonFromSchema(this.tabsListSelectedTab.api);
    }

    async userSelected_ValueChange(apiUser: IApiUser) {
        this.tab.api.apiUser = apiUser;
    }

    async apiCategoryChanged() {
        this.reqActiveIndex = 0;
    }

    async testHookChanged() {
        this.reqActiveIndex = 0;
        // The editor shows the hook which is tried, or the code of the API again : in the language of each.
        setTimeout(() => this.apiCS.applyCodeLanguage(<any>this.tab));
    }

    // setAuthorizationHeaderTokenValue() {
    //     if (!this.tab?.api?.apiUser) return;
    //     for (let header of this.tab.api.headers) {
    //         if (header.name === EHeader.AUTHORIZATION_AM) header.value = this.tab.api.apiUser.amToken;
    //     }
    // }

    private async setDefaultValuesInApi(api: ISupportedAPI) {
        if (!api) return;
        this.generalS.setDefaultValueOfAMAuthorizationHeader(api, this.am_authorizations);
        this.generalS.setDefaultValueOfCustomAuthorizationHeader(api.headers);

        // load the latest users of user authorization
        this.user_authorizations = await this.apiS.getUserAuthorizationUserList(this.tab.api, this.tab);
        this.generalS.setDefaultValueOfUserAuthorizationHeader(api, this.user_authorizations);

        // set code versions
        api.codeVersions = api.codeVersions || [];
        await this.requestTabSelected();
        await this.responseTabSelected();
    }

    async sendRequest(tab: IAPIListTab) {
        await this.apiCS.sendRequest(EBackendType.AM, <any>tab, this.functionS.getCodeHash.bind(this.functionS), this.authCS.gUser, this, environment.BE_HOST_PORT);
        if (this.respActiveIndex !== this.tabIndexResp.response) this.responseUnseen = true;

        // Recorded for the states dialog. Not awaited & never allowed to throw: writing the history down is a side
        // effect of testing an API and must not delay, or break, the answer the user is waiting for.
        this.apiTestingStateUtilsS.recordSentRequest(tab).then();

        this.logsC?.cd.detectChanges();
    }

    /**
     * Puts a recorded state back on the page.
     *
     * Three steps, in this order, because each one needs the one before it: point the dropdowns at what the state
     * was recorded against, wait for the API list that produced, then fill the request in. Everything which could
     * not be restored is collected along the way and handed back to the dialog, which shows it — a state is meant
     * to survive the API changing under it, so a missing piece is reported and never fatal.
     */
    async applyTestingState(event: { state: IApiTestingState; done: (skipped: string[]) => void }) {
        const notApplied: string[] = [];
        try {
            await this.filterSectionInPanelC.selectTargetOfState(event.state, notApplied);
            await this.waitForApiList();
            // The reload of the list selects an API by itself (the url param or the first one) and swaps tab.api for a
            // fresh object when its server call answers : applied before that, the request was wiped by the swap.
            await this.filterSectionC?.setApiPending;

            const api = this.apiTestingStateUtilsS.findApiOfState(this.tab, event.state);
            if (!api) {
                notApplied.push(`"${event.state.apiName || 'The API'}" this state was recorded against is not in the list any more.`);
                event.done(notApplied);
                return;
            }

            if (this.tab.api !== api) {
                this.tab.api = api;
                await this.filterSectionC.setApi();
            }

            const report = this.apiTestingStateUtilsS.applyRequestToApi(event.state, this.tab.api, this.tab);
            notApplied.push(...report.skipped);

            this.reqActiveIndex = this.tabIndexReq.header;
            this.cd.detectChanges();
        } catch (e) {
            console.log(e);
            notApplied.push(`This state could not be applied completely. ${e?.message || ''}`.trim());
        }
        event.done(notApplied);
    }

    /**
     * The dropdowns load their API list through a subject which the level above them does not await, so the list
     * can still be empty when the cascade returns. Polled rather than subscribed to because the same wait has to
     * cover every category, and only some of them go through that subject at all.
     */
    private async waitForApiList(maxRetries = 30, intervalMs = 100): Promise<boolean> {
        for (let attempt = 0; attempt < maxRetries; attempt += 1) {
            if (this.tab?.apiList?.length) return true;
            await new Promise<void>(resolve => setTimeout(() => resolve(), intervalMs));
        }
        return false;
    }

    unsubscribeFromRequest() {
        // this.apiCS.unsubscribeFromRequest(this);
    }

    toggleRequestTab() {
        this.isRequestCollapsed = !this.isRequestCollapsed;
        if (this.isRequestCollapsed) this.isResponseCollapsed = false;
    }

    toggleResponseTab() {
        this.isResponseCollapsed = !this.isResponseCollapsed;
        if (this.isResponseCollapsed) this.isRequestCollapsed = false;
    }

    isRequestCollapsed = false;
    isResponseCollapsed = false;
    isResponseFullscreen = false;

    /** The line between the request and the response, dragged : the share of each, kept by the browser. */
    startSplit(event: PointerEvent) {
        const row = this.requestResponse?.nativeElement;
        if (!row || this.isRequestCollapsed || this.isResponseCollapsed) return;
        event.preventDefault();
        const handle = <HTMLElement>event.currentTarget;
        handle.setPointerCapture?.(event.pointerId);
        this.resizingSplit = true;
        const box = row.getBoundingClientRect();
        const move = (moved: PointerEvent) => {
            this.requestShare = shareAt(moved.clientX, box.left, box.width);
            this.cd.detectChanges();
        };
        const up = () => {
            handle.removeEventListener('pointermove', move);
            handle.removeEventListener('pointerup', up);
            handle.removeEventListener('pointercancel', up);
            this.resizingSplit = false;
            this.keepSplit();
            this.cd.detectChanges();
        };
        this.ngZone.runOutsideAngular(() => {
            handle.addEventListener('pointermove', move);
            handle.addEventListener('pointerup', up);
            handle.addEventListener('pointercancel', up);
        });
    }

    /** The line between the request and the response moved by the keyboard (the arrows), or put back in the middle. */
    splitKey(event: KeyboardEvent) {
        const width = this.requestResponse?.nativeElement?.getBoundingClientRect().width || 0;
        const step = event.shiftKey ? 10 : 2;
        if (event.key === 'ArrowLeft') this.requestShare = clampShare(this.requestShare - step, width);
        else if (event.key === 'ArrowRight') this.requestShare = clampShare(this.requestShare + step, width);
        else if (event.key === 'Home' || event.key === 'Enter') this.requestShare = SPLIT_DEFAULT;
        else return;
        event.preventDefault();
        this.keepSplit();
    }

    resetSplit() {
        this.requestShare = SPLIT_DEFAULT;
        this.keepSplit();
    }

    private keepSplit() {
        try {
            localStorage.setItem(SPLIT_KEY, String(this.requestShare));
        } catch (e) {
            // The share is the browser's own : a browser which keeps nothing starts at half and half.
        }
    }

    async editorCodeGenerated(tab: IAPIListTab, editor: any) {
        tab.editorCode = editor;
        this.apiCS.applyCodeLanguage(<any>tab);

        // If setDataInCodeTab ran before the editor was ready (Monaco CDN delay), the code was skipped.
        // Re-apply it now that the editor is ready, but only if the editor is still empty.
        if (!editor.getValue() && tab.api) {
            if (!tab.testHook && tab.api.code) {
                editor.setValue(tab.api.code);
            } else if (tab.testHook) {
                // The hook which is tried : the code the editor shows and sends (an API of a table has no code of its own)
                const hook = tab.api.selectedVersionHook;
                if (hook?.hookCode) editor.setValue(hook.hookCode);
            }
        }

        await this.monacoS.loadSchemaEditorSettings(this.BE_HOST_PORT, this.authCS.getUserId(), {
            enableSeparateSandboxForThis: this.tab?.api?.separateSandboxSettings?.enableSeparateSandboxForThis,
            allowAllPackagesOfAdmin: this.tab?.api?.separateSandboxSettings?.packages?.allowAllPackagesOfAdmin ?? false,
        });
        this.monacoS.addRunCodeKeyBinding(editor, (ed: ICodeEditor) => {
            this.eventCenterS.apiList.testCurrentCode.emit(Math.random());
        });
        this.monacoS.addSaveCodeKeyBinding(editor, (ed: ICodeEditor) => {
            this.saveVersionCode({
                tabTemp: this.tab,
                savingHook: this.tab.testHook,
            });
            if (this.tab.api
                && (
                    this.tab.apiCategory.id === EAPICategory.MIGRATION_SCRIPT
                    || this.tab.apiCategory.id === EAPICategory.PROCESS_INITIALIZER
                    || this.tab.apiCategory.id === EAPICategory.INSTANCE_HOOKS
                    || this.tab.apiCategory.id === EAPICategory.DATABASE_HOOKS
                    || this.tab.apiCategory.id === EAPICategory.COLLECTION_HOOKS
                    || this.tab.apiCategory.id === EAPICategory.TOKEN_GENERATORS
                )
            ) this.updateMigrationOrInitializerCode(this.tab.api);
        });
        this.monacoS.addInsertCodeKeyBinding(editor, (ed: ICodeEditor) => {
            this.insertCodeModalC.showModal(EComponentNames.ApiListC);
        });
        this.monacoS.addSelectionListener(editor, tab.docsFrameId, environment.DOCS_HOST_PORT);
        this.subscriptions.push(this.generalS.messageReceived.subscribe((eventData: IDocsEventData) => {
            if (eventData.type && eventData.type === EDocsEventType.TEXT_COPIED && eventData.componentName === EComponentNames.ApiListC) {
                this.monacoS.insertAtCursor(editor, eventData.selectedText);
                this.insertCodeModalC.hideModal();
            }
        }));
        this.monacoS.addToggleCodeKeyBinding(editor, (ed: ICodeEditor) => {
            this.toggleResponseTab();
            this.cd.detectChanges();
        });
        this.monacoS.addFullscreenCodeKeyBinding(editor, (ed: ICodeEditor) => {
            if (this.isResponseFullscreen) this.changePanelState(EPanelState.restore);
            else this.changePanelState(EPanelState.maximize);
            this.isResponseFullscreen = !this.isResponseFullscreen;
            this.cd.detectChanges();
        });
    }

    // reloadTypes() {
    //     this.removeExistingAndLoadFreshTypesInMonacoEditor();
    // }
    //
    // private async removeExistingAndLoadFreshTypesInMonacoEditor() {
    //     this.showLoadingTypes = true;
    //     try {
    //         if (!this.tab.editorCode) {
    //             this.showLoadingTypes = false;
    //             return;
    //         }
    //         await this.monacoS.loadTypesInMonaco(this.BE_HOST_PORT, this.authCS.getUserId(), {
    //             enableSeparateSandboxForThis: this.tab.api.separateSandboxSettings?.enableSeparateSandboxForThis,
    //             allowAllPackagesOfAdmin: this.tab.api.separateSandboxSettings?.packages?.allowAllPackagesOfAdmin ?? false,
    //         });
    //     } catch (e) {
    //     }
    //     this.showLoadingTypes = false;
    // }

    changePanelState(newState: EPanelState) {
        this.panelState = newState;
        const nameReqResSection = `nameReqResSection_${this.tab?.id}`;
        if (this.panelState === EPanelState.maximize) {
            this.maximizeApiTitle = this.tab.api?.name || '';
            $(`div.${nameReqResSection}`).addClass('maximize-testing-tab');
            $('#idApiListPanel').addClass('maximize-testing-panel');

            const jqSelectorTabContent = $('div.tab-content-h');
            jqSelectorTabContent.addClass('tab-content-h-maximize');
            jqSelectorTabContent.removeClass('tab-content-h');
        } else if (this.panelState === EPanelState.restore) {
            this.maximizeApiTitle = '';
            $(`div.${nameReqResSection}`).removeClass('maximize-testing-tab');
            $('#idApiListPanel').removeClass('maximize-testing-panel');

            const jqSelectorTabContent = $('div.tab-content-h-maximize');
            jqSelectorTabContent.addClass('tab-content-h');
            jqSelectorTabContent.removeClass('tab-content-h-maximize');
        }
    }

    authDBUsersLoaded(users) {
        this.user_authorizations = users;
        this.generalS.setDefaultValueOfUserAuthorizationHeader(this.tab.api, this.user_authorizations);
    }

    async loadApiUsers() {
        const query: IQueryFormat = {
            find: <IApiUser_P>{
                user: <any>this.authCS.getUserId(),
                active: true,
            },
            select: <IApiUser_S>{
                name: 1,
                username: 1,
                active: 1,
            },
            sort: {
                name: 1,
            },
        };
        const res = await this.apiUserS.query<IApiUser[]>(query).toPromise();
        if (res.success) this.am_authorizations = res.data;
    }

    async updateMigrationOrInitializerCode(api: ISupportedAPI) {
        // console.log('updateMigrationOrInitializerCode');
        if (!this.tab.api) return;
        try {
            if (this.tab.apiCategory.id === EAPICategory.MIGRATION_SCRIPT) {
                const dbMigration: IDBMigration = <any>(await this.dbMigrationS.queryOne({
                    find: <IDBMigration_P>{
                        name: api.name,
                        user: this.authCS.gUser._id,
                    },
                }));
                dbMigration.dbMigrationScriptCode = this.tab.editorCode.getValue();
                await this.dbMigrationS.put(dbMigration._id, dbMigration, { select: IModelBaseProps._id }).toPromise();
                this.notificationCS.showSuccess('Changes saved.');
                await this.tab.loadDbMigrationScripts();
            } else if (this.tab.apiCategory.id === EAPICategory.PROCESS_INITIALIZER) {
                const initializer: IProcessInitializer = <any>(await this.processInitializersS.queryOne({
                    find: <IProcessInitializer_P>{
                        name: api.name,
                        user: this.authCS.gUser._id,
                    },
                }));

                initializer.processInitializerCode = this.tab.editorCode.getValue();
                await this.processInitializersS.put(initializer._id, initializer, { select: IModelBaseProps._id }).toPromise();
                this.notificationCS.showSuccess('Changes saved.');
                await this.tab.loadProcessInitializerScripts();
            } else if (this.tab.apiCategory.id === EAPICategory.TOKEN_GENERATORS) {
                // api._id format = `{generatorId}:{subKey}` where subKey is fields-generator | token-generator | token-validator
                const compositeId: string = api._id || <any>api.id;
                const sepIndex = compositeId.lastIndexOf(':');
                const generatorId = sepIndex > 0 ? compositeId.substring(0, sepIndex) : compositeId;
                const subKey = sepIndex > 0 ? compositeId.substring(sepIndex + 1) : '';

                const fullGen: IAuthProvider = <any>(await this.dbTokenGeneratorS.getById<IAuthProvider>(generatorId).toPromise()).data;
                if (!fullGen) throw new Error('Auth provider not found.');

                const newCode = this.tab.editorCode.getValue();
                if (subKey === 'fields-generator') fullGen.fieldsGeneratorFunCode = newCode;
                else if (subKey === 'token-generator') fullGen.customTokenGeneratorFunCode = newCode;
                else if (subKey === 'token-validator') fullGen.customTokenValidatorFunCode = newCode;
                else throw new Error(`Unknown auth provider sub-section: ${subKey}.`);

                await this.dbTokenGeneratorS.replace<IAuthProvider>(fullGen._id, fullGen, { select: IModelBaseProps._id }).toPromise();
                this.notificationCS.showSuccess('Changes saved.');
                if (this.tab.loadTokenGenerators) await this.tab.loadTokenGenerators();
            } else if (this.tab.apiCategory.id === EAPICategory.INSTANCE_HOOKS) {
                const hook: IInstanceHooks = <any>(await this.instanceHooksS.queryOne({
                    find: <IInstanceHooks_P>{
                        instanceName: api.instanceName,
                        user: this.authCS.gUser._id,
                    },
                }));

                const preOrPostHook = _.find(hook.preHooks || [], o => o._id === this.tab.api._id) || _.find(hook.postHooks || [], o => o._id === this.tab.api._id);
                preOrPostHook.hookCode = this.tab.editorCode.getValue();
                await this.instanceHooksS.put(hook._id, <IInstanceHooks_P>{
                    preHooks: hook.preHooks,
                    postHooks: hook.postHooks,
                }, { select: IModelBaseProps._id }).toPromise();
                this.notificationCS.showSuccess('Changes saved.');
                await this.tab.loadInstanceHooks();
            } else if (this.tab.apiCategory.id === EAPICategory.DATABASE_HOOKS) {
                const hook: IDatabaseHooks = <any>(await this.databaseHooksS.queryOne({
                    find: <IDatabaseHooks_P>{
                        instanceName: api.instanceName,
                        databaseName: api.databaseName,
                        user: this.authCS.gUser._id,
                    },
                }));

                const preOrPostHook = _.find(hook.preHooks || [], o => o._id === this.tab.api._id) || _.find(hook.postHooks || [], o => o._id === this.tab.api._id);
                preOrPostHook.hookCode = this.tab.editorCode.getValue();
                await this.databaseHooksS.put(hook._id, <IInstanceHooks_P>{
                    preHooks: hook.preHooks,
                    postHooks: hook.postHooks,
                }, { select: IModelBaseProps._id }).toPromise();
                this.notificationCS.showSuccess('Changes saved.');
                await this.tab.loadDatabaseHooks();
            } else if (this.tab.apiCategory.id === EAPICategory.COLLECTION_HOOKS) {
                const hook: ICollectionHooks = <any>(await this.collectionHooksS.queryOne({
                    find: <ICollectionHooks_P>{
                        instanceName: api.instanceName,
                        databaseName: api.databaseName,
                        collectionName: api.collectionName,
                        user: this.authCS.gUser._id,
                    },
                }));

                const preOrPostHook = _.find(hook.preHooks || [], o => o._id === this.tab.api._id) || _.find(hook.postHooks || [], o => o._id === this.tab.api._id);
                preOrPostHook.hookCode = this.tab.editorCode.getValue();
                await this.collectionHooksS.put(hook._id, <IInstanceHooks_P>{
                    preHooks: hook.preHooks,
                    postHooks: hook.postHooks,
                }, { select: IModelBaseProps._id }).toPromise();
                this.notificationCS.showSuccess('Changes saved.');
                await this.tab.loadCollectionHooks();
            }
        } catch (e) {
            this.notificationCS.showErrorMessageFromErrorObject(e);
            this.dbmLastError = e.error;
        }
    }

    bulkEditEvent(params, component: ParamFillerC) {
        const cb = (data: any[]) => {
            params.length = 0;
            params.push(...data);
            component.saveCustomAuthorizationValueFromParams();
            component.cd.detectChanges();
        };
        if (this.reqActiveIndex === this.tabIndexReq.header) this.bulkEditGeneratorC.showModal(this.tab.api.headers, this.tab.api.autoAddHeaders, cb.bind(this));
        else if (this.reqActiveIndex === this.tabIndexReq.params) this.bulkEditGeneratorC.showModal(this.tab.api.params, this.tab.api.autoAddParams, cb.bind(this));
        else if (this.reqActiveIndex === this.tabIndexReq.queryParams) this.bulkEditGeneratorC.showModal(this.tab.api.queryParams, this.tab.api.autoAddQueryParams, cb.bind(this));
        else if (this.reqActiveIndex === this.tabIndexReq.body) this.bulkEditGeneratorC.showModal(this.tab.api.reqBodyFormData, this.tab.api.autoAddReqBodyFormData, cb.bind(this));
    }

    bulkEditEventOutFromBody(eventData) {
        this.bulkEditEvent(eventData.params, eventData.component);
    }

    async saveVersionCode(eventData: { tabTemp: IAPIListTab; savingHook?: boolean; }) {
        if (eventData.tabTemp.apiCategory.id === EAPICategory.CUSTOM_APIS) eventData.tabTemp.api.apiDocs = this.QuillEditorC.getValue();
        await this.apiS.saveVersionCode(eventData);
    }

    async addUpdateDeleteCuMidSch(data: any) {
        if (data.mode === EFormMode.ADD) {
            if (data.apiCategory === EAPICategory.CUSTOM_APIS) {
                this.add();
                this.addUpdateCustomApis();
            } else if (data.apiCategory === EAPICategory.SCHEDULERS) {
                this.addScheduler();
                this.addUpdateScheduler();
            } else if (data.apiCategory === EAPICategory.MIGRATION_SCRIPT) {
                this.addDbMigration();
                this.addUpdateDbMigration();
            } else if (data.apiCategory === EAPICategory.PROCESS_INITIALIZER) {
                this.addProcessInitializer();
                this.addUpdateProcessInitializer();
            } else if (data.apiCategory === EAPICategory.TOKEN_GENERATORS) {
                const allowed: ETokenGeneratorType[] = [
                    ETokenGeneratorType.DB_TOKEN_GENERATOR,
                    ETokenGeneratorType.CUSTOM_TOKEN_GENERATOR,
                    ETokenGeneratorType.AWS,
                    ETokenGeneratorType.AZURE,
                    ETokenGeneratorType.GOOGLE,
                    ETokenGeneratorType.SUPABASE,
                ];
                const chosenType: ETokenGeneratorType = allowed.indexOf(data.generatorType) >= 0
                    ? data.generatorType
                    : ETokenGeneratorType.DB_TOKEN_GENERATOR;
                this.addTokenGenerator(chosenType);
                this.addUpdateTokenGenerator();
            } else if (data.apiCategory === EAPICategory.INSTANCE_HOOKS
                || data.apiCategory === EAPICategory.DATABASE_HOOKS
                || data.apiCategory === EAPICategory.COLLECTION_HOOKS) {
                this.addOrEditIDCHook(EFormMode.ADD, undefined, ETabEvents.HOOK_OPEN_FORM_IN_ADD_MODE);
            }
        } else if (data.mode === EFormMode.EDIT) {
            const guidPlusUser = `${this.tab.api.guid}:${this.authCS.gUser._id}`;
            if (data.apiCategory === EAPICategory.CUSTOM_APIS) {
                this.editCustomApi();
                this.addUpdateCustomApis();
            } else if (data.apiCategory === EAPICategory.SCHEDULERS) {
                this.editScheduler();
                this.addUpdateScheduler();
            } else if (data.apiCategory === EAPICategory.MIGRATION_SCRIPT) {
                this.editDbMigration();
                this.addUpdateDbMigration();
            } else if (data.apiCategory === EAPICategory.PROCESS_INITIALIZER) {
                this.editProcessInitializer();
                this.addUpdateProcessInitializer();
            } else if (data.apiCategory === EAPICategory.TOKEN_GENERATORS) {
                this.editTokenGenerator();
                this.addUpdateTokenGenerator();
            } else if (data.apiCategory === EAPICategory.INSTANCE_HOOKS) {
                const hook: ICollectionHooks = <any>(await this.instanceHooksS.getById(guidPlusUser).toPromise()).data;
                const preOrPostHook = _.find(hook.preHooks || [], o => o._id === this.tab.api._id) || _.find(hook.postHooks || [], o => o._id === this.tab.api._id);
                this.addOrEditIDCHook(EFormMode.EDIT, preOrPostHook, ETabEvents.HOOK_OPEN_FORM_IN_EDIT_MODE);
            } else if (data.apiCategory === EAPICategory.DATABASE_HOOKS) {
                const hook: ICollectionHooks = <any>(await this.databaseHooksS.getById(guidPlusUser).toPromise()).data;
                const preOrPostHook = _.find(hook.preHooks || [], o => o._id === this.tab.api._id) || _.find(hook.postHooks || [], o => o._id === this.tab.api._id);
                this.addOrEditIDCHook(EFormMode.EDIT, preOrPostHook, ETabEvents.HOOK_OPEN_FORM_IN_EDIT_MODE);
            } else if (data.apiCategory === EAPICategory.COLLECTION_HOOKS) {
                const hook: ICollectionHooks = <any>(await this.collectionHooksS.getById(guidPlusUser).toPromise()).data;
                const preOrPostHook = _.find(hook.preHooks || [], o => o._id === this.tab.api._id) || _.find(hook.postHooks || [], o => o._id === this.tab.api._id);
                this.addOrEditIDCHook(EFormMode.EDIT, preOrPostHook, ETabEvents.HOOK_OPEN_FORM_IN_EDIT_MODE);
            }
        }
    }

    add() {
        this.dataItem.formData = undefined;
        this.dataItem.mode = EFormMode.ADD;
        this.dataItem.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
    }

    editCustomApi() {
        this.dataItem.formData = <any>{
            _id: this.tab.id,
            guid: this.tab.api.guid,
            user: this.authCS.gUser._id,
        };
        this.dataItem.mode = EFormMode.EDIT;
        this.dataItem.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
    }

    addScheduler() {
        this.schDataItem.formData = undefined;
        this.schDataItem.mode = EFormMode.ADD;
        this.schDataItem.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
    }

    editScheduler() {
        this.schDataItem.formData = <any>{
            _id: this.tab.id,
            guid: this.tab.api.guid,
            user: this.authCS.gUser._id,
        };
        this.schDataItem.mode = EFormMode.EDIT;
        this.schDataItem.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
    }

    addDbMigration() {
        this.dbMDataItem.formData = undefined;
        this.dbMDataItem.mode = EFormMode.ADD;
        this.dbMDataItem.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
    }

    addProcessInitializer() {
        this.PIDataItem.formData = undefined;
        this.PIDataItem.mode = EFormMode.ADD;
        this.PIDataItem.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
    }

    addTokenGenerator(generatorType: ETokenGeneratorType = ETokenGeneratorType.DB_TOKEN_GENERATOR) {
        this.tokenGenDataItem.formData = <any>{ generatorType };
        this.tokenGenDataItem.mode = EFormMode.ADD;
        this.tokenGenDataItem.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
    }

    editTokenGenerator() {
        const apiAny: any = this.tab.api;
        if (!apiAny) return;

        // Prefer explicit fields the BE includes on every entry; fall back to composite id/guid parsing.
        let generatorId: string = apiAny.tokenGeneratorId;
        if (!generatorId) {
            const compositeId: string = apiAny._id || apiAny.id || '';
            const sepIndex = compositeId.lastIndexOf(':');
            generatorId = sepIndex > 0 ? compositeId.substring(0, sepIndex) : compositeId;
        }
        let generatorGuid: string = apiAny.tokenGeneratorGuid;
        if (!generatorGuid) {
            const compositeGuid: string = apiAny.guid || '';
            const sepGuid = compositeGuid.lastIndexOf(':');
            generatorGuid = sepGuid > 0 ? compositeGuid.substring(0, sepGuid) : compositeGuid;
        }
        const generatorType: ETokenGeneratorType = apiAny.generatorType || ETokenGeneratorType.DB_TOKEN_GENERATOR;

        this.tokenGenDataItem.formData = <any>{
            _id: generatorId,
            guid: generatorGuid,
            user: this.authCS.gUser._id,
            generatorType,
        };
        this.tokenGenDataItem.mode = EFormMode.EDIT;
        this.tokenGenDataItem.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
    }

    addUpdateTokenGenerator() {
        const generatorType: ETokenGeneratorType = (<any>this.tokenGenDataItem.formData)?.generatorType || ETokenGeneratorType.DB_TOKEN_GENERATOR;
        if (generatorType === ETokenGeneratorType.CUSTOM_TOKEN_GENERATOR) this.customTokenGeneratorFormC.showModal();
        else this.dbTokenGeneratorFormC.showModal();
    }

    addOrEditIDCHook(mode: EFormMode, formData: any, type: ETabEvents) {
        const hookFormData: IFormDataInstance<IApiHook> = this.tab.hookFormData;
        hookFormData.formData = formData;
        hookFormData.mode = mode;
        hookFormData.hookType = this.tab.insDbColHookType === 'pre' ? EHookType.PRE_REQUEST : EHookType.POST_REQUEST;
        this.events.emit(<any>{
            type,
            tab: this.tab,
            shouldLoadMonacoEditor: true,
            hookType: hookFormData.hookType,
        });
        this.showHookAddOrEditForm();
    }

    showHookAddOrEditForm() {
        const hookType = this.tab.insDbColHookType === 'pre' ? EHookType.PRE_REQUEST : EHookType.POST_REQUEST;
        $(`#idApiHookForm_${hookType}`).modal('show');
    }

    hideHookAddOrEditForm() {
        const hookType = this.tab.insDbColHookType === 'pre' ? EHookType.PRE_REQUEST : EHookType.POST_REQUEST;
        $(`#idApiHookForm_${hookType}`).modal('hide');
    }

    editDbMigration() {
        this.dbMDataItem.formData = <any>{
            _id: this.tab.id,
            guid: this.tab.api.guid,
            user: this.authCS.gUser._id,
        }; ;
        this.dbMDataItem.mode = EFormMode.EDIT;
        this.dbMDataItem.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
    }

    editProcessInitializer() {
        this.PIDataItem.formData = <any>{
            _id: this.tab.id,
            guid: this.tab.api.guid,
            user: this.authCS.gUser._id,
        };
        this.PIDataItem.mode = EFormMode.EDIT;
        this.PIDataItem.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
    }

    addUpdateCustomApis() {
        this.FunManFormC.showModal();
    }

    addUpdateScheduler() {
        this.schedulerManFormC.showModal();
    }

    addUpdateDbMigration() {
        this.databasesMigrationFormC.showModal();
    }

    addUpdateProcessInitializer() {
        this.processInitializersFormC.showModal();
    }

    testCode() {
        this.eventCenterS.apiList.testCurrentCode.emit(Math.random());
    }

    showInsertCodeModel(data?: boolean) {
        this.generalCS.messageReceivedFor = EMessageReceivedFor.All;
        this.insertCodeModalC.showModal(EComponentNames.ApiListC);
    }

    utilityClassModalClosedNew() {
        // this.reloadTypes();
    }

    viewError() {
        this.viewDockerfileModelC.showModal(this.generalS.stringify(this.dbmLastError), EMonacoLanguage.json);
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
        this.paneObserver?.disconnect();
    }

    protected readonly onabort = onabort;
}
