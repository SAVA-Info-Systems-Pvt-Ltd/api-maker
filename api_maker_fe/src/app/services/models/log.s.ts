import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { IAPIResponse } from '../../../assets/schema-types/types';
import { environment } from '../../../environments/environment';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { ILog } from '../../interfaces/shared/models/ILog';
import { ILogExportRequest, ILogQueryRequest, ILogQueryResponse } from '../../interfaces/shared/models/ILogSearch';
import { BaseServiceS } from './base-service.s';

@Injectable({ providedIn: 'root' })
export class LogS extends BaseServiceS {
    constructor(public http: HttpClient) {
        super(http, EModelApiPaths.LOGS);
    }

    clearUserLogs(adminId: string) {
        return this.http.post<IAPIResponse<any>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/user-logs/clear`, { adminId });
    }

    /**
     * One screenful of the Log Explorer. The `include` flags on the request decide how much of it is
     * computed, so paging asks for rows only while a filter change asks for everything in one trip.
     */
    explorerQuery(body: ILogQueryRequest) {
        return this.http.post<IAPIResponse<ILogQueryResponse>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/explorer/query`, body).toPromise();
    }

    /** Full document of one event, including the parts the table never loads (payloads, headers, logs). */
    explorerDetail(id: string) {
        return this.http.get<IAPIResponse<ILog>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/explorer/detail/${id}`).toPromise();
    }

    explorerExport(body: ILogExportRequest) {
        return this.http.post<IAPIResponse<ILog[]>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/explorer/export`, body).toPromise();
    }
}
