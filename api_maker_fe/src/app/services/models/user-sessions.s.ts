import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { IAPIResponse } from 'src/assets/schema-types/types';
import { environment } from 'src/environments/environment';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { IUserSessionsEnded, IUserSessionsPage } from '../../interfaces/shared/models/IUserSession';

/**
 * The sessions of the people of the panel (`/api/sites/users/sessions…`) : the ones the person sees, and their ends.
 * Every request goes inside the encrypted channel of the panel, with the token of the session it is asked from.
 */
@Injectable({ providedIn: 'root' })
export class UserSessionsS {
    constructor(private http: HttpClient) {
    }

    private ask<T>(path: string, body: any = {}) {
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + EModelApiPaths.USERS + path, body).toPromise();
    }

    /** The sessions the person sees : of one person of the scope when `person` names one. */
    list(person?: string) {
        return this.ask<IUserSessionsPage>('/sessions', person ? { person } : {});
    }

    /** Ends one session. */
    end(id: string) {
        return this.ask<IUserSessionsEnded>('/sessions/end', { id });
    }

    /** Ends every session of the person but the one of this browser. */
    endOthers() {
        return this.ask<IUserSessionsEnded>('/sessions/end-others');
    }

    /** Ends every session of a person. */
    endPerson(person: string) {
        return this.ask<IUserSessionsEnded>('/sessions/end-person', { person });
    }
}
