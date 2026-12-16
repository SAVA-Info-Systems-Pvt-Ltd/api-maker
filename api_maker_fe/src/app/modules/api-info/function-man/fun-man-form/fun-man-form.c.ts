import { Component, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { MonacoCS } from 'common/app/services/monaco-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { TabViewChangeEvent } from 'primeng/tabview';
import { ISubscription } from 'rxjs-compat/Subscription';
import { ICustomApi, ICustomApi_P } from 'src/app/interfaces/shared/models/ICustomApi';
import { IApiVersion } from 'src/app/interfaces/shared/models/IApiVersion';
import { FunctionS } from 'src/app/services/models/function.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { InsertCodeModalC } from '../../../../../../common/app/components/insert-code-modal/insert-code-modal.c';
import { MonacoEditorModalC } from '../../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.c';
import { QuillEditorC } from '../../../../../../common/app/components/quill-editor/quill-editor.c';
import { EMessageReceivedFor } from '../../../../../../common/app/enums/EMessageReceivedFor';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { EAPIAccessType } from '../../../../../assets/schema-types/types';
import { environment } from '../../../../../environments/environment';
import { EAPICategory } from '../../../../enums/shared/EAPICategory';
import { EMonacoLanguage } from '../../../../enums/shared/EMonacoLanguage';
import { EComponentNames } from '../../../../enums/shared/fe/EComponentNames';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { EDocsEventType, IDocsEventData, IEditorTypesLoadRequest } from '../../../../interfaces/shared/monaco-types/IEditorTypesLoadRequest';
import { InstanceS } from '../../../../services/models/instance.s';
import { EventCenterS } from '../../../../services/utils/event-center.s';
import { BASIC_INFO_LANGUAGE, BASIC_INFO_LOCKED_BY, CodeLanguagesS, DEFAULT_CODE_LANGUAGE, hooksNotIn, hooksOfVersions, INamedHook } from '../../../../services/utils/code-languages.s';
import { editor } from '../../../../../types/monaco/monaco';

import ICodeEditor = editor.ICodeEditor;
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';
import { EGitSyncType } from 'src/app/enums/shared/git/EGitSyncType';

@Component({
    selector: 'app-w-fun-man-form',
    templateUrl: './fun-man-form.c.html',
})
export class FunManFormC implements OnInit, OnDestroy {
    EGitSyncType = EGitSyncType;
    @Input() data: IFormDataInstance<ICustomApi>;

    loading = { form: false };
    EFormMode = EFormMode;
    subscriptions: ISubscription[] = [];
    EAPIAccessType = EAPIAccessType;

    // monaco editor variables
    editorFunctions: MonacoEditorProxy;
    editorFunctionsBasicInfo: MonacoEditorProxy;
    editorOptionsSchema: IStandaloneEditorConstructionOptions = {
        readOnly: false,
        language: 'typescript',
        contextmenu: true,
    };

    lastError: Error;
    editorOptionsMonacoEditorModal: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        language: 'json',
        contextmenu: true,
    };

    updateObj: ICustomApi;
    /** The language the code is written in. */
    codeLanguage = DEFAULT_CODE_LANGUAGE;
    /** The runtime which runs the code : empty for the one of the settings of the sandboxes. */
    codeRuntime = '';

    @ViewChild('QuillEditorC') QuillEditorC: QuillEditorC;
    userNoteHtml = `
    <span class="font-weight-bold text-success">Note:</span><br/>
    <span>Name might be used in code,<br/> so consider changing in code also.</span>
    `;

    BE_HOST_PORT = environment.BE_HOST_PORT;
    DOCS_HOST_PORT = environment.DOCS_HOST_PORT;
    shouldLoadMonacoEditor = false;
    @ViewChild('insertCodeModalC') insertCodeModalC: InsertCodeModalC;
    @ViewChild('monacoEditorModalC') viewDockerfileModelC: MonacoEditorModalC;

    constructor(private ns: NotificationCS,
                private functionS: FunctionS,
                public generalS: GeneralCS,
                public instanceS: InstanceS,
                public constantsS: ConstantsS,
                private authCS: AuthCS<IUser>,
                private monacoS: MonacoCS,
                private eventCenterS: EventCenterS,
                private codeLanguagesS: CodeLanguagesS,
                public generalCS: GeneralCS) {
    }

    /** The settings of the API (its Basic Info) are TypeScript, whatever its code is written in, and API Maker runs them itself : their tab shows TypeScript, locked, and no runtime. */
    readonly BASIC_INFO_LANGUAGE = BASIC_INFO_LANGUAGE;
    readonly BASIC_INFO_LOCKED_BY = BASIC_INFO_LOCKED_BY;
    /** The tab which is open : the picker of the header is the one of its editor (0 = Basic Info, the settings). */
    activeTab = 0;

    ngOnInit(): void {
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE || data.action === EFormAction.OPEN_FORM_IN_VIEW_MODE) {
                const userId = this.authCS.gUser._id;
                const guidPlusUser = `${this.data.formData.guid}:${userId}`;
                const res = await this.functionS.getById<ICustomApi>(guidPlusUser).toPromise();
                this.updateObj = res.data;
                this.codeLanguage = res.data?.codeLanguage || DEFAULT_CODE_LANGUAGE;
                this.codeRuntime = res.data?.codeRuntime || '';
                this.applyEditorLanguage().then();
                this.generalCS.setValueInEditor<FunManFormC>(this, 'editorFunctionsBasicInfo', res.data?.functionBasicInfo || '');
                this.generalCS.setValueInEditor<FunManFormC>(this, 'editorFunctions', res.data?.functionCode || '');
                this.generalCS.setValueInEditor<FunManFormC>(this, 'QuillEditorC', res.data?.apiDocs || '');

                const typesLoadRequest: IEditorTypesLoadRequest = {};
                if (this.updateObj.separateSandboxSettings?.enableSeparateSandboxForThis) {
                    typesLoadRequest.enableSeparateSandboxForThis = this.updateObj.separateSandboxSettings.enableSeparateSandboxForThis;
                    typesLoadRequest.allowAllPackagesOfAdmin = this.updateObj.separateSandboxSettings?.packages?.allowAllPackagesOfAdmin ?? false;
                }
                await this.monacoS.loadTypesInMonaco(this.BE_HOST_PORT, this.authCS.getUserId(), typesLoadRequest);
            } else if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE) {
                const res = <any>await this.instanceS.getDefaultContent(this.BE_HOST_PORT, EAPICategory.CUSTOM_API_JSON).toPromise();
                const resp = <any>await this.instanceS.getDefaultContent(this.BE_HOST_PORT, EAPICategory.CUSTOM_APIS).toPromise();

                this.generalCS.setValueInEditor<FunManFormC>(this, 'editorFunctionsBasicInfo', res.data);
                this.generalCS.setValueInEditor<FunManFormC>(this, 'editorFunctions', resp.data);

                setTimeout(() => {
                    this.QuillEditorC.quill.setContents([
                        { insert: '### API ' },
                        {
                            insert: 'Documentation',
                            attributes: { bold: true },
                        },
                        { insert: '\n' },
                    ]);
                }, 1000);

                this.updateObj = <ICustomApi>{};
                this.codeLanguage = DEFAULT_CODE_LANGUAGE;
                this.codeRuntime = '';
                this.applyEditorLanguage().then();
            }
        },
        ));
    }

    showModal() {
        this.lastError = undefined;
        this.shouldLoadMonacoEditor = true;
        setTimeout(() => {
            $('#idFunctionForm').modal('show');
        }, 100);
    }

    hideModal() {
        $('#idFunctionForm').modal('hide');
    }

    async save() {
        const formData: ICustomApi = <any>{};
        let fun: ICustomApi;

        if (this.data.formData && this.data.formData._id) {
            fun = <any>(await this.functionS.queryOne({
                find: <ICustomApi_P>{
                    guid: this.data.formData.guid,
                    user: this.authCS.gUser._id,
                },
            }));
        } else fun = <any>{};

        const active: IApiVersion = _.find(fun.versions || [], { isActive: true });
        if (active) active.apiCodeStr = this.editorFunctions.getValue();

        let saveMe: ICustomApi = Object.assign({}, fun, formData);
        saveMe.user = <any>this.authCS.getUserId();
        saveMe.functionCode = this.editorFunctions.getValue();
        saveMe.codeLanguage = this.codeLanguage;
        // No runtime is said with `null` : a save keeps what it does not send.
        saveMe.codeRuntime = this.codeRuntime || null;
        saveMe.functionBasicInfo = this.editorFunctionsBasicInfo.getValue();
        saveMe.apiDocs = this.QuillEditorC.getValue();
        for (const v of saveMe?.versions || []) v.version = v.version.toString();
        saveMe = Object.assign({}, this.updateObj || {}, saveMe);
        // The Basic Info names neither a language nor a runtime : an API saved when it could keeps none of them.
        delete (<any>saveMe).settingsLanguage;
        delete (<any>saveMe).settingsRuntime;

        try {
            this.loading.form = true;
            this.lastError = undefined;

            let res;
            if (this.data.mode === EFormMode.ADD) res = await this.functionS.post<ICustomApi>(saveMe).toPromise();
            else if (this.data.mode === EFormMode.EDIT) res = await this.functionS.replace<ICustomApi>(saveMe._id, saveMe, { select: IModelBaseProps._id }).toPromise();

            if (this.data.mode === EFormMode.ADD) this.ns.showSuccess(this.constantsS.functions.addSuccess);
            else this.ns.showSuccess(this.constantsS.functions.editSuccess);
            this.data.eventChannel.emit({
                action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
            });
            this.eventCenterS.customApiSavedAndUpdate.next(true);
            this.loading.form = false;
        } catch (e) {
            this.ns.showErrorMessageFromErrorObject(e);
            this.loading.form = false;
            this.lastError = e.error;
        }
    }

    selectedTabTitle: string;

    tabSelected(event: TabViewChangeEvent) {
        this.selectedTabTitle = ((<any>event.originalEvent).originalTarget || (<any>event.originalEvent).currentTarget).text;
        this.activeTab = event.index;
    }

    setMessageReceiver() {
        if (this.selectedTabTitle === undefined || this.selectedTabTitle === 'Basic Info') {
            this.generalCS.messageReceivedFor = EMessageReceivedFor.Settings;
        } else {
            this.generalCS.messageReceivedFor = EMessageReceivedFor.All;
        }
    }

    showInsertCodeModel() {
        this.setMessageReceiver();
        this.insertCodeModalC.showModal(EComponentNames.FunManFormC);
    }

    async editorGenerated(editor) {
        this.editorFunctions = editor;
        await this.applyEditorLanguage();
        await this.monacoS.loadSchemaEditorSettings(this.BE_HOST_PORT, this.authCS.getUserId(), null);
        this.monacoS.addSaveCodeKeyBinding(editor, (ed: ICodeEditor) => {
            if (this.data.mode !== EFormMode.VIEW) this.save();
        });
        this.monacoS.addInsertCodeKeyBinding(editor, (ed: ICodeEditor) => {
            if (this.data.mode !== EFormMode.VIEW) {
                this.setMessageReceiver();
                this.insertCodeModalC.showModal(EComponentNames.FunManFormC);
            }
        });
        this.subscriptions.push(this.generalS.messageReceived.subscribe((eventData: IDocsEventData) => {
            if (eventData.type && eventData.type === EDocsEventType.TEXT_COPIED && this.selectedTabTitle === 'Code' && eventData.componentName === EComponentNames.FunManFormC) {
                this.monacoS.insertAtCursor(editor, eventData.selectedText);
                this.insertCodeModalC.hideModal();
            }
        }));
    }

    async editorGeneratedBasicInfo(editor) {
        this.editorFunctionsBasicInfo = editor;
        // The editor holds settings (`typesFor="settings"`) : it asks for its own types, the ones of what settings find.
        this.monacoS.addSaveCodeKeyBinding(editor, (ed: ICodeEditor) => {
            if (this.data.mode !== EFormMode.VIEW) this.save();
        });
        this.monacoS.addInsertCodeKeyBinding(editor, (ed: ICodeEditor) => {
            if (this.data.mode !== EFormMode.VIEW) {
                this.setMessageReceiver();
                this.insertCodeModalC.showModal(EComponentNames.FunManFormC);
            }
        });
        this.subscriptions.push(this.generalS.messageReceived.subscribe((eventData: IDocsEventData) => {
            if (eventData.type && eventData.type === EDocsEventType.TEXT_COPIED && eventData.componentName === EComponentNames.FunManFormC && (this.selectedTabTitle === undefined || this.selectedTabTitle === 'Basic Info')) {
                this.monacoS.insertAtCursor(editor, eventData.selectedText);
                this.insertCodeModalC.hideModal();
            }
        }));
    }

    // pathBlur(event) {
    //     const pathValue: string = (event?.target?.value || '').trim();
    //     if (pathValue && !pathValue.startsWith('/')) this.form.get('path').setValue('/' + pathValue);
    //     else this.form.get('path').setValue(pathValue); // trim and set value again.
    // }

    /**
     * The hooks of the API which are not written in a language on a runtime : the code of an API and all its hooks
     * are one language on one runtime (they run in one sandbox, for one request), so they stand in the way of the
     * code changing to them.
     */
    private hooksNotIn(language: string, runtime: string): INamedHook[] {
        return hooksNotIn(hooksOfVersions(this.updateObj?.versions), language, runtime);
    }

    /**
     * Another language : the editor speaks it, and the code starts from its template when nothing was written. An
     * API which has hooks in the language it would leave keeps its language.
     */
    async languageChanged(language: string) {
        const runtime = await this.codeLanguagesS.runtimeAfter(this.codeLanguage, language, this.codeRuntime);
        const hooks = this.hooksNotIn(language, runtime);
        if (hooks.length) {
            this.codeLanguagesS.refuseOtherLanguage(language, runtime, hooks);
            return;
        }
        const code = this.editorFunctions?.getValue() || '';
        const next = await this.codeLanguagesS.codeFor(language, code, to => this.codeLanguagesS.defaultCode(EAPICategory.CUSTOM_APIS, to));
        this.codeRuntime = runtime;
        this.codeLanguage = language;
        if (this.updateObj) this.updateObj.codeLanguage = language;
        await this.applyEditorLanguage();
        if (next !== null) this.editorFunctions?.setValue(next);
    }

    /** Another runtime : the hooks of the API run on it too, so they have to name it as the code does. */
    runtimeChanged(runtime: string) {
        const hooks = this.hooksNotIn(this.codeLanguage, runtime || '');
        if (hooks.length) {
            this.codeLanguagesS.refuseOtherLanguage(this.codeLanguage, runtime || '', hooks);
            return;
        }
        this.codeRuntime = runtime || '';
        if (this.updateObjOfCode()) this.updateObjOfCode().codeRuntime = this.codeRuntime || null;
    }

    /** How many hooks the API has : they are written in the language of its code. */
    get hookCount(): number {
        return hooksOfVersions(this.updateObj?.versions).length;
    }

    /** What the form edits, when it keeps it : it names the runtime too. */
    private updateObjOfCode(): any {
        return (<any>this).updateObj;
    }

    /** The code editor in the language of the code. */
    async applyEditorLanguage() {
        const info = await this.codeLanguagesS.of(this.codeLanguage).catch(() => undefined);
        if (this.editorFunctions && info) this.monacoS.setLanguage(this.editorFunctions, info.editor);
    }

    viewError() {
        this.viewDockerfileModelC.showModal(this.generalS.stringify(this.lastError), EMonacoLanguage.json);
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
        this.eventCenterS.customApiSavedAndUpdate.next(false);
    }
}
