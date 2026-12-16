import { Component, Input, OnDestroy, OnInit } from '@angular/core';
import { ConfirmationService } from 'primeng/api';
import { environment } from '../../../../../environments/environment';
import { IQueryFormat } from '../../../../../assets/schema-types/types';
import { ILogProfile, ILogProfile_P, ILogProfile_S } from '../../../../interfaces/shared/models/ILogProfile';
import * as _ from 'lodash';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { ISubscription } from 'rxjs-compat/Subscription';
import { IEventData, IFormDataInstance } from '../../../../../../common/app/enums/IFormDataInstance';
import { NotificationCS } from '../../../../../../common/app/services/notification-c.s';
import { LogProfileS } from '../../../../services/models/logProfile.s';
import { GeneralCS } from '../../../../../../common/app/services/general-c.s';
import { ConstantsS } from '../../../../services/utils/constants.s';
import { NavigationS } from '../../../../services/utils/navigation.s';
import { EventCenterS } from '../../../../services/utils/event-center.s';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { IUser } from '../../../../interfaces/shared/models/IUser';

@Component({
    selector: 'app-log-profile-model',
    templateUrl: './log-profile-model.c.html',
    styles: [],
})
export class LogProfileModelC implements OnInit, OnDestroy {
    @Input() data: IFormDataInstance<ILogProfile>;

    BE_HOST_PORT = environment.BE_HOST_PORT;

    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    rows: ILogProfile[] = [];
    rowsMap: { [_id: string]: ILogProfile } = {};
    showAll: boolean = false;

    /** The rows picked in the grid (the grid hands over rows, not ids) : the first one is the profile to activate. */
    selectedRows: ILogProfile[] = [];
    gridKey = IModelBaseProps._id;

    constructor(private ns: NotificationCS,
                private confirmationService: ConfirmationService,
                private logProfileS: LogProfileS,
                private generalS: GeneralCS,
                private navigationS: NavigationS,
                private authCS: AuthCS<IUser>,
                public eventCenterS: EventCenterS,
                public constantsS: ConstantsS) {
    }

    ngOnInit() {
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            this.loadGridData();
        }));
    }

    loadGridData() {
        this.loading.grid = true;
        const query: IQueryFormat = {
            find: <ILogProfile_P>{
                user: <any>this.authCS.getUserId(),
                active: true,
            },
            select: <ILogProfile_S>{
                name: 1,
                active: 1,
                isDefault: 1,
            },
            sort: {
                name: 1,
            },
        };
        if (this.showAll) delete query.find.active;
        this.subscriptions.push(this.logProfileS.query<ILogProfile[]>(query).subscribe(async (res) => {
            if (res.success) {
                this.rows = res.data;
                this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
                this.selectedRows = []; // the rows of the last load are gone
            }
            this.loading.grid = false;
        }));
    }

    async defaultDialog() {
        this.confirmationService.confirm({
            message: this.constantsS.logProfile.defaultMark(this.selectedRows[0]?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.logProfileDefault();
            },
        });
    }

    async logProfileDefault() {
        const profileId = this.selectedRows[0]?._id;
        if (!profileId) return;
        this.loading.grid = true;
        const logProfileData: ILogProfile_P = {
            _id: profileId,
            user: <any>this.authCS.getUserId(),
            isDefault: true,
        };
        try {
            const res = <any>await this.logProfileS.put<ILogProfile>(profileId, logProfileData, { select: IModelBaseProps._id }).toPromise();
            if (res.success) {
                this.loadGridData();
                this.ns.showSuccess(this.constantsS.logProfile.editSuccess);
                this.hideModal();
                await this.eventCenterS.dashboard.refreshGrid.next(Math.random());
                this.loading.grid = false;
            }
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to load log profile default');
        }
        this.loading.grid = false;
    }

    showModal() {
        $('#logProfileLayout').modal('show');
    }

    hideModal() {
        $('#logProfileLayout').modal('hide');
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
