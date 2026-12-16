import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { tap } from 'rxjs/operators';
import { EApiPaths, IAPIResponse, IQueryFormat } from '../../assets/schema-types/types';
import { EModelApiPaths } from '../enums/shared/EAPIId';
import { IEditorTypesLoadRequest } from '../interfaces/shared/monaco-types/IEditorTypesLoadRequest';
import { IPostmanCGLanguageListRes } from '../interfaces/shared/postman-cg/IPostmanCGLanguageListRes';
import { INpmResponse } from '../interfaces/shared/utils/npm/INpmResponse';
import { GeneralCS } from './general-c.s';
import { environment } from '../../../src/environments/environment';
import { IAmTestCase } from '../interfaces/shared/models/IAmTestCase';
import { ITestRunOptions, ITestRunResult } from '../interfaces/shared/test-run/ITestRun';
import { EditorTypesCS } from './editor-types-c.s';

@Injectable({
    providedIn: 'root',
})
export class FEStoreCS {
    constructor(public http: HttpClient, public generalS: GeneralCS, private editorTypesCS: EditorTypesCS) {
    }

    cachedCommonTypes: Map<string, any> = new Map();

    async getCommonTypesFromAMBE(hostAndPort: string, adminId: string, editorTypesLoadRequest: IEditorTypesLoadRequest): Promise<IAPIResponse<any>> {
        const typesKey = `${editorTypesLoadRequest?.storeApiVersionId || ''}__${editorTypesLoadRequest?.enableSeparateSandboxForThis || ''}`;

        if (this.cachedCommonTypes.get(typesKey)) return this.cachedCommonTypes.get(typesKey);
        else {
            const resp = await this.http.post<IAPIResponse<any>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}/types/${adminId}/get-common-types-from-be`, editorTypesLoadRequest || {}).toPromise();
            this.cachedCommonTypes.set(typesKey, resp);
            return resp;
        }
    }

    getDBInterfaces(hostAndPort: string, adminId: string, body: {}) {
        return this.http.post<IAPIResponse<any>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}/types/${adminId}/db-interfaces`, body);
    }

    getUtilityClassTypes(hostAndPort: string, adminId: string, body: {}) {
        return this.http.post<IAPIResponse<any>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}/types/${adminId}/utility-class-types`, body);
    }

    getModelFromJSON<T>(hostAndPort: string, body: any) {
        return this.http.post<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}/mock/get-model-from-json`, body);
    }

    npmSearch(hostAndPort: string, searchText: string) {
        return this.http.get<IAPIResponse<INpmResponse[]>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}/npm/search?searchText=${searchText}`).toPromise();
    }

    getNpmPackageVersions(hostAndPort: string, packageName: string) {
        return this.http.get<IAPIResponse<string[]>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}/npm/package/versions?packageName=${packageName}`).toPromise();
    }

    // postman methods
    getLanguageList(hostAndPort: string) {
        return this.http.post<IAPIResponse<IPostmanCGLanguageListRes[]>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.POSTMAN}/language-list`, {});
    }

    getSnippet(hostAndPort: string, item: IPostmanCGLanguageListRes) {
        return this.http.post<IAPIResponse<IPostmanCGLanguageListRes[]>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.POSTMAN}/get-snippet`, item);
    }

    // utility-classes methods
    // A utility class saved here : every editor of the page takes its new types (the server tells the other tabs).
    postUtilityClasses<T>(hostAndPort: string, body: any) {
        return this.http.post<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.UTILITY_CLASSES}`, body)
            .pipe(tap(() => this.editorTypesCS?.utilityClassesChanged('panel')));
    }

    putUtilityClasses<T>(hostAndPort: string, id: string, body: any, queryParams?: any) {
        return this.http.put<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.UTILITY_CLASSES}/${id}`, body, { params: queryParams })
            .pipe(tap(() => this.editorTypesCS?.utilityClassesChanged('panel')));
    }

    queryUtilityClasses<T>(hostAndPort: string, body: IQueryFormat) {
        return this.http.post<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.UTILITY_CLASSES}/query`, body);
    }

    permanentDeleteUtilityClasses<T>(hostAndPort: string, id: string) {
        return this.http.delete<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.UTILITY_CLASSES}/${id}`)
            .pipe(tap(() => this.editorTypesCS?.utilityClassesChanged('panel')));
    }

    getByIdUtilityClasses<T>(hostAndPort: string, id: string) {
        return this.http.get<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.UTILITY_CLASSES}/${id}`);
    }

    // Test Cases methods
    postTestCases<T>(hostAndPort: string, body: any) {
        return this.http.post<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.AM_TEST_CASES}`, body);
    }

    putTestCases<T>(hostAndPort: string, id: string, body: any, queryParams?: any) {
        return this.http.put<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.AM_TEST_CASES}/${id}`, body, { params: queryParams });
    }

    queryTestCases<T>(hostAndPort: string, body: IQueryFormat) {
        return this.http.post<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.AM_TEST_CASES}/query`, body);
    }

    async queryOneTestCase<T>(hostAndPort: string, body: IQueryFormat): Promise<IAmTestCase> {
        const output = await this.http.post<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.AM_TEST_CASES}/query`, body).toPromise();
        return output.data[0];
    }

    permanentDeleteTestCases<T>(hostAndPort: string, id: string) {
        return this.http.delete<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.AM_TEST_CASES}/${id}`);
    }

    getByIdTestCases<T>(hostAndPort: string, id: string) {
        return this.http.get<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.AM_TEST_CASES}/${id}`);
    }

    testAllSelectedTestCases<T>(hostAndPort: string, body: any, apiPath: string) {
        return this.http.post<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.AM_TEST_CASES}/${apiPath}/test-all-selected-test-cases`, body);
    }

    /** Runs test cases and answers with the whole run once it is over. The steps come meanwhile on the socket (BROWSER_TEST_RUN_PROGRESS). */
    runTestCases(hostAndPort: string, apiPath: string, options: ITestRunOptions) {
        return this.http.post<IAPIResponse<ITestRunResult>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.AM_TEST_CASES}/${apiPath}/run`, options);
    }

    cancelTestRun(hostAndPort: string, apiPath: string, runId: string) {
        return this.http.post<IAPIResponse<{ runId: string; cancelled: boolean; }>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.AM_TEST_CASES}/${apiPath}/run/${runId}/cancel`, {});
    }

    getLastTestRun(hostAndPort: string, apiPath: string) {
        return this.http.get<IAPIResponse<{ last: ITestRunResult | null; running: boolean; }>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.AM_TEST_CASES}/${apiPath}/run/last`);
    }

    /** Clears the last run of the account : its results and its coverage, or only its coverage. Refused while a run is going on. */
    clearLastTestRun(hostAndPort: string, apiPath: string, coverageOnly: boolean) {
        return this.http.delete<IAPIResponse<{ cleared: boolean; coverageOnly: boolean; }>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.AM_TEST_CASES}/${apiPath}/run/last${coverageOnly ? '/coverage' : ''}`);
    }

    getApiLogs<T>(hostAndPort: string, requestId: string) {
        return this.http.post<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}/types/get-api-logs`, { requestId }).toPromise();
    }

    geDefaultDockerfile<T>(hostAndPort: string) {
        return this.http.post<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}/types/get-default-dockerfile`, {}).toPromise();
    }

    geDefaultDockerfileBase<T>(hostAndPort: string) {
        return this.http.post<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}/types/get-default-dockerfile-base`, {}).toPromise();
    }

    geDefaultDockerfileExtendedBase<T>(hostAndPort: string) {
        return this.http.post<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}/types/get-default-dockerfile-extended-base`, {}).toPromise();
    }

    geDefaultPnpmWorkspaceYaml<T>(hostAndPort: string) {
        return this.http.post<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}/types/get-default-pnpm-workspace-yaml`, {}).toPromise();
    }

    queryFunction<T>(hostAndPort: string, body: IQueryFormat) {
        return this.http.post<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.CUSTOM_APIS}/query`, body);
    }

    postFunction<T>(hostAndPort: string, body: IQueryFormat) {
        return this.http.post<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.CUSTOM_APIS}`, body);
    }

    getByIdFunction<T>(hostAndPort: string, id: string) {
        return this.http.get<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.CUSTOM_APIS}/${id}`);
    }

    // am system logs methods
    querySystemLogs<T>(hostAndPort: string, body: IQueryFormat) {
        return this.http.post<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.AM_SYSTEM_LOGS}/query`, body);
    }

    permanentDeleteSystemLogs<T>(hostAndPort: string, id: string) {
        return this.http.delete<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.AM_SYSTEM_LOGS}/${id}`);
    }

    permanentDeleteAllSystemLogs<T>(hostAndPort: string, body) {
        return this.http.post<IAPIResponse<T>>(`${hostAndPort}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.AM_SYSTEM_LOGS}/query/delete`, body);
    }
}
