import { ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { Router } from '@angular/router';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { EQueryParam } from 'common/app/enums/EQueryParam';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { IGroup } from 'src/app/interfaces/shared/models/IGroup';
import { IIntervalArr, IScheduler, IScheduler_P, IScheduler_S } from 'src/app/interfaces/shared/models/IScheduler';
import { DataProviderS } from 'src/app/services/data-provider.s';
import { SchedulerS } from 'src/app/services/models/scheduler.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { IQueryFormat } from 'src/assets/schema-types/types';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { ConstantsCS } from '../../../../../../common/app/services/constants-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IModelBaseProps, ISchedulerProps } from '../../../../../assets/schema-types/InterfaceProps';
import { EAPICategory } from '../../../../enums/shared/EAPICategory';
import { ESchedulerInterval } from '../../../../enums/shared/ESchedulerInterval';
import { EUserType } from '../../../../enums/shared/EUserType';
import { IItemInterface } from '../../../../interfaces/shared/IItemInterface';
import { ILogApiLevelSettings, ILogProfile } from '../../../../interfaces/shared/models/ILogProfile';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { SchedulerManFormC } from './scheduler-man-form/scheduler-man-form.c';
import { ISchedulersRunningOn } from '../../../../interfaces/shared/models/ISchedulerRunInfo';
import { ESchedulerRunOn } from '../../../../enums/shared/ESchedulerRunOn';

declare let moment: any;

/** Everything the schedule column of one row needs, resolved once per load instead of per change-detection pass. */
interface ISchedulerScheduleMeta {
    text: string;
    isCustom: boolean;
    timeZone: string;
    total: number;
    activeCount: number;
    more: number;
    tooltip: string;
}

@Component({
    selector: 'app-scheduler-man-w',
    templateUrl: './scheduler-man-w.c.html',
})
export class SchedulerManWC implements OnInit, OnDestroy {
    @Input('IsReadOnly') isReadOnly = false;
    @Input('IsMultiSelect') isMultiSelect = false;
    @Input('IsDependentOnGroup') isDependentOnGroup = false;
    @Input('isLPM') isLPM = false;
    @Input('isFilterLogTable') isFilterLogTable = false;
    @Input('metaKeySelection') metaKeySelection = true;
    @Input('showCheckbox') showCheckbox = true;

    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<IScheduler> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    rows: IScheduler[] = [];
    rowsMap: { [_id: string]: IScheduler } = {};
    rowsMapName: { [name: string]: IScheduler } = {};
    showAll: boolean = false;

    selectedRows: IScheduler[] = [];
    gridKey = IModelBaseProps._id;
    EUserType = EUserType;
    EAPICategory = EAPICategory;

    /** _id → schedule summary, and _id → "last updated" label. */
    scheduleMap: { [_id: string]: ISchedulerScheduleMeta } = {};
    updatedAtMap: { [_id: string]: string } = {};
    /** _id → the server which runs the scheduler now. A scheduler which runs nowhere is not in it. */
    runningOnMap: ISchedulersRunningOn = {};
    ESchedulerRunOn = ESchedulerRunOn;

    /** Where a scheduler runs now, in words : its server, or how many servers run a scheduler of every server. */
    runningOnText(id: string): string {
        const on = this.runningOnMap[id];
        if (!on) return '';
        if (!on.servers?.length) return on.serverName;
        return on.servers.length === 1 ? on.servers[0].serverName : `${on.servers.length} servers`;
    }

    /** The servers which run a scheduler, by their names, ids and addresses. */
    runningOnTip(id: string): string {
        const on = this.runningOnMap[id];
        if (!on) return '';
        const servers = on.servers?.length ? on.servers : [on];
        const said = servers.map(server => `${server.serverName} (${server.serverId}${server.address ? ' · ' + server.address : ''})`);
        const each = on.runOn === ESchedulerRunOn.EVERY_RUNNER ? ', once in each runner' : '';
        return `Runs on ${said.join(', ')}${each}`;
    }

    private intervalNameMap: { [id: string]: IItemInterface } = {};

    @ViewChild('schedulerManFormC') schedulerManFormC: SchedulerManFormC;

    constructor(
        private schedulerS: SchedulerS,
        public generalS: GeneralCS,
        private notificationS: NotificationCS,
        private confirmationService: ConfirmationService,
        private navigationCS: NavigationCS,
        public authCS: AuthCS<IUser>,
        public constantsS: ConstantsS,
        public constantsCS: ConstantsCS,
        public eventCenterS: EventCenterS,
        public dataProviderS: DataProviderS,
        public cd: ChangeDetectorRef,
        public router: Router,
    ) {
    }

    /** The standalone page shows every column; the group / log-profile panes embed this as a narrow picker. */
    get isFullView(): boolean {
        return !this.isDependentOnGroup && !this.isLPM && !this.isFilterLogTable;
    }


    get emptyColSpan(): number {
        let count = 2; // on + name
        if (this.isMultiSelect || this.showCheckbox) count++;
        if (this.isFullView) count += 6; // index + schedule + server + timeout + updated + actions
        if (this.isLPM) count++;
        return count;
    }

    ngOnInit(): void {
        this.intervalNameMap = _.keyBy(this.dataProviderS.getSchedulerIntervals(), 'id');
        this.loadGridData();
        this.subscriptions.push(this.data.eventChannel.subscribe((data: IEventData) => {
            if (data.action === EFormAction.SAVED) {
                this.schedulerManFormC.hideModal();
                this.loadGridData();
            } else if (data.action === EFormAction.UPDATED) {
                if (data.closeModal) this.schedulerManFormC.hideModal();
                this.loadGridData();
            }
        }));

        if (this.isDependentOnGroup) {
            this.subscriptions.push(this.eventCenterS.group.selectedGroups.subscribe(async (group: IGroup[]) => {
                if (!group.length) return;
                this.loadGridData();
            }));
        }

        if (this.isFilterLogTable || this.isLPM) {
            this.subscriptions.push(this.eventCenterS.filterInLog.refreshGrid.subscribe((data: any) => {
                if (!data) return;
                this.loadGridData();
            }));
        }
        this.generalS.setNewTitle('Schedulers');
    }

    loadGridData() {
        this.loading.grid = true;
        const query: IQueryFormat = {
            find: <IScheduler_P>{
                user: this.authCS.getUserId(),
                active: true,
            },
            select: <IScheduler_S>{
                name: 1,
                label: 1,
                isActive: 1,
                active: 1,
                runOnNativeProcess: 1,
                // Where it runs : the grid says a scheduler of every server, or of every runner.
                runOn: 1,
                isRunning: 1,
                isDevUserItem: 1,
                schedulerTimeoutInMinutes: 1,
                intervalArr: 1,
                updatedAt: 1,
                // The language and the runtime of the code : the grid shows their logos.
                codeLanguage: 1,
                codeRuntime: 1,
            },
            sort: {
                name: 1,
            },
        };
        if (this.showAll) delete query.find.active;
        this.subscriptions.push(this.schedulerS.query<IScheduler[]>(query).subscribe(async (res) => {
            if (res.success) {
                this.selectedRows = [];
                this.rows = res.data || [];
                this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
                this.rowsMapName = _.keyBy(this.rows, ISchedulerProps.name);
                this.buildRowMeta();
                this.loadRunningOn().then();
            } else this.resetGridAndUrl();

            const paramScheduler: string = this.navigationCS.getQueryParam(EQueryParam.am_scheduler)
                || (this.isFilterLogTable ? this.eventCenterS.filterInLog.schedulersIds.value.join(',') : this.eventCenterS.group.schedulersIds.value.join(','))
                || (this.isDependentOnGroup && this.eventCenterS.group.selectedGroups.value[0]?.queryParams?.schedulerNames ? this.eventCenterS.group.selectedGroups.value[0]?.queryParams.schedulerNames.join(',') : '');
            if (paramScheduler) {
                const urlArr = paramScheduler.split(',');
                const newSelectionArray = _.intersection(_.keys(this.rowsMap), urlArr); // intersection to remove current checked which are no longer useful because of parent value check

                const selectedSchedulers: IScheduler[] = [];
                for (const urlCollection of newSelectionArray) if (this.rowsMap[urlCollection]) selectedSchedulers.push(this.rowsMap[urlCollection]);
                this.selectedRows = selectedSchedulers;
                // this.eventCenterS.schedulers.selectedSchedulers.next(selectedSchedulers);
                this.eventCenterS.group.selectedSchedulers.next(selectedSchedulers);
                this.eventCenterS.group.schedulersIds.next(newSelectionArray);
                this.eventCenterS.filterInLog.schedulersIds.next(newSelectionArray);
            }
            if (this.isLPM && this.eventCenterS.group.selectedGroups.value[0]?.queryParams?.schedulerNames?.length) {
                const logProfile: ILogProfile = <any>this.eventCenterS.group.selectedGroups.value[0];
                for (const schedulerName of logProfile?.queryParams?.schedulerNames) {
                    if (this.rowsMapName[schedulerName]) {
                        this.rowsMapName[schedulerName].saveResponseInLog = (<ILogApiLevelSettings>logProfile.schedulersLog?.[schedulerName])?.saveResponseInLog || false;
                        // this.checkedKeysMap[schedulerName] = true;
                    }
                }
                // this.checkedDataKeys = this.eventCenterS.group.selectedGroups.value[0]?.queryParams?.schedulersNames;
                this.setResDataInEventCenter();
            }
            this.loading.grid = false;
            this.cd.detectChanges();
        }));
    }

    /**
     * A scheduler's real identity is "when does it run" — that lives in `intervalArr`, an array
     * of cron expressions. The grid shows the first interval that is switched on and counts the
     * rest, so one line answers when it fires without opening the form.
     */
    private buildRowMeta() {
        this.scheduleMap = {};
        this.updatedAtMap = {};
        for (const row of this.rows) {
            const all: IIntervalArr[] = row.intervalArr || [];
            const active = all.filter((i) => i.active);
            const primary = active[0] || all[0];

            this.scheduleMap[row._id] = {
                text: this.intervalText(primary),
                isCustom: primary?.timeInterval === ESchedulerInterval.CUSTOM,
                timeZone: primary?.timeZone || '',
                total: all.length,
                activeCount: active.length,
                more: Math.max(all.length - 1, 0),
                tooltip: all
                    .map((i) => `${this.intervalText(i)}${i.timeZone ? ` · ${i.timeZone}` : ''}${i.active ? '' : ' (off)'}`)
                    .join('   |   ') || 'No interval configured',
            };

            if (row.updatedAt) this.updatedAtMap[row._id] = moment(row.updatedAt).format(this.constantsCS.DATETIME_FORMAT_USER);
        }
    }

    /** Which server runs each scheduler : the servers share the schedulers, each one runs on one of them. */
    async loadRunningOn() {
        try {
            const res = await this.schedulerS.runningOn();
            this.runningOnMap = res?.data || {};
        } catch (e) {
            this.runningOnMap = {};
        }
        this.cd.detectChanges();
    }

    private intervalText(interval: IIntervalArr): string {
        if (!interval) return '';
        if (interval.timeInterval === ESchedulerInterval.CUSTOM) return interval.customInterval || 'Custom';
        return `Every ${this.intervalNameMap[interval.timeInterval]?.name || interval.timeInterval}`;
    }

    add() {
        this.data.formData = undefined;
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.schedulerManFormC.showModal();
    }

    view() {
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.VIEW;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_VIEW_MODE });
        this.schedulerManFormC.showModal();
    }

    edit() {
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.schedulerManFormC.showModal();
    }

    async clone() {
        try {
            if (!this.selectedRows[0] || !this.selectedRows[0]) return;
            const scheduler: IScheduler = (await this.schedulerS.getById<any>(this.selectedRows[0]._id).toPromise()).data;
            delete scheduler._id;
            delete scheduler.guid;

            scheduler.name = `${scheduler.name}-clone`;
            const res = await this.schedulerS.post<IScheduler>(scheduler).toPromise();
            if (res.success) {
                this.notificationS.showSuccess(this.constantsS.schedulers.cloneSuccess);
                this.loadGridData();
            } else this.notificationS.showErrorFromResponse(res, this.constantsS.schedulers.cloneError);
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, this.constantsS.schedulers.cloneError);
        }
    }

    private setResDataInEventCenter() {
        if (this.isDependentOnGroup) {
            this.eventCenterS.group.schedulersApis.next(this.selectedRows);
            this.eventCenterS.group.selectedSchedulers.next(this.selectedRows);
        }
        if (this.isFilterLogTable) this.eventCenterS.filterInLog.schedulersApis.next(this.selectedRows);
    }

    async removePermanentDialog() {
        if (this.selectedRows.length > 1) {
            this.removePermanentBulkDialog();
            return;
        }
        this.confirmationService.confirm({
            message: this.constantsS.schedulers.removePermanentConfirm(this.selectedRows[0]?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        this.loading.grid = true;
        const res = await this.schedulerS.permanentDelete<IScheduler>(this.selectedRows[0]._id).toPromise();
        this.loading.grid = false;
        if (res.success) {
            this.notificationS.showSuccess(this.constantsS.schedulers.removePermanent);
            this.resetGridAndUrl(); // make it 0 because currently selected row might not available.
            this.loadGridData();
        } else {
            this.notificationS.showErrorFromResponse(res, this.constantsS.schedulers.removePermanentError);
        }
    }

    removePermanentBulkDialog() {
        if (this.selectedRows.length < 2) return;
        this.confirmationService.confirm({
            message: this.constantsS.schedulers.removePermanentBulkConfirm(this.selectedRows.length),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanentBulk();
            },
        });
    }

    async removePermanentBulk() {
        if (this.selectedRows.length < 2) return;
        this.loading.grid = true;
        const rowsToDelete = this.selectedRows;
        try {
            const results = await Promise.all(rowsToDelete.map((row) => {
                return this.schedulerS.permanentDelete<IScheduler>(row._id).toPromise();
            }));
            const failedCount = results.filter((res) => !res.success).length;
            if (failedCount === 0) {
                this.notificationS.showSuccess(this.constantsS.schedulers.removePermanentBulk(rowsToDelete.length));
            } else if (failedCount < rowsToDelete.length) {
                this.notificationS.showError(`${rowsToDelete.length - failedCount} of ${rowsToDelete.length} schedulers removed. ${failedCount} failed.`);
            } else {
                this.notificationS.showError(this.constantsS.schedulers.removePermanentBulkError);
            }
            this.resetGridAndUrl();
            this.loadGridData();
        } catch (e) {
            this.notificationS.showError(this.constantsS.schedulers.removePermanentBulkError);
        }
        this.loading.grid = false;
    }

    async resetDependents() {
        // this.eventCenterS.schedulers.selectedSchedulers.next([]);
        await this.navigationCS.setQueryParam(EQueryParam.am_scheduler, null);
    }

    async selectionChange() {
        this.resetDependents().then();
        this.fillData().then();
        if (this.selectedRows?.[0]) this.generalS.setNewTitle(this.selectedRows[0].name, EAPICategory.SCHEDULERS);
        else this.generalS.setNewTitle('Schedulers');
    }

    private resetGridAndUrl() {
        this.rows = [];
        this.selectedRows = [];
        this.rowsMap = {};
        this.rowsMapName = {};
        this.scheduleMap = {};
        this.updatedAtMap = {};
        this.runningOnMap = {};
        // this.eventCenterS.schedulers.selectedSchedulers.next([]);
    }

    async fillData() {
        if (!this.selectedRows.length) {
            await this.navigationCS.setQueryParam(EQueryParam.am_scheduler, '');
            this.eventCenterS.group.schedulersIds.next([]);
            this.eventCenterS.group.schedulersApis.next([]);
            this.eventCenterS.filterInLog.schedulersIds.next([]);
            this.eventCenterS.filterInLog.schedulersApis.next([]);
            return;
        }
        if (!this.isDependentOnGroup && !this.isFilterLogTable) {
            const scheduler = (await this.schedulerS.getById<IScheduler>(this.selectedRows[0]._id).toPromise()).data;

            if (scheduler._id) { // get instances from apis and set in query param
                await this.navigationCS.setQueryParam(EQueryParam.am_scheduler, scheduler._id);
                // this.eventCenterS.schedulers.selectedSchedulers.next([scheduler]);
            } else this.resetDependents();
        } else {
            this.eventCenterS.group.schedulersIds.next(_.map(this.selectedRows, '_id'));
            this.eventCenterS.group.schedulersApis.next(this.selectedRows);
            if (this.isFilterLogTable) {
                this.eventCenterS.filterInLog.schedulersIds.next(_.map(this.selectedRows, '_id'));
                this.eventCenterS.filterInLog.schedulersApis.next(this.selectedRows);
            }
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }

    dblClickSchedulerList() {
        if (this.selectedRows.length && !this.isMultiSelect) this.edit();
    }

    copyValue(event: MouseEvent, value: string) {
        event.stopPropagation();
        if (this.generalS.copyToClipboard(value)) this.notificationS.showSuccess('Copied!');
        else this.notificationS.showError('Copy failed');
    }

    // async redirectToApiTestingPage(event, testApi: IScheduler) {
    //     event.stopPropagation();
    //     await this.router.navigate(['/api-info/api-testing/testing'], {
    //         queryParams: {
    //             [EQueryParam.at_category]: EAPICategory.SCHEDULERS,
    //             [EQueryParam.at_user]: this.authCS.getUserId(),
    //             [EQueryParam.at_api]: testApi._id,
    //         },
    //     });
    // }
}
