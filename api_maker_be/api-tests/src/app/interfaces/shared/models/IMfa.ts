import { EMfaMethod, EMfaStage } from '../../../enums/shared/EMfa';

/**
 * MFA state stored on a user document (am_users.mfa).
 * Nothing here is reversible on purpose: the TOTP secret is the only decryptable value
 * (the algorithm needs it back), recovery codes are stored as one way hashes.
 */
export interface IUserMfa {
    totpEnabled: boolean; // true only after the user proved one code from their authenticator.
    totpSecret: string; // base32 secret, encrypted with the database secret.
    totpConfirmedAt: Date;
    recoveryCodes: IRecoveryCode[];
    recoveryCodesGeneratedAt: Date;
    lastVerifiedAt: Date;
    lastVerifiedMethod: EMfaMethod;
}

export interface IRecoveryCode {
    codeHash: string; // sha512 of the plain code + database secret. The plain code is shown exactly once.
    used: boolean;
    usedAt: Date;
}

/**
 * What POST /users/login returns when the credentials were right but a second factor is still owed.
 * No access token is present in this response — it is only issued by /users/mfa/verify.
 */
export interface IMfaChallengeResponse {
    mfaRequired: boolean;
    stage: EMfaStage;
    mfaToken: string; // opaque handle of the Redis challenge, not a JWT.
    expiresInSeconds: number;
    availableMethods: EMfaMethod[];
    recoveryCodesRemaining: number;

    // Only present when stage === ENROLL_TOTP.
    totpSecret?: string;
    totpQrSvg?: string;
    totpUri?: string;
}

export interface IMfaVerifyRequest {
    mfaToken: string;
    method: EMfaMethod;
    code: string;
}

/**
 * Returned once, right after a fresh set of recovery codes was minted. The plain codes
 * never leave the backend again — only their hashes are kept.
 */
export interface IRecoveryCodesResponse {
    recoveryCodes: string[];
    generatedAt: Date;
}

/**
 * GET /users/mfa/status — drives the user facing security page.
 */
export interface IMfaStatusResponse {
    totpEnforced: boolean;
    recoveryCodesEnabled: boolean;
    totpEnabled: boolean;
    totpConfirmedAt: Date;
    recoveryCodesRemaining: number;
    recoveryCodesGeneratedAt: Date;
    email: string;
}

export interface ITotpSetupResponse {
    secret: string;
    uri: string;
    qrSvg: string;
}

export interface ITotpConfirmRequest {
    code: string;
    secret: string; // the pending secret handed out by /mfa/setup-totp, echoed back so nothing is stored before it is proven.
}
