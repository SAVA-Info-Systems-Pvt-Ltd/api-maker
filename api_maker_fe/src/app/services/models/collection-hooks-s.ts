import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { NotificationCS } from '../../../../common/app/services/notification-c.s';
import { IAPIResponse, IBaseParams } from '../../../assets/schema-types/types';
import { environment } from '../../../environments/environment';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { IUser } from '../../interfaces/shared/models/IUser';
import { ISupportedAPI } from '../../interfaces/shared/pages/api-list/ISupportedAPI';
import { ConstantsS } from '../utils/constants.s';
import { BaseServiceS } from './base-service.s';

@Injectable({ providedIn: 'root' })
export class CollectionHooksS extends BaseServiceS {
    constructor(public http: HttpClient, public authCS: AuthCS<IUser>, public ns: NotificationCS, public cs: ConstantsS) {
        super(http, EModelApiPaths.COLLECTION_HOOKS);
    }

    async getCollectionHooksAsAPI(hookType: 'pre' | 'post', instanceName: string, database: string, collection: string) {
        const apiPath = this.authCS.getUserPath();
        const body: IBaseParams = {
            instanceName,
            database,
            collection,
            hookType,
        };
        return this.http.post<IAPIResponse<ISupportedAPI[]>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/collection-hooks-list-arr`, body).toPromise();
    }
}
