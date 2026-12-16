import { Injectable } from '@angular/core';
import { HttpClient } from '@angular/common/http';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { BaseServiceS } from './base-service.s';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { IUser } from '../../interfaces/shared/models/IUser';

@Injectable({ providedIn: 'root' })
export class LogProfileS extends BaseServiceS {
    constructor(public http: HttpClient, public authCS: AuthCS<IUser>) {
        super(http, EModelApiPaths.LOG_PROFILE);
    }
}
