import { Component, OnDestroy, OnInit } from '@angular/core';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EFormMode } from '../../../../../../common/app/enums/EFormMode';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { ConstantsCS } from '../../../../../../common/app/services/constants-c.s';
import { EventCenterCS } from '../../../../../../common/app/services/event-center-c.s';
import { GeneralCS } from '../../../../../../common/app/services/general-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { IHookRecentHit } from '../../../../interfaces/shared/models/IDeploymentHooks';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { DeploymentHooksS } from '../../../../services/models/deployment-hooks-s';
import * as _ from 'lodash';

declare const moment: any;

@Component({
    selector: 'app-hook-recent-hits-from-ips',
    templateUrl: './recent-hits-from-ips-model.c.html',
})
export class RecentHitsFromIpsModelC implements OnInit, OnDestroy {
    loading = { grid: false };
    mode: string = EFormMode.ADD;
    EFormMode = EFormMode;
    callback: Function;
    gridKey = IModelBaseProps._id;
    recentIPHIts: IHookRecentHit[] = [];
    recentIPHitsSelected: string[] = [];
    subscriptions: ISubscription[] = [];

    constructor(
        public generalS: GeneralCS,
        public authCS: AuthCS<IUser>,
        public eventCenterCS: EventCenterCS,
        public constantsCS: ConstantsCS,
        public deploymentHooksS: DeploymentHooksS,
    ) {
    }

    ngOnInit(): void {
    }

    async showModal(mode: string, callback: any) {
        this.mode = mode;
        $('#idRecentHitsOfDeploymentFromIPsModal').modal('show');
        await this.getRecentIPHIts();
        this.callback = callback;
    }

    async getRecentIPHIts() {
        this.loading.grid = true;
        this.recentIPHIts = [];
        const resp = <any>await this.deploymentHooksS.getListOfRecentHitsFormIps({}).toPromise();
        if (resp) {
            this.recentIPHIts = resp.data || [];
            for (const item of this.recentIPHIts) {
                item.time = moment(item.time).toDate();
                item.timeUI = moment(item.time).format(this.constantsCS.DATETIME_FORMAT_USER);
            }
            this.recentIPHIts = _.orderBy(this.recentIPHIts, ['time'], ['desc']);
        }
        this.loading.grid = false;
    }

    async clearRecentIPHIts() {
        this.loading.grid = true;
        const resp = await this.deploymentHooksS.cleatListOfRecentHitsFormIps({}).toPromise();
        if (resp) this.recentIPHIts = [];
        this.loading.grid = false;
    }

    hideModal() {
        $('#idRecentHitsOfDeploymentFromIPsModal').modal('hide');
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
