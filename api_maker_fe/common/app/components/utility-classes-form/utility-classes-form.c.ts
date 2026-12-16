import { ChangeDetectionStrategy, ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit, Output, TemplateRef, ViewChild } from '@angular/core';
import { FormBuilder, FormGroup } from '@angular/forms';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { debounceTime } from 'rxjs/operators';
import { EFormAction } from '../../enums/EFormAction';
import { EFormMode } from '../../enums/EFormMode';
import { EMessageReceivedFor } from '../../enums/EMessageReceivedFor';
import { IEventData, IFormDataInstance } from '../../enums/IFormDataInstance';
import { EAPICategory } from '../../enums/shared/EAPICategory';
import { EMonacoLanguage } from '../../enums/shared/EMonacoLanguage';
import { EPanelState } from '../../enums/shared/EPanelState';
import { IApiVersion } from '../../interfaces/shared/models/IApiVersion';
import { IUser } from '../../interfaces/shared/models/IUser';
import { IUtilityClasses } from '../../interfaces/shared/models/IUtilityClasses';
import { EDocsEventType, IDocsEventData, IEditorTypesLoadRequest } from '../../interfaces/shared/monaco-types/IEditorTypesLoadRequest';
import { IAPIListTab } from '../../interfaces/shared/pages/api-list/IAPIListTab';
import { AuthCS } from '../../services/auth-c.s';
import { ConstantsCS } from '../../services/constants-c.s';
import { EventCenterCS } from '../../services/event-center-c.s';
import { FEStoreCS } from '../../services/fe-store-c.s';
import { MonacoCS } from '../../services/monaco-c.s';
import { InsertCodeModalC } from '../insert-code-modal/insert-code-modal.c';
import { MonacoEditorModalC } from '../monaco-editor-modal/monaco-editor-modal.c';
import { VersionManWC } from '../version-man-w/version-man-w.c';
import { EComponentNames } from '../../enums/shared/fe/EComponentNames';
import { EGitSyncType } from '../../../../src/app/enums/shared/git/EGitSyncType';
import { LocalClientSyncUtilsS } from '../../../../src/app/services/utils/local-client-sync-utils.s';
import { WebSocketClientCS } from '../../services/web-socket-client-c.s';
import { ISupportedAPI } from '../../../../src/app/interfaces/shared/pages/api-list/ISupportedAPI';
import { editor } from '../../../../src/types/monaco/monaco';
import ICodeEditor = editor.ICodeEditor;
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { MonacoEditorProxy } from '../../interfaces/shared/MonacoEditorProxy';
import { MonacoEditorC } from '../monaco-editor/monaco-editor.c';
import { CodeLanguagesS, DEFAULT_CODE_LANGUAGE } from '../../../../src/app/services/utils/code-languages.s';

@Component({
    selector: 'app-utility-classes-form',
    templateUrl: './utility-classes-form.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
    styles: [`
        .height-modal { height: calc(100vh - 155px); }
        .height-page { height: calc(100vh - 144px); }
        /* The page : the tabs of the classes open are the header, the actions of the class on their right. */
        .card-header.uc-tabs-header { display: flex; align-items: stretch; padding: 0; font-weight: 400; overflow: hidden; }
        .uc-spacer { flex: 1 1 auto; min-width: 8px; }
        .uc-tab-tools { flex: 0 0 auto; display: flex; align-items: center; gap: 14px; padding: 0 14px 0 6px; white-space: nowrap; }
        .uc-tab-tools > .uc-tool { display: inline-flex; align-items: center; cursor: pointer; }
        .uc-tab-tools > app-git-history-btn { display: inline-flex; align-items: center; }
        /* The dialog : its round close sits in the corner, over the end of this header ; the actions stop before it. */
        .card-header.uc-under-close { padding-right: 3rem; }
        .uc-path { max-width: 280px; overflow: hidden; text-overflow: ellipsis; font-family: var(--uc-mono, monospace); font-size: 11px; color: var(--content-tertiary); }
    `],
})
export class UtilityClassesFormC implements OnInit, OnDestroy {
    EGitSyncType = EGitSyncType;
    @Input('modalId') modalId: string;
    @Input() projectType: string;
    @Input('hostAndPort') hostAndPort: string;
    @Input('docsHostAndPort') docsHostAndPort: string;
    @Input() loading;
    @Input() data: IFormDataInstance<IUtilityClasses>;
    @Input() editorOptionsVersions: IStandaloneEditorConstructionOptions;
    /** The page : the tabs of the classes open, shown as the header instead of the title. */
    @Input() tabsTemplate: TemplateRef<any>;
    @Output('saveVersionCode') saveVersionCodeEvent = new EventEmitter<{ tabTemp: IAPIListTab; savingHook?: boolean; }>();

    editorUtilityClass: MonacoEditorProxy;

    EFormMode = EFormMode;
    form: FormGroup;
    subscriptions: ISubscription[] = [];

    formData: IEventData;
    IEventData = EFormAction;
    id: string;
    codeVersions?: IApiVersion[];
    versionModalId = 'idVersionUtilityClassForm';

    editorOptionsMonacoEditorModal: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        language: 'json',
        contextmenu: true,
    };

    selectedRows: string[] = [];

    tab: IAPIListTab; // This tab will be replaced in case of modal.
    @ViewChild('insertCodeModalC') insertCodeModalC: InsertCodeModalC;
    @ViewChild('monacoEditorModalC') viewDockerfileModelC: MonacoEditorModalC;
    @ViewChild('versionManWC') versionManWC: VersionManWC;
    @ViewChild('utilitySchemaEditorC') utilitySchemaEditorC: MonacoEditorC;
    monacoDecorations = [];
    layout: any; // UtilityClassesLayoutC // do not assign layout type, it will break cloud project build.
    callFromList: any = '';
    heightClass = ''; // height-modal | height-page
    selectedUtilityObject: IUtilityClasses = <any>{};
    private pendingTypesLoadRequest: IEditorTypesLoadRequest = null;

    constructor(
        private fb: FormBuilder,
        public cd: ChangeDetectorRef,
        private ns: NotificationCS,
        public generalS: GeneralCS,
        public constantsCS: ConstantsCS,
        private authCS: AuthCS<IUser>,
        public eventCenterCS: EventCenterCS,
        public localClientSyncUtilsS: LocalClientSyncUtilsS,
        public webSocketClientCS: WebSocketClientCS,
        public feStoreCS: FEStoreCS,
        private monacoCS: MonacoCS,
        public generalCS: GeneralCS,
        private monacoS: MonacoCS,
        private codeLanguagesS: CodeLanguagesS,
    ) {
    }

    ngOnInit() {
    }

    /** The label of the language of the class which is open, when it is no TypeScript : `Python`, `C#`. */
    languageLabel = '';

    /** The editor speaks the language of the class which is open. */
    private async applyLanguage(utilityClass: IUtilityClasses) {
        const language = (utilityClass?.codeLanguage || DEFAULT_CODE_LANGUAGE).toLowerCase();
        const info = this.projectType === 'AM' ? await this.codeLanguagesS.of(language).catch(() => undefined) : undefined;
        this.languageLabel = info && language !== DEFAULT_CODE_LANGUAGE ? info.label : '';
        if (this.editorUtilityClass) this.monacoS.setLanguage(this.editorUtilityClass, info?.editor || DEFAULT_CODE_LANGUAGE);
        this.cd.detectChanges();
    }

    private getTypesLoadRequest(): IEditorTypesLoadRequest {
        return {};
    }

    private async loadTypesForCurrentUtility() {
        this.pendingTypesLoadRequest = this.getTypesLoadRequest();
        if (!this.editorUtilityClass) return;
        // Re-register this editor's iframe as the active channel.
        // On pages with multiple schema editors (e.g. api-list + utility modal)
        // another editor may have overwritten the singleton after we first registered.
        this.utilitySchemaEditorC?.activateAsTypescriptChannel();
        await this.monacoCS.loadSchemaEditorSettings(this.hostAndPort, this.authCS.getUserId(), this.pendingTypesLoadRequest);
        // The types are the ones of TypeScript, and loading them leaves the editor in TypeScript : it speaks the language of the class which is open.
        await this.applyLanguage(this.selectedUtilityObject);
    }

    async init() {
        this.subscriptions.push(this.eventCenterCS.utilityClasses.detectChangesForm.pipe(debounceTime(100)).subscribe(async (data: IUtilityClasses) => {
            this.cd.detectChanges();
        }));

        // Revert
        this.subscriptions.push(this.eventCenterCS.utilityClasses.revertUtilityRow.subscribe(async (data: any) => {
            if (!data) return;
            this.formData = data;
            const res = <any>(await this.feStoreCS.getByIdUtilityClasses(this.hostAndPort, data._id).toPromise()).data;
            setTimeout(async () => {
                this.eventCenterCS.utilityClasses.name = res.name;
                this.codeVersions = res.versions;
                const activeVersion = _.find(res.versions, { isActive: true });

                if (this.editorUtilityClass) {
                    this.monacoCS.clearEditorDecorations(this.editorUtilityClass, this.monacoDecorations);
                    this.editorUtilityClass.setValue(activeVersion?.apiCodeStr || '');
                    if (data.tab) {
                        this.monacoCS.highlightErrorInMonacoEditor(this.editorUtilityClass, data.tab, this.data.formData.name, this.monacoDecorations);
                    }
                }
                this.loadVersionDataAndCreateTabObject(activeVersion);
                this.tab.api.id = res?._id;
                this.loading.form = false;
                this.cd.detectChanges();
            });
            this.cd.detectChanges();
        }));

        // Edit & View mode
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            const utilityClassObj: IUtilityClasses = data.data;

            // selectedUtilityObject will have old value right now.
            if (!_.isEmpty(this.selectedUtilityObject)) {
                for (const row of this.selectedUtilityObject.versions) {
                    if (!row.hasOwnProperty(<keyof IApiVersion>'apiCodeStrBack')
                        || row.apiCodeStr !== row.apiCodeStrBack) {
                        this.eventCenterCS.utilityClasses.updateUtility.next(this.selectedUtilityObject);
                        break;
                    }
                }
                this.getBackupOfMonacoEditor(this.selectedUtilityObject);
            }

            this.selectedUtilityObject = utilityClassObj;
            this.formData = data;
            if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE || data.action === EFormAction.OPEN_FORM_IN_VIEW_MODE) {
                this.loading.form = true;

                setTimeout(async () => {
                    this.eventCenterCS.utilityClasses.name = utilityClassObj.name;
                    this.codeVersions = utilityClassObj.versions;
                    const activeVersion = _.find(utilityClassObj.versions, { isActive: true });

                    if (this.editorUtilityClass) {
                        this.monacoCS.clearEditorDecorations(this.editorUtilityClass, this.monacoDecorations);
                        this.editorUtilityClass.setValue(activeVersion?.apiCodeStr || '');
                        if (activeVersion.isActive) {
                            if (data.tab) {
                                this.monacoCS.highlightErrorInMonacoEditor(this.editorUtilityClass, data.tab, this.data.formData.name, this.monacoDecorations);
                            }
                        }
                    }
                    this.loadVersionDataAndCreateTabObject(activeVersion);
                    this.tab.api.selectedVersion = activeVersion;
                    this.tab.api.id = utilityClassObj?._id;

                    this.restoreBackupOfMonacoEditor(utilityClassObj);
                    await this.applyLanguage(utilityClassObj);
                    await this.loadTypesForCurrentUtility();

                    this.loading.form = false;
                    this.cd.detectChanges();
                });
            }
            this.cd.detectChanges();
        }));

        this.subscriptions.push(this.generalS.messageReceived.subscribe((eventData: IDocsEventData) => {
            if (eventData.type && eventData.type === EDocsEventType.TEXT_COPIED && eventData.componentName === EComponentNames.UtilityClassesFormC) {
                this.monacoCS.insertAtCursor(this.editorUtilityClass, eventData.selectedText);
                this.insertCodeModalC.hideModal();
            }
        }));

        this.subscriptions.push(this.eventCenterCS.dataChangedInDatabase.subscribe(async (res) => {
            if (res) {
                for (const filePath in res) {
                    const gitSyncCategory: EGitSyncType = this.webSocketClientCS.getCategoryOfPath(filePath);

                    const contentObj: { encoding: 'base64', content: string } = <any>res[filePath];
                    const utf8Content = this.generalCS.getUtf8FromBase64String(contentObj.content);

                    if (gitSyncCategory === EGitSyncType.UTILITY_CLASSES) {
                        this.localClientSyncUtilsS.dataChangedInUtilityClasses(filePath, <any>this.tab, utf8Content);
                    }
                }
            }
        }));
    }

    getBackupOfMonacoEditor(utilityClass: IUtilityClasses) {
        if (!this.editorUtilityClass) return;
        utilityClass.viewState = this.editorUtilityClass.saveViewState();
        utilityClass.cursorPosition = this.editorUtilityClass.getPosition() || utilityClass.cursorPosition;
    }

    restoreBackupOfMonacoEditor(utilityClass: IUtilityClasses) {
        if (!this.editorUtilityClass) return;
        if (utilityClass.viewState) this.editorUtilityClass.restoreViewState(utilityClass.viewState);
        if (utilityClass.cursorPosition) this.editorUtilityClass.setPosition(utilityClass.cursorPosition);
        else {
            utilityClass.cursorPosition = {
                lineNumber: 1,
                column: 1,
            };
            this.editorUtilityClass.setPosition(utilityClass.cursorPosition);
            this.editorUtilityClass.setScrollTop(0);
            this.editorUtilityClass.setScrollLeft(0);
        }
        this.editorUtilityClass.focus();
    }

    loadVersionDataAndCreateTabObject(activeVersion: IApiVersion) {
        if (this.tab) {
            this.tab.projectType = this.projectType;
            this.tab.editorCode = this.editorUtilityClass;
            this.tab.api.codeVersions = this.codeVersions;
            this.tab.api.selectedVersion = activeVersion;
            this.tab.api.name = this.eventCenterCS.utilityClasses.name;
        } else {
            this.tab = <Partial<IAPIListTab>>{
                projectType: this.projectType,
                apiCategory: { id: EAPICategory.UTILITY_CLASS },
                api: <any><Partial<ISupportedAPI>>{
                    codeVersions: this.codeVersions,
                    selectedVersion: activeVersion,
                    name: this.eventCenterCS.utilityClasses.name,
                    utilityClassObj: this.selectedUtilityObject,
                    guid: this.selectedUtilityObject.guid,
                },
                editorCode: this.editorUtilityClass,
            };
        }
    }

    async editorGenerated(editor) {
        this.editorUtilityClass = editor;

        // A class can be selected before the editor is ready : the list does not wait for the editor, and Monaco
        // comes from a CDN. The edit handler has then skipped what needs the editor (null guard) : the code, the
        // editor of the tab and the cursor. They are done here, but only if the editor is still empty.
        const isClassWaitingForEditor = !editor.getValue() && !_.isEmpty(this.selectedUtilityObject);
        if (isClassWaitingForEditor) {
            const version = this.tab?.api?.selectedVersion || _.find(this.selectedUtilityObject.versions || [], { isActive: true });
            if (version?.apiCodeStr) {
                this.editorUtilityClass.setValue(version.apiCodeStr);
            }
            // Save and the version dropdown read and write the code through the tab : without the editor in it, a save sends the code of before the edits.
            if (this.tab) this.tab.editorCode = this.editorUtilityClass;
            this.restoreBackupOfMonacoEditor(this.selectedUtilityObject);
            await this.applyLanguage(this.selectedUtilityObject);
        }

        // The code of a waiting class is on screen now, so its types can not wait : without them every API Maker type is marked as an error.
        setTimeout(async () => {
            await this.loadTypesForCurrentUtility();
        }, isClassWaitingForEditor ? 0 : 1000);

        this.monacoCS.addSaveCodeKeyBinding(editor, (ed: ICodeEditor) => {
            this.tab.saveVersionCode(this.tab);
            // setTimeout(() => {
            //     this.reloadTypes();
            // }, 100);
        });
        this.monacoCS.addInsertCodeKeyBinding(editor, (ed: ICodeEditor) => {
            this.generalCS.messageReceivedFor = EMessageReceivedFor.All;
            if (this.projectType === 'AM') this.insertCodeModalC.showModal(EComponentNames.UtilityClassesFormC);
        });

        this.editorUtilityClass.onDidChangeCursorPosition((e) => {
            if (this.selectedUtilityObject && e.position.lineNumber !== 1 && e.position.column !== 1) this.selectedUtilityObject.cursorPosition = e.position;
        });

        this.editorUtilityClass.onDidChangeCursorSelection((e) => {
            if (this.selectedUtilityObject) {
                this.selectedUtilityObject.viewState = {
                    ...(this.selectedUtilityObject.viewState || {}),
                    selection: e.selection,
                    position: this.selectedUtilityObject.cursorPosition || this.editorUtilityClass.getPosition(),
                };
            }
        });

        this.monacoS.addToggleCodeKeyBinding(editor, (ed: ICodeEditor) => {
            this.toggleResponseTab();
            this.layout.cd.detectChanges();
            this.cd.detectChanges();
        });
        if (!this.modalId) {
            this.monacoS.addFullscreenCodeKeyBinding(editor, (ed: ICodeEditor) => {
                if (this.isResponseFullscreen) this.changePanelState(EPanelState.restore);
                else this.changePanelState(EPanelState.maximize);
                this.isResponseFullscreen = !this.isResponseFullscreen;
                this.cd.detectChanges();
            });
        }
    }

    isResponseCollapsed = false;
    isResponseFullscreen = false;

    editorBlur(value: string) {
        this.tab.api.selectedVersion.apiCodeStr = value;
    }

    toggleResponseTab() {
        this.isResponseCollapsed = !this.isResponseCollapsed;
        this.layout.isResponseCollapsed = !this.layout.isResponseCollapsed;
    }

    EPanelState = EPanelState;
    panelState: EPanelState = EPanelState.restore;
    maximizeApiTitle = '';

    changePanelState(newState: EPanelState) {
        this.panelState = newState;
        const nameReqResSection = `nameReqResSection_${this.tab.id}`;
        if (this.panelState === EPanelState.maximize) {
            this.maximizeApiTitle = this.tab.api.name;
            $(`div.${nameReqResSection}`).addClass('maximize-testing-tab');
            $('#idUtilityClassesFormPanel').addClass('maximize-testing-panel');

            const jqSelectorTabContent = $('div.tab-content-h');
            jqSelectorTabContent.addClass('tab-content-h-maximize');
            jqSelectorTabContent.removeClass('tab-content-h');
        } else if (this.panelState === EPanelState.restore) {
            this.maximizeApiTitle = '';
            $(`div.${nameReqResSection}`).removeClass('maximize-testing-tab');
            $('#idUtilityClassesFormPanel').removeClass('maximize-testing-panel');

            const jqSelectorTabContent = $('div.tab-content-h-maximize');
            jqSelectorTabContent.addClass('tab-content-h');
            jqSelectorTabContent.removeClass('tab-content-h-maximize');
        }
    }

    async saveVersionCode(eventData: { tabTemp: IAPIListTab; savingHook?: boolean; }) {
        this.saveVersionCodeEvent.emit(eventData);
        // await this.reloadTypes();
    }

    showInsertCodeModel(data?: boolean) {
        this.insertCodeModalC.showModal(EComponentNames.UtilityClassesFormC);
    }

    viewError() {
        this.viewDockerfileModelC.showModal(this.generalS.stringify(this.eventCenterCS.lastUtilityClassError), EMonacoLanguage.json);
    }

    // async reloadTypes() {
    //     await this.removeExistingAndLoadFreshTypesInMonacoEditor();
    // }
    //
    // showLoadingTypes: boolean;
    //
    // async removeExistingAndLoadFreshTypesInMonacoEditor() {
    //     this.showLoadingTypes = true;
    //     try {
    //         if (!this.tab.saveVersionCode) return;
    //         await this.monacoS.loadTypesInMonaco(this.hostAndPort, this.authCS.getUserId(), null);
    //     } catch (e) {
    //     }
    //     this.showLoadingTypes = false;
    //     this.cd.detectChanges();
    // }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
