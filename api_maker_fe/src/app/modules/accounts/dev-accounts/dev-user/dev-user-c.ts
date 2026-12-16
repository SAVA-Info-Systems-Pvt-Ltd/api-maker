import { Component, EventEmitter, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { EQueryParam } from 'common/app/enums/EQueryParam';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EUserType } from 'src/app/enums/shared/EUserType';
import { IUser, IUser_P, IUser_S } from 'src/app/interfaces/shared/models/IUser';
import { UserS } from 'src/app/services/models/user.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { IQueryFormat } from 'src/assets/schema-types/types';
import { ConstantsCS } from '../../../../../../common/app/services/constants-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { DevUserFormC } from './dev-user-form/dev-user-form-c';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { Router } from '@angular/router';
import { ConfirmationService } from 'primeng/api';

declare let moment: any;

@Component({
    selector: 'app-w-dev-users',
    templateUrl: './dev-user-c.html',
    styleUrls: ['./dev-user-c.scss'],
})
export class DevUserC implements OnInit, OnDestroy {
    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<IUser> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    rows: IUser[] = [];
    rowsMap: { [_id: string]: IUser } = {};
    showAll: boolean = false;

    // Single-selected card id (drives the URL user query-param that dependents read).
    selectedId: string = null;
    gridKey = IModelBaseProps._id;

    @ViewChild('devUserFormC') devUserFormC: DevUserFormC;

    constructor(
        private userS: UserS,
        private generalS: GeneralCS,
        private notificationS: NotificationCS,
        private navigationCS: NavigationCS,
        public constantsCS: ConstantsCS,
        private authCS: AuthCS<IUser>,
        public eventCenterS: EventCenterS,
        private confirmationService: ConfirmationService,
        private router: Router,
    ) {
    }

    ngOnInit(): void {
        this.eventCenterS.user.selectedUsers.next([]);
        this.loadGridData();
        this.subscriptions.push(this.data.eventChannel.subscribe((data: IEventData) => {
            if (data.action === EFormAction.SAVED) {
                this.devUserFormC.hideModal();
                this.loadGridData();
            } else if (data.action === EFormAction.UPDATED) {
                this.devUserFormC.hideModal();
                this.loadGridData();
            }
        }));
        this.generalS.setNewTitle('Developer Accounts');
    }

    loadGridData() {
        this.loading.grid = true;
        const query: IQueryFormat = {
            find: <IUser_P>{
                active: true,
                userType: EUserType.DEVELOPER,
                user: <any>this.authCS.getUserId(),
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
                this.rows = res.data;
                this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
                // Drop the selection if the previously-selected user no longer exists.
                if (this.selectedId && !this.rowsMap[this.selectedId]) this.selectedId = null;
            }
            const urlUserId = this.navigationCS.getQueryParam(EQueryParam.user);
            if (this.rowsMap[urlUserId]) {
                this.selectedId = urlUserId;
                this.eventCenterS.user.selectedUsers.next([this.rowsMap[urlUserId]]);
                await this.fillData();
            }
            this.loading.grid = false;
        }));
    }

    add() {
        this.data.formData = undefined;
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.devUserFormC.showModal();
    }

    view(devUser: IUser) {
        this.data.formData = devUser;
        this.data.mode = EFormMode.VIEW;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_VIEW_MODE });
        this.devUserFormC.showModal();
    }

    edit(devUser: IUser) {
        this.data.formData = devUser;
        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.devUserFormC.showModal();
    }

    async removePermanentDialog(devUser: IUser) {
        this.confirmationService.confirm({
            message: this.constantsCS.devUser.removePermanentConfirm(devUser?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent(devUser);
            },
        });
    }

    async removePermanent(devUser: IUser) {
        this.loading.grid = true;
        const res = await this.userS.permanentDelete<IUser>(devUser._id).toPromise();
        this.loading.grid = false;
        if (res.success) {
            this.notificationS.showSuccess(this.constantsCS.devUser.removePermanent);
            if (this.selectedId === devUser._id) this.selectedId = null; // clear selection if it was the removed one.
            this.resetDependents(); // dependents no longer point at a valid selection.
            this.loadGridData();
        } else {
            this.notificationS.showErrorFromResponse(res, this.constantsCS.devUser.removePermanentError);
        }
    }

    async resetDependents() {
        this.eventCenterS.user.selectedUsers.next([]);
        await this.navigationCS.setQueryParam(EQueryParam.user, null);
    }

    /** Card click → toggle single selection and sync the URL user query-param. */
    async devUserSelected(devUser: IUser) {
        this.selectedId = this.selectedId === devUser._id ? null : devUser._id;
        await this.resetDependents();
        await this.fillData();
    }

    async fillData() {
        if (!this.selectedId) {
            await this.navigationCS.setQueryParam(EQueryParam.user, '');
            this.eventCenterS.user.selectedUsers.next([]);
            return;
        }
        const adminUser = (await this.userS.getById<IUser>(this.selectedId).toPromise()).data;

        if (adminUser._id) { // get instances from apis and set in query param
            await this.navigationCS.setQueryParam(EQueryParam.user, adminUser._id);
            this.eventCenterS.user.selectedUsers.next([adminUser]);
        } else this.resetDependents();
    }

    /** Copy a developer user's email to the clipboard with a confirmation toast. */
    copyEmail(devUser: IUser) {
        try {
            navigator.clipboard.writeText(devUser.email);
            this.notificationS.showSuccess('Email copied to clipboard.');
        } catch (e) {
            this.notificationS.showError('Unable to copy email.');
        }
    }

    /** Copy a developer user's API path to the clipboard with a confirmation toast. */
    copyApiPath(devUser: IUser) {
        try {
            navigator.clipboard.writeText(devUser.apiPath);
            this.notificationS.showSuccess('API Path copied to clipboard.');
        } catch (e) {
            this.notificationS.showError('Unable to copy API Path.');
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
