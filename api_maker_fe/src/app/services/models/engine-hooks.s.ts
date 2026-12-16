import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { IAPIResponse } from '../../../assets/schema-types/types';
import { environment } from '../../../environments/environment';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { IEngineHookCall } from '../../interfaces/shared/models/IEngineHook';
import { IUser } from '../../interfaces/shared/models/IUser';
import { BaseServiceS } from './base-service.s';

@Injectable({ providedIn: 'root' })
export class EngineHooksS extends BaseServiceS {
    constructor(public http: HttpClient, public authCS: AuthCS<IUser>) {
        super(http, EModelApiPaths.ENGINE_HOOKS);
    }

    /** The calls of a webhook, the newest first. */
    recentCalls(hookId: string) {
        return this.http.post<IAPIResponse<IEngineHookCall[]>>(`${environment.BE_HOST_PORT_SITES}${this.modelPath}/${this.authCS.getUserPath()}/recent-calls`, { hookId });
    }

    clearRecentCalls(hookId: string) {
        return this.http.post<IAPIResponse<IEngineHookCall[]>>(`${environment.BE_HOST_PORT_SITES}${this.modelPath}/${this.authCS.getUserPath()}/clear-recent-calls`, { hookId });
    }
}
