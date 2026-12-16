import { Injectable } from '@angular/core';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { FEStoreCS } from '../../../../../../common/app/services/fe-store-c.s';
import { GeneralCS } from '../../../../../../common/app/services/general-c.s';
import { IQueryFormat } from '../../../../../assets/schema-types/types';
import { environment } from '../../../../../environments/environment';
import { EAmSystemLogType } from '../../../../enums/shared/EAmSystemLogType';
import { IAmSystemLog, IAmSystemLog_S } from '../../../../interfaces/shared/models/IAmSystemLog';
import { IUser } from '../../../../interfaces/shared/models/IUser';

/** The Git hosts whose web pages the Git page can link to. `OTHER` only gets a link to the repository itself. */
export enum EGitHost {
    GITHUB = 'GITHUB',
    GITLAB = 'GITLAB',
    BITBUCKET = 'BITBUCKET',
    AZURE = 'AZURE',
    OTHER = 'OTHER',
}

/** Where the repository of the account lives. Worked out from its Git URL, and never carries the credentials of it. */
export interface IGitRepo {
    host: string; // "github.com"
    path: string; // "acme/shop-api"
    hostKind: EGitHost;
    hostLabel: string; // "GitHub"
    faIcon: string;
    /** The repository in the browser. Empty when the Git URL is not an http(s) one. */
    webUrl: string;
}

/** The pulls of one branch into this account, as far back as the pull history was read. */
export interface IGitBranchPulls {
    count: number;
    lastAt: Date;
}

export interface IGitPullHistory {
    byBranch: { [branch: string]: IGitBranchPulls };
    total: number;
    failed: number;
    /** The newest pull, whatever its outcome. */
    last?: { at: Date; success: boolean; branch: string };
}

/**
 * What the Git page can tell about the repository and its branches without asking Git for anything : the host
 * comes from the Git URL of the account, and the pulls of a branch from the pull history of the system
 * logs (one small query on the internal database, never a clone).
 */
@Injectable()
export class GitInsightsS {
    /** How many entries of the pull history are read. Enough to say when a branch was last pulled, small enough to stay one light request. */
    private readonly PULL_HISTORY_LIMIT = 300;

    constructor(
        private authCS: AuthCS<IUser>,
        private generalS: GeneralCS,
        private feStoreCS: FEStoreCS,
    ) {
    }

    /**
     * The repository behind a Git URL of an account, or null when it can not be read as a web address.
     *
     * @param gitUrl `IUser.gitUrlWithCredentials` as the users API answers it (get by id, query) : plain, inside the
     * encrypted channel of the panel. The one of `authCS.gUser` and of get-user-info is not that : it is still the
     * way the database stores it, which the browser has no key for.
     */
    getRepo(gitUrl: string): IGitRepo {
        if (!gitUrl) return null;
        try {
            // The URL is only held inside this function : what leaves it has no user name, token or query string.
            const url = new URL(gitUrl);
            if (url.protocol !== 'http:' && url.protocol !== 'https:') return null;

            const path = decodeURIComponent(url.pathname).replace(/^\/+/, '').replace(/\/+$/, '').replace(/\.git$/i, '');
            if (!url.host || !path) return null;
            const hostKind = this.hostKindOf(url.hostname.toLowerCase());
            return {
                host: url.host,
                path,
                hostKind,
                ...this.hostLook(hostKind),
                webUrl: `${url.protocol}//${url.host}/${path.split('/').map(encodeURIComponent).join('/')}`,
            };
        } catch (e) {
            return null;
        }
    }

    /**
     * Two Git URLs of an account are the same one. Both are `gitUrlWithCredentials` the way `authCS.gUser` and
     * get-user-info hold it : as the database stores it. The browser can not decrypt that, and does not have to,
     * the same URL is always stored as the same text.
     */
    isSameGitUrl(storedA: string, storedB: string): boolean {
        return (storedA || '') === (storedB || '');
    }

    private hostKindOf(hostname: string): EGitHost {
        if (hostname === 'dev.azure.com' || hostname.endsWith('.visualstudio.com')) return EGitHost.AZURE;
        if (hostname === 'bitbucket.org') return EGitHost.BITBUCKET;
        // Self-managed installations keep the paths of the product : "github.acme.com", "gitlab.acme.com".
        if (hostname.includes('github')) return EGitHost.GITHUB;
        if (hostname.includes('gitlab')) return EGitHost.GITLAB;
        return EGitHost.OTHER;
    }

    private hostLook(hostKind: EGitHost): { hostLabel: string; faIcon: string } {
        switch (hostKind) {
        case EGitHost.GITHUB:
            return {
                hostLabel: 'GitHub',
                faIcon: 'fab fa-github',
            };
        case EGitHost.GITLAB:
            return {
                hostLabel: 'GitLab',
                faIcon: 'fab fa-gitlab',
            };
        case EGitHost.BITBUCKET:
            return {
                hostLabel: 'Bitbucket',
                faIcon: 'fab fa-bitbucket',
            };
        case EGitHost.AZURE:
            return {
                hostLabel: 'Azure DevOps',
                faIcon: 'fab fa-microsoft',
            };
        default:
            return {
                hostLabel: 'the Git host',
                faIcon: 'fab fa-git-alt',
            };
        }
    }

    /** The page of a branch on the Git host, or '' when the host is not one whose addresses are known. */
    branchUrl(repo: IGitRepo, branch: string): string {
        if (!repo?.webUrl || !branch) return '';
        const ref = branch.split('/').map(encodeURIComponent).join('/');
        switch (repo.hostKind) {
        case EGitHost.GITHUB:
            return `${repo.webUrl}/tree/${ref}`;
        case EGitHost.GITLAB:
            return `${repo.webUrl}/-/tree/${ref}`;
        case EGitHost.BITBUCKET:
            return `${repo.webUrl}/branch/${ref}`;
        case EGitHost.AZURE:
            return `${repo.webUrl}?version=GB${encodeURIComponent(branch)}`;
        default:
            return '';
        }
    }

    /** The "new pull request" page of the Git host with `branch` as the source, or '' when the host is not known. */
    pullRequestUrl(repo: IGitRepo, branch: string): string {
        if (!repo?.webUrl || !branch) return '';
        const ref = branch.split('/').map(encodeURIComponent).join('/');
        switch (repo.hostKind) {
        case EGitHost.GITHUB:
            return `${repo.webUrl}/compare/${ref}?expand=1`;
        case EGitHost.GITLAB:
            return `${repo.webUrl}/-/merge_requests/new?merge_request%5Bsource_branch%5D=${encodeURIComponent(branch)}`;
        case EGitHost.BITBUCKET:
            return `${repo.webUrl}/pull-requests/new?source=${encodeURIComponent(branch)}`;
        case EGitHost.AZURE:
            return `${repo.webUrl}/pullrequestcreate?sourceRef=${encodeURIComponent(branch)}`;
        default:
            return '';
        }
    }

    /**
     * When each branch was last pulled into this account, and how often. Only the three small fields the page
     * needs are selected : the errors of a failed pull can be large and are of no use here.
     */
    async loadPullHistory(): Promise<IGitPullHistory> {
        const query: IQueryFormat = {
            find: <Partial<IAmSystemLog>>{
                user: this.authCS.gUser._id,
                systemLogType: EAmSystemLogType.GIT_PULL_HISTORY,
            },
            select: <IAmSystemLog_S>{
                logStr: 1,
                successOfImageBuild: 1,
                createdAt: 1,
            },
            sort: <IAmSystemLog_S>{ createdAt: -1 },
            limit: this.PULL_HISTORY_LIMIT,
        };
        const res = await this.feStoreCS.querySystemLogs<IAmSystemLog[]>(environment.BE_HOST_PORT, query).toPromise();
        return this.summarizePullHistory(res?.data || []);
    }

    /** `logs` newest first, the way the history is read. */
    summarizePullHistory(logs: IAmSystemLog[]): IGitPullHistory {
        const history: IGitPullHistory = {
            byBranch: {},
            total: logs.length,
            failed: 0,
        };
        for (const log of logs) {
            const at = new Date(log.createdAt);
            const branch = log.successOfImageBuild ? this.branchOfPullLog(log.logStr) : '';
            if (!history.last) {
                history.last = {
                    at,
                    success: !!log.successOfImageBuild,
                    branch,
                };
            }
            if (!log.successOfImageBuild) {
                history.failed++; // the log of a failed pull holds its errors, not the name of the branch.
                continue;
            }
            if (!branch) continue;
            const pulls = history.byBranch[branch];
            if (pulls) pulls.count++;
            else {
                history.byBranch[branch] = {
                    count: 1,
                    lastAt: at,
                };
            }
        }
        return history;
    }

    /**
     * "Git pull successfully done of branch 'dev'." → "dev". It is the first line of the log : the pull of a branch API
     * Maker 3 wrote says more on the lines after it (the parts not pulled, the packages named).
     */
    private branchOfPullLog(logStr: string): string {
        const match = /of branch '(.+)'\.?\s*$/m.exec(logStr || '');
        return match ? match[1] : '';
    }
}
