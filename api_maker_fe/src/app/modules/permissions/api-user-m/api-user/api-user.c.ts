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
import { IApiUser, IApiUser_P, IApiUser_S } from 'src/app/interfaces/shared/models/IApiUser';
import { ApiUserS } from 'src/app/services/models/api-user.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { IQueryFormat } from 'src/assets/schema-types/types';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { ApiUserFormC } from './api-user-form/api-user-form.c';

@Component({
    selector: 'app-w-api-users',
    templateUrl: './api-user.c.html',
    styles: [`
        .copy-cell .copy-icon { opacity: 0; transition: opacity 0.15s ease-in-out; }
        .copy-cell:hover .copy-icon { opacity: 1; }
        .copy-cell .copy-icon:hover { color: var(--am-blue-52); }
    `],
})
export class ApiUserC implements OnInit, OnDestroy {
    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<IApiUser> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    rows: IApiUser[] = [];
    rowsMap: { [_id: string]: IApiUser } = {};
    showAll: boolean = false;

    selectedRows: IApiUser[] = [];
    gridKey = IModelBaseProps._id;

    @ViewChild('apiUserFormC') apiUserFormC: ApiUserFormC;

    constructor(
        private apiUserS: ApiUserS,
        private generalS: GeneralCS,
        private notificationS: NotificationCS,
        private navigationCS: NavigationCS,
        private authCS: AuthCS<IUser>,
        public constantsS: ConstantsS,
        private confirmationService: ConfirmationService,
        public eventCenterS: EventCenterS,
    ) {
    }

    ngOnInit(): void {
        this.eventCenterS.apiUser.selectedApiUsers.next([]);
        this.loadGridData();
        this.subscriptions.push(this.data.eventChannel.subscribe((data: IEventData) => {
            if (data.action === EFormAction.SAVED) {
                this.apiUserFormC.hideModal();
                this.loadGridData();
            } else if (data.action === EFormAction.UPDATED) {
                this.apiUserFormC.hideModal();
                this.loadGridData();
            }
        }));
        this.generalS.setNewTitle('API Users');
    }

    loadGridData() {
        this.loading.grid = true;
        const query: IQueryFormat = {
            find: <IApiUser_P>{
                user: this.authCS.getUserId(),
                active: true,
            },
            select: <IApiUser_S>{
                name: 1,
                username: 1,
                active: 1,
            },
            sort: {
                name: 1,
            },
        };
        if (this.showAll) delete query.find.active;
        this.subscriptions.push(this.apiUserS.query<IApiUser[]>(query).subscribe(async (res) => {
            if (res.success) {
                this.selectedRows = [];
                this.rows = res.data;
                this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
                // The API user the address names (a link of the security report), else the first one.
                const named = this.navigationCS.getQueryParam(EQueryParam.api_user);
                const selected = (named && this.rowsMap[named]) || this.rows[0];
                if (selected?._id) {
                    const apiUser = (await this.apiUserS.getById<IApiUser>(selected._id).toPromise()).data;
                    if (apiUser._id) { // get instances from apis and set in query param
                        await this.navigationCS.setQueryParam(EQueryParam.api_user, apiUser._id);
                        this.eventCenterS.apiUser.selectedApiUsers.next([apiUser]);
                        this.selectedRows = [apiUser];
                        await this.fillData();
                    }
                }
            }
            this.generalS.setNewTitle('API Users');
            this.loading.grid = false;
        }));
    }

    add() {
        this.data.formData = undefined;
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.apiUserFormC.showModal();
    }

    view() {
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.VIEW;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_VIEW_MODE });
        this.apiUserFormC.showModal();
    }

    edit() {
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.apiUserFormC.showModal();
    }

    async removePermanentDialog() {
        this.confirmationService.confirm({
            message: this.constantsS.apiUser.removePermanentConfirm(this.selectedRows[0]?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        this.loading.grid = true;
        const res = await this.apiUserS.permanentDelete<IApiUser>(this.selectedRows[0]._id).toPromise();
        this.loading.grid = false;
        if (res.success) {
            this.notificationS.showSuccess(this.constantsS.apiUser.removePermanent);
            this.resetSelectedRows(); // make it 0 because currently selected row might not available.
            this.loadGridData();
        } else {
            this.notificationS.showErrorFromResponse(res, this.constantsS.apiUser.removePermanentError);
        }
    }

    resetSelectedRows() {
        this.selectedRows.length = 0;
        this.eventCenterS.apiUser.selectedApiUsers.next([]);
    }

    async resetDependents() {
        this.eventCenterS.apiUser.selectedApiUsers.next([]);
        await this.navigationCS.setQueryParam(EQueryParam.api_user, null);
    }

    async apiUserSelected() {
        await this.resetDependents();
        // this.selectedRows = this.generalS.getSelectedRowIds(event, this.gridKey);
        await this.fillData();
    }

    async fillData() {
        if (!this.selectedRows.length) {
            await this.navigationCS.setQueryParam(EQueryParam.api_user, '');
            this.eventCenterS.apiUser.selectedApiUsers.next([]);
            return;
        }
        const apiUser = (await this.apiUserS.getById<IApiUser>(this.selectedRows[0]._id).toPromise()).data;
        if (apiUser._id) { // get instances from apis and set in query param
            await this.navigationCS.setQueryParam(EQueryParam.api_user, apiUser._id);
            this.eventCenterS.apiUser.selectedApiUsers.next([apiUser]);
        } else this.resetDependents().then();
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

    dblClickUsers() {
        if (this.selectedRows.length) this.edit();
    }
}
