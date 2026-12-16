import { Component, EventEmitter, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { CodeLanguagesS, DEFAULT_CODE_LANGUAGE } from '../../../../../services/utils/code-languages.s';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { MonacoCS } from 'common/app/services/monaco-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { ESchedulerInterval } from 'src/app/enums/shared/ESchedulerInterval';
import { ESchedulerRunOn } from 'src/app/enums/shared/ESchedulerRunOn';
import { IItemInterface } from 'src/app/interfaces/shared/IItemInterface';
import { IIntervalArr, IScheduler, IScheduler_P } from 'src/app/interfaces/shared/models/IScheduler';
import { ISchedulerRunInfoInterval } from 'src/app/interfaces/shared/models/ISchedulerRunInfo';
import { DataProviderS } from 'src/app/services/data-provider.s';
import { SchedulerS } from 'src/app/services/models/scheduler.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { InsertCodeModalC } from '../../../../../../../common/app/components/insert-code-modal/insert-code-modal.c';
import { MonacoEditorModalC } from '../../../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.c';
import { EMessageReceivedFor } from '../../../../../../../common/app/enums/EMessageReceivedFor';
import { AuthCS } from '../../../../../../../common/app/services/auth-c.s';
import { EventCenterCS } from '../../../../../../../common/app/services/event-center-c.s';
import { IGeneralProps, IModelBaseProps, ISchedulerProps } from '../../../../../../assets/schema-types/InterfaceProps';
import { environment } from '../../../../../../environments/environment';
import { EAPICategory } from '../../../../../enums/shared/EAPICategory';
import { EMonacoLanguage } from '../../../../../enums/shared/EMonacoLanguage';
import { EComponentNames } from '../../../../../enums/shared/fe/EComponentNames';
import { IApiVersion } from '../../../../../interfaces/shared/models/IApiVersion';
import { IUser } from '../../../../../interfaces/shared/models/IUser';
import { EDocsEventType, IDocsEventData } from '../../../../../interfaces/shared/monaco-types/IEditorTypesLoadRequest';
import { InstanceS } from '../../../../../services/models/instance.s';
import { EventCenterS } from '../../../../../services/utils/event-center.s';
import { IntervalsAddEditC } from '../intervals-add-edit/intervals-add-edit.c';
import { editor } from '../../../../../../types/monaco/monaco';

import ICodeEditor = editor.ICodeEditor;
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';
import { EGitSyncType } from 'src/app/enums/shared/git/EGitSyncType';

@Component({
    selector: 'app-w-scheduler-man-form',
    templateUrl: './scheduler-man-form.c.html',
    styleUrls: ['./scheduler-man-form.c.scss'],
})
export class SchedulerManFormC implements OnInit, OnDestroy {
    EGitSyncType = EGitSyncType;
    @Input() data: IFormDataInstance<IScheduler>;

    loading = { form: false };
    EFormMode = EFormMode;
    form: FormGroup;
    subscriptions: ISubscription[] = [];
    ESchedulerInterval = ESchedulerInterval;
    ESchedulerRunOn = ESchedulerRunOn;

    // monaco editor variables
    editorSchedulers: MonacoEditorProxy;
    editorOptionsSchedulers: IStandaloneEditorConstructionOptions = {
        readOnly: false,
        language: 'typescript',
        contextmenu: true,
    };

    intervalList: IItemInterface[] = [];

    selectedRows: string[] = [];
    rows: IIntervalArr[] = [];
    rowsMap: { [_id: string]: IIntervalArr } = {};
    dataItem: IFormDataInstance<IIntervalArr> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    intervalListMap: { [id: string]: IItemInterface } = {};
    gridKey = 'id';
    idCounter = 0;
    BE_HOST_PORT = environment.BE_HOST_PORT;
    DOCS_HOST_PORT = environment.DOCS_HOST_PORT;
    shouldLoadMonacoEditor = false;

    lastError: Error;
    editorOptionsMonacoEditorModal: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        language: 'json',
        contextmenu: true,
    };

    ISchedulerProps = ISchedulerProps;

    // ── the "Schedule" panel next to the form (SchedulerRunPanelC) ──
    /** The dialog is on screen : the panel only asks the backend and ticks while it is. */
    isModalOpen = false;
    /** The scheduler the dialog was opened for has arrived. Until then the form still holds the previous one. */
    isScheduleReady = false;
    /** `_id` of the scheduler which is edited. None while one is added. */
    scheduleSchedulerId: string;
    /** Its name as it is saved : its logs are filed under that one, whatever the name field says by now. */
    scheduleSchedulerName: string;
    /** The intervals of the grid, as the panel is given them. A new array on every change, the panel is OnPush. */
    scheduleIntervals: ISchedulerRunInfoInterval[] = [];
    /** What is saved, to tell the panel when the form shows something else than what is running. */
    private savedIntervalsSignature = '';
    private savedIsActive = false;
    private savedRunOn = ESchedulerRunOn.ONE_SERVER;

    /** The language the code is written in. */
    codeLanguage = DEFAULT_CODE_LANGUAGE;
    /** The runtime which runs the code : empty for the one of the settings of the sandboxes. */
    codeRuntime = '';

    @ViewChild('intervalsAddEditC') intervalsAddEditC: IntervalsAddEditC;
    @ViewChild('insertCodeModalC') insertCodeModalC: InsertCodeModalC;
    @ViewChild('monacoEditorModalC') viewDockerfileModelC: MonacoEditorModalC;

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        private schedulerS: SchedulerS,
        public generalS: GeneralCS,
        public constantsS: ConstantsS,
        private authCS: AuthCS<IUser>,
        private monacoS: MonacoCS,
        private instanceS: InstanceS,
        private notificationS: NotificationCS,
        public eventCenterCS: EventCenterCS,
        public eventCenterS: EventCenterS,
        private dataProviderS: DataProviderS,
        private codeLanguagesS: CodeLanguagesS,
        public generalCS: GeneralCS,
    ) {
    }

    ngOnInit(): void {
        this.intervalList = this.dataProviderS.getSchedulerIntervals();
        this.intervalListMap = _.keyBy(this.intervalList, IGeneralProps.id);
        this.createForm();
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            this.form.enable();
            if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE) {
                this.isScheduleReady = false;
                await this.updateEditCommon();
            } else if (data.action === EFormAction.OPEN_FORM_IN_VIEW_MODE) {
                this.isScheduleReady = false;
                await this.updateEditCommon();
                this.form.disable();
            } else if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE) {
                this.isScheduleReady = false;
                this.form.reset();
                this.rows = [];
                this.scheduleSchedulerId = undefined;
                this.scheduleSchedulerName = undefined;
                this.savedIntervalsSignature = '';
                this.savedIsActive = false;
                this.syncSchedule();
                this.isScheduleReady = true;
                this.codeLanguage = DEFAULT_CODE_LANGUAGE;
                this.codeRuntime = '';
                this.applyEditorLanguage().then();
                const res = <any>await this.instanceS.getDefaultContent(this.BE_HOST_PORT, EAPICategory.SCHEDULERS).toPromise();
                this.generalCS.setValueInEditor<SchedulerManFormC>(this, 'editorSchedulers', res.data);
                this.form.get(ISchedulerProps.isActive).setValue(false);
                this.form.get(ISchedulerProps.runOnNativeProcess).setValue(false);
                this.form.get(ISchedulerProps.runOn).setValue(ESchedulerRunOn.ONE_SERVER);
                this.savedRunOn = ESchedulerRunOn.ONE_SERVER;
            }
        }));

        this.subscriptions.push(this.dataItem.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            this.form.enable();
            if (data.action === EFormAction.SAVED) {
                this.intervalsAddEditC.hideModal();
                this.loadGridData();
            } else if (data.action === EFormAction.UPDATED) {
                this.intervalsAddEditC.hideModal();
                this.loadGridData();
            }
        }));
        this.subscriptions.push(this.eventCenterCS.intervalArr.subscribe(intervals => {
            if (this.dataItem.mode === EFormMode.ADD) {
                this.rows.unshift(intervals);
                this.loadGridData();
            }
        }));
    }

    createForm() {
        this.form = this.fb.group(<IScheduler_P>{
            name: <any>[null, [Validators.required]],
            schedulerTimeoutInMinutes: <any>[null, [Validators.min(1), Validators.max(43200)]],
            isActive: <any>[null, []],
            runOnNativeProcess: <any>[null, []],
            runOn: <any>[ESchedulerRunOn.ONE_SERVER, []],
        });
    }

    /** Where the scheduler runs, as the form says : on one server when nothing was chosen (the schedulers saved before). */
    get runOn(): ESchedulerRunOn {
        return this.form?.get(ISchedulerProps.runOn)?.value || ESchedulerRunOn.ONE_SERVER;
    }

    /** It runs on every server : once on each, or once in each runner of each. */
    get onEveryServer(): boolean {
        return this.runOn !== ESchedulerRunOn.ONE_SERVER;
    }

    /** One server, or every server : once on each, unless the form said every runner already. */
    setEveryServer(every: boolean) {
        if (this.data.mode === EFormMode.VIEW) return;
        const next = !every ? ESchedulerRunOn.ONE_SERVER : (this.onEveryServer ? this.runOn : ESchedulerRunOn.EVERY_SERVER);
        this.setRunOn(next);
    }

    /** On every server : once on each server, or once in each runner of each server. */
    setPerRunner(perRunner: boolean) {
        if (this.data.mode === EFormMode.VIEW) return;
        this.setRunOn(perRunner ? ESchedulerRunOn.EVERY_RUNNER : ESchedulerRunOn.EVERY_SERVER);
    }

    private setRunOn(runOn: ESchedulerRunOn) {
        const control = this.form.get(ISchedulerProps.runOn);
        control.setValue(runOn);
        control.markAsDirty();
    }

    showInsertCodeModel() {
        this.generalCS.messageReceivedFor = EMessageReceivedFor.All;
        this.insertCodeModalC.showModal(EComponentNames.SchedulerManFormC);
    }

    async updateEditCommon() {
        const scheduler: IScheduler = <any>(await this.schedulerS.queryOne({
            find: <IScheduler>{
                guid: this.data.formData.guid,
                user: this.authCS.gUser._id,
            },
        }));

        this.form.reset();
        this.form.patchValue(scheduler);
        // A scheduler saved before it could run on every server runs on one.
        this.form.get(ISchedulerProps.runOn).setValue(scheduler.runOn || ESchedulerRunOn.ONE_SERVER);
        this.savedRunOn = scheduler.runOn || ESchedulerRunOn.ONE_SERVER;
        this.rows = scheduler.intervalArr || [];
        this.scheduleSchedulerId = scheduler._id;
        this.scheduleSchedulerName = scheduler.name;
        this.savedIntervalsSignature = this.intervalsSignature(this.rows);
        this.savedIsActive = !!scheduler.isActive;
        this.codeLanguage = scheduler.codeLanguage || DEFAULT_CODE_LANGUAGE;
        this.codeRuntime = scheduler.codeRuntime || '';
        this.applyEditorLanguage().then();
        this.generalCS.setValueInEditor<SchedulerManFormC>(this, 'editorSchedulers', scheduler.schedulerCode || '');
        this.loadGridData();
        this.isScheduleReady = true;
    }

    loadGridData() {
        this.selectedRows = [];
        for (const item of this.rows) item.id = this.idCounter++;
        this.rowsMap = _.keyBy(this.rows, this.gridKey);
        this.syncSchedule();
    }

    /** Hands the intervals of the grid to the "Schedule" panel. Called after every change of the grid. */
    private syncSchedule() {
        this.scheduleIntervals = this.rows.map(row => ({
            timeInterval: row.timeInterval,
            customInterval: row.customInterval,
            timeZone: row.timeZone,
            active: row.active,
        }));
    }

    private intervalsSignature(rows: IIntervalArr[]): string {
        return (rows || []).map(row => [row.timeInterval, row.customInterval || '', row.timeZone, row.active !== false].join('|')).join(';');
    }

    /** The form shows intervals or a state which are not saved yet : the scheduler still runs the saved ones. */
    get isScheduleUnsaved(): boolean {
        if (!this.scheduleSchedulerId) return false;
        return this.intervalsSignature(this.rows) !== this.savedIntervalsSignature
            || !!this.form.get(ISchedulerProps.isActive).value !== this.savedIsActive
            || this.runOn !== this.savedRunOn;
    }

    /** "Every 5 Minute", or "Custom" for an interval which carries its own cron expression. */
    intervalTitle(interval: IIntervalArr): string {
        if (interval.timeInterval === ESchedulerInterval.CUSTOM) return 'Custom';
        return `Every ${this.intervalListMap[interval.timeInterval]?.name || interval.timeInterval}`;
    }

    /** The cron expression the interval runs on. */
    intervalCron(interval: IIntervalArr): string {
        return interval.timeInterval === ESchedulerInterval.CUSTOM ? (interval.customInterval || '') : interval.timeInterval;
    }

    /** Switches one interval on or off from the grid, without opening its dialog. */
    toggleIntervalActive(dataItem: IIntervalArr, active: boolean) {
        dataItem.active = active;
        this.syncSchedule();
    }

    reqActiveIndex = 0;
    tabIndexReq = {
        Basic: 0,
        Code: 1,
    };

    async save(closeModal: boolean) {
        const formData: IScheduler = this.form.getRawValue();
        let scheduler: IScheduler;

        if (this.data.formData && this.data.formData._id) {
            scheduler = <any>(await this.schedulerS.queryOne({
                find: <IScheduler>{
                    guid: this.data.formData.guid,
                    user: this.authCS.gUser._id,
                },
            }));
        } else scheduler = <any>{};

        const active: IApiVersion = _.find(scheduler.versions || [], { isActive: true });
        if (active) active.apiCodeStr = this.editorSchedulers.getValue();

        const saveMe: IScheduler = Object.assign({}, scheduler, formData);
        saveMe.user = <any>this.authCS.getUserId();
        saveMe.intervalArr = this.rows;
        saveMe.runOn = this.runOn;
        saveMe.schedulerCode = this.editorSchedulers.getValue();
        saveMe.codeLanguage = this.codeLanguage;
        // No runtime is said with `null` : a save keeps what it does not send.
        saveMe.codeRuntime = this.codeRuntime || null;
        for (const v of saveMe?.versions || []) v.version = v.version.toString();

        try {
            this.loading.form = true;
            this.lastError = undefined;

            let res;
            if (this.data.mode === EFormMode.ADD) res = await this.schedulerS.post<IScheduler>(saveMe).toPromise();
            else if (this.data.mode === EFormMode.EDIT) res = await this.schedulerS.put<IScheduler>(scheduler._id, saveMe, { select: IModelBaseProps._id }).toPromise();

            if (this.data.mode === EFormMode.ADD) this.ns.showSuccess(this.constantsS.schedulers.addSuccess);
            else this.ns.showSuccess(this.constantsS.schedulers.editSuccess);
            this.savedIntervalsSignature = this.intervalsSignature(this.rows);
            this.savedIsActive = !!saveMe.isActive;
            this.savedRunOn = saveMe.runOn;
            this.data.eventChannel.emit({
                action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
                closeModal,
            });
            this.form.get('name').disable();
            this.eventCenterS.schedulerSavedAndUpdate.next(true);
            this.loading.form = false;
        } catch (e) {
            if (e?.error?.errors?.[0]?.message?.includes('Interval')) this.reqActiveIndex = this.tabIndexReq.Basic; // the intervals are on that tab.
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save scheduler.');
            this.lastError = e.error;
        }
    }

    showModal() {
        this.lastError = undefined;
        this.shouldLoadMonacoEditor = true;
        setTimeout(() => {
            $('#idSchedulerForm').modal('show');
            this.isModalOpen = true;
        }, 100);
    }

    hideModal() {
        this.isModalOpen = false;
        $('#idSchedulerForm').modal('hide');
    }

    add() {
        this.dataItem.formData = undefined;
        this.dataItem.mode = EFormMode.ADD;
        this.dataItem.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.intervalsAddEditC.showModal();
    }

    view() {
        this.dataItem.formData = this.rowsMap[this.selectedRows[0]];
        this.dataItem.mode = EFormMode.VIEW;
        this.dataItem.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_VIEW_MODE });
        this.intervalsAddEditC.showModal();
    }

    edit(event, dataItem) {
        event.stopPropagation();
        event.preventDefault();
        this.dataItem.formData = dataItem;
        this.dataItem.mode = EFormMode.EDIT;
        this.dataItem.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.intervalsAddEditC.showModal();
    }

    deleteInterval(event, dataItem) {
        event.stopPropagation();
        event.preventDefault();
        this.rows.splice(
            this.rows.indexOf(dataItem), 1,
        );
        this.syncSchedule();
        this.notificationS.showSuccess(this.constantsS.interval.removePermanent);
    }

    /** Another language : the editor speaks it, and the code starts from its template when nothing was written. */
    async languageChanged(language: string) {
        const code = this.editorSchedulers?.getValue() || '';
        const next = await this.codeLanguagesS.codeFor(language, code, to => this.codeLanguagesS.defaultCode(EAPICategory.SCHEDULERS, to));
        this.codeRuntime = await this.codeLanguagesS.runtimeAfter(this.codeLanguage, language, this.codeRuntime);
        this.codeLanguage = language;
        await this.applyEditorLanguage();
        if (next !== null) this.editorSchedulers?.setValue(next);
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
        if (this.editorSchedulers && info) this.monacoS.setLanguage(this.editorSchedulers, info.editor);
    }

    async editorGenerated(editor) {
        this.editorSchedulers = editor;
        await this.applyEditorLanguage();
        await this.monacoS.loadSchemaEditorSettings(this.BE_HOST_PORT, this.authCS.getUserId(), null);
        this.monacoS.addSaveCodeKeyBinding(editor, (ed: ICodeEditor) => {
            if (this.form.valid) this.save(true);
        });
        this.monacoS.addInsertCodeKeyBinding(editor, (ed: ICodeEditor) => {
            this.generalCS.messageReceivedFor = EMessageReceivedFor.All;
            if (this.data.mode !== EFormMode.VIEW) this.insertCodeModalC.showModal(EComponentNames.SchedulerManFormC);
        });
        this.subscriptions.push(this.generalS.messageReceived.subscribe((eventData: IDocsEventData) => {
            if (eventData.type && eventData.type === EDocsEventType.TEXT_COPIED && eventData.componentName === EComponentNames.SchedulerManFormC) {
                this.monacoS.insertAtCursor(editor, eventData.selectedText);
                this.insertCodeModalC.hideModal();
            }
        }));
    }

    viewError() {
        this.viewDockerfileModelC.showModal(this.generalS.stringify(this.lastError), EMonacoLanguage.json);
    }

    dblClickIntervalOpenModel(event) {
        if (this.selectedRows.length && this.data.mode !== EFormMode.VIEW) this.edit(event, this.selectedRows[0]);
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
        this.eventCenterS.schedulerSavedAndUpdate.next(false);
    }
}
