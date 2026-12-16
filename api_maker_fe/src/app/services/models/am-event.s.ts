import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { environment } from 'src/environments/environment';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { IAPIResponse } from '../../../assets/schema-types/types';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { IAmEvent } from '../../interfaces/shared/models/IAmEvent';
import { IUser } from '../../interfaces/shared/models/IUser';
import { ISupportedAPI } from '../../interfaces/shared/pages/api-list/ISupportedAPI';
import { BaseServiceS } from './base-service.s';

@Injectable({ providedIn: 'root' })
export class AmEventS extends BaseServiceS {
    constructor(public http: HttpClient, public authCS: AuthCS<IUser>) {
        super(http, EModelApiPaths.AM_EVENTS);
    }

    getEventsAsAPI(event: IAmEvent) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<ISupportedAPI[]>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/${event._id}/events-api-list-arr`, {});
    }
}
