import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { environment } from 'src/environments/environment';
import { GeneralCS } from '../../../../common/app/services/general-c.s';
import { IAPIResponse } from '../../../assets/schema-types/types';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { IApiUser_P } from '../../interfaces/shared/models/IApiUser';
import { ConstantsS } from '../utils/constants.s';
import { BaseServiceS } from './base-service.s';

@Injectable({ providedIn: 'root' })
export class ApiUserS extends BaseServiceS {
    constructor(public http: HttpClient, public generalS: GeneralCS, public CS: ConstantsS) {
        super(http, EModelApiPaths.API_USERS);
    }

    /** The users an API can be tried as. The request goes inside the encrypted channel of the panel. */
    getUserAuthorizationUsersList<T>(body: { data: IApiUser_P }) {
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/token/user-authorization-user-list`, body);
    }
}
