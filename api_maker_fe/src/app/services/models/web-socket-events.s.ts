import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { IAPIResponse, IQueryFormat } from '../../../assets/schema-types/types';
import { environment } from '../../../environments/environment';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { IUser } from '../../interfaces/shared/models/IUser';
import { BaseServiceS } from './base-service.s';

@Injectable({ providedIn: 'root' })
export class WebSocketEventsS extends BaseServiceS {
    constructor(public http: HttpClient, public authCS: AuthCS<IUser>) {
        super(http, EModelApiPaths.WEB_SOCKET_EVENTS);
    }

    getWSEventKGrid(queryFormat: IQueryFormat, headers?: any) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<any>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-ws-event-kendo-grid`, queryFormat, { headers });
    }

    loadWebSocketEventCanUserConnectCode<T>(headers?: any) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/web-socket-user-can-connect-api-list`, {}, { headers });
    }
}
