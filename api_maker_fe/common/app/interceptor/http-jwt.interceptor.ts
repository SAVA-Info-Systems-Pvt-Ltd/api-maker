import { HttpHandler, HttpInterceptor, HttpRequest } from '@angular/common/http';
import { Injectable, OnDestroy } from '@angular/core';
import { Observable, throwError } from 'rxjs';
import { fromPromise } from 'rxjs/internal/observable/innerFrom';
import { catchError, switchMap } from 'rxjs/operators';
import { EApiPaths, EHeader, IResponseError } from '../../assets/schema-types/types';
import { EModelApiPaths } from '../enums/shared/EAPIId';
import { IUser } from '../interfaces/shared/models/IUser';
import { AuthCS, SESSION_ENDED, SESSION_ENDED_NOTICE } from '../services/auth-c.s';

@Injectable({ providedIn: 'root' })
export class JWTInterceptor implements HttpInterceptor, OnDestroy {
    refreshInterval: any;
    private refreshPromise: Promise<void> = null;

    doNotAddAuthPaths = [
        `${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.USERS}/login`,
        `${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.USERS}/refresh-token`,
        `${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.USERS}/captcha`,
    ];

    /**
     * Endpoints that run before a session exists. A 401 from these is a real answer — "that code
     * is wrong", "your verification session expired" — not a stale token, so the refresh-and-retry
     * path below must stay out of the way. Without this, a mistyped MFA code would wipe local
     * storage and reload the page instead of showing the message.
     */
    preAuthPaths = [
        `${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.USERS}/login`,
        `${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.USERS}/mfa/verify`,
        `${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.USERS}/mfa/resend-otp`,
        `${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.USERS}/captcha`,
        // The sign out : the session ends whatever its tokens say, and nothing is renewed for it.
        `${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.USERS}/logout`,
    ];

    constructor(private authCS: AuthCS<IUser>) {
        this.refreshInterval = setInterval(async () => {
            await this.authCS.refreshTokenFun(); // keep refreshing token every 1 hour // token expire time is 3 hours.
        }, 60 * 60_000);

        // Refresh token withing 30 second of login.
        setTimeout(async () => {
            try {
                await this.authCS.refreshTokenFun();
            } catch (e) {
            }
        }, 30_000);
    }

    intercept(req: HttpRequest<unknown>, next: HttpHandler) {
        const reqUrl = req.url;

        for (const doNotAdd of this.doNotAddAuthPaths) {
            if (reqUrl.indexOf(doNotAdd) === -1) {
                req = this.cloneReqWithHeader(req);
            }
        }

        const isPreAuthRequest = this.preAuthPaths.some(preAuthPath => reqUrl.indexOf(preAuthPath) >= 0);

        // A 401 on the refresh endpoint itself means the refresh token is dead. Sending it back
        // through reAuthenticate() would post refresh-token again — and again — with nothing to
        // stop it, so the answer to a failed refresh is always logout, never another refresh.
        const isRefreshRequest = reqUrl.indexOf('/refresh-token') >= 0;

        return next.handle(req).pipe(catchError(error => {
            if (error.status === 401 && !isPreAuthRequest && !isRefreshRequest) {
                const errors: IResponseError[] = error?.error?.errors || [];
                if (errors.length && errors[0].message === 'Password changed.') this.authCS.logout();
                else if (errors.length && errors[0].message === 'Invalid JWT token provided.') this.authCS.logout();
                // The session was signed out (Active Sessions) : no renewal brings it back.
                else if (errors.length && errors[0].message === SESSION_ENDED) this.authCS.logout(SESSION_ENDED_NOTICE);
                else if (!this.authCS.getRefreshToken()) {
                    // No token to refresh with — a stray request from a session that is already
                    // gone (logout tears down late). Retrying it just 401s forever.
                    this.authCS.logout();
                } else {
                    return this.reAuthenticate().pipe(
                        switchMap(() => {
                            req = this.cloneReqWithHeader(req);
                            return next.handle(req);
                        }),
                    );
                }
            }
            return throwError(error);
        }));
    }

    /**
     * Single-flight: a page that 401s on ten parallel requests must trigger one refresh, not ten.
     * On failure it logs out (which leaves the page) instead of the old window.location.href = '',
     * which reloaded the current protected URL and fed straight back into the logout loop.
     */
    reAuthenticate(): Observable<any> {
        if (!this.refreshPromise) {
            this.refreshPromise = new Promise<void>(async (resolve, reject) => {
                try {
                    await this.authCS.refreshTokenFun();
                    resolve();
                } catch (e) {
                    const ended = (e?.error?.errors || [])[0]?.message === SESSION_ENDED;
                    this.authCS.logout(ended ? SESSION_ENDED_NOTICE : undefined);
                    reject(e);
                } finally {
                    this.refreshPromise = null;
                }
            });
        }
        return fromPromise(this.refreshPromise);
    }

    private cloneReqWithHeader(req: HttpRequest<any>) {
        const headers = {
            [EHeader.AUTHORIZATION]: this.authCS.getAccessToken() || '',
            [EHeader.AM_WS_Client_ID]: this.authCS?.wsClientService?.wsClientId_BROWSER_CLIENT_SYNC_EVENTS || '',
        };
        return req.clone({ setHeaders: headers });
    }

    ngOnDestroy() {
        console.log('clear referesh interval...');
        clearInterval(this.refreshInterval);
    }
}
