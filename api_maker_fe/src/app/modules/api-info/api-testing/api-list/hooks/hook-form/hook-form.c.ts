import { ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { CodeLanguagesS, DEFAULT_CODE_LANGUAGE, hooksOfVersions, ICodeLanguageInForce, INamedHook, languageInForce, languageOf } from 'src/app/services/utils/code-languages.s';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { EFormMode } from 'common/app/enums/EFormMode';
import { IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { MonacoCS } from 'common/app/services/monaco-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EHookType } from 'src/app/enums/shared/EHookType';
import { IApiHook, IApiHook_P } from 'src/app/interfaces/shared/models/IApiVersion';
import { IGroup, IGroup_P } from 'src/app/interfaces/shared/models/IGroup';
import { ETabEvents, IAPIListTab, IApiTabEvent } from 'src/app/interfaces/shared/pages/api-list/IAPIListTab';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { InsertCodeModalC } from '../../../../../../../../common/app/components/insert-code-modal/insert-code-modal.c';
import { EMessageReceivedFor } from '../../../../../../../../common/app/enums/EMessageReceivedFor';
import { AuthCS } from '../../../../../../../../common/app/services/auth-c.s';
import { IPrePostHookProps } from '../../../../../../../assets/schema-types/InterfaceProps';
import { environment } from '../../../../../../../environments/environment';
import { EAPICategory } from '../../../../../../enums/shared/EAPICategory';
import { EComponentNames } from '../../../../../../enums/shared/fe/EComponentNames';
import { IUser } from '../../../../../../interfaces/shared/models/IUser';
import { EDocsEventType, IDocsEventData } from '../../../../../../interfaces/shared/monaco-types/IEditorTypesLoadRequest';
import { GroupS } from '../../../../../../services/models/group.s';
import { InstanceS } from '../../../../../../services/models/instance.s';
import { editor } from '../../../../../../../types/monaco/monaco';

import ICodeEditor = editor.ICodeEditor;
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';
import { getGitHistoryOfTab, IGitHistoryTabTarget } from 'src/app/services/utils/git-history-tab';

@Component({
    selector: 'app-w-hook-form',
    templateUrl: './hook-form.c.html',
    styles: [
        '.hf-own { display: inline-flex; align-items: center; gap: 6px; height: 24px; margin-left: 8px; padding: 0 4px 0 8px; border-radius: 7px; border: 1px dashed rgba(var(--am-yellow-rgb, 255, 193, 7), .55); font-size: 12px; font-weight: 400; vertical-align: middle; }',
        '.hf-own button { height: 18px; padding: 0 7px; border: 0; border-radius: 5px; background: rgba(var(--am-blue-66-rgb), .22); color: var(--content-primary); font-size: 11px; font-weight: 600; cursor: pointer; }',
        '.hf-own button:hover { background: rgba(var(--am-blue-66-rgb), .4); }',
    ],
})
export class HookFormC implements OnInit, OnDestroy {
    /**
     * A hook is a folder of its own in git : the hook the form edits has its own history, in the row of whatever it
     * belongs to. A hook which is being added has none yet : the history of that row.
     */
    get gitHistoryOfTab(): IGitHistoryTabTarget {
        const target = getGitHistoryOfTab(this.tab);
        const editing = this.data?.mode !== EFormMode.ADD ? this.data?.formData?._id : undefined;
        return target && editing ? { ...target, hookId: editing } : target;
    }

    /** Pre and post hooks share this form : its words and its docs page follow the type. */
    get isPostHook(): boolean {
        return this.hookType === EHookType.POST_REQUEST;
    }

    @Input() data: IFormDataInstance<IApiHook>;
    @Input() tab: IAPIListTab;
    @Input() events: EventEmitter<IApiTabEvent>;
    @Input() hookType: EHookType;

    loading = { form: false };
    activeTabIndex = 0;
    EFormMode = EFormMode;
    groupOptions: { label: string; value: string }[] = [];
    form: FormGroup;
    subscriptions: ISubscription[] = [];

    // monaco editor variables
    editorHook: MonacoEditorProxy;
    editorOptionsSchema: IStandaloneEditorConstructionOptions = {
        readOnly: false,
        language: 'typescript',
        contextmenu: true,
    };

    BE_HOST_PORT = environment.BE_HOST_PORT;
    DOCS_HOST_PORT = environment.DOCS_HOST_PORT;
    IPrePostHookProps = IPrePostHookProps;
    shouldLoadMonacoEditor = false;
    @ViewChild('insertCodeModalC') insertCodeModalC: InsertCodeModalC;
    /** The language the code is written in. */
    codeLanguage = DEFAULT_CODE_LANGUAGE;
    /** The runtime which runs the code : empty for the one of the settings of the sandboxes. */
    codeRuntime = '';
    /**
     * What decides the language and the runtime of the hook : the code of its API, or another hook of it. An API
     * and all its hooks are one language on one runtime. `undefined` for the first hook of an API which has no code
     * of its own : that hook chooses.
     */
    inForce: ICodeLanguageInForce | undefined;

    /** The hook is written as what decides says : there is nothing to choose. */
    get locked(): boolean {
        return !!this.inForce && this.inForce.language === languageOf(this.codeLanguage) && this.inForce.runtime === (this.codeRuntime || '').toLowerCase();
    }

    /** Why the language of the hook is not chosen here. */
    get lockedBy(): string {
        if (!this.locked) return '';
        return `An API and all its hooks are written in one language and run on one runtime : ${this.inForce.by} is ${this.spokenInForce}.`;
    }

    get spokenInForce(): string {
        return this.inForce ? this.codeLanguagesS.spoken(this.inForce.language, this.inForce.runtime) : '';
    }

    get spokenOwn(): string {
        return this.codeLanguagesS.spoken(this.codeLanguage, this.codeRuntime);
    }

    /** What the other code of the API of the tab is written in : its own code (a custom API), else its other hooks. */
    private findInForce(adding: boolean): ICodeLanguageInForce | undefined {
        const editing = adding ? undefined : this.data.formData?._id;
        const category = this.tab?.apiCategory?.id;
        // The hooks of an instance, of a database and of a table are the entries of the list of the tab.
        if (category === EAPICategory.INSTANCE_HOOKS || category === EAPICategory.DATABASE_HOOKS || category === EAPICategory.COLLECTION_HOOKS) {
            const kind = this.isPostHook ? 'post hook' : 'pre hook';
            const others: INamedHook[] = (this.tab.apiList || []).map(hook => ({ _id: hook._id, name: hook.name, codeLanguage: hook.codeLanguage, codeRuntime: hook.codeRuntime, kind }));
            return languageInForce(undefined, others, editing);
        }
        const api = this.tab?.api;
        if (!api) return undefined;
        return languageInForce(category === EAPICategory.CUSTOM_APIS ? api : undefined, hooksOfVersions(api.codeVersions), editing);
    }

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        private generalS: GeneralCS,
        private instanceS: InstanceS,
        public constantsS: ConstantsS,
        private authCS: AuthCS<IUser>,
        private monacoS: MonacoCS,
        public generalCS: GeneralCS,
        private groupS: GroupS,
        private cd: ChangeDetectorRef,
        private codeLanguagesS: CodeLanguagesS,
    ) {
    }

    ngOnInit(): void {
        this.createForm();
        this.loadGroups();
        this.subscriptions.push(this.events.subscribe(async (data: any) => {
            if (!data) return;
            if (data.hookType !== this.hookType) return;
            this.form.enable();
            this.tab = data.tab;
            this.shouldLoadMonacoEditor = <any>data.shouldLoadMonacoEditor;
            // A new hook is written in what the code of its API is written in ; a hook which is opened shows what it
            // was saved in, which the picker locks when it is what the API is written in.
            const adding = data.type === ETabEvents.HOOK_OPEN_FORM_IN_ADD_MODE;
            this.inForce = this.findInForce(adding);
            const own = adding ? undefined : this.data.formData;
            this.codeLanguage = languageOf(own ? own.codeLanguage : this.inForce?.language);
            this.codeRuntime = ((own ? own.codeRuntime : this.inForce?.runtime) || '').toLowerCase();
            setTimeout(() => this.applyEditorLanguage(), 500);
            if (data.type === ETabEvents.HOOK_OPEN_FORM_IN_EDIT_MODE) {
                this.activeTabIndex = 0;
                this.form.reset();
                this.form.patchValue(this.data.formData);
                setTimeout(() => { // do not remove this timeout
                    this.generalCS.setValueInEditor<HookFormC>(this, 'editorHook', this.data.formData.hookCode || '');
                }, 500);
            } else if (data.type === ETabEvents.HOOK_OPEN_FORM_IN_VIEW_MODE) {
                this.activeTabIndex = 0;
                this.form.reset();
                this.form.patchValue(this.data.formData);
                setTimeout(() => { // do not remove this timeout
                    this.generalCS.setValueInEditor<HookFormC>(this, 'editorHook', this.data.formData.hookCode || '');
                }, 500);
                this.form.disable();
            } else if (data.type === ETabEvents.HOOK_OPEN_FORM_IN_ADD_MODE) {
                this.activeTabIndex = 0;
                this.form.reset();
                this.form.get(IPrePostHookProps.isActive).setValue(true);
                // this.form.get(IPrePostHookProps.runOnNativeProcess).setValue(true);
                const code = await this.codeLanguagesS.defaultCode(EAPICategory.HOOKS_CODE_JSON, this.codeLanguage);
                this.generalCS.setValueInEditor<HookFormC>(this, 'editorHook', code);
            }
        }));
    }

    private async loadGroups() {
        try {
            const res = await this.groupS.query<IGroup[]>({
                find: <IGroup_P>{
                    active: true,
                    user: <any>this.authCS.getUserId(),
                },
                select: { name: 1 },
            }).toPromise();
            this.groupOptions = ((res.data as IGroup[]) || []).map((g: IGroup) => ({
                label: g.name,
                value: g.name,
            }));
        } catch (e) {
            this.groupOptions = [];
        }
        this.cd.detectChanges();
    }

    createForm() {
        this.form = this.fb.group(<IApiHook_P>{
            name: <any>[null, [Validators.required]],
            isActive: <any>[null, []],
            runOnNativeProcess: <any>[null, []],
            [IPrePostHookProps.groupNames]: <any>[[]],
        });
    }

    async save() {
        const formData: IApiHook = this.form.getRawValue();
        const hook: IApiHook = this.data.formData;

        const saveMe: IApiHook = Object.assign({}, hook, formData);
        saveMe.hookCode = this.editorHook.getValue();
        saveMe.codeLanguage = this.codeLanguage;
        // No runtime is said with `null` : a save keeps what it does not send.
        saveMe.codeRuntime = this.codeRuntime || null;
        saveMe.isActive = !!saveMe.isActive;
        const groupNames: string[] = formData[IPrePostHookProps.groupNames] || [];
        saveMe.groupNames = groupNames.length ? groupNames : undefined;
        try {
            this.loading.form = true;

            if (this.data.mode === EFormMode.ADD) {
                saveMe._id = this.generalS.generateMongoObjectId();
                if (this.tab.apiCategory.id === EAPICategory.INSTANCE_HOOKS
                    || this.tab.apiCategory.id === EAPICategory.DATABASE_HOOKS
                    || this.tab.apiCategory.id === EAPICategory.COLLECTION_HOOKS) {
                    // do nothing.
                } else {
                    if (this.hookType === EHookType.PRE_REQUEST) {
                        this.tab.api.selectedVersionPreHook.preHooks = this.tab.api.selectedVersionPreHook.preHooks || [];
                        this.tab.api.selectedVersionPreHook.preHooks.push(saveMe);
                    } else if (this.hookType === EHookType.POST_REQUEST) {
                        this.tab.api.selectedVersionPostHook.postHooks = this.tab.api.selectedVersionPostHook.postHooks || [];
                        this.tab.api.selectedVersionPostHook.postHooks.push(saveMe);
                    }
                }
            } else if (this.data.mode === EFormMode.EDIT) {
                if (this.tab.apiCategory.id === EAPICategory.INSTANCE_HOOKS
                    || this.tab.apiCategory.id === EAPICategory.DATABASE_HOOKS
                    || this.tab.apiCategory.id === EAPICategory.COLLECTION_HOOKS) {
                    // do nothing.
                } else {
                    if (this.hookType === EHookType.PRE_REQUEST) {
                        this.tab.api.selectedVersionPreHook.preHooks = this.tab.api.selectedVersionPreHook.preHooks || [];
                        const originalObj = _.find(this.tab.api.selectedVersionPreHook.preHooks, { _id: hook._id });
                        Object.assign(originalObj, saveMe);
                    } else if (this.hookType === EHookType.POST_REQUEST) {
                        this.tab.api.selectedVersionPostHook.postHooks = this.tab.api.selectedVersionPostHook.postHooks || [];
                        const originalObj = _.find(this.tab.api.selectedVersionPostHook.postHooks, { _id: hook._id });
                        Object.assign(originalObj, saveMe);
                    }
                }
            }

            // this.ns.showSuccess(this.constantsS.apiHook.addSuccess);

            this.events.emit({
                type: this.data.mode === EFormMode.ADD ? ETabEvents.HOOK_SAVED : ETabEvents.HOOK_UPDATED,
                tab: this.tab,
                data: saveMe,
            });

            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save hook.');
        }
    }

    showInsertCodeModel() {
        this.generalCS.messageReceivedFor = EMessageReceivedFor.All;
        this.insertCodeModalC.showModal(EComponentNames.HookFormC);
    }

    /**
     * Another language : the editor speaks it, and the code starts from its template when nothing was written. A
     * hook of an API which is written already takes the language of that API only.
     */
    async languageChanged(language: string) {
        if (this.inForce && languageOf(language) !== this.inForce.language) {
            this.codeLanguagesS.refuseHookLanguage(this.inForce);
            return;
        }
        const code = this.editorHook?.getValue() || '';
        const next = await this.codeLanguagesS.codeFor(language, code, to => this.codeLanguagesS.defaultCode(EAPICategory.HOOKS_CODE_JSON, to));
        this.codeRuntime = this.inForce ? this.inForce.runtime : await this.codeLanguagesS.runtimeAfter(this.codeLanguage, language, this.codeRuntime);
        this.codeLanguage = language;
        await this.applyEditorLanguage();
        if (next !== null) this.editorHook?.setValue(next);
    }

    runtimeChanged(runtime: string) {
        if (this.inForce && (runtime || '').toLowerCase() !== this.inForce.runtime) {
            this.codeLanguagesS.refuseHookLanguage(this.inForce);
            return;
        }
        this.codeRuntime = runtime || '';
    }

    /** A hook which was saved in another language, or for another runtime, than its API : moved to what its API is written in. */
    async useInForce() {
        if (!this.inForce) return;
        if (languageOf(this.codeLanguage) !== this.inForce.language) await this.languageChanged(this.inForce.language);
        else this.codeRuntime = this.inForce.runtime;
    }

    /** The code editor in the language of the code. */
    async applyEditorLanguage() {
        const info = await this.codeLanguagesS.of(this.codeLanguage).catch(() => undefined);
        if (this.editorHook && info) this.monacoS.setLanguage(this.editorHook, info.editor);
    }

    async editorGenerated(editor) {
        this.editorHook = editor;
        await this.applyEditorLanguage();
        await this.monacoS.loadSchemaEditorSettings(this.BE_HOST_PORT, this.authCS.getUserId(), null);
        this.monacoS.addSaveCodeKeyBinding(editor, (ed: ICodeEditor) => {
            if (this.form.valid) this.save();
        });
        this.monacoS.addInsertCodeKeyBinding(editor, (ed: ICodeEditor) => {
            this.generalCS.messageReceivedFor = EMessageReceivedFor.All;
            this.insertCodeModalC.showModal(EComponentNames.HookFormC);
        });
        this.subscriptions.push(this.generalS.messageReceived.subscribe((eventData: IDocsEventData) => {
            if (eventData.type && eventData.type === EDocsEventType.TEXT_COPIED && eventData.componentName === EComponentNames.HookFormC) {
                this.monacoS.insertAtCursor(editor, eventData.selectedText);
                this.insertCodeModalC.hideModal();
            }
        }));
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
