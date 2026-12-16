import { Component, EventEmitter, Input, OnDestroy, OnInit } from '@angular/core';
import { IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { debounceTime } from 'rxjs/operators';
import { IApiUser } from 'src/app/interfaces/shared/models/IApiUser';
import { IGroup, IGroup_P, IGroup_S } from 'src/app/interfaces/shared/models/IGroup';
import { GroupS } from 'src/app/services/models/group.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { NavigationS } from 'src/app/services/utils/navigation.s';
import { IAPIResponse, IQueryFormat } from 'src/assets/schema-types/types';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { IGroupProps, IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { ApiUserS } from '../../../../services/models/api-user.s';

@Component({
    selector: 'app-w-api-group-list',
    templateUrl: './api-group-list-c.html',
    styles: [`
        :host ::ng-deep .copy-icon { opacity: 0; transition: opacity 0.2s; }
        :host ::ng-deep tr:hover .copy-icon { opacity: 1; }
        :host ::ng-deep .copy-icon:hover { color: var(--am-blue-66) !important; }
        :host ::ng-deep .copy-cell { display: inline-flex; align-items: center; }
    `],
})
export class ApiGroupListC implements OnInit, OnDestroy {
    @Input('showCheckbox') showCheckbox = true;
    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<IGroup> = {
        eventChannel: new EventEmitter(),
    };

    rows: IGroup[] = [];
    rowsMap: { [name: string]: IGroup } = {};

    selectedRows: IGroup[] = [];
    gridKey = IGroupProps.name;

    constructor(
        private groupS: GroupS,
        private generalS: GeneralCS,
        private notificationS: NotificationCS,
        private navigationS: NavigationS,
        private authCS: AuthCS<IUser>,
        private apiUserS: ApiUserS,
        public constantsS: ConstantsS,
        public eventCenterS: EventCenterS,
    ) {
    }

    ngOnInit(): void {
        this.eventCenterS.apiUser.selectedGroups.next([]);
        this.subscriptions.push(this.eventCenterS.apiUser.selectedApiUsers.pipe(debounceTime(10)).subscribe(async (apiUsers: IApiUser[]) => { // keep debounceTime to prevent console error.
            if (apiUsers.length) await this.loadGridData();
            else this.resetList();
        }));
    }

    async loadGridData() {
        this.loading.grid = true;
        const query: IQueryFormat = {
            find: <IGroup_P>{
                user: this.authCS.getUserId(),
                active: true,
            },
            select: <IGroup_S>{ name: 1 },
            sort: {
                name: 1,
            },
        };
        const res: IAPIResponse<IGroup[]> = await this.groupS.query<IGroup[]>(query).toPromise();
        if (res.success) {
            this.selectedRows = [];
            this.rows = res.data;
            this.rowsMap = _.keyBy(this.rows, 'name');
            const selectedUserGroupNames = <any>this.eventCenterS.apiUser.selectedApiUsers.value[0].groupNames || [];
            // This section is useful for data cleanup. Do not add non existing groups in the selected array so on save they will be removed automatically.
            const newGroups = [];
            for (const selectedUserGroup of selectedUserGroupNames) if (this.rowsMap[selectedUserGroup]) newGroups.push(this.rowsMap[selectedUserGroup]);
            this.selectedRows = newGroups;
            // Names, the way apiGroupSelected() publishes them : "Save" writes this list into groupNames. With ids here, a save
            // which followed no change of the list replaced the group names of the API user by ids, and it lost its permissions.
            this.eventCenterS.apiUser.selectedGroups.next(_.map(this.selectedRows, this.gridKey));
        }
        this.loading.grid = false;
    }

    async resetList() {
        this.rows = [];
        this.rowsMap = {};
        this.selectedRows.length = 0;
        this.eventCenterS.apiUser.selectedGroups.next([]);
    }

    async apiGroupSelected() {
        this.eventCenterS.apiUser.selectedGroups.next(_.map(this.selectedRows, this.gridKey));
    }

    // async fillData() {
    //     if (!this.eventCenterS.apiUser.selectedGroups.value.length) {
    //         await this.navigationS.setQueryParameter(EQueryParam.api_groups, '');
    //         return;
    //     }
    //     let apiUser = (await this.groupS.getById<IGroup>(this.eventCenterS.apiUser.selectedGroups.value[0]._id).toPromise()).data;
    //
    //     // get instances from apis and set in query param
    //     if (apiUser._id) {
    //         await this.navigationS.setQueryParameter(EQueryParam.api_groups, apiUser._id);
    //     } else this.resetDependents();
    // }

    async saveUserPermissions() {
        const saveMe: IApiUser = JSON.parse(JSON.stringify(this.eventCenterS.apiUser.selectedApiUsers.value[0]));
        saveMe.user = this.authCS.getUserId();
        saveMe.groupNames = <any>this.eventCenterS.apiUser.selectedGroups.value || [];
        this.loading.grid = true;
        const res = await this.apiUserS.put(saveMe._id, saveMe, { select: IModelBaseProps._id }).toPromise();
        if (res && res.success) this.notificationS.showSuccess('User updated successfully.');
        this.loading.grid = false;
    }

    copyValue(event: MouseEvent, value: string) {
        event.stopPropagation();
        if (this.generalS.copyToClipboard(value)) this.notificationS.showSuccess('Copied!');
        else this.notificationS.showError('Copy failed');
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
