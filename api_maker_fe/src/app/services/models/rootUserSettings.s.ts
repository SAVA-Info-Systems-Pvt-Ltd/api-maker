import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { environment } from 'src/environments/environment';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { IAPIResponse } from '../../../assets/schema-types/types';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { IUser } from '../../interfaces/shared/models/IUser';
import { BaseServiceS } from './base-service.s';

@Injectable({ providedIn: 'root' })
export class RootUserSettingsS extends BaseServiceS {
    constructor(public http: HttpClient, public authCS: AuthCS<IUser>) {
        super(http, EModelApiPaths.ROOT_USER_SETTINGS);
    }

    saveRootUserSettings<T>(body: T) {
        return this.http.put<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/set-root-user-settings`, body).toPromise();
    }

    getRootUserSettings() {
        return this.http.get<IAPIResponse<any>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/get-root-user-settings`);
    }

    verifyRootUserSettings<T>(body: T) {
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/verify-root-user-settings`, body).toPromise();
    }
}
