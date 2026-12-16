import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { BaseServiceS } from './base-service.s';

@Injectable({ providedIn: 'root' })
export class SystemApiSettingsS extends BaseServiceS {
    constructor(public http: HttpClient) {
        super(http, EModelApiPaths.SYSTEM_API_SETTINGS);
    }
}
