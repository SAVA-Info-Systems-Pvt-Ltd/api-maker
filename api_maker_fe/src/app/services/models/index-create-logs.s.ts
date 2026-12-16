import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { IUser } from '../../interfaces/shared/models/IUser';
import { BaseServiceS } from './base-service.s';

@Injectable({ providedIn: 'root' })
export class IndexCreateLogsS extends BaseServiceS {
    constructor(
        public http: HttpClient,
        public authCS: AuthCS<IUser>,
    ) {
        super(http, EModelApiPaths.INDEX_CREATE_LOGS);
    }
}
