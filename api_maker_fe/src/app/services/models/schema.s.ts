import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { IQueryFormat } from 'src/assets/schema-types/types';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { ISchema, ISchema_P } from '../../interfaces/shared/models/ISchema';
import { IUser } from '../../interfaces/shared/models/IUser';
import { EventCenterS } from '../utils/event-center.s';
import { BaseServiceS } from './base-service.s';

@Injectable({ providedIn: 'root' })
export class SchemaS extends BaseServiceS {
    constructor(
        public http: HttpClient,
        private authCS: AuthCS<IUser>,
        public eventCenterS: EventCenterS,
    ) {
        super(http, EModelApiPaths.SCHEMAS);
    }

    async getSchemaFromIDC(
        instanceName: string,
        databaseName: string,
        collectionName: string,
    ): Promise<ISchema> {
        if (!instanceName || !databaseName || !collectionName) return null;

        const query: IQueryFormat = {
            find: <ISchema_P>{
                instanceName,
                databaseName: <any>{
                    $regex: `^(${databaseName})$`,
                    $options: 'i',
                },
                collectionName,
                active: true,
                user: this.authCS.getUserId(),
            },
        };
        const res = await this.query<ISchema[]>(query).toPromise();
        return res.data.length ? res.data[0] : undefined;
    }
}
