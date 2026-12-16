import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { IQueryFormat } from 'src/assets/schema-types/types';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { ISecret, ISecret_P, ISecret_S } from '../../interfaces/shared/models/ISecret';
import { IUser } from '../../interfaces/shared/models/IUser';
import { BaseServiceS } from './base-service.s';

@Injectable({ providedIn: 'root' })
export class SecretS extends BaseServiceS {
    constructor(public http: HttpClient, public authCS: AuthCS<IUser>) {
        super(http, EModelApiPaths.SECRETS);
    }

    async getActiveSecretsOfUser(select?: ISecret): Promise<ISecret[]> {
        const secretQuery: IQueryFormat = {
            find: <ISecret_P>{
                user: <any>this.authCS.getUserId(),
                active: true,
            },
            select: select || <ISecret_S>{
                name: 1,
                isDefault: 1,
            },
        };
        const secrets: ISecret[] = ((await this.query<ISecret[]>(secretQuery).toPromise())?.data || []);
        return secrets;
    }
}
