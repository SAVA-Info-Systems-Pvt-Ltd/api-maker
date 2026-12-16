import { ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { Router } from '@angular/router';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { EQueryParam } from 'common/app/enums/EQueryParam';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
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
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { IKTreeBaseItem } from '../../../../interfaces/shared/plugins/k/IKTreeBaseItem';
import { IPrimeNGTreeBaseItem } from '../../../../interfaces/shared/plugins/primeng/IPrimeNGTreeBaseItem';
import { FunctionS } from '../../../../services/models/function.s';
import { EventManFormC } from '../event-man-form/event-man-form.c';

@Component({
    selector: 'app-events-tree',
    templateUrl: './events-tree.c.html',
})
export class EventsTreeC implements OnInit, OnDestroy {
    @Input('IsReadOnly') isReadOnly = false;

    @ViewChild('eventManFormC') eventManFormC: EventManFormC;

    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<IAmEvent> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    showAll: boolean = false;
    selectedRows: IPrimeNGTreeBaseItem[] = [];
    gridKey = IModelBaseProps._id;

    public treeNodes: IPrimeNGTreeBaseItem[] = [];
    public allTreeItemsMap: { [_id: string]: IPrimeNGTreeBaseItem } = {};
    /** event _id → listener count; the tree endpoint does not carry the listeners themselves. */
    public listenerCountMap: { [_id: string]: number } = {};
    public selectByKey = '_id';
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
        private functionS: FunctionS,
        private router: Router,
        private confirmationService: ConfirmationService,
    ) {
    }

    ngOnInit(): void {
        this.loadTreeData().then();
        this.subscriptions.push(this.data.eventChannel.subscribe((data: IEventData) => {
            if (data.action === EFormAction.SAVED) {
                this.eventManFormC.hideModal();
                this.loadTreeData().then();
            } else if (data.action === EFormAction.UPDATED) {
                this.eventManFormC.hideModal();
                this.loadTreeData().then();
            }
        }));

        this.generalS.setNewTitle('Events');
    }

    add() {
        this.data.formData = undefined;
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.eventManFormC.showModal();
    }

    edit() {
        if (!this.selectedRows[0]) return;
        this.data.formData = this.selectedRows[0].data;
        console.log(this.data.formData);
        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.eventManFormC.showModal();
    }

    async clone() {
        this.confirmationService.confirm({
            message: this.constantsS.amEvents.cloneConfirm(this.selectedRows[0]?.data?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                try {
                    if (!this.selectedRows[0]) return;
                    const amEvent: IAmEvent = (await this.amEventS.getById<any>(this.selectedRows[0].data._id).toPromise()).data;
                    delete amEvent._id;
                    delete amEvent.guid;

                    amEvent.name = `event-${Math.random().toString().substr(2, 6)}`;
                    const res = await this.amEventS.post<IAmEvent>(amEvent).toPromise();
                    if (res.success) {
                        this.notificationS.showSuccess(this.constantsS.amEvents.cloneSuccess);
                        await this.loadTreeData();
                    } else this.notificationS.showErrorFromResponse(res, this.constantsS.amEvents.cloneError);
                } catch (e) {
                    this.notificationS.showErrorFromResponse(e.error || e, this.constantsS.amEvents.cloneError);
                }
            },
        });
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
        this.confirmationService.confirm({
            message: this.constantsS.amEvents.removePermanentConfirm(this.selectedRows[0]?.data?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        this.loading.grid = true;
        const res = await this.amEventS.permanentDelete<IAmEvent>(this.selectedRows[0].data._id).toPromise();
        this.loading.grid = false;
        if (res.success) {
            this.notificationS.showSuccess(this.constantsS.amEvents.removePermanent);
            this.resetGridAndUrl(); // make it 0 because currently selected row might not available.
            await this.loadTreeData();
            this.selectedRows = [];
        } else {
            this.notificationS.showErrorFromResponse(res, this.constantsS.amEvents.removePermanentError);
        }
    }

    removePermanentBulkDialog() {
        const leafRows = this.getSelectedLeafRows();
        if (leafRows.length < 2) return;
        this.confirmationService.confirm({
            message: this.constantsS.amEvents.removePermanentBulkConfirm(leafRows.length),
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
            const results = await Promise.all(leafRows.map((row) => this.amEventS.permanentDelete<IAmEvent>(row.data._id).toPromise()));
            const failedCount = results.filter((res) => !res.success).length;
            if (failedCount === 0) {
                this.notificationS.showSuccess(this.constantsS.amEvents.removePermanentBulk(leafRows.length));
            } else if (failedCount < leafRows.length) {
                this.notificationS.showError(`${leafRows.length - failedCount} of ${leafRows.length} events removed. ${failedCount} failed.`);
            } else {
                this.notificationS.showError(this.constantsS.amEvents.removePermanentBulkError);
            }
            this.resetGridAndUrl(); // make it 0 because currently selected row might not available.
            await this.loadTreeData();
            this.selectedRows = [];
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
        await this.resetDependents();
        await this.fillData();
        if (this.selectedRows[0]) this.generalS.setNewTitle(this.selectedRows[0].data?.name, EAPICategory.EVENTS);
        else this.generalS.setNewTitle('Events');
    }

    private resetGridAndUrl() {
        this.selectedRows = [];
        this.eventCenterS.amEvents.selectedEvents.next([]);
    }

    async fillData() {
        const amEventSelected: IAmEvent = this.selectedRows?.[0]?.data;
        if (!amEventSelected) return;
        const amEvent = (await this.amEventS.getById<IAmEvent>(amEventSelected._id).toPromise()).data;

        if (amEvent._id) { // get instances from apis and set in query param
            await this.navigationCS.setQueryParam(EQueryParam.am_events, amEvent._id);
            this.eventCenterS.amEvents.selectedEvents.next([amEvent]);
        } else this.resetDependents().then();
    }

    async openEventsGridPage() {
        this.router.navigate(['api-info', 'am-events', 'layout']).then();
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
        this.loading.grid = true;
        try {
            const treeNodesTemp = (await this.functionS.getEventKTree().toPromise()).data;
            for (const item of treeNodesTemp) this.generalS.convertKTreeItemToPrimeNGTreeItem(item);

            const allTreeItemsMapTemp = {};
            this.generalS.getMapOfAllItems(allTreeItemsMapTemp, treeNodesTemp);
            this.generalS.setIsExpandedStateFromOldMap(this.allTreeItemsMap, allTreeItemsMapTemp);
            this.treeNodes = treeNodesTemp;
            this.allTreeItemsMap = allTreeItemsMapTemp;
            await this.loadListenerCounts();
            this.functionSelected().then();
        } catch (e) {
            console.log(e);
        }

        this.loading.grid = false;
        this.cd.detectChanges();
    }

    /**
     * The tree endpoint carries only `_id` / `name` / `text`, but "how many listeners does this
     * event have" is the one thing that tells an event apart at a glance — the grid view shows it,
     * so the tree does too. One extra query, merged onto the nodes by `_id`.
     */
    private async loadListenerCounts() {
        this.listenerCountMap = {};
        try {
            const res = await this.amEventS.query<IAmEvent[]>(<IQueryFormat>{
                find: <IAmEvent_P>{
                    user: this.authCS.getUserId(),
                    active: true,
                },
                select: <IAmEvent_S>{
                    eventListeners: 1,
                },
            }).toPromise();
            if (!res.success) return;
            for (const amEvent of res.data || []) this.listenerCountMap[amEvent._id] = (amEvent.eventListeners || []).length;
        } catch (e) {
            console.log(e);
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }

    dblClickEvent() {
        if (this.selectedRows.length) this.edit();
    }

    copyValue(event: MouseEvent, value: string) {
        event.stopPropagation();
        if (this.generalS.copyToClipboard(value)) this.notificationS.showSuccess('Copied!');
        else this.notificationS.showError('Copy failed');
    }
}
