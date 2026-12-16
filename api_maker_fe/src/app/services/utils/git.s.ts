import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { IAPIResponse, EGitSyncMode } from '../../../assets/schema-types/types';
import { environment } from '../../../environments/environment';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { EGitSyncType } from '../../enums/shared/git/EGitSyncType';
import { IGitFileHistory } from '../../interfaces/shared/git/IGitFileHistory';
import { IGitStatus } from '../../interfaces/shared/git/IGitStatus';
import { IBaseDropdown } from '../../interfaces/shared/IBaseDropdown';
import { IUser, IUser_P } from '../../interfaces/shared/models/IUser';

@Injectable({ providedIn: 'root' })
export class GitS {
    constructor(public http: HttpClient,
                public authCS: AuthCS<IUser>) {
    }

    async getBranchList(takeFresh?: boolean): Promise<IBaseDropdown[]> {
        const apiPath = this.authCS.getUserPath();
        const resp = await this.http.post<IAPIResponse<any[]>>(environment.BE_HOST_PORT_SITES + `${EModelApiPaths.GIT}/${apiPath}/get-git-branch-list`, { takeFresh }).toPromise();
        return resp.data;
    }

    /**
     * Writes the parts `commitItems` names (keys of EGitSyncType, every part when it is empty) over the working branch
     * and pushes them. `commitFiles` (the `filePathOriginal` of changes of the status) commits those changes only : the
     * other changes stay out of the commit, and the next status still lists them.
     */
    async commitChangesToBranch(commitMessage: string, commitItems: EGitSyncType[], commitFiles?: string[]): Promise<IBaseDropdown[]> {
        const apiPath = this.authCS.getUserPath();
        const body: Partial<IUser> & { commitFiles?: string[] } = {
            commitMessage,
            commitItems,
            commitFiles,
        };
        const resp = await this.http.post<IAPIResponse<any[]>>(environment.BE_HOST_PORT_SITES + `${EModelApiPaths.GIT}/${apiPath}/commit-changes-to-branch`, body).toPromise();
        return resp.data;
    }

    async getGitStatus(): Promise<IGitStatus[]> {
        const apiPath = this.authCS.getUserPath();
        const resp = await this.http.post<IAPIResponse<any[]>>(environment.BE_HOST_PORT_SITES + `${EModelApiPaths.GIT}/${apiPath}/get-git-status`, {}).toPromise();
        return resp.data;
    }

    /**
     * Pulls the branch into the database. `pullId` is made by the caller and is what the backend
     * stamps on every live progress event of this run, so the page can tell its own pull apart from
     * one another session started.
     */
    async syncBranch(syncMode: EGitSyncMode, pullId?: string): Promise<IGitStatus[]> {
        const apiPath = this.authCS.getUserPath();
        const resp = await this.http.post<IAPIResponse<any[]>>(environment.BE_HOST_PORT_SITES + `${EModelApiPaths.GIT}/${apiPath}/sync-branch`, {
            syncMode,
            pullId,
        }).toPromise();
        return resp.data;
    }

    async createBranch(from: string, name: string): Promise<IGitStatus[]> {
        const apiPath = this.authCS.getUserPath();
        const resp = await this.http.post<IAPIResponse<any[]>>(environment.BE_HOST_PORT_SITES + `${EModelApiPaths.GIT}/${apiPath}/create-branch`, {
            from,
            name,
        }).toPromise();
        return resp.data;
    }

    async deleteBranch(name: string): Promise<IGitStatus[]> {
        const apiPath = this.authCS.getUserPath();
        const resp = await this.http.post<IAPIResponse<any[]>>(environment.BE_HOST_PORT_SITES + `${EModelApiPaths.GIT}/${apiPath}/delete-branch`, { name }).toPromise();
        return resp.data;
    }

    /**
     * Every version of one item which is there in git, newest first, along with the version which is live in the
     * database. "depth" is how many commits of the branch the backend clones to look for them, so a bigger depth digs
     * further back into the history at the cost of a slower call.
     *
     * The kind of the item is only "gitSyncType" here, everything specific to it is resolved on the backend. "hookId"
     * asks for one hook of a row of hooks : every hook is a folder of its own in git.
     */
    async getGitItemHistory(gitSyncType: EGitSyncType, itemId: string, guid: string, depth?: number, hookId?: string): Promise<IGitFileHistory> {
        const apiPath = this.authCS.getUserPath();
        const resp = await this.http.post<IAPIResponse<IGitFileHistory>>(environment.BE_HOST_PORT_SITES + `${EModelApiPaths.GIT}/${apiPath}/get-git-item-history`, {
            gitSyncType,
            itemId,
            guid,
            depth,
            hookId,
        }).toPromise();
        return resp.data;
    }

    /**
     * Writes the version of the given commit back into the database & answers with the refreshed history.
     * Everything the item is stored as in that commit is restored, not only the file which is on screen.
     */
    async revertGitItemToVersion(gitSyncType: EGitSyncType, itemId: string, guid: string, oid: string, depth?: number, hookId?: string): Promise<IGitFileHistory> {
        const apiPath = this.authCS.getUserPath();
        const resp = await this.http.post<IAPIResponse<IGitFileHistory>>(environment.BE_HOST_PORT_SITES + `${EModelApiPaths.GIT}/${apiPath}/revert-git-item-to-version`, {
            gitSyncType,
            itemId,
            guid,
            oid,
            depth,
            hookId,
        }).toPromise();
        return resp.data;
    }

    async revertGitChanges(statusObjects: IGitStatus[]): Promise<IGitStatus[]> {
        const apiPath = this.authCS.getUserPath();
        const resp = await this.http.post<IAPIResponse<any[]>>(environment.BE_HOST_PORT_SITES + `${EModelApiPaths.GIT}/${apiPath}/revert-git-changes`, statusObjects).toPromise();
        return resp.data;
    }
}
