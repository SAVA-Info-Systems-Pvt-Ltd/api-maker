import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { environment } from 'src/environments/environment';
import { IAPIResponse } from '../../../assets/schema-types/types';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import {
    IServerConfiguration,
    IServerConfigurationCheck,
    IServerConfigurationFile,
    IServerConfigurationImport,
    IServerConfigurationValue,
} from '../../interfaces/shared/models/IServerConfiguration';

/** The server configuration of the root user : the values of the `am` block every server reads when it starts. */
@Injectable({ providedIn: 'root' })
export class ServerConfigurationS {
    private get base() {
        return environment.BE_HOST_PORT_SITES + `${EModelApiPaths.ROOT_USER_SETTINGS}/server-configuration`;
    }

    constructor(private http: HttpClient) {
    }

    /** The catalog, the values saved and what every server says about them. */
    async read() {
        return (await this.http.get<IAPIResponse<IServerConfiguration>>(this.base).toPromise()).data;
    }

    /** What these values would do on every server, without saving them. */
    async check(values: IServerConfigurationValue[]) {
        return (await this.http.post<IAPIResponse<IServerConfigurationCheck>>(`${this.base}/check`, { values }).toPromise()).data;
    }

    /** Saves these values : every server takes them when it starts again. */
    async save(values: IServerConfigurationValue[]) {
        return (await this.http.put<IAPIResponse<IServerConfiguration>>(this.base, { values }).toPromise()).data;
    }

    /** The values saved, as a file : its secrets sealed with `password`. */
    async export(password: string) {
        return (await this.http.post<IAPIResponse<{ file: IServerConfigurationFile }>>(`${this.base}/export`, { password }).toPromise()).data.file;
    }

    /** The values of an exported file, its secrets opened with `password`. */
    async import(file: IServerConfigurationFile, password: string) {
        return (await this.http.post<IAPIResponse<IServerConfigurationImport>>(`${this.base}/import`, { file, password }).toPromise()).data;
    }

    /** Restarts one server, or every server when none is named. */
    async restart(server?: string) {
        return (await this.http.post<IAPIResponse<{ restarting: string }>>(`${this.base}/restart`, server ? { server } : {}).toPromise()).data;
    }
}
