/**
 * Multi factor authentication related enums.
 * Shared between API Maker backend & frontend (this folder is symlinked into the backend).
 */

/**
 * The factor a user proves during the second step of login.
 */
export enum EMfaMethod {
    TOTP = 'TOTP', // Time based one time password from an authenticator app.
    RECOVERY_CODE = 'RECOVERY_CODE', // Single use break-glass code, works when the authenticator is unavailable.
}

/**
 * What the backend wants the frontend to render after step 1 (email + password + captcha) succeeded.
 */
export enum EMfaStage {
    NONE = 'NONE', // MFA is off, tokens are already issued.
    VERIFY = 'VERIFY', // User has everything enrolled, just needs to prove a factor.
    ENROLL_TOTP = 'ENROLL_TOTP', // Authenticator is enforced but this user never scanned a QR code.
}
