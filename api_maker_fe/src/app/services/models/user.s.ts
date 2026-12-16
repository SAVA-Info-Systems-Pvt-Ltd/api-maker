import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { IAPIResponse, IQueryFormat } from 'src/assets/schema-types/types';
import { environment } from 'src/environments/environment';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { EventCenterCS } from '../../../../common/app/services/event-center-c.s';
import { EFormAction } from '../../../../common/app/enums/EFormAction';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { IUser, IUser_P, IUser_S } from '../../interfaces/shared/models/IUser';
import { AuthS } from '../utils/auth.s';
import { BaseServiceS } from './base-service.s';
import { Router } from '@angular/router';
import { GeneralCS } from '../../../../common/app/services/general-c.s';

@Injectable({ providedIn: 'root' })
export class UserS extends BaseServiceS {
    constructor(
        public http: HttpClient,
        private authS: AuthS,
        private authCS: AuthCS<IUser>,
        private eventCenterCS: EventCenterCS,
        public generalCS: GeneralCS,
        public router: Router,
    ) {
        super(http, EModelApiPaths.USERS);

        this.eventCenterCS.gUser.subscribe(async (data) => {
            if (!data) return;
            if (data.action === EFormAction.REFRESH_G_USER) {
                // let userInfoRes = await this.loadGUserInfo(this.authCS.gUser._id).toPromise();
                const userInfoRes = await this.getUserInfo(this.authCS.gUser._id);
                this.authCS.setUserToLocalStorage(userInfoRes);
            }
        });
    }

    async getCaptcha() {
        // Note: do NOT swallow the error here — let the caller's catch handle it
        // (and show a proper notification). Returning undefined on failure made
        // the caller crash with "Cannot read properties of undefined".
        const res = <any>await this.http.post(environment.BE_HOST_PORT_SITES + `${this.modelPath}/captcha`, {}).toPromise();
        return res?.data;
    }

    async login<T>(email: string, password: string, captchaKey: string, captcha: string) {
        const res: IAPIResponse<IUser> = <any>await this.http.post(environment.BE_HOST_PORT_SITES + `${this.modelPath}/login`, <IUser_P>{
            email,
            password,
            captchaKey,
            captcha,
        }).toPromise();
        return res.data;
    }

    async refreshToken() {
        if (!this.authCS.getRefreshToken()) return;
        const res: IAPIResponse<IUser_P> = <any>await this.http.post(environment.BE_HOST_PORT_SITES + `${this.modelPath}/refresh-token`, <IUser_P>{
            refreshToken: this.authCS.getRefreshToken(),
        }).toPromise();

        const user: IUser = this.authCS.gUser;
        this.authCS.setAccessToken(res.data.accessToken);
        this.authCS.setRefreshToken(res.data.refreshToken);
        this.authCS.setUserToLocalStorage(user);

        return res.data;
    }

    /**
     * Ends the session of a refresh token on the server : its tokens are refused from then on, on every server. A sign
     * out whose access token ran out still ends its session (the route needs no token). Never fails : the panel signs out
     * whatever the server says.
     */
    async signOut(refreshToken: string) {
        if (!refreshToken) return;
        try {
            await this.http.post(environment.BE_HOST_PORT_SITES + `${this.modelPath}/logout`, { refreshToken }).toPromise();
        } catch (e) {
            // The session ends by itself when its tokens run out.
        }
    }

    loadSettings() { // settingsType = root | admin | dev
        return new Promise<void>(async (resolve, reject) => {
            try {
                const adminId = this.authCS.getUserId();
                if (!adminId) { // We won't have adminId for root user.
                    resolve();
                    return;
                }

                const beSettings = await this.getBackendSettings().toPromise();
                const res = await this.http.get<IAPIResponse<IUser>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${adminId}?select=settings`).toPromise();
                if (res.success) {
                    if (res.data) {
                        this.authS.gSettings = res.data.settings;
                        this.authS.backendSettings = <any>beSettings.data;
                        this.authCS.backendSettings = this.authS.backendSettings;
                        // this.authS.setBackendSettingsToLocalStorage(<any>beSettings.data);
                    } else {
                        // logout() rather than clear + reload(): reloading kept the protected URL,
                        // which boots straight back into a session-less page instead of the login one.
                        this.authCS.logout();
                    }
                    resolve();
                } else resolve(null);
            } catch (e) {
                this.authCS.logout();
                resolve();
            }
        });
    }

    loadGUserInfo(id: string) {
        return this.http.post<IAPIResponse<IUser>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/query`, <IQueryFormat>{
            find: { _id: id },
            select: <IUser_S>{
                name: 1,
                userType: 1,
                apiPath: 1,
                active: 1,
                user: 1,
                gitUrlWithCredentials: 1,
                gitBranch: 1,
            },
        });
    }

    getBackendSettings<T>() {
        return this.http.get<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + '/instances/settings/backend-settings');
    }

    async getUserInfo<T>(id) {
        const res = <any>await this.http.get<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/get-user-info`, { params: { id } }).toPromise();
        return res.data;
    }
}
