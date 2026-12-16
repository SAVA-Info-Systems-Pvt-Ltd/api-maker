import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { IAPIResponse } from '../../assets/schema-types/types';
import { AuthCS } from './auth-c.s';
import { EModelApiPaths } from '../enums/shared/EAPIId';

@Injectable({
    providedIn: 'root',
})
export class UtilityCS {
    constructor(public http: HttpClient, public authCS: AuthCS<any>) {
    }

    getUtilityClassKTree(hostAndPort, headers?: any) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<any>>(hostAndPort + `${EModelApiPaths.API}${EModelApiPaths.SITES}${EModelApiPaths.CUSTOM_APIS}/${apiPath}/get-utility-class-kendo-tree`, {}, { headers });
    }

    moveUP(event, rowIndex: number, rows: any[], selectedRows: any[]) {
        event.stopImmediatePropagation();
        const upMe = rows[rowIndex];
        const backup = rows[rowIndex - 1];
        rows[rowIndex - 1] = upMe;
        rows[rowIndex] = backup;
        selectedRows.length = 0;
    }

    moveDown(event, rowIndex: number, rows: any[], selectedRows: any[]) {
        event.stopImmediatePropagation();
        const downMe = rows[rowIndex];
        const backup = rows[rowIndex + 1];
        rows[rowIndex + 1] = downMe;
        rows[rowIndex] = backup;
        selectedRows.length = 0;
    }
}
