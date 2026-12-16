import { Injectable } from '@angular/core';
import { Router } from '@angular/router';
import { ELocalStorage } from '../enums/ELocalStorage';
import { EUserType } from '../enums/shared/EUserType';
import { IBackendSettings } from '../interfaces/shared/IBackendSettings';
import { IUser, IUserCommon } from '../interfaces/shared/models/IUser';
import { GeneralCS } from './general-c.s';
import { WebSocketClientCS } from './web-socket-client-c.s';

/** What the server answers a token whose session was signed out (Active Sessions) : the panel signs out at once. */
export const SESSION_ENDED = 'This session was signed out. Please sign in again.';

/** The key of `sessionStorage` which carries to the login page why the panel signed out by itself. */
export const SIGNED_OUT_NOTICE = 'amSignedOutNotice';

/** What the login page says after a session was signed out from somewhere else. */
export const SESSION_ENDED_NOTICE = 'Your session was signed out from Active Sessions, on another device or by an administrator. Please sign in again.';

/** How long a sign out waits for the server to end its session before it leaves the page. */
const SIGN_OUT_WAIT_MS = 1500;

@Injectable({ providedIn: 'root' })
export class AuthCS<User> {
    refreshTokenFun: Function;
    /**
     * Ends the session of a refresh token on the server (`POST /api/sites/users/logout`) : its tokens are refused from
     * then on, on every server. Set when the panel starts ; never fails.
     */
    signOutFun: (refreshToken: string) => Promise<any>;
    gUser: User;
    private token = { // DB Tokens
        accessToken: '',
        refreshToken: '',
    };

    private loggingOut = false;

    backendSettings: IBackendSettings;
    wsClientService: WebSocketClientCS = null;

    constructor(
        public generalS: GeneralCS,
        public router: Router,
    ) {
    }

    getAccessToken() {
        return this.token.accessToken;
    }

    setAccessToken(token: string) {
        this.token.accessToken = token;
    }

    getRefreshToken() {
        return this.token.refreshToken;
    }

    setRefreshToken(token: string) {
        this.token.refreshToken = token;
    }

    setUserToLocalStorage(userObj: User) {
        this.gUser = userObj;
        (<IUserCommon>this.gUser).accessToken = this.getAccessToken();
        (<IUserCommon>this.gUser).refreshToken = this.getRefreshToken();
        const encryptedCode = this.generalS.getEncryptedString(this.gUser, this.generalS.localSecret());
        localStorage.setItem(ELocalStorage.USER, encryptedCode);
    }

    /** The user kept by `setUserToLocalStorage`; none when it can not be read (kept by an older panel : log in again). */
    getUserFromLocalStorage(): User {
        const value = localStorage.getItem(ELocalStorage.USER);
        if (value) {
            const decryptedObj = this.generalS.getDecryptedObject(value, this.generalS.localSecret());
            if (decryptedObj) return decryptedObj;
            else localStorage.setItem(ELocalStorage.USER, '');
        }
    }

    getUserId() {
        const tempUser: IUser = <any>this.gUser;
        if (!tempUser) {
            this.logout(); // logout() leaves the page itself — never reload() here, see the note on logout().
            return;
        }
        if (tempUser.userType === EUserType.ADMIN) return tempUser._id;
        else if (tempUser.userType === EUserType.DEVELOPER) return tempUser._id;
        else if (tempUser.userType === EUserType.ROOT) return tempUser._id;
    }

    getUserPath(gUser?: IUser): string {
        const tempUser: IUser = <any>gUser || this.gUser;
        if (!tempUser) {
            this.logout(); // logout() leaves the page itself — never reload() here, see the note on logout().
            return;
        }
        if (tempUser.userType === EUserType.ADMIN) return tempUser.apiPath;
        else if (tempUser.userType === EUserType.DEVELOPER) return tempUser.apiPath;
        else if (tempUser.userType === EUserType.ROOT) return ''; // root user does not have apiPath
    }

    getUserType(gUser?: IUser) {
        const tempUser: IUser = <any>gUser || this.gUser;
        if (!tempUser) return null;
        else return tempUser.userType;
    }

    clearLocalStorage() {
        localStorage.clear();
        this.gUser = undefined;
        this.setAccessToken('');
        this.setRefreshToken('');
        this.wsClientService?.cleanWS();
    }

    /**
     * It is common function for BE & STORE both projects.
     *
     * Leaves the app with a full document replace instead of router.navigate(). Navigation is
     * async: the protected page stays rendered until it settles, and every getUserId() /
     * getUserPath() binding on it now sees a cleared session and calls back in here. The old
     * code answered that with window.location.reload(), which reloaded the *protected* URL —
     * most lazy routes have no canActivate, so the page came back, asked again, and reloaded
     * again: the logout loop that could only be escaped by closing the browser.
     *
     * replace() also tears down everything still running (timers, sockets, in-flight requests)
     * and drops the protected URL from history, so Back cannot walk into it without a session.
     *
     * The session ends on the server too (signOutFun) : a copy of its tokens left somewhere is refused from then on.
     * The page leaves once the server answered, or after SIGN_OUT_WAIT_MS at most. `notice` : what the login page says,
     * for a sign out the person did not ask for.
     */
    logout(notice?: string) {
        if (this.loggingOut) return; // re-entrant: many bindings hit this in the same CD pass.
        this.loggingOut = true;
        const refreshToken = this.getRefreshToken();
        this.clearLocalStorage();
        if (notice) {
            try {
                sessionStorage.setItem(SIGNED_OUT_NOTICE, notice);
            } catch (e) {
                // A browser without storage : the login page says nothing.
            }
        }
        const leave = () => window.location.replace(document.baseURI || '/');
        if (!refreshToken || !this.signOutFun) {
            leave();
            return;
        }
        const told = this.signOutFun(refreshToken).catch(() => undefined);
        Promise.race([told, new Promise(resolve => setTimeout(resolve, SIGN_OUT_WAIT_MS))]).then(leave);
    }
}
