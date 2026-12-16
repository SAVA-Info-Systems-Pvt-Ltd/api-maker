import { Injectable } from '@angular/core';
import { ActivatedRouteSnapshot, Router, UrlTree } from '@angular/router';
import { ELocalStorage } from '../../../common/app/enums/ELocalStorage';
import { EViewMode } from '../../../common/app/enums/EViewMode';
import { GeneralCS } from '../../../common/app/services/general-c.s';

/**
 * Redirects a feature's empty path to whichever of its two views (tree/table)
 * the user last switched to. Used by screens where the two views are separate
 * routes rather than a flag on one component (Custom APIs, WebSocket Events).
 *
 * Angular 16 only accepts a string for `redirectTo`, so the choice has to be
 * made in a guard returning a UrlTree. Config comes from the route's `data`:
 *   data: { viewModeKey, defaultViewMode, treePath, tablePath }
 */
@Injectable()
export class ViewModeG {
    constructor(private router: Router) {
    }

    canActivate(route: ActivatedRouteSnapshot): UrlTree {
        const key: ELocalStorage = route.data.viewModeKey;
        const defaultMode: EViewMode = route.data.defaultViewMode;
        const target = GeneralCS.getViewMode(key, defaultMode) === EViewMode.TREE
            ? route.data.treePath
            : route.data.tablePath;

        // resolve relative to the feature root so this works under any parent path
        const parentSegments: string[] = [];
        for (const snapshot of route.pathFromRoot) {
            for (const segment of snapshot.url) parentSegments.push(segment.path);
        }
        return this.router.createUrlTree([...parentSegments, target]);
    }
}
