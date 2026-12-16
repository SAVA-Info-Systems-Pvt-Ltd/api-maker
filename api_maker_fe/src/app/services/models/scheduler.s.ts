import { Injectable } from '@angular/core';
import { HttpClient } from '@angular/common/http';
import { IAPIResponse } from '../../../assets/schema-types/types';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { BaseServiceS } from './base-service.s';
import { environment } from 'src/environments/environment';
import { ISupportedAPI } from '../../interfaces/shared/pages/api-list/ISupportedAPI';
import { NotificationCS } from '../../../../common/app/services/notification-c.s';
import { ConstantsS } from '../utils/constants.s';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { IUser } from '../../interfaces/shared/models/IUser';
import { ISchedulerRunInfoRequest, ISchedulerRunInfoResponse, ISchedulersRunningOn } from '../../interfaces/shared/models/ISchedulerRunInfo';

@Injectable({ providedIn: 'root' })
export class SchedulerS extends BaseServiceS {
    constructor(public http: HttpClient, public authCS: AuthCS<IUser>, public ns: NotificationCS, public cs: ConstantsS) {
        super(http, EModelApiPaths.SCHEDULERS);
    }

    isCronExpressionValid<T>(expr: string) {
        return this.http.get<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/cron/is-expression-valid`, { params: { expr } });
    }

    /** Upcoming runs of the given intervals and, for a saved scheduler, its state and its recent runs. */
    runInfo(body: ISchedulerRunInfoRequest) {
        return this.http.post<IAPIResponse<ISchedulerRunInfoResponse>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/run-info`, body).toPromise();
    }

    /** The server which runs each scheduler of the account, by the id of the scheduler. */
    runningOn() {
        return this.http.get<IAPIResponse<ISchedulersRunningOn>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/running-on`).toPromise();
    }

    getSchedulersAsAPI() {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<ISupportedAPI[]>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/schedulers-list-arr`, {});
    }
}
