import { ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { Router } from '@angular/router';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { ELocalStorage } from 'common/app/enums/ELocalStorage';
import { EViewMode } from 'common/app/enums/EViewMode';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EAPICategory } from 'src/app/enums/shared/EAPICategory';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EQueryParam } from '../../../../../../common/app/enums/EQueryParam';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { EventCenterCS } from '../../../../../../common/app/services/event-center-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { ERequestMethod } from '../../../../../assets/schema-types/types';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { IWebSocketEvents } from '../../../../interfaces/shared/models/IWebSocketEvents';
import { IKTreeBaseItem } from '../../../../interfaces/shared/plugins/k/IKTreeBaseItem';
import { IPrimeNGTreeBaseItem } from '../../../../interfaces/shared/plugins/primeng/IPrimeNGTreeBaseItem';
import { FunctionS } from '../../../../services/models/function.s';
import { WebSocketEventsS } from '../../../../services/models/web-socket-events.s';
import { EventCenterS } from '../../../../services/utils/event-center.s';
import { WebSocketEventsManFormC } from '../web-socket-events-man-form/web-socket-events-man-form.c';

@Component({
    selector: 'app-web-socket-events-tree',
    templateUrl: './web-socket-events-tree.c.html',
    styleUrls: ['../../api-testing/api-list/api-list.c.scss'],
})
export class WebSocketEventsTreeC implements OnInit, OnDestroy {
    @Input('IsReadOnly') isReadOnly = false;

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

    selectedRows: IPrimeNGTreeBaseItem[] = [];
    gridKey = IModelBaseProps._id;
    EAPICategory = EAPICategory;
    ERequestMethod = ERequestMethod;

    public treeNodes: any[] = [];
    public allTreeItemsMap: { [_id: string]: IPrimeNGTreeBaseItem } = {};
    leafSelected: boolean = false;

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
        this.loadTreeData().then();
        this.subscriptions.push(this.data.eventChannel.subscribe((data: IEventData) => {
            if (data.action === EFormAction.SAVED) {
                this.webSocketEventsManFormC.hideModal();
                this.loadTreeData().then();
            } else if (data.action === EFormAction.UPDATED) {
                this.webSocketEventsManFormC.hideModal();
                this.loadTreeData().then();
            }
        }));

        this.generalS.setNewTitle('Web Socket Events');
    }

    add() {
        this.data.formData = undefined;
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.webSocketEventsManFormC.showModal().then();
    }

    edit() {
        if (!this.selectedRows.length) return;
        this.data.formData = this.selectedRows[0].data;

        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.webSocketEventsManFormC.showModal().then();
    }

    getSelectedLeafRows(): IPrimeNGTreeBaseItem[] {
        return (this.selectedRows || []).filter((node) => !node.children?.length);
    }

    isNodeSelected(node: IPrimeNGTreeBaseItem): boolean {
        return !!this.selectedRows?.includes(node);
    }

    async removePermanentDialog() {
        const leafRows = this.getSelectedLeafRows();
        if (leafRows.length > 1) {
            this.removePermanentBulkDialog();
            return;
        }
        if (!this.leafSelected) return;
        this.confirmationService.confirm({
            message: this.constantsS.webSocketEvents.removePermanentConfirm(this.selectedRows[0]?.data?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        this.loading.grid = true;
        const wsEventObj: IWebSocketEvents = this.selectedRows[0].data;
        const res = await this.webSocketEventsS.permanentDelete<IWebSocketEvents>(wsEventObj._id).toPromise();
        this.loading.grid = false;
        if (res.success) {
            this.notificationS.showSuccess(this.constantsS.webSocketEvents.removePermanent);
            this.resetGridAndUrl(); // make it 0 because currently selected row might not available.
            this.loadTreeData().then();
            this.selectedRows = [];
        } else {
            this.notificationS.showErrorFromResponse(res, this.constantsS.webSocketEvents.removePermanentError);
        }
    }

    removePermanentBulkDialog() {
        const leafRows = this.getSelectedLeafRows();
        if (leafRows.length < 2) return;
        this.confirmationService.confirm({
            message: this.constantsS.webSocketEvents.removePermanentBulkConfirm(leafRows.length),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanentBulk();
            },
        });
    }

    async removePermanentBulk() {
        const leafRows = this.getSelectedLeafRows();
        if (leafRows.length < 2) return;
        this.loading.grid = true;
        try {
            const results = await Promise.all(leafRows.map((row) => this.webSocketEventsS.permanentDelete<IWebSocketEvents>(row.data._id).toPromise()));
            const failedCount = results.filter((res) => !res.success).length;
            if (failedCount === 0) {
                this.notificationS.showSuccess(this.constantsS.webSocketEvents.removePermanentBulk(leafRows.length));
            } else if (failedCount < leafRows.length) {
                this.notificationS.showError(`${leafRows.length - failedCount} of ${leafRows.length} websocket events removed. ${failedCount} failed.`);
            } else {
                this.notificationS.showError(this.constantsS.webSocketEvents.removePermanentBulkError);
            }
            this.resetGridAndUrl(); // make it 0 because currently selected row might not available.
            this.loadTreeData().then();
            this.leafSelected = false;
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

    async navigateToGrid() {
        this.generalS.setViewMode(ELocalStorage.VIEW_MODE_WEB_SOCKET_EVENTS, EViewMode.TABLE);
        this.router.navigate(['api-info', 'web-socket-events', 'layout-grid']).then();
    }

    expandAll() {
        this.treeNodes = this.generalS.setTreeExpansion(this.treeNodes, true);
        this.cd.detectChanges();
    }

    collapseAll() {
        this.treeNodes = this.generalS.setTreeExpansion(this.treeNodes, false);
        this.cd.detectChanges();
    }

    async loadTreeData() {
        const treeNodesTemp = (await this.functionS.getWSEventKTree().toPromise()).data;
        for (const item of treeNodesTemp) this.generalS.convertKTreeItemToPrimeNGTreeItem(item);
        const allTreeItemsMapTemp = {};
        this.generalS.getMapOfAllItems(allTreeItemsMapTemp, treeNodesTemp);
        this.generalS.setIsExpandedStateFromOldMap(this.allTreeItemsMap, allTreeItemsMapTemp);

        this.treeNodes = treeNodesTemp;
        this.allTreeItemsMap = allTreeItemsMapTemp;
        this.loading.grid = false;
        this.cd.detectChanges();
    }

    async resetThisUrl() {
        this.eventCenterS.webSocketEvents.selectedWebSocketEvents.next([]);
        await this.navigationCS.setQueryParam(EQueryParam.am_ws_event, null);
    }

    async selectedKeysChange() {
        if (this.selectedRows.length) {
            const selectedItem: IPrimeNGTreeBaseItem = this.selectedRows[0];
            if (!selectedItem.children?.length) {
                this.leafSelected = true;
                if (selectedItem && selectedItem?.label) this.generalS.setNewTitle(selectedItem.label, EAPICategory.WEB_SOCKET_EVENT);
                else this.generalS.setNewTitle('Web Socket Events');
                await this.resetThisUrl();
            } else this.leafSelected = false;
        } else this.leafSelected = false;
    }

    dblClickTreeEvent() {
        if (this.leafSelected && this.selectedRows.length) this.edit();
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
