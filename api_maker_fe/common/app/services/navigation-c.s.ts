import { Injectable } from '@angular/core';
import { ActivatedRoute, Router } from '@angular/router';
import { IUser } from '../interfaces/shared/models/IUser';
import { AuthCS } from './auth-c.s';

@Injectable({ providedIn: 'root' })
export class NavigationCS {
    constructor(
        private authCS: AuthCS<IUser>,
        private router: Router,
        private route: ActivatedRoute,
    ) {
    }

    async setQueryParam(key: string, value: string) {
        await this.router.navigate([], {
            queryParams: { [key]: value },
            queryParamsHandling: 'merge',
        });
    }

    /**
     * Same as setQueryParam but for many keys in a single navigation, so callers that seed a whole set of params
     * do not have to await one router.navigate per key. A null value removes the param. `replaceUrl` : the address
     * changes in place, without a new entry in the history of the browser (Back still leaves the page).
     */
    async setQueryParams(params: { [key: string]: string }, replaceUrl = false) {
        await this.router.navigate([], {
            queryParams: params,
            queryParamsHandling: 'merge',
            replaceUrl,
        });
    }

    getQueryParam(key: string) {
        return this.route.snapshot.queryParamMap.get(key);
    }

    getUrlParam(key: string) {
        return this.route.snapshot.params[key];
    }
}
