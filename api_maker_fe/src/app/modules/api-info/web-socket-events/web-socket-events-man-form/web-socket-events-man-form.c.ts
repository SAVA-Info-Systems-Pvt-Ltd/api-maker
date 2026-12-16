import { ChangeDetectorRef, Component, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { CodeLanguageBinding, CodeLanguagesS } from '../../../../services/utils/code-languages.s';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { EAPICategory } from 'common/app/enums/shared/EAPICategory';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { NameGeneratorS } from 'src/app/services/utils/name-generator.s';
import { InsertCodeModalC } from '../../../../../../common/app/components/insert-code-modal/insert-code-modal.c';
import { EMessageReceivedFor } from '../../../../../../common/app/enums/EMessageReceivedFor';
import { EQueryParam } from '../../../../../../common/app/enums/EQueryParam';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { MonacoCS } from '../../../../../../common/app/services/monaco-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IModelBaseProps, ISchedulerProps, IWebSocketEventsProps } from '../../../../../assets/schema-types/InterfaceProps';
import { environment } from '../../../../../environments/environment';
import { EComponentNames } from '../../../../enums/shared/fe/EComponentNames';
import { INameGeneratorPart } from '../../../../interfaces/shared/INameGeneratorPart';
import { IPrimeNGTreeBaseItem } from '../../../../interfaces/shared/plugins/primeng/IPrimeNGTreeBaseItem';
import { IAuthProvider, IAuthProvider_P } from '../../../../interfaces/shared/models/IAuthProvider';
import { IInstance } from '../../../../interfaces/shared/models/IInstance';
import { IApiVersion } from '../../../../interfaces/shared/models/IApiVersion';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { IWebSocketEvents, IWebSocketEvents_P } from '../../../../interfaces/shared/models/IWebSocketEvents';
import { EDocsEventType, IDocsEventData } from '../../../../interfaces/shared/monaco-types/IEditorTypesLoadRequest';
import { DBTokenGeneratorS } from '../../../../services/models/db-token-generator.s';
import { InstanceS } from '../../../../services/models/instance.s';
import { WebSocketEventsS } from '../../../../services/models/web-socket-events.s';
import { WebSocketEventsFormSecondC } from '../web-socket-events-form-second/web-socket-events-form-second.c';
import { editor } from '../../../../../types/monaco/monaco';

import ICodeEditor = editor.ICodeEditor;
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';
import { EGitSyncType } from 'src/app/enums/shared/git/EGitSyncType';

@Component({
    selector: 'app-web-socket-events-man-form',
    templateUrl: './web-socket-events-man-form.c.html',
    // PrimeNG keeps the select label on a single clipped line, which ends every selection of more than one or two
    // providers in an ellipsis. Here it wraps instead, so the user always sees every provider they selected.
    // The panel itself is styled globally in primeng-theme-overrides.scss, it is appendTo="body".
    styles: [`
        /* Same resting height as .form-control-sm (1.5em + 0.5rem + 2px at 0.875rem), so this control
           lines up with the plain inputs and the dropdowns around it. It still grows when chips wrap. */
        :host ::ng-deep .ws-auth-provider-select {
            align-items: center;
            font-size: 0.875rem;
            min-height: calc(1.5em + 0.5rem + 2px);
        }

        /* Centered on the control's own height — top:50% alone leans high once the chips wrap. */
        :host ::ng-deep .ws-auth-provider-select .p-treeselect-clear-icon {
            top: 50%;
            margin-top: 0;
            transform: translateY(-50%);
        }

        :host ::ng-deep .ws-auth-provider-select .p-treeselect-label-container { overflow: visible; }

        :host ::ng-deep .ws-auth-provider-select .p-treeselect-label {
            display: flex;
            flex-wrap: wrap;
            align-items: center;
            gap: 0.3rem;
            padding: 0.15rem 0.5rem;
            line-height: 1.5;
            white-space: normal;
            overflow: visible;
            text-overflow: clip;
        }

        /* Chip per selected provider, readable on both themes and clearly a "token" rather than plain text.
           Kept under 21px tall so a single row does not push the control past the .form-control-sm height. */
        :host ::ng-deep .ws-auth-provider-chip {
            display: inline-flex;
            align-items: center;
            gap: 0.35rem;
            padding: 0 0.55rem;
            border-radius: 1rem;
            font-size: 0.8125rem;
            line-height: 1.35;
            color: var(--brand-secondary, var(--am-blue-66));
            background: rgba(var(--am-blue-66-rgb), .12);
            border: 1px solid rgba(var(--am-blue-66-rgb), .35);
        }

        :host ::ng-deep .ws-auth-provider-chip .ws-auth-provider-chip-type {
            font-size: 0.6875rem;
            letter-spacing: 0.03em;
            opacity: 0.65;
        }
    `],
})
export class WebSocketEventsManFormC implements OnInit, OnDestroy {
    EGitSyncType = EGitSyncType;
    @Input() data: IFormDataInstance<IWebSocketEvents>;
    EFormMode = EFormMode;
    form: FormGroup;
    subscriptions: ISubscription[] = [];
    loading = { form: false };
    EAPICategory = EAPICategory;

    authProviders: IAuthProvider[] = [];
    /** Flat list of the auth providers above, in the node shape the multi select works with. */
    authProviderNodes: IPrimeNGTreeBaseItem[] = [];

    /** Url params the second form resolves its dropdowns from. They are seeded per record on every open of the form. */
    private static readonly API_TARGET_PARAMS = [
        EQueryParam.at_category, EQueryParam.at_instance, EQueryParam.at_database,
        EQueryParam.at_collection, EQueryParam.at_api,
    ];

    private authProvidersLoaded: Promise<void>;
    private pendingFormLoad: Promise<void>;

    reqActiveIndex = 0;
    tabIndexReq = {
        Basic: 0,
        Code: 1,
        Intervals: 2,
    };

    BE_HOST_PORT = environment.BE_HOST_PORT;
    DOCS_HOST_PORT = environment.DOCS_HOST_PORT;
    shouldLoadMonacoEditor = false;

    // monaco editor variables
    editorWSNotifications: MonacoEditorProxy;
    editorOptionsSchedulers: IStandaloneEditorConstructionOptions = {
        readOnly: false,
        language: 'typescript',
        contextmenu: true,
    };

    @ViewChild('webSocketEventsFormSecondC') wsFormSecondC: WebSocketEventsFormSecondC;
    @ViewChild('insertCodeModalC') insertCodeModalC: InsertCodeModalC;

    constructor(
        private fb: FormBuilder,
        private generalCS: GeneralCS,
        private webSocketEventsS: WebSocketEventsS,
        private ns: NotificationCS,
        public constantsS: ConstantsS,
        private authCS: AuthCS<IUser>,
        private monacoS: MonacoCS,
        public instanceS: InstanceS,
        private navigationCS: NavigationCS,
        private nameGeneratorS: NameGeneratorS,
        private dbTokenGeneratorS: DBTokenGeneratorS,
        private codeLanguagesS: CodeLanguagesS,
        public cd: ChangeDetectorRef) {
        this.code = this.codeLanguagesS.bind({
            editor: () => this.editorWSNotifications,
            category: EAPICategory.WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE,
            changed: () => this.cd.detectChanges(),
        });
    }

    /** The language the code of the event is written in, and the runtime which runs it. */
    code: CodeLanguageBinding;

    ngOnInit(): void {
        this.createForm();
        this.authProvidersLoaded = this.loadAuthProviders();
        this.subscriptions.push(this.data.eventChannel.subscribe((data: IEventData) => {
            if (!data) return;
            if (data.action !== EFormAction.OPEN_FORM_IN_EDIT_MODE
                && data.action !== EFormAction.OPEN_FORM_IN_VIEW_MODE
                && data.action !== EFormAction.OPEN_FORM_IN_ADD_MODE) return;
            // Assigned synchronously, showModal() runs right after this emit and waits on it before it lets the
            // second form load its dropdowns, otherwise that cascade races the url params of the record being opened.
            this.pendingFormLoad = this.openForm(data.action).catch((e) => {
                this.ns.showErrorFromResponse(e.error || e, 'Unable to open websocket event.');
            });
        }));
    }

    /**
     * Fills the form for the requested mode. Everything the second form needs (the at_* url params) is written here,
     * before showModal() triggers the dropdown cascade.
     */
    private async openForm(action: EFormAction) {
        this.form.enable();
        this.form.reset();
        // Options must be in place before the selection is written, the multi select resolves the given nodes
        // against its (still empty) options list.
        await this.authProvidersLoaded;
        this.setSelectedAuthProviders([]); // form.reset() leaves the nodes of the previously opened record ticked.

        if (action === EFormAction.OPEN_FORM_IN_ADD_MODE) {
            const cleared: { [key: string]: string } = {};
            for (const param of WebSocketEventsManFormC.API_TARGET_PARAMS) cleared[param] = null;
            await this.navigationCS.setQueryParams(cleared); // add mode must not inherit the target of the last edited record.
            const resp = <any>await this.instanceS.getDefaultContent(this.BE_HOST_PORT, EAPICategory.WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE).toPromise();
            this.generalCS.setValueInEditor<WebSocketEventsManFormC>(this, 'editorWSNotifications', resp.data);
            await this.code.load();
            return;
        }

        if (!this.data.formData) return;
        const res = await this.webSocketEventsS.getById<IWebSocketEvents>(this.data.formData._id).toPromise();
        await this.editModelLoadData(res.data);
        this.form.patchValue(res.data);
        // patchValue put the saved provider names in the control, the multi select needs its own nodes instead.
        this.setSelectedAuthProviders(res.data.authProviders);
        if (action === EFormAction.OPEN_FORM_IN_VIEW_MODE) this.form.disable();
        this.cd.detectChanges();
    }

    createForm() {
        this.form = this.fb.group(<IWebSocketEvents_P>{
            name: <any>[null, [Validators.required]],
            // The multi select works with nodes, so this control holds the selected nodes and not the provider names.
            authProviders: <any>[null, [Validators.required]],
            runOnNativeProcess: <any>[false, []],
        });
    }

    /**
     * Auth providers the user can pick from. A client can register for this event with the token of any one of the
     * selected ones, so the list is limited to the active auth providers of the logged in user.
     */
    async loadAuthProviders() {
        try {
            const res = await this.dbTokenGeneratorS.query<IAuthProvider[]>({
                find: <IAuthProvider_P>{
                    user: <any>this.authCS.getUserId(),
                    active: true,
                },
                select: <any>{
                    name: 1,
                    generatorType: 1,
                    // The language and the runtime of its code : the picker shows them.
                    codeLanguage: 1,
                    codeRuntime: 1,
                },
            }).toPromise();
            this.authProviders = _.sortBy(res?.data || [], o => (o.name || '').toLowerCase());
        } catch (e) {
            this.authProviders = [];
        }
        this.authProviderNodes = this.buildAuthProviderNodes();
        this.cd.detectChanges();
    }

    /** One node per auth provider. The list is flat, the token generator type is shown on the node itself. */
    private buildAuthProviderNodes(): IPrimeNGTreeBaseItem[] {
        return this.authProviders.map(provider => <IPrimeNGTreeBaseItem><any>{
            key: provider.name,
            label: provider.name,
            data: provider,
            children: [],
        });
    }

    /** The control holds nodes, the event stores the provider names. */
    private getSelectedAuthProviderNames(): string[] {
        const selected: IPrimeNGTreeBaseItem[] = this.form.get(IWebSocketEventsProps.authProviders).value || [];
        return selected.filter(node => !!node?.data).map(node => (<IAuthProvider>node.data).name);
    }

    /** Writes the saved provider names into the multi select, which works with nodes instead of names. */
    private setSelectedAuthProviders(names: string[]) {
        const selectedNames = names || [];
        const selection = this.authProviderNodes.filter(node => selectedNames.indexOf(node.key) >= 0);
        this.form.get(IWebSocketEventsProps.authProviders).setValue(selection.length ? selection : null);
    }

    /**
     * Fills default value of name in add mode, based on the selected api of the tab.
     * User can change it, we only give a starting value. It is not filled in edit mode to not break existing git folder.
     */
    async generateDefaultName() {
        if (this.data.mode !== EFormMode.ADD) return;
        if (!this.wsFormSecondC?.tab?.apiCategory) return;

        const tab = this.wsFormSecondC.tab;
        const category = tab.apiCategory.id;
        let parts: INameGeneratorPart[] = [];

        if (category === EAPICategory.INSTANCES) {
            parts = this.nameGeneratorS.getInstanceParts((<IInstance>tab.instance)?.name, tab.database?.db, tab.collection?.name, tab.api?.name);
        } else if (category === EAPICategory.CUSTOM_APIS) {
            parts = [tab.api?.customApiName];
        } else if (category === EAPICategory.SYSTEM_APIS) {
            parts = [tab.api?.systemApiId];
        } else return; // WEB_SOCKET_EVENT name is given by user, it is a path like "level1/level2/name".

        const existingEvents: IWebSocketEvents[] = (await this.webSocketEventsS.query<IWebSocketEvents[]>({
            find: <IWebSocketEvents_P>{ user: <any>this.authCS.getUserId() },
            select: <any>{ name: 1 },
        }).toPromise())?.data || [];
        const existingNames = existingEvents.map(o => o.name);

        const generatedName = this.nameGeneratorS.generate(parts, existingNames);
        if (generatedName) this.form.get(IWebSocketEventsProps.name).setValue(generatedName);
    }

    showInsertCodeModel() {
        this.generalCS.messageReceivedFor = EMessageReceivedFor.All;
        this.insertCodeModalC.showModal(EComponentNames.WebSocketFormC);
    }

    async showModal() {
        this.shouldLoadMonacoEditor = true;
        $('#idWebSocketEventsForm').modal('show');
        this.cd.detectChanges(); // renders the second form, so its ViewChild is available below.
        await this.pendingFormLoad; // url params of the record are written by now.
        await this.wsFormSecondC?.loadApiCategories();
        this.cd.detectChanges();
    }

    hideModal() {
        $('#idWebSocketEventsForm').modal('hide');
    }

    async editModelLoadData(dataItem: IWebSocketEvents_P) {
        // Written as one navigation and always as a full set, so nothing of the previously opened record survives
        // and the second form sees a complete, consistent selection when its cascade runs.
        const params: { [key: string]: string } = {};
        for (const param of WebSocketEventsManFormC.API_TARGET_PARAMS) params[param] = null;
        params[EQueryParam.at_category] = dataItem.apiCategory;
        if (dataItem.apiCategory === EAPICategory.SYSTEM_APIS) {
            params[EQueryParam.at_api] = dataItem.systemApiName;
        } else if (dataItem.apiCategory === EAPICategory.CUSTOM_APIS) {
            params[EQueryParam.at_api] = dataItem.customApiName;
        } else if (dataItem.apiCategory === EAPICategory.INSTANCES) {
            params[EQueryParam.at_instance] = dataItem.instanceName;
            params[EQueryParam.at_database] = dataItem.databaseName;
            params[EQueryParam.at_collection] = dataItem.collectionName;
            params[EQueryParam.at_api] = dataItem.instanceApiName;
        }
        await this.navigationCS.setQueryParams(params);

        if (!dataItem.canUserConnectViaWSCode) {
            const activeVersion = _.find(dataItem.versions, { isActive: true });
            if (activeVersion) dataItem.canUserConnectViaWSCode = activeVersion.apiCodeStr;
        }
        this.generalCS.setValueInEditor<WebSocketEventsManFormC>(this, 'editorWSNotifications', dataItem.canUserConnectViaWSCode || '');
        await this.code.load(dataItem);
    }

    async save() {
        try {
            this.loading.form = true;
            const formData: IWebSocketEvents = this.form.getRawValue();
            let webSocketEventDB: IWebSocketEvents;

            formData.authProviders = this.getSelectedAuthProviderNames(); // the control holds nodes, not names.
            formData.user = this.authCS.getUserId();
            formData.apiCategory = this.wsFormSecondC.tab.apiCategory.id;

            if (this.data.formData && this.data.formData._id) webSocketEventDB = <any>(await this.webSocketEventsS.getById(this.data.formData._id).toPromise()).data;
            else webSocketEventDB = <any>{};

            const active: IApiVersion = _.find(webSocketEventDB.versions || [], { isActive: true });
            if (active) active.apiCodeStr = this.editorWSNotifications.getValue();

            const saveMe: IWebSocketEvents = Object.assign({}, webSocketEventDB, formData);
            saveMe.user = <any>this.authCS.getUserId();
            saveMe.canUserConnectViaWSCode = this.editorWSNotifications.getValue();
            this.code.save(saveMe);
            for (const v of saveMe?.versions || []) v.version = v.version.toString();

            if (!saveMe.name) {
                this.loading.form = false;
                return this.ns.showError('Please provide websocket events name.');
            } // name is the folder name in git for every category.
            if (!saveMe.authProviders?.length) {
                this.loading.form = false;
                return this.ns.showError('Please select at least one auth provider for this websocket event.');
            } // client can register for this event only with the token of one of these auth providers.
            if (saveMe.apiCategory === EAPICategory.CUSTOM_APIS) saveMe.customApiName = this.wsFormSecondC.tab.api.customApiName;
            if (saveMe.apiCategory === EAPICategory.SYSTEM_APIS) saveMe.systemApiName = this.wsFormSecondC.tab.api.systemApiId;
            if (saveMe.apiCategory === EAPICategory.INSTANCES) {
                saveMe.instanceName = (<IInstance>this.wsFormSecondC.tab.instance).name;
                saveMe.databaseName = this.wsFormSecondC.tab.database.db;
                saveMe.collectionName = this.wsFormSecondC.tab.collection.name;
                saveMe.instanceApiName = this.wsFormSecondC.tab.api.id;
            }
            let res;
            if (this.data.mode === EFormMode.ADD) res = await this.webSocketEventsS.post<IWebSocketEvents>(saveMe).toPromise();
            else if (this.data.mode === EFormMode.EDIT) res = await this.webSocketEventsS.put<IWebSocketEvents>(this.data.formData._id, saveMe, { select: IModelBaseProps._id }).toPromise();

            if (res) {
                if (this.data.mode === EFormMode.ADD) this.ns.showSuccess(this.constantsS.webSocketEvents.addSuccess);
                else this.ns.showSuccess(this.constantsS.webSocketEvents.editSuccess);
                this.data.eventChannel.emit({
                    action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
                });
            }
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save websocket event.');
        }
        this.cd.detectChanges();
    }

    async editorGenerated(editor) {
        this.editorWSNotifications = editor;
        this.code.applyEditor().then();
        await this.monacoS.loadSchemaEditorSettings(this.BE_HOST_PORT, this.authCS.getUserId(), null);
        this.monacoS.addSaveCodeKeyBinding(editor, (ed: ICodeEditor) => {
            if (this.form.valid) this.save();
        });
        this.monacoS.addInsertCodeKeyBinding(editor, (ed: ICodeEditor) => {
            this.generalCS.messageReceivedFor = EMessageReceivedFor.All;
            if (this.data.mode !== EFormMode.VIEW) this.insertCodeModalC.showModal(EComponentNames.WebSocketFormC);
        });
        this.subscriptions.push(this.generalCS.messageReceived.subscribe((eventData: IDocsEventData) => {
            if (eventData.type && eventData.type === EDocsEventType.TEXT_COPIED && eventData.componentName === EComponentNames.WebSocketFormC) {
                this.monacoS.insertAtCursor(editor, eventData.selectedText);
                this.insertCodeModalC.hideModal();
            }
        }));
    }

    ngOnDestroy(): void {
        this.generalCS.unsubscribe(this.subscriptions);
    }

    protected readonly ISchedulerProps = ISchedulerProps;
}
