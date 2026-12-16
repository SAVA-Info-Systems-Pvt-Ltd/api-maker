import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { environment } from 'src/environments/environment';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { IAPIResponse } from '../../../assets/schema-types/types';
import { IEnvSecretCards } from '../../interfaces/shared/models/IEnvSecrets';
import { IUser } from '../../interfaces/shared/models/IUser';

/** The read-only secrets of the environment of an account (`/api/sites/secrets-environment/:apiPath/cards`). */
@Injectable({ providedIn: 'root' })
export class EnvSecretsS {
    constructor(private http: HttpClient, private authCS: AuthCS<IUser>) {
    }

    cards() {
        const path = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<IEnvSecretCards>>(environment.BE_HOST_PORT_SITES + `/secrets-environment/${path}/cards`, {}).toPromise();
    }
}
