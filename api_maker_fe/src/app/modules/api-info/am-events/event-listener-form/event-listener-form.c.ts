import { Component, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { CodeLanguagesS, DEFAULT_CODE_LANGUAGE } from 'src/app/services/utils/code-languages.s';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { MonacoCS } from 'common/app/services/monaco-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { IAmEventListener, IAmEventListener_P } from 'src/app/interfaces/shared/models/IAmEvent';
import { IApiVersion } from 'src/app/interfaces/shared/models/IApiVersion';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { InsertCodeModalC } from '../../../../../../common/app/components/insert-code-modal/insert-code-modal.c';
import { EMessageReceivedFor } from '../../../../../../common/app/enums/EMessageReceivedFor';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { IAmEventListenerProps, IPrePostHookProps } from '../../../../../assets/schema-types/InterfaceProps';
import { environment } from '../../../../../environments/environment';
import { EAPICategory } from '../../../../enums/shared/EAPICategory';
import { EComponentNames } from '../../../../enums/shared/fe/EComponentNames';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { EDocsEventType, IDocsEventData } from '../../../../interfaces/shared/monaco-types/IEditorTypesLoadRequest';
import { InstanceS } from '../../../../services/models/instance.s';
import { EventCenterS } from '../../../../services/utils/event-center.s';
import { editor } from '../../../../../types/monaco/monaco';

import ICodeEditor = editor.ICodeEditor;
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';
import { EGitSyncType } from 'src/app/enums/shared/git/EGitSyncType';

@Component({
    selector: 'app-w-event-listener-form',
    templateUrl: './event-listener-form.c.html',
})
export class EventListenerFormC implements OnInit, OnDestroy {
    EGitSyncType = EGitSyncType;

    /** A listener is stored inside the folder of its event, so the event is what carries the history. */
    get eventId(): string {
        return this.eventCenterS.amEvents.selectedEvents.value?.[0]?._id;
    }

    get eventName(): string {
        return this.eventCenterS.amEvents.selectedEvents.value?.[0]?.name;
    }

    @Input() data: IFormDataInstance<IAmEventListener>;
    eventData: IEventData;

    EFormMode = EFormMode;
    form: FormGroup;
    subscriptions: ISubscription[] = [];

    // monaco editor variables
    editorEventListener: MonacoEditorProxy;
    editorOptionsSchema: IStandaloneEditorConstructionOptions = {
        readOnly: false,
        language: 'typescript',
        contextmenu: true,
    };

    BE_HOST_PORT = environment.BE_HOST_PORT;
    DOCS_HOST_PORT = environment.DOCS_HOST_PORT;
    IAmEventListenerProps = IAmEventListenerProps;
    @ViewChild('insertCodeModalC') insertCodeModalC: InsertCodeModalC;
    /** The language the code is written in. */
    codeLanguage = DEFAULT_CODE_LANGUAGE;
    /** The runtime which runs the code : empty for the one of the settings of the sandboxes. */
    codeRuntime = '';

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        private generalS: GeneralCS,
        public constantsS: ConstantsS,
        public instanceS: InstanceS,
        private authCS: AuthCS<IUser>,
        private eventCenterS: EventCenterS,
        private monacoS: MonacoCS,
        private codeLanguagesS: CodeLanguagesS,
        public generalCS: GeneralCS,
    ) {
    }

    ngOnInit(): void {
        this.createForm();
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            this.eventData = data;
            this.form.enable();
            this.form.reset();
            this.codeLanguage = (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE ? '' : this.data.formData?.codeLanguage) || DEFAULT_CODE_LANGUAGE;
            this.codeRuntime = (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE ? '' : this.data.formData?.codeRuntime) || '';
            this.applyEditorLanguage().then();
            if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE) {
                this.form.patchValue(this.data.formData);
                this.generalCS.setValueInEditor<EventListenerFormC>(this, 'editorEventListener', this.data.formData.apiCodeStr || '');
            } else if (data.action === EFormAction.OPEN_FORM_IN_VIEW_MODE) {
                this.form.patchValue(this.data.formData);
                this.generalCS.setValueInEditor<EventListenerFormC>(this, 'editorEventListener', this.data.formData.apiCodeStr || '');
                this.form.disable();
            } else if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE) {
                const res = <any>await this.instanceS.getDefaultContent(this.BE_HOST_PORT, EAPICategory.EVENTS).toPromise();
                this.generalCS.setValueInEditor<EventListenerFormC>(this, 'editorEventListener', res.data);
            }
        }));
    }

    createForm() {
        this.form = this.fb.group(<IAmEventListener_P>{
            name: <any>[null, [Validators.required]],
            eventListenerTimeoutInMinutes: <any>[null, []],
            runOnNativeProcess: <any>[null, []],
        });
    }

    showModal() {
        $('#idEventListenerForm').modal('show');
    }

    hideModal() {
        $('#idEventListenerForm').modal('hide');
    }

    showInsertCodeModel() {
        this.generalCS.messageReceivedFor = EMessageReceivedFor.All;
        this.insertCodeModalC.showModal(EComponentNames.EventListenerFormC);
    }

    async save() {
        const formData: IAmEventListener = this.form.getRawValue();
        const listener: IAmEventListener = this.data.formData || <any>{};

        const active: IApiVersion = _.find(listener.versions || [], { isActive: true });
        if (active) active.apiCodeStr = this.editorEventListener.getValue();

        const saveMe = Object.assign({}, listener, formData);
        saveMe.apiCodeStr = this.editorEventListener.getValue();
        saveMe.codeLanguage = this.codeLanguage;
        // No runtime is said with `null` : a save keeps what it does not send.
        saveMe.codeRuntime = this.codeRuntime || null;

        try {
            if (this.data.mode === EFormMode.ADD) this.data.sourceArr.push(saveMe);
            else if (this.data.mode === EFormMode.EDIT) Object.assign(this.data.formData, saveMe);
            this.data.eventChannel.emit({
                action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
            });
            this.eventCenterS.eventListenersSavedAndUpdate.next(<any>saveMe);
        } catch (e) {
            console.log(e);
        }
    }

    /** Another language : the editor speaks it, and the code starts from its template when nothing was written. */
    async languageChanged(language: string) {
        const code = this.editorEventListener?.getValue() || '';
        const next = await this.codeLanguagesS.codeFor(language, code, to => this.codeLanguagesS.defaultCode(EAPICategory.EVENTS, to));
        this.codeRuntime = await this.codeLanguagesS.runtimeAfter(this.codeLanguage, language, this.codeRuntime);
        this.codeLanguage = language;
        await this.applyEditorLanguage();
        if (next !== null) this.editorEventListener?.setValue(next);
    }

    runtimeChanged(runtime: string) {
        this.codeRuntime = runtime || '';
        if (this.updateObjOfCode()) this.updateObjOfCode().codeRuntime = this.codeRuntime || null;
    }

    /** What the form edits, when it keeps it : it names the runtime too. */
    private updateObjOfCode(): any {
        return (<any>this).updateObj;
    }

    /** The code editor in the language of the code. */
    async applyEditorLanguage() {
        const info = await this.codeLanguagesS.of(this.codeLanguage).catch(() => undefined);
        if (this.editorEventListener && info) this.monacoS.setLanguage(this.editorEventListener, info.editor);
    }

    async editorGenerated(editor) {
        this.editorEventListener = editor;
        await this.applyEditorLanguage();
        await this.monacoS.loadSchemaEditorSettings(this.BE_HOST_PORT, this.authCS.getUserId(), null);
        this.monacoS.addSaveCodeKeyBinding(editor, (ed: ICodeEditor) => {
            if (this.form.valid) this.save();
        });
        this.monacoS.addInsertCodeKeyBinding(editor, (ed: ICodeEditor) => {
            this.generalCS.messageReceivedFor = EMessageReceivedFor.All;
            if (this.data.mode !== EFormMode.VIEW) this.insertCodeModalC.showModal(EComponentNames.EventListenerFormC);
        });
        this.subscriptions.push(this.generalS.messageReceived.subscribe((eventData: IDocsEventData) => {
            if (eventData.type && eventData.type === EDocsEventType.TEXT_COPIED && eventData.componentName === EComponentNames.EventListenerFormC) {
                this.monacoS.insertAtCursor(editor, eventData.selectedText);
                this.insertCodeModalC.hideModal();
            }
        }));
    }

    ngOnDestroy(): void {
        this.eventCenterS.eventListenersSavedAndUpdate.next(<any>undefined);
        this.generalS.unsubscribe(this.subscriptions);
    }
}
