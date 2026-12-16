import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { IAPIResponse } from '../../../../../assets/schema-types/types';
import { environment } from '../../../../../environments/environment';
import { EModelApiPaths } from '../../../../enums/shared/EAPIId';
import {
    ISecurityActionRequest,
    ISecurityActionResponse,
    ISecurityAutoScanRunRequest,
    ISecurityAutoScanRunResponse,
    ISecurityAutoScanStatus,
    ISecurityExportRequest,
    ISecurityExportResponse,
    ISecurityPreviewResponse,
    ISecurityReport,
    ISecurityScanRequest,
    ISecuritySettingsRequest,
} from '../../../../interfaces/shared/models/ISecurityReport';
import { IUser } from '../../../../interfaces/shared/models/IUser';

/** The routes of the API Security Report page (AmSecurityReportsMUtils on the backend). */
@Injectable({ providedIn: 'root' })
export class SecurityReportS {
    constructor(private http: HttpClient, private authCS: AuthCS<IUser>) {
    }

    private url(action: string): string {
        return `${environment.BE_HOST_PORT_SITES}${EModelApiPaths.AM_SECURITY_REPORTS}/${this.authCS.getUserPath()}/${action}`;
    }

    scan(body: ISecurityScanRequest) {
        return this.http.post<IAPIResponse<ISecurityReport>>(this.url('scan'), body).toPromise();
    }

    getReport() {
        return this.http.post<IAPIResponse<ISecurityReport | null>>(this.url('report'), {}).toPromise();
    }

    action(body: ISecurityActionRequest) {
        return this.http.post<IAPIResponse<ISecurityActionResponse>>(this.url('action'), body).toPromise();
    }

    /** What an action which changes code would change, nothing saved : the code before and after. */
    preview(body: ISecurityActionRequest) {
        return this.http.post<IAPIResponse<ISecurityPreviewResponse>>(this.url('preview'), body).toPromise();
    }

    export(body: ISecurityExportRequest) {
        return this.http.post<IAPIResponse<ISecurityExportResponse>>(this.url('export'), body).toPromise();
    }

    /** Changes the settings of the report (live catalog, automatic scans) without a scan. */
    saveSettings(body: ISecuritySettingsRequest) {
        return this.http.post<IAPIResponse<ISecurityReport>>(this.url('settings'), body).toPromise();
    }

    autoScanStatus() {
        return this.http.post<IAPIResponse<ISecurityAutoScanStatus>>(this.url('auto-scan-status'), {}).toPromise();
    }

    /** One cycle of the automatic scan, now. */
    runAutoScan(body: ISecurityAutoScanRunRequest) {
        return this.http.post<IAPIResponse<ISecurityAutoScanRunResponse>>(this.url('auto-scan-run'), body).toPromise();
    }
}
