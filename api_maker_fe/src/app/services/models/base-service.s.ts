import { HttpClient } from '@angular/common/http';
import { IAPIResponse, IQueryFormat } from 'src/assets/schema-types/types';
import { environment } from 'src/environments/environment';

export class BaseServiceS {
    modelPath: string = '';

    constructor(public http: HttpClient, modelPath: string) {
        this.modelPath = modelPath;
    }

    query<T>(body: IQueryFormat, queryStr?: string) {
        if (body.select && typeof body.select === 'object') {
            body.select.guid = 1;
            body.select.user = 1;
        }
        if (queryStr) return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/query?${queryStr}`, body);
        else return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/query`, body);
    }

    async queryOne<T>(body: IQueryFormat) {
        const output = await this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/query`, body).toPromise();
        return output.data[0];
    }

    post<T>(body: T) {
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}`, body);
    }

    put<T>(id: string, body: Partial<T>, queryParams?: any) {
        return this.http.put<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${id}`, body, { params: queryParams });
    }

    replace<T>(id: string, body: T, queryParams?: any) {
        return this.http.put<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${id}/replace`, body, { params: queryParams });
    }

    getAll<T>() {
        return this.http.get<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}`);
    }

    getById<T>(id: string, queryParams?: Partial<{ [Property in keyof T]: 1 | -1 }>) {
        return this.http.get<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${id}`, { params: queryParams });
    }

    softDelete<T>(id: string) {
        return this.put(id, { active: false });
    }

    queryDelete<T>(query: T) {
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/query/delete`, query);
    }

    makeActive<T>(id: string) {
        return this.put(id, { active: true });
    }

    permanentDelete<T>(id: string) {
        return this.http.delete<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${id}`);
    }

    getAdminSettings<T>(adminId) {
        return this.http.get<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/settings/get-settings`, { params: { adminId } });
    }
}
