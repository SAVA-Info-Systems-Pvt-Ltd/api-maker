import { ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { Router } from '@angular/router';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { ELocalStorage } from 'common/app/enums/ELocalStorage';
import { EViewMode } from 'common/app/enums/EViewMode';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EAPICategory } from 'src/app/enums/shared/EAPICategory';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EQueryParam } from '../../../../../../common/app/enums/EQueryParam';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { EventCenterCS } from '../../../../../../common/app/services/event-center-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IModelBaseProps, IWebSocketEventsProps } from '../../../../../assets/schema-types/InterfaceProps';
import { ERequestMethod } from '../../../../../assets/schema-types/types';
import { IGroup } from '../../../../interfaces/shared/models/IGroup';
import { ILogApiLevelSettings, ILogProfile } from '../../../../interfaces/shared/models/ILogProfile';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { IWebSocketEvents } from '../../../../interfaces/shared/models/IWebSocketEvents';
import { FunctionS } from '../../../../services/models/function.s';
import { WebSocketEventsS } from '../../../../services/models/web-socket-events.s';
import { EventCenterS } from '../../../../services/utils/event-center.s';
import { WebSocketEventsManFormC } from '../web-socket-events-man-form/web-socket-events-man-form.c';

@Component({
    selector: 'app-web-socket-events-grid',
    templateUrl: './web-socket-events-grid.c.html',
    styleUrls: ['../../api-testing/api-list/api-list.c.scss'],
    styles: [`
        .copy-cell .copy-icon { opacity: 0; transition: opacity 0.15s ease-in-out; }
        .copy-cell:hover .copy-icon { opacity: 1; }
        .copy-cell .copy-icon:hover { color: var(--am-blue-52); }
    `],
})
export class WebSocketEventsGridC implements OnInit, OnDestroy {
    @Input('IsReadOnly') isReadOnly = false;
    @Input('showCheckbox') showCheckbox = false;
    @Input('IsDependentOnGroup') isDependentOnGroup = false;
    @Input('isLPM') isLPM = false;
    @Input('isFilterLogTable') isFilterLogTable = false;
    @Input('metaKeySelection') metaKeySelection = true;

    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<IWebSocketEvents> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    rows: IWebSocketEvents[] = [];
    rowsMap: { [_id: string]: IWebSocketEvents } = {};
    rowsMapName: { [name: string]: IWebSocketEvents } = {};
    showAll: boolean = false;
    selectedRows: IWebSocketEvents[] = [];
    gridKey = IModelBaseProps._id;
    EAPICategory = EAPICategory;
    ERequestMethod = ERequestMethod;

    @ViewChild('webSocketEventsManFormC') webSocketEventsManFormC: WebSocketEventsManFormC;

    constructor(
        private generalS: GeneralCS,
        private notificationS: NotificationCS,
        private webSocketEventsS: WebSocketEventsS,
        private authCS: AuthCS<IUser>,
        public constantsS: ConstantsS,
        public eventCenterS: EventCenterS,
        public cd: ChangeDetectorRef,
        public eventCenterCS: EventCenterCS,
        private functionS: FunctionS,
        private navigationCS: NavigationCS,
        private confirmationService: ConfirmationService,
        private router: Router,
    ) {
    }


    ngOnInit(): void {
        this.loadGridData().then();
        this.subscriptions.push(this.data.eventChannel.subscribe((data: IEventData) => {
            if (data.action === EFormAction.SAVED) {
                this.webSocketEventsManFormC.hideModal();
                this.loadGridData().then();
            } else if (data.action === EFormAction.UPDATED) {
                this.webSocketEventsManFormC.hideModal();
                this.loadGridData().then();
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
                this.loadGridData().then();
            }));
        }

        this.generalS.setNewTitle('Web Socket Events');
    }

    async loadGridData() {
        if (this.isDependentOnGroup && this.eventCenterS.group.selectedGroups.value.length === 0) {
            this.resetGridAndUrl();
            return;
        }

        this.loading.grid = true;
        const res = await this.webSocketEventsS.getWSEventKGrid({}).toPromise();
        if (res.success) {
            this.selectedRows = [];
            this.rows = res.data;
            this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
            this.rowsMapName = _.keyBy(this.rows, IWebSocketEventsProps.id);
        } else this.resetGridAndUrl();

        const queryParam: string = this.navigationCS.getQueryParam(EQueryParam.am_ws_event)
                || (this.isFilterLogTable ? this.eventCenterS.filterInLog.webSocketIds.value.join(',') : this.eventCenterS.group.webSocketIds.value.join(','));
        // || (this.isDependentOnGroup && this.eventCenterS.group.selectedGroups.value[0]?.groupPermissions?.webSocketEventNames ? this.eventCenterS.group.selectedGroups.value[0].groupPermissions.webSocketEventNames.join(',') : '');
        if (queryParam) {
            const urlArr = queryParam.split(',');
            const newSelectionArray = _.intersection(_.keys(this.rowsMap), urlArr); // intersection to remove current checked which are no longer useful because of parent value check

            const webSocketEvents: IWebSocketEvents[] = [];
            for (const urlWSEvent of newSelectionArray) if (this.rowsMap[urlWSEvent]) webSocketEvents.push(this.rowsMap[urlWSEvent]);
            this.selectedRows = webSocketEvents;
            this.eventCenterS.webSocketEvents.selectedWebSocketEvents.next(webSocketEvents);
            this.eventCenterS.filterInLog.webSocketIds.next(newSelectionArray);
        }

        if (this.isDependentOnGroup) {
            if (this.eventCenterS.group.webSocketIds.value.length) {
                this.selectedRows = this.generalS.getObjectsFromIdArray(this.eventCenterS.group.webSocketIds.value, this.rowsMap);
                this.eventCenterS.group.webSocketApis.next(this.selectedRows);
            }
        }

        if (this.isLPM) {
            if (this.eventCenterS.group.selectedGroups.value[0]?.queryParams?.webSocketEventNames?.length) {
                const logProfile: ILogProfile = <any>this.eventCenterS.group.selectedGroups.value[0];
                for (const wsEventNames of logProfile?.queryParams?.webSocketEventNames) {
                    if (this.rowsMapName[wsEventNames]) {
                        this.rowsMapName[wsEventNames].saveResponseInLog = (<ILogApiLevelSettings>logProfile.webSocketEventsLog?.[wsEventNames])?.saveResponseInLog || false;
                    }
                }
                this.setResDataInEventCenter();
            }
        }
        setTimeout(() => {
            this.loading.grid = false;
            this.cd.detectChanges();
        }, 100);
    }

    add() {
        this.data.formData = undefined;
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.webSocketEventsManFormC.showModal().then();
    }

    view() {
        this.data.formData = this.selectedRows[0];

        this.data.mode = EFormMode.VIEW;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_VIEW_MODE });
        this.webSocketEventsManFormC.showModal().then();
    }

    edit() {
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.webSocketEventsManFormC.showModal();
    }

    async removePermanentDialog() {
        if (this.selectedRows.length > 1) {
            this.removePermanentBulkDialog();
            return;
        }
        this.confirmationService.confirm({
            message: this.constantsS.webSocketEvents.removePermanentConfirm(this.selectedRows[0]?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        this.loading.grid = true;
        const res = await this.webSocketEventsS.permanentDelete<IWebSocketEvents>(this.selectedRows[0]._id).toPromise();
        this.loading.grid = false;
        if (res.success) {
            this.notificationS.showSuccess(this.constantsS.webSocketEvents.removePermanent);
            this.resetGridAndUrl(); // make it 0 because currently selected row might not available.
            this.loadGridData().then();
            this.selectedRows = [];
        } else {
            this.notificationS.showErrorFromResponse(res, this.constantsS.webSocketEvents.removePermanentError);
        }
    }

    removePermanentBulkDialog() {
        if (this.selectedRows.length < 2) return;
        this.confirmationService.confirm({
            message: this.constantsS.webSocketEvents.removePermanentBulkConfirm(this.selectedRows.length),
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
            const results = await Promise.all(rowsToDelete.map((row) => this.webSocketEventsS.permanentDelete<IWebSocketEvents>(row._id).toPromise()));
            const failedCount = results.filter((res) => !res.success).length;
            if (failedCount === 0) {
                this.notificationS.showSuccess(this.constantsS.webSocketEvents.removePermanentBulk(rowsToDelete.length));
            } else if (failedCount < rowsToDelete.length) {
                this.notificationS.showError(`${rowsToDelete.length - failedCount} of ${rowsToDelete.length} websocket events removed. ${failedCount} failed.`);
            } else {
                this.notificationS.showError(this.constantsS.webSocketEvents.removePermanentBulkError);
            }
            this.resetGridAndUrl();
            this.loadGridData().then();
        } catch (e) {
            this.notificationS.showError(this.constantsS.webSocketEvents.removePermanentBulkError);
        }
        this.loading.grid = false;
    }

    private resetGridAndUrl() {
        this.rows = [];
        this.selectedRows = [];
        this.rowsMap = {};
        this.rowsMapName = {};
        this.eventCenterS.webSocketEvents.selectedWebSocketEvents.next([]);
    }

    dblClickWebSocketEvent() {
        if (this.selectedRows.length) this.edit();
    }

    navigateToTreeView() {
        this.generalS.setViewMode(ELocalStorage.VIEW_MODE_WEB_SOCKET_EVENTS, EViewMode.TREE);
        this.router.navigate(['api-info', 'web-socket-events', 'layout-tree']).then();
    }

    async resetThisUrl() {
        this.eventCenterS.webSocketEvents.selectedWebSocketEvents.next([]);
        await this.navigationCS.setQueryParam(EQueryParam.am_ws_event, null);
    }

    private setResDataInEventCenter() {
        if (this.isDependentOnGroup) {
            this.eventCenterS.group.webSocketApis.next(this.selectedRows);
            this.eventCenterS.group.selectedWebSocket.next(this.selectedRows);
            this.eventCenterS.group.webSocketIds.next(_.map(this.selectedRows, '_id'));
        }
        if (this.isFilterLogTable) this.eventCenterS.filterInLog.webSocketApis.next(this.selectedRows);
    }

    async webSocketEventSelected() {
        this.fillData().then();
        if (this.selectedRows?.[0]) {
            const nameArray = (this.selectedRows[0]?.nameUI || '').split('/');
            this.generalS.setNewTitle(nameArray[nameArray.length - 1], EAPICategory.WEB_SOCKET_EVENT);
        }
    }

    async fillData() {
        if (!this.selectedRows.length) {
            await this.navigationCS.setQueryParam(EQueryParam.am_ws_event, '');
            this.eventCenterS.group.webSocketIds.next([]);
            this.eventCenterS.group.webSocketApis.next([]);
            this.eventCenterS.filterInLog.webSocketIds.next([]);
            this.eventCenterS.filterInLog.webSocketApis.next([]);
            return;
        }
        if (!this.isDependentOnGroup && !this.isFilterLogTable) {
            const wsEvent = (await this.webSocketEventsS.getById<IWebSocketEvents>(this.selectedRows[0]._id).toPromise()).data;

            if (wsEvent._id) { // get instances from apis and set in query param
                await this.navigationCS.setQueryParam(EQueryParam.am_ws_event, wsEvent._id);
                this.eventCenterS.webSocketEvents.selectedWebSocketEvents.next([wsEvent]);
            } else this.resetThisUrl();
        } else {
            this.eventCenterS.group.webSocketIds.next(_.map(this.selectedRows, '_id'));
            this.eventCenterS.group.webSocketApis.next(this.selectedRows);
            if (this.isFilterLogTable) {
                this.eventCenterS.filterInLog.webSocketIds.next(_.map(this.selectedRows, '_id'));
                this.eventCenterS.filterInLog.webSocketApis.next(this.selectedRows);
            }
        }
    }

    checkedChangeGridItem(dataItem: IWebSocketEvents) {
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

    // saveResponseInLogCheckData(dataItem) {
    //     setTimeout(() => {
    //         if (dataItem.saveResponseInLog) {
    //             this.selectedRows.push(dataItem._id);
    //             this.selectedRows = _.uniq(this.selectedRows);
    //         }
    //         this.setResDataInEventCenter();
    //     }, 100); // keep it in timeout to run after digest cycle
    // }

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
}
