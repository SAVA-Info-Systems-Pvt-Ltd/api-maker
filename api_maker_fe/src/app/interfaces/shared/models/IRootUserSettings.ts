import { IModelBase } from './IModelBase';
import { IUser_P } from './IUser';

export interface IRootUserSettings extends IModelBase {
    logDatabaseConnectionString: string; // UI: textarea // save encrypted
    logRemoveSchedulerInterval: string;
    passJWTOfAPIUsers: string; // UI: input text // save encrypted
    jwtTokenExpiresInSeconds: number; // UI: input text // save encrypted
    maxLogsCount: number;
    // The Redis of the cached answers and of the keys the code sets : JSON of { nodes, redisValueExpireInSeconds,
    // maxCharsResToCache }. It wins over `redisExternal` of the settings of the servers.
    externalRedisSettingsJsonString: string; // UI: nodes and numbers // save encrypted
    universalLoginCaptcha: string;
    operateUsingApi: boolean; // UI: checkbox
    rootUserCommunicationToken: string; // UI: input text // save encrypted // min 48 chars
    // When on, an API user's 'x-am-authorization' token issued under one admin user is also accepted by the
    // other admin users, but only where an active API user with the same username *and* the same password exists.
    // The API user of the admin user serving the request is the one whose groups & permissions are applied.
    allowApiUserTokenAcrossAdminUsers: boolean; // UI: checkbox

    // ==== Login security policy (applies to every API Maker user) ====
    totpLoginEnabled: boolean; // UI: checkbox // require an authenticator app code at login.
    recoveryCodesEnabled: boolean; // UI: checkbox // allow break-glass codes when the authenticator is unavailable.
    mfaChallengeExpiresInSeconds: number; // how long the whole second step stays open.
    mfaMaxAttempts: number; // wrong codes allowed before the challenge is destroyed.
    mfaRecoveryCodesCount: number; // codes minted per batch.
    mfaIssuerName: string; // label shown inside the authenticator app.

    // validation related properties.
    logDatabaseConnectionMessage?: string;
    externalRedisSettingsJsonMessage?: string;
    logRemoveSchedulerIntervalMessage?: string;

    // Calculated properties
    passJWTDecrypted?: string;
}

export type IRootUserSettings_P = Partial<IRootUserSettings>;
export type IRootUserSettings_S = { [Property in keyof IRootUserSettings_P]: 1 | -1 };

export interface IOperateApiMakerUsingApiRequest {
    token: string;
    operation: EAMOperation;
    payload: any;
}

export enum EAMOperation {
    CREATE_ADMIN_USER = 'CREATE_ADMIN_USER',
    DELETE_ADMIN_USER = 'DELETE_ADMIN_USER',
    UPDATE_ADMIN_USER = 'UPDATE_ADMIN_USER',

    UPDATE_SECRET = 'UPDATE_SECRET', // No need for create because it is already there. No need for delete because default can't be removed.
}
