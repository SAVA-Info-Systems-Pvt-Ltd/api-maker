import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { IAPIResponse } from 'src/assets/schema-types/types';
import { environment } from 'src/environments/environment';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { EMfaMethod } from '../../enums/shared/EMfa';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import {
    IMfaChallengeResponse,
    IMfaStatusResponse,
    IMfaVerifyRequest,
    IRecoveryCodesResponse,
    ITotpConfirmRequest,
    ITotpSetupResponse,
} from '../../interfaces/shared/models/IMfa';
import { IUser, IUser_P } from '../../interfaces/shared/models/IUser';
import { BaseServiceS } from './base-service.s';

/**
 * Client for the second login step and for a user's own security settings.
 *
 * verify / resendOtp run before any JWT exists — they are authorised by the opaque mfaToken
 * that /users/login handed back, so they must never rely on the auth interceptor.
 */
@Injectable({ providedIn: 'root' })
export class MfaS extends BaseServiceS {
    constructor(public http: HttpClient, public authCS: AuthCS<IUser>) {
        super(http, EModelApiPaths.USERS);
    }

    /**
     * Completes a login. Resolves to the same user shape /login returns for a deployment with
     * no MFA — identity plus access/refresh tokens — and, on the very first success, a one-off
     * batch of recovery codes the UI must make the user save.
     */
    async verify(mfaToken: string, method: EMfaMethod, code: string): Promise<IUser_P> {
        const res: IAPIResponse<IUser_P> = <any>await this.http.post(
            environment.BE_HOST_PORT_SITES + `${this.modelPath}/mfa/verify`,
            <IMfaVerifyRequest>{
                mfaToken,
                method,
                code,
            },
        ).toPromise();
        return res.data;
    }

    async getStatus(): Promise<IMfaStatusResponse> {
        const res: IAPIResponse<IMfaStatusResponse> = <any>await this.http.get(
            environment.BE_HOST_PORT_SITES + `${this.modelPath}/mfa/status`,
        ).toPromise();
        return res.data;
    }

    async setupTotp(): Promise<ITotpSetupResponse> {
        const res: IAPIResponse<ITotpSetupResponse> = <any>await this.http.post(
            environment.BE_HOST_PORT_SITES + `${this.modelPath}/mfa/setup-totp`, {},
        ).toPromise();
        return res.data;
    }

    async confirmTotp(secret: string, code: string): Promise<IRecoveryCodesResponse> {
        const res: IAPIResponse<IRecoveryCodesResponse> = <any>await this.http.post(
            environment.BE_HOST_PORT_SITES + `${this.modelPath}/mfa/confirm-totp`,
            <ITotpConfirmRequest>{
                secret,
                code,
            },
        ).toPromise();
        return res.data;
    }

    async disableTotp(code: string) {
        const res: IAPIResponse<any> = <any>await this.http.post(
            environment.BE_HOST_PORT_SITES + `${this.modelPath}/mfa/disable-totp`, { code },
        ).toPromise();
        return res.data;
    }

    async regenerateRecoveryCodes(): Promise<IRecoveryCodesResponse> {
        const res: IAPIResponse<IRecoveryCodesResponse> = <any>await this.http.post(
            environment.BE_HOST_PORT_SITES + `${this.modelPath}/mfa/regenerate-recovery-codes`, {},
        ).toPromise();
        return res.data;
    }

}
