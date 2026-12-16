import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { IAPIResponse } from '../../../assets/schema-types/types';
import { environment } from '../../../environments/environment';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { IAdminDashboards } from '../../interfaces/shared/models/IAdminDashboards';
import { IUser } from '../../interfaces/shared/models/IUser';
import { EventCenterS } from '../utils/event-center.s';
import { BaseServiceS } from './base-service.s';

@Injectable({ providedIn: 'root' })
export class AdminDashboardsS extends BaseServiceS {
    constructor(
        public http: HttpClient,
        private authCS: AuthCS<IUser>,
        public eventCenterS: EventCenterS,
    ) {
        super(http, EModelApiPaths.ADMIN_DASHBOARDS);
    }

    async getAdminDashboard(): Promise<IAdminDashboards> {
        const adminUserId = this.authCS.getUserId();
        const out = await this.http.get<IAPIResponse<IAdminDashboards>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/get-admin-dashboard/${adminUserId}`).toPromise();
        return out.data;
    }
}
