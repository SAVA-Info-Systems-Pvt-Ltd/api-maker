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
import { IAmEvent, IAmEvent_P, IAmEventListener } from 'src/app/interfaces/shared/models/IAmEvent';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { MoveS } from 'src/app/services/utils/move.s';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IGeneralProps, IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { EUserType } from '../../../../enums/shared/EUserType';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { AmEventS } from '../../../../services/models/am-event.s';
import { EventListenerFormC } from '../event-listener-form/event-listener-form.c';

@Component({
    selector: 'app-listeners-w',
    templateUrl: './event-listeners-w.c.html',
})
export class EventListenersWC implements OnInit, OnDestroy {
    @Input('IsReadOnly') isReadOnly = false;
    loading = { grid: false };

    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<IAmEventListener> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    rows: IAmEventListener[] = [];
    rowsMap: { [name: string]: IAmEventListener } = {};
    showAll: boolean = false;

    selectedRows: IAmEventListener[] = [];
    gridKey = IGeneralProps.id;
    idCounter = 0;
    EUserType = EUserType;

    @ViewChild('eventListenerFormC') eventListenerFormC: EventListenerFormC;

    constructor(
        private generalS: GeneralCS,
        private notificationS: NotificationCS,
        private navigationCS: NavigationCS,
        private amEventS: AmEventS,
        public authCS: AuthCS<IUser>,
        public constantsS: ConstantsS,
        public eventCenterS: EventCenterS,
        public moveS: MoveS,
        public router: Router,
        private confirmationService: ConfirmationService,
        public cd: ChangeDetectorRef,
    ) {
    }

    ngOnInit(): void {
        this.eventCenterS.amEvents.selectedEventListeners.next([]);
        this.subscriptions.push(this.data.eventChannel.subscribe((data: IEventData) => {
            if (data.action === EFormAction.SAVED) {
                this.eventListenerFormC.hideModal();
                this.loadGridData();
            } else if (data.action === EFormAction.UPDATED) {
                this.eventListenerFormC.hideModal();
                this.loadGridData();
            }
        }));

        this.subscriptions.push(this.eventCenterS.amEvents.selectedEvents.subscribe(async (events: IAmEvent[]) => {
            if (events && events.length) this.loadGridData();
            else this.resetGridAndUrl();
        }));
    }

    loadGridData() {
        this.loading.grid = true;
        try {
            if (this.eventCenterS.amEvents.selectedEvents.value[0]) {
                this.selectedRows = [];
                this.rows = this.eventCenterS.amEvents.selectedEvents.value[0].eventListeners;
                for (const item of this.rows) item.id = this.idCounter++;
                this.rowsMap = _.keyBy(this.rows, this.gridKey);
            } else this.resetGridAndUrl();

            const urlFunctions: string = this.navigationCS.getQueryParam(EQueryParam.am_event_listener);
            if (urlFunctions) {
                const urlArr = urlFunctions.split(',');
                const newSelectionArray = _.intersection(_.keys(this.rowsMap), urlArr); // intersection to remove current checked which are no longer useful because of parent value check

                const selectedListeners: IAmEventListener[] = [];
                for (const urlCollection of newSelectionArray) if (this.rowsMap[urlCollection]) selectedListeners.push(this.rowsMap[urlCollection]);
                this.selectedRows = selectedListeners;
                this.eventCenterS.amEvents.selectedEventListeners.next(selectedListeners);
            }
        } catch (e) {
            console.log(e);
        }
        this.loading.grid = false;
        this.cd.detectChanges();
    }

    add() {
        this.data.formData = undefined;
        this.data.mode = EFormMode.ADD;
        this.data.sourceArr = this.getSourceArr();
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.eventListenerFormC.showModal();
    }

    view() {
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.VIEW;
        this.data.sourceArr = this.getSourceArr();
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_VIEW_MODE });
        this.eventListenerFormC.showModal();
    }

    edit() {
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.EDIT;
        this.data.sourceArr = this.getSourceArr();
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.eventListenerFormC.showModal();
    }

    private getSourceArr() {
        const event: IAmEvent = this.eventCenterS.amEvents.selectedEvents.value[0];
        event.eventListeners = event.eventListeners || [];
        return event.eventListeners;
    }

    async removePermanentDialog() {
        const isBulk = this.selectedRows.length > 1;
        this.confirmationService.confirm({
            message: isBulk
                ? this.constantsS.amEventListeners.removePermanentBulkConfirm(this.selectedRows.length)
                : this.constantsS.amEventListeners.removePermanentConfirm(this.selectedRows[0]?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        if (!this.selectedRows.length) return;
        const isBulk = this.selectedRows.length > 1;
        const removedCount = this.selectedRows.length;
        this.loading.grid = true;
        try {
            if (isBulk) _.pullAll(this.rows, this.selectedRows);
            else _.pull(this.rows, this.selectedRows[0]);
            this.rowsMap = _.keyBy(this.rows, this.gridKey);
            await this.saveEventListenersState();
            this.eventCenterS.eventListenersSavedAndUpdate.next(<any>this.eventCenterS.amEvents.selectedEvents.value[0]);
            if (isBulk) this.notificationS.showSuccess(this.constantsS.amEventListeners.removePermanentBulk(removedCount));
            else this.notificationS.showSuccess(this.constantsS.amEventListeners.removePermanent);
            this.resetGridAndUrl(); // make it 0 because currently selected row might not available.
            this.loadGridData();
        } catch (e) {
            this.notificationS.showError(this.constantsS.amEventListeners.removePermanentError);
        }
        this.loading.grid = false;
    }

    async resetDependents() {
        this.eventCenterS.amEvents.selectedEventListeners.next([]);
        await this.navigationCS.setQueryParam(EQueryParam.am_event_listener, null);
    }

    async eventListenerSelected() {
        this.resetDependents();
        this.fillData();
    }

    private resetGridAndUrl() {
        this.rows = [];
        this.selectedRows = [];
        this.rowsMap = {};
        this.eventCenterS.amEvents.selectedEventListeners.next([]);
    }

    async fillData() {
        if (!this.selectedRows.length) {
            await this.navigationCS.setQueryParam(EQueryParam.am_event_listener, '');
            this.eventCenterS.amEvents.selectedEventListeners.next([]);
            return;
        }
        const listener: IAmEventListener = this.selectedRows[0];
        if (listener.name) { // get instances from apis and set in query param
            await this.navigationCS.setQueryParam(EQueryParam.am_event_listener, listener.name);
            this.eventCenterS.amEvents.selectedEventListeners.next([listener]);
        } else this.resetDependents();
    }

    // async redirectToApiTestingPage(event, testApi: IAmEvent) {
    //     event.stopPropagation();
    //     const atEvent = this.eventCenterS.amEvents.selectedEvents.value[0]._id;
    //     await this.router.navigate(['/api-info/api-testing/testing'], {
    //         queryParams: {
    //             [EQueryParam.at_category]: EAPICategory.EVENTS,
    //             [EQueryParam.at_user]: this.authCS.getUserId(),
    //             [EQueryParam.at_event]: atEvent,
    //             [EQueryParam.at_api]: testApi._id,
    //         },
    //     });
    // }

    dblClickListeners() {
        if (this.selectedRows.length) this.edit();
    }

    copyValue(event: MouseEvent, value: string) {
        event.stopPropagation();
        if (this.generalS.copyToClipboard(value)) this.notificationS.showSuccess('Copied!');
        else this.notificationS.showError('Copy failed');
    }

    async saveEventListenersState() {
        const originalObj = this.eventCenterS.amEvents.selectedEvents.value[0];
        const eventObj: IAmEvent = <any><IAmEvent_P>{
            eventListeners: this.rows,
            name: originalObj.name,
        };
        if (!originalObj) return;
        originalObj.eventListeners = this.rows;

        await this.amEventS.put<IAmEvent>(originalObj._id, eventObj, { select: IModelBaseProps._id }).toPromise();
    }

    ngOnDestroy(): void {
        this.eventCenterS.eventListenersSavedAndUpdate.next(<any>undefined);
        this.generalS.unsubscribe(this.subscriptions);
    }
}
