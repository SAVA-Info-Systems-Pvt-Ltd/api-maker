import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { IQueryFormat } from '../../../assets/schema-types/types';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { EApiTestingStateKind, EApiTestingStateScope } from '../../enums/shared/EApiTestingState';
import { IApiTestingState, IApiTestingState_P, IApiTestingState_S } from '../../interfaces/shared/models/IApiTestingState';
import { IUser } from '../../interfaces/shared/models/IUser';
import { BaseServiceS } from './base-service.s';

/**
 * The recorded states of the API Testing page.
 *
 * Everything here is a plain query of the generic model routes — the collection needs no endpoint of its own — but
 * the queries are kept in one place because the dialog, the page and the recorder all have to agree on which rows
 * they are looking at and in which order.
 */
@Injectable({ providedIn: 'root' })
export class ApiTestingStateS extends BaseServiceS {
    constructor(public http: HttpClient,
                public authCS: AuthCS<IUser>,
    ) {
        super(http, EModelApiPaths.AM_API_TESTING_STATES);
    }

    /**
     * The accounts whose shared states this user may see.
     *
     * What really hands a shared state to everybody is git: it is committed with the rest of the project and every
     * user gets their own row on the next pull. Until then the states shared by the admin account are shown to its
     * developers too, so a state shared by the owner of the project is usable straight away.
     */
    private getVisibleOwnerIds(): string[] {
        const myId: string = this.authCS.getUserId();
        const adminId: string = (<IUser>this.authCS.gUser)?.user; // only a developer account carries one
        const ids = [myId];
        if (adminId && adminId !== myId) ids.push(adminId);
        return ids;
    }

    /**
     * Everything recorded against one item of the API Testing page, newest first.
     *
     * The rows of this user plus the states shared with the account: nothing is scoped to the user automatically,
     * so the "$or" is what keeps one account's history out of another's, and at the same time keeps one user's
     * personal states out of the list of their colleagues.
     *
     * The two big fields (the code of the editor & the response body) are left out. The list only shows the
     * headline of a state, and pulling a response body per row would make opening the dialog as expensive as the
     * requests it lists — "getFullState" fetches them for the one state which is actually opened.
     */
    listStatesOfTarget(targetKey: string, limit: number = 200) {
        return this.query<IApiTestingState[]>(this.getListQuery(targetKey, limit));
    }

    /** Shared by the two listings above so both stay scoped and projected the same way. */
    private getListQuery(targetKey: string, limit: number): IQueryFormat {
        return {
            find: <any>{
                ...(targetKey ? { targetKey } : {}),
                active: true,
                $or: [
                    { user: this.authCS.getUserId() },
                    {
                        user: { $in: this.getVisibleOwnerIds() },
                        kind: EApiTestingStateKind.SAVED,
                        scope: EApiTestingStateScope.SHARED,
                    },
                ],
            },
            select: <IApiTestingState_S>{
                name: 1,
                kind: 1,
                scope: 1,
                isFavorite: 1,
                description: 1,
                savedByName: 1,
                apiCategory: 1,
                targetKey: 1,
                apiName: 1,
                apiUrl: 1,
                requestMethod: 1,
                instanceName: 1,
                databaseName: 1,
                collectionName: 1,
                eventName: 1,
                eventListenerName: 1,
                bundleName: 1,
                apiVersion: 1,
                testHook: 1,
                insDbColHookType: 1,
                response: 1,
                createdAt: 1,
                updatedAt: 1,
                user: 1,
            },
            // Favourites first, then newest first, so a pinned state never scrolls away as the history grows.
            sort: <IApiTestingState_S>{
                isFavorite: -1,
                createdAt: -1,
            },
            limit,
        };
    }

    /**
     * The same list, but across every API of the page rather than the one which is open.
     *
     * "targetKey" is simply left out of the filter; everything else, including the account scoping, is identical,
     * so the dialog can switch between the two views without a second code path.
     */
    listAllStates(limit: number = 200) {
        return this.query<IApiTestingState[]>(this.getListQuery(null, limit));
    }

    /** One state with everything in it, for the preview & for applying it. */
    getFullState(id: string) {
        return this.getById<IApiTestingState>(id);
    }

    /**
     * Refuses a name which the user already gave to one of their saved states, so that the folder a shared state
     * becomes in git stays unambiguous. "exceptId" lets a state keep its own name while being edited.
     */
    async isSavedNameTaken(name: string, exceptId: string): Promise<boolean> {
        const res = await this.query<IApiTestingState[]>(<IQueryFormat>{
            find: <any>{
                name,
                kind: EApiTestingStateKind.SAVED,
                user: this.authCS.getUserId(),
            },
            select: <IApiTestingState_S>{ _id: 1 },
            limit: 2,
        }).toPromise();

        return (res.data || []).some(o => o._id !== exceptId);
    }

    /** Removes one state, whichever kind it is. */
    removeState(id: string) {
        return this.permanentDelete<IApiTestingState>(id);
    }

    /** Drops the whole automatic history of one item, leaving the named states alone. */
    clearAutoStatesOfTarget(targetKey: string) {
        return this.queryDelete<IApiTestingState_P>({
            targetKey,
            kind: EApiTestingStateKind.AUTO,
            user: <any>this.authCS.getUserId(),
        });
    }

    /**
     * Turns an automatically recorded state into one saved under a name, or renames / re-scopes a saved one.
     *
     * A state saved from an auto entry keeps its response excerpt: the whole body was never stored, and going back
     * to the server for it is not possible — the request would have to be sent again, which is exactly what the
     * user did not ask for. The dialog says so.
     */
    saveAsNamedState(id: string, patch: IApiTestingState_P) {
        return this.put<IApiTestingState>(id, {
            ...patch,
            kind: EApiTestingStateKind.SAVED,
        });
    }

    toggleFavorite(id: string, isFavorite: boolean) {
        return this.put<IApiTestingState>(id, <IApiTestingState_P>{ isFavorite });
    }

    setScope(id: string, scope: EApiTestingStateScope) {
        return this.put<IApiTestingState>(id, <IApiTestingState_P>{ scope });
    }
}
