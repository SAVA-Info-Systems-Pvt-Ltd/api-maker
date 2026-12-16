import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { environment } from 'src/environments/environment';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { IAPIResponse } from '../../../assets/schema-types/types';
import { TSbRoute } from '../../interfaces/shared/models/ISupabase';
import { IUser } from '../../interfaces/shared/models/IUser';

/** The Supabase section of the project's account : `POST /api/sites/supabase/:apiPath/<route>`. */
@Injectable({ providedIn: 'root' })
export class SupabaseS {
    constructor(private http: HttpClient, private authCS: AuthCS<IUser>) {
    }

    /** Asks a route of the section, with its body. */
    call<T>(route: TSbRoute, body: any = {}): Promise<IAPIResponse<T>> {
        const path = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `/supabase/${path}/${route}`, body).toPromise();
    }
}
