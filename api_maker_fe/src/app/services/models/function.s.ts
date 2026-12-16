import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { environment } from 'src/environments/environment';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { NotificationCS } from '../../../../common/app/services/notification-c.s';
import { IAPIResponse } from '../../../assets/schema-types/types';
import { EAPICategory } from '../../enums/shared/EAPICategory';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { EApiListResponseFor } from '../../enums/shared/EApiListResponseFor';
import { IUser } from '../../interfaces/shared/models/IUser';
import { ISupportedAPI } from '../../interfaces/shared/pages/api-list/ISupportedAPI';
import { ConstantsS } from '../utils/constants.s';
import { BaseServiceS } from './base-service.s';

@Injectable({ providedIn: 'root' })
export class FunctionS extends BaseServiceS {
    constructor(public http: HttpClient, public authCS: AuthCS<IUser>, public ns: NotificationCS, public cs: ConstantsS) {
        super(http, EModelApiPaths.CUSTOM_APIS);
    }

    /**
     * @param responseFor how much of each API to fetch. Required so every screen states what it
     *        actually renders — the full shape carries each API's code plus every version's and
     *        hook's TS + JS + source map, which only the API Testing page reads.
     */
    getFunctionsAsAPI(responseFor: EApiListResponseFor, headers?: any) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<ISupportedAPI[]>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/custom-api-list-arr`, { responseFor }, { headers });
    }

    getCustomAPITree(headers?: any) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<any>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-custom-apis-tree`, {}, { headers });
    }

    getEventKTree(headers?: any) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<any>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-event-kendo-tree`, {}, { headers });
    }

    getWSEventKTree(headers?: any) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<any>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-ws-event-kendo-tree`, {}, { headers });
    }

    /**
     * Code of the API Testing page the backend keeps for a few seconds under its hash, to run it for the request
     * which names that hash (x-am-code-hash) : the hash. The code goes inside the encrypted channel of the panel.
     */
    async getCodeHash(code: string, apiCategory: EAPICategory, runOnNativeProcess: boolean, codeLanguage?: string, codeRuntime?: string): Promise<string> {
        const apiPath = this.authCS.getUserPath();
        const body: any = {
            code,
            a: apiCategory,
            n: (runOnNativeProcess ?? false).toString(),
        };
        // The language the code is written in and the runtime which runs it : TypeScript on the runtime of the account when not said.
        if (codeLanguage) body.l = codeLanguage;
        if (codeRuntime) body.r = codeRuntime;
        const resp = (await this.http.post<IAPIResponse<{ data: string }>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/is-server-ready`, body).toPromise()).data;
        return resp?.data;
    }
}
