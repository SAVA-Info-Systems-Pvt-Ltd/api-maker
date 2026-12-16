import { Component, EventEmitter, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { EQueryParam } from 'common/app/enums/EQueryParam';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EUserType } from 'src/app/enums/shared/EUserType';
import { IUser, IUser_P, IUser_S } from 'src/app/interfaces/shared/models/IUser';
import { UserS } from 'src/app/services/models/user.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { IQueryFormat } from 'src/assets/schema-types/types';
import { ConstantsCS } from '../../../../../../common/app/services/constants-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { AdminUserFormC } from './admin-user-form/admin-user-form-c';

@Component({
    selector: 'app-w-admin-users',
    templateUrl: './admin-user-c.html',
    styles: [`
        .copy-cell .copy-icon { opacity: 0; transition: opacity 0.15s ease-in-out; }
        .copy-cell:hover .copy-icon { opacity: 1; }
        .copy-cell .copy-icon:hover { color: var(--am-blue-52); }
    `],
})
export class AdminUserC implements OnInit, OnDestroy {
    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<IUser> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    rows: IUser[] = [];
    rowsMap: { [_id: string]: IUser } = {};
    showAll: boolean = true;

    selectedRows: IUser[] = [];
    gridKey = IModelBaseProps._id;

    @ViewChild('adminUserFormC') adminUserFormC: AdminUserFormC;

    constructor(
        private userS: UserS,
        private generalS: GeneralCS,
        private notificationS: NotificationCS,
        private confirmationService: ConfirmationService,
        private navigationCS: NavigationCS,
        public constantsCS: ConstantsCS,
        public eventCenterS: EventCenterS,
    ) {
    }

    ngOnInit(): void {
        this.eventCenterS.user.selectedUsers.next([]);
        this.loadGridData();
        this.subscriptions.push(this.data.eventChannel.subscribe((data: IEventData) => {
            if (data.action === EFormAction.SAVED) {
                this.adminUserFormC.hideModal();
                this.loadGridData();
            } else if (data.action === EFormAction.UPDATED) {
                this.adminUserFormC.hideModal();
                this.loadGridData();
            }
        }));
    }

    loadGridData() {
        this.loading.grid = true;
        const query: IQueryFormat = {
            find: <IUser_P>{
                active: true,
                userType: <any>{
                    $in: [EUserType.ROOT, EUserType.ADMIN],
                },
            },
            select: <IUser_S>{
                name: 1,
                email: 1,
                apiPath: 1,
                active: 1,
                userType: 1,
            },
            sort: {
                name: 1,
            },
        };
        if (this.showAll) delete query.find.active;
        this.subscriptions.push(this.userS.query<IUser[]>(query).subscribe(async (res) => {
            if (res.success) {
                this.selectedRows = [];
                this.rows = res.data;
                this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
            }
            const urlUserId = this.navigationCS.getQueryParam(EQueryParam.user);
            if (this.rowsMap[urlUserId]) {
                this.eventCenterS.user.selectedUsers.next([this.rowsMap[urlUserId]]);
                this.selectedRows = [this.rowsMap[urlUserId]];
                await this.fillData();
            }
            this.loading.grid = false;
        }));
    }

    add() {
        this.data.formData = undefined;
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.adminUserFormC.showModal();
    }

    view() {
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.VIEW;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_VIEW_MODE });
        this.adminUserFormC.showModal();
    }

    edit() {
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.adminUserFormC.showModal();
    }

    async removePermanentDialog() {
        this.confirmationService.confirm({
            message: this.constantsCS.user.removePermanentConfirm(this.selectedRows[0]?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        this.loading.grid = true;
        const res = await this.userS.permanentDelete<IUser>(this.selectedRows[0]._id).toPromise();
        this.loading.grid = false;
        if (res.success) {
            this.notificationS.showSuccess(this.constantsCS.user.removePermanent);
            this.resetSelectedRows(); // make it 0 because currently selected row might not available.
            this.loadGridData();
        } else {
            this.notificationS.showErrorFromResponse(res, this.constantsCS.user.removePermanentError);
        }
    }

    resetSelectedRows() {
        this.selectedRows.length = 0;
        this.eventCenterS.user.selectedUsers.next([]);
    }

    async resetDependents() {
        this.eventCenterS.user.selectedUsers.next([]);
        await this.navigationCS.setQueryParam(EQueryParam.user, null);
    }

    async adminUserSelected(event) {
        this.selectedRows = event;
        this.resetDependents();
        // this.selectedRows = this.generalS.getSelectedRowIds(event, this.gridKey);
        this.fillData();
    }

    async fillData() {
        if (!this.selectedRows.length) {
            await this.navigationCS.setQueryParam(EQueryParam.user, '');
            this.eventCenterS.user.selectedUsers.next([]);
            return;
        }
        const adminUser = (await this.userS.getById<IUser>(this.selectedRows[0]._id).toPromise()).data;

        if (adminUser._id) { // get instances from apis and set in query param
            await this.navigationCS.setQueryParam(EQueryParam.user, adminUser._id);
            this.eventCenterS.user.selectedUsers.next([adminUser]);
        } else this.resetDependents();
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }

    dblClickUsers() {
        if (this.selectedRows.length) this.edit();
    }

    async copyValue(event: MouseEvent, value: string) {
        event.stopPropagation();
        if (!value) return;
        const ok = await this.generalS.copyToClipboard(value);
        if (ok) this.notificationS.showSuccess(`Copied "${value}" to clipboard.`);
        else this.notificationS.showError('Unable to copy to clipboard.');
    }
}
