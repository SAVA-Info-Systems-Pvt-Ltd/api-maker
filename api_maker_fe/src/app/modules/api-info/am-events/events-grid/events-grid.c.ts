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
import { EAPICategory } from 'src/app/enums/shared/EAPICategory';
import { IAmEvent, IAmEvent_P, IAmEvent_S } from 'src/app/interfaces/shared/models/IAmEvent';
import { AmEventS } from 'src/app/services/models/am-event.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { ERequestMethod, IQueryFormat } from 'src/assets/schema-types/types';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { EventCenterCS } from '../../../../../../common/app/services/event-center-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IAmEventProps, IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { IGroup } from '../../../../interfaces/shared/models/IGroup';
import { ILogApiLevelSettings, ILogProfile } from '../../../../interfaces/shared/models/ILogProfile';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { EventManFormC } from '../event-man-form/event-man-form.c';

@Component({
    selector: 'app-events-grid',
    templateUrl: './events-grid.c.html',
})
export class EventsGridC implements OnInit, OnDestroy {
    @Input('IsReadOnly') isReadOnly = false;
    @Input('showCheckbox') showCheckbox = true;
    @Input('IsDependentOnGroup') isDependentOnGroup = false;
    @Input('isLPM') isLPM = false;
    @Input('isFilterLogTable') isFilterLogTable = false;
    @Input('metaKeySelection') metaKeySelection = true;

    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<IAmEvent> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    rows: IAmEvent[] = [];
    rowsMap: { [_id: string]: IAmEvent } = {};
    rowsMapName: { [name: string]: IAmEvent } = {};
    showAll: boolean = false;
    selectedRows: IAmEvent[] = [];
    gridKey = IModelBaseProps._id;
    public treeNodes: any[] = [];

    /** _id → how many of the event's listeners run natively. */
    nativeListenersMap: { [_id: string]: number } = {};

    @ViewChild('eventManFormC') eventManFormC: EventManFormC;
    EAPICategory = EAPICategory;
    ERequestMethod = ERequestMethod;

    constructor(
        private amEventS: AmEventS,
        private generalS: GeneralCS,
        private notificationS: NotificationCS,
        private navigationCS: NavigationCS,
        private authCS: AuthCS<IUser>,
        public constantsS: ConstantsS,
        public cd: ChangeDetectorRef,
        public eventCenterS: EventCenterS,
        public eventCenterCS: EventCenterCS,
        private router: Router,
        private confirmationService: ConfirmationService,
    ) {
    }

    /** The standalone page shows every column; the group / log-profile panes embed this as a narrow picker. */
    get isFullView(): boolean {
        return !this.isDependentOnGroup && !this.isLPM && !this.isFilterLogTable;
    }


    /**
     * The sized columns, and the name at 10rem at least. A fixed layout gives the name what the sized columns leave :
     * in a pane narrower than all of them it had none, and the events showed no name. The grid scrolls sideways then.
     */
    get tableMinWidth(): string | null {
        if (!this.isFullView) return null;
        let px = 160 + 52 + 150 + 130 + 84; // name, index, listeners, trigger, save action
        if (this.showCheckbox) px += 45;
        return px + 'px';
    }

    get emptyColSpan(): number {
        let count = 1; // name
        if (this.showCheckbox) count++;
        if (this.isFullView) count += 4; // index + listeners + trigger + save action
        if (this.isLPM) count++;
        return count;
    }

    ngOnInit(): void {
        this.loadGridData();
        this.subscriptions.push(this.data.eventChannel.subscribe((data: IEventData) => {
            if (data.action === EFormAction.SAVED) {
                this.eventManFormC.hideModal();
                this.loadGridData();
            } else if (data.action === EFormAction.UPDATED) {
                this.eventManFormC.hideModal();
                this.loadGridData();
            }
        }));

        if (this.isDependentOnGroup) {
            this.subscriptions.push(this.eventCenterS.group.selectedGroups.subscribe(async (group: IGroup[]) => {
                if (!group.length) return;
                await this.loadGridData();
            }));
        }

        if (this.isFilterLogTable || this.isLPM) {
            this.subscriptions.push(this.eventCenterS.filterInLog.refreshGrid.subscribe((data: any) => {
                if (!data) return;
                this.loadGridData();
            }));
        }

        this.generalS.setNewTitle('Events');
    }

    async loadGridData() {
        this.loading.grid = true;
        try {
            const query: IQueryFormat = {
                find: <IAmEvent_P>{
                    user: this.authCS.getUserId(),
                    active: true,
                },
                select: <IAmEvent_S>{
                    name: 1,
                    eventListeners: 1,
                    active: 1,
                    isAutomaticallyTriggerOnApiHit: 1,
                    triggerOnApis: 1,
                },
                sort: {
                    name: 1,
                },
            };
            if (this.showAll) delete query.find.active;

            const res = await this.amEventS.query<IAmEvent[]>(query).toPromise();
            if (res.success) {
                this.selectedRows = [];
                this.rows = <any>res.data || [];
                this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
                this.rowsMapName = _.keyBy(this.rows, IAmEventProps.name);
                this.buildRowMeta();
            } else this.resetGridAndUrl();
            const urlFunctions: string = this.navigationCS.getQueryParam(EQueryParam.am_events)
                || (this.isFilterLogTable ? this.eventCenterS.filterInLog.eventIds.value.join(',') : this.eventCenterS.group.eventIds.value.join(','))
                || (this.isDependentOnGroup && this.eventCenterS.group.selectedGroups.value[0]?.queryParams?.eventNames ? this.eventCenterS.group.selectedGroups.value[0]?.queryParams.eventNames.join(',') : '');
            if (urlFunctions) {
                const urlArr = urlFunctions.split(',');
                const newSelectionArray = _.intersection(_.keys(this.rowsMap), urlArr); // intersection to remove current checked which are no longer useful because of parent value check

                const selectedEvents: IAmEvent[] = [];
                for (const urlCollection of newSelectionArray) if (this.rowsMap[urlCollection]) selectedEvents.push(this.rowsMap[urlCollection]);
                this.selectedRows = selectedEvents;
                this.eventCenterS.amEvents.selectedEvents.next(selectedEvents);
                this.eventCenterS.group.eventIds.next(newSelectionArray);
                this.eventCenterS.filterInLog.eventIds.next(newSelectionArray);
            }
            if (this.isLPM) {
                if (this.eventCenterS.group.selectedGroups.value[0]?.queryParams?.eventNames?.length) {
                    const logProfile: ILogProfile = <any>this.eventCenterS.group.selectedGroups.value[0];
                    for (const eventName of logProfile?.queryParams?.eventNames) {
                        if (this.rowsMapName[eventName]) {
                            this.rowsMapName[eventName].saveResponseInLog = (<ILogApiLevelSettings>logProfile.eventLog?.[eventName])?.saveResponseInLog || false;
                        }
                    }
                    this.setResDataInEventCenter();
                }
            }
        } catch (e) {
            console.log(e);
        }
        this.loading.grid = false;
        this.cd.detectChanges();
    }

    /**
     * "How many listeners, and do any of them escape the sandbox" — resolved once
     * per load so the template stays free of per-row scans.
     */
    private buildRowMeta() {
        this.nativeListenersMap = {};
        for (const row of this.rows) {
            this.nativeListenersMap[row._id] = (row.eventListeners || []).filter((l) => l.runOnNativeProcess).length;
        }
    }

    private setResDataInEventCenter() {
        if (this.isDependentOnGroup) {
            this.eventCenterS.group.eventsApis.next(this.selectedRows);
            this.eventCenterS.group.selectedEvents.next(this.selectedRows);
        }
        if (this.isFilterLogTable) this.eventCenterS.filterInLog.eventsApis.next(this.selectedRows);
    }

    add() {
        this.data.formData = undefined;
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.eventManFormC.showModal();
    }

    edit() {
        if (!this.selectedRows[0]) return;
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.eventManFormC.showModal();
    }

    async clone() {
        try {
            if (!this.selectedRows[0]) return;
            const amEvent: IAmEvent = (await this.amEventS.getById<any>(this.selectedRows[0]._id).toPromise()).data;
            delete amEvent._id;
            delete amEvent.guid;

            amEvent.name = `event-${Math.random().toString().substr(2, 6)}`;
            const res = await this.amEventS.post<IAmEvent>(amEvent).toPromise();
            if (res.success) {
                this.notificationS.showSuccess(this.constantsS.amEvents.cloneSuccess);
                this.loadGridData();
            } else this.notificationS.showErrorFromResponse(res, this.constantsS.amEvents.cloneError);
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, this.constantsS.amEvents.cloneError);
        }
    }

    async removePermanentDialog() {
        if (this.selectedRows.length > 1) {
            this.removePermanentBulkDialog();
            return;
        }
        this.confirmationService.confirm({
            message: this.constantsS.amEvents.removePermanentConfirm(this.selectedRows[0]?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        this.loading.grid = true;
        const res = await this.amEventS.permanentDelete<IAmEvent>(this.selectedRows[0]._id).toPromise();
        this.loading.grid = false;
        if (res.success) {
            this.notificationS.showSuccess(this.constantsS.amEvents.removePermanent);
            this.resetGridAndUrl(); // make it 0 because currently selected row might not available.
            this.loadGridData();
            this.selectedRows = [];
        } else {
            this.notificationS.showErrorFromResponse(res, this.constantsS.amEvents.removePermanentError);
        }
    }

    removePermanentBulkDialog() {
        if (this.selectedRows.length < 2) return;
        this.confirmationService.confirm({
            message: this.constantsS.amEvents.removePermanentBulkConfirm(this.selectedRows.length),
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
            const results = await Promise.all(rowsToDelete.map((row) => this.amEventS.permanentDelete<IAmEvent>(row._id).toPromise()));
            const failedCount = results.filter((res) => !res.success).length;
            if (failedCount === 0) {
                this.notificationS.showSuccess(this.constantsS.amEvents.removePermanentBulk(rowsToDelete.length));
            } else if (failedCount < rowsToDelete.length) {
                this.notificationS.showError(`${rowsToDelete.length - failedCount} of ${rowsToDelete.length} events removed. ${failedCount} failed.`);
            } else {
                this.notificationS.showError(this.constantsS.amEvents.removePermanentBulkError);
            }
            this.resetGridAndUrl();
            this.loadGridData();
        } catch (e) {
            this.notificationS.showError(this.constantsS.amEvents.removePermanentBulkError);
        }
        this.loading.grid = false;
    }

    async resetDependents() {
        this.eventCenterS.amEvents.selectedEvents.next([]);
        await this.navigationCS.setQueryParam(EQueryParam.am_events, null);
    }

    async functionSelected() {
        setTimeout(() => {
            this.resetDependents();

            for (const rowItem of this.rows) {
                if (this.selectedRows.indexOf(<any>rowItem) === -1) rowItem.saveResponseInLog = false;
            }

            this.fillData();
            if (this.selectedRows?.[0]?.eventListeners?.[0]?.name) this.generalS.setNewTitle(this.selectedRows[0].eventListeners[0].name, EAPICategory.EVENTS);
            else this.generalS.setNewTitle('Events');
        }, 100);
    }

    private resetGridAndUrl() {
        this.rows = [];
        this.selectedRows = [];
        this.rowsMap = {};
        this.rowsMapName = {};
        this.eventCenterS.amEvents.selectedEvents.next([]);
    }

    async fillData() {
        if (!this.selectedRows.length) {
            this.eventCenterS.amEvents.selectedEvents.next([]);
            await this.navigationCS.setQueryParam(EQueryParam.am_events, '');
            return;
        }

        if (!this.isDependentOnGroup && !this.isFilterLogTable) {
            const amEvent = (await this.amEventS.getById<IAmEvent>(this.selectedRows[0]._id).toPromise()).data;

            if (amEvent._id) { // get instances from apis and set in query param
                await this.navigationCS.setQueryParam(EQueryParam.am_events, amEvent._id);
                this.eventCenterS.amEvents.selectedEvents.next([amEvent]);
            } else this.resetDependents();
        } else {
            this.eventCenterS.group.eventIds.next(_.map(this.selectedRows, '_id'));
            this.eventCenterS.group.eventsApis.next(this.selectedRows);
            if (this.isFilterLogTable) {
                this.eventCenterS.filterInLog.eventIds.next(_.map(this.selectedRows, '_id'));
                this.eventCenterS.filterInLog.eventsApis.next(this.selectedRows);
            }
        }
    }

    checkedChangeGridItem(dataItem: IAmEvent) {
        setTimeout(async () => {
            this.selectedRows.push(dataItem);
            this.selectedRows = _.uniq(this.selectedRows);

            for (const key in this.rowsMap) {
                const value = this.rowsMap[key];
                if (this.selectedRows.indexOf(value) === -1) value.saveResponseInLog = false;
            }
            this.setResDataInEventCenter();
            this.cd.detectChanges();
        }, 100);
    }

    async toggleTreeView() {
        this.router.navigate(['api-info', 'am-events', 'layout-tree']);
    }

    async copyValue(event: MouseEvent, value: string) {
        event.stopPropagation();
        if (!value) return;
        const ok = await this.generalS.copyToClipboard(value);
        if (ok) this.notificationS.showSuccess(`Copied "${value}" to clipboard.`);
        else this.notificationS.showError('Unable to copy to clipboard.');
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }

    dblClickEvent() {
        if (this.selectedRows.length) this.edit();
    }
}
