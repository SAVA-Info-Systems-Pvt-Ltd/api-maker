import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { IAPIResponse } from '../../../assets/schema-types/types';
import { environment } from '../../../environments/environment';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { IUser } from '../../interfaces/shared/models/IUser';
import { BaseServiceS } from './base-service.s';

@Injectable({ providedIn: 'root' })
export class DeploymentHooksS extends BaseServiceS {
    constructor(public http: HttpClient, public authCS: AuthCS<IUser>) {
        super(http, EModelApiPaths.DEPLOYMENT_HOOKS);
    }

    getListOfRecentHitsFormIps(body: any) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<any[]>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-list-of-recent-hits-from-ips`, body);
    }

    cleatListOfRecentHitsFormIps(body: any) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<any[]>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/clear-list-of-recent-hits-from-ips`, body);
    }
}
