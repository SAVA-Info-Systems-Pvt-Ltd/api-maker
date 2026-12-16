/**
 * The sessions of the people of the panel : one for every sign in, named by its tokens (`sid`). The page Active
 * Sessions lists them (`POST /api/sites/users/sessions`) and ends them. Times are milliseconds since 1970 (0 : never).
 */

/**
 * What became of a session. `active` : a tab of the panel is open with it. `idle` : it stands, but no tab is open with
 * it ; its tokens still work until it is signed out or runs out.
 */
export type TUserSessionState = 'active' | 'idle' | 'ended' | 'expired';

/** Why a session is over. */
export type TUserSessionReason = 'signedOut' | 'ended' | 'passwordChanged' | 'deactivated' | 'removed' | 'expired';

/** The kind of network an address is in. */
export type TUserSessionNetwork = 'local' | 'private' | 'public' | 'unknown';

/** The kind of device a sign in came from, as its browser says it. */
export type TUserSessionDevice = 'Desktop' | 'Mobile' | 'Tablet' | 'Program';

/** Whose sessions the asker sees : every one (root), the ones of an account (admin), its own (developer). */
export type TUserSessionScope = 'all' | 'account' | 'own';

/** Who ended a session. `userType` is `PROCESS` for the access token of the server. */
export interface IUserSessionEndedBy {
    id: string;
    name: string;
    userType: string;
}

export interface IUserSession {
    id: string;
    /** The id of the person. */
    user: string;
    name: string;
    email: string;
    userType: string;
    /** The path of the account the person works in : an admin's own, a developer's admin's. */
    account: string;
    /** When the person signed in. */
    createdAt: number;
    /** When the session was used last. */
    lastSeenAt: number;
    /** When its tokens were renewed last. */
    refreshedAt: number;
    refreshes: number;
    /** When its tokens run out : the panel renews them while it is open. */
    validUntil: number;
    endedAt: number;
    state: TUserSessionState;
    reason: TUserSessionReason | '';
    endedBy: IUserSessionEndedBy | null;
    /** Where the sign in came from. */
    ip: string;
    /** Where it was used from last. */
    lastIp: string;
    ipNetwork: TUserSessionNetwork;
    lastIpNetwork: TUserSessionNetwork;
    /** `Chrome 131`, `curl 8`. */
    browser: string;
    /** `macOS`, `Android 14`. */
    os: string;
    device: TUserSessionDevice | string;
    userAgent: string;
    /** How the person proved who they are : `PASSWORD`, `TOTP`, `EMAIL_OTP`, `RECOVERY_CODE`, `RENEWED`. */
    method: string;
    /** Signed in with the access token of the server in place of the captcha : a program, a test suite. */
    trusted: boolean;
    /** No session of the person of the last days came from this browser and system. */
    newDevice: boolean;
    /** No session of the person of the last days came from this address. */
    newIp: boolean;
    /** Signed in before the server kept sessions : renewed since. */
    legacy: boolean;
    /** The session of this browser. */
    current: boolean;
    /** The tabs of the panel open with it now, on every server : 0 when it is not active. */
    tabs: number;
}

/** A person of the scope, for the filter of the page. */
export interface IUserSessionPerson {
    id: string;
    name: string;
    email: string;
    userType: string;
    account: string;
    active: boolean;
    /** Their active sessions : the ones with a tab open. */
    sessions: number;
}

/** What the page is given. */
export interface IUserSessionsPage {
    now: number;
    scope: TUserSessionScope;
    /** The id of the asker. */
    me: string;
    /** The session of this browser. */
    current: string;
    /** How many days an ended session stays listed. */
    keptDays: number;
    /** More sessions than a list shows. */
    more: boolean;
    /** The servers which did not say which tabs are open on them : their tabs are not counted. */
    silentServers: number;
    people: IUserSessionPerson[];
    active: IUserSession[];
    inactive: IUserSession[];
}

/** What an end of sessions answers. `current` : the session of this browser ended too. */
export interface IUserSessionsEnded {
    ended: number;
    current?: boolean;
}
