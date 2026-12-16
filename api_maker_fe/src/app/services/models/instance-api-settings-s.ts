import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { IAPIResponse } from '../../../assets/schema-types/types';
import { environment } from '../../../environments/environment';
import { EInstanceApiWidgetMode } from '../../enums/pages/api-settings/EInstanceApiWidgetMode';
import { EAPIId, EModelApiPaths } from '../../enums/shared/EAPIId';
import { ICollection } from '../../interfaces/shared/db/ICollection';
import { IDatabase } from '../../interfaces/shared/db/IDatabase';
import { IInstanceApiSettings, IInstanceApiSettings_P } from '../../interfaces/shared/models/IInstanceApiSettings';
import { IUser } from '../../interfaces/shared/models/IUser';
import { ISupportedAPI } from '../../interfaces/shared/pages/api-list/ISupportedAPI';
import { BaseServiceS } from './base-service.s';

@Injectable({ providedIn: 'root' })
export class InstanceApiSettingsS extends BaseServiceS {
    constructor(public http: HttpClient, public authCS: AuthCS<IUser>) {
        super(http, EModelApiPaths.INSTANCE_API_SETTINGS);
    }

    public async getSettings(api: ISupportedAPI | ICollection | IDatabase, mode: EInstanceApiWidgetMode): Promise<IInstanceApiSettings> {
        let returnObj: IInstanceApiSettings = <any>undefined;
        if (!api) return returnObj;
        let collectionName;
        let databaseName;
        let apiId;
        if (mode === EInstanceApiWidgetMode.API) {
            const tempItem: ISupportedAPI = <any>api;
            collectionName = tempItem.collectionName;
            apiId = tempItem.id;
            databaseName = tempItem.databaseName;
        } else if (mode === EInstanceApiWidgetMode.Collection) {
            const tempItem: ICollection = <any>api;
            collectionName = tempItem.name;
            apiId = EAPIId.__COLLECTION_SETTINGS__;
            databaseName = tempItem.databaseName;
        } else if (mode === EInstanceApiWidgetMode.Database) {
            const tempItem: IDatabase = <any>api;
            collectionName = EAPIId.__DATABASE_SETTINGS__;
            apiId = EAPIId.__DATABASE_SETTINGS__;
            databaseName = tempItem.db;
        }
        const resp: IAPIResponse<any> = <any>await this.getInstanceApiSettings(<any><IInstanceApiSettings_P>{
            instanceName: api.instanceName,
            databaseName,
            collectionName,
            apiId,
            user: this.authCS.getUserId(),
        }).toPromise();
        if (resp.success && resp.data) returnObj = resp.data;
        return returnObj;
    }

    getInstanceApiSettings<T>(body: IInstanceApiSettings) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-instance-api-settings`, body);
    }
}
