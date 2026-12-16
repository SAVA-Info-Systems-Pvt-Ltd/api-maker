import { Component, ElementRef, HostListener, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { ConfirmationService } from 'primeng/api';
import { Subscription } from 'rxjs';
import { TestCaseViewResultCompareC } from '../../../../../../common/app/components/am-test-cases/test-case-view-result-compare/test-case-view-result-compare.c';
import { MonacoEditorModalC } from '../../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.c';
import { EFormAction } from '../../../../../../common/app/enums/EFormAction';
import { EFormMode } from '../../../../../../common/app/enums/EFormMode';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { ConstantsCS } from '../../../../../../common/app/services/constants-c.s';
import { EventCenterCS } from '../../../../../../common/app/services/event-center-c.s';
import { GeneralCS } from '../../../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../../../common/app/services/notification-c.s';
import { cmAction, cmCount, cmTarget, confirmMessage } from '../../../../../../common/app/utils/confirm-message';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { EGitSyncMode, ITestCaseFail } from '../../../../../assets/schema-types/types';
import { environment } from '../../../../../environments/environment';
import { editor } from '../../../../../types/monaco/monaco';
import { EAmSystemLogType } from '../../../../enums/shared/EAmSystemLogType';
import { EMonacoLanguage } from '../../../../enums/shared/EMonacoLanguage';
import { EGitStatus } from '../../../../enums/shared/git/EGitStatus';
import { EGitSyncType } from '../../../../enums/shared/git/EGitSyncType';
import { IGitStatus } from '../../../../interfaces/shared/git/IGitStatus';
import { IBaseDropdown } from '../../../../interfaces/shared/IBaseDropdown';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { UserS } from '../../../../services/models/user.s';
import { ConstantsS } from '../../../../services/utils/constants.s';
import { gitFolderName, withoutGitKindFolder } from '../../../../services/utils/git-folder-names';
import { GitS } from '../../../../services/utils/git.s';
import { GitUnifiedDiffC } from '../../../../shared/c/git-unified-diff/git-unified-diff.c';
import { GitInsightsS, IGitPullHistory, IGitRepo } from '../services/git-insights.s';
import { GitPullS } from '../services/git-pull.s';
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;

declare let moment: any;

/**
 * One branch of the branch list. Git does not keep when a branch was made, so `createdAt` is only there when the
 * backend can tell : the list shows it for the branches which carry it.
 */
interface IGitBranch extends IBaseDropdown {
    createdAt?: string | number | Date;
}

/** A branch as the list shows it. Everything is worked out when the list is built, so a row costs nothing to redraw. */
interface IGitBranchRow {
    name: string;
    /** "feature/" of "feature/login-otp" : shown dimmed, the rest is what the eye looks for. */
    prefix: string;
    leaf: string;
    /** The branch this account commits to and pulls from. */
    isWorking: boolean;
    /** The branch this account pulled last : what the server runs. */
    isLastPulled: boolean;
    /** dev, qa, uat or prod : the branches Auto Increments are meant to be committed to. */
    isEnvironment: boolean;
    /** Created from this page during this visit. */
    isNew: boolean;
    createdLabel: string;
    createdTitle: string;
    pulledLabel: string;
    pulledTitle: string;
    /** The branch on the Git host. Empty when the host is not one whose pages are known. */
    webUrl: string;
}

/** One changed file of the status, with what its row shows. */
interface IGitFileRow {
    file: IGitStatus;
    key: string;
    path: string;
    fullPath: string;
    letter: string;
    letterClass: string;
    statusLabel: string;
}

interface IGitStatusSubGroup {
    id: string;
    name: string;
    files: IGitFileRow[];
    /** A file which is not part of a named item (a custom API, a schema...), so it has no header of its own. */
    isStandalone: boolean;
    allSelected: boolean;
    someSelected: boolean;
}

interface IGitStatusGroup {
    type: string;
    /** What the header of the group reads : the kind, or what it holds when its name is one file (see KIND_LABELS). */
    label: string;
    count: number;
    subGroups: IGitStatusSubGroup[];
    /** Every listed file of the group : the ones its checkbox picks. */
    rows: IGitFileRow[];
    allSelected: boolean;
    someSelected: boolean;
}

/**
 * Kinds named after one file which hold more : the project files of every language a commit writes (Cargo.toml,
 * go.mod, ApiMaker.csproj...) go with package.json, and a group "package.json" of 96 files read as a mistake.
 * AGENTS.md says what it is for : a person who never asked for it sees why a commit writes it.
 */
const KIND_LABELS: { [type: string]: string } = {
    [EGitSyncType.PACKAGE_JSON]: 'Project files (package.json, go.mod, Cargo.toml…)',
    [EGitSyncType.AGENTS_MD]: 'AGENTS.md (guide for AI agents)',
    [EGitSyncType.AGENTS_SKILLS]: 'Skills for AI agents (.agents/skills)',
    [EGitSyncType.CLAUDE_SKILLS]: 'Skills for AI agents (.claude/skills)',
};

/** The same kinds in the one line which says what a commit carries, where the room is short. */
const KIND_SHORT_LABELS: { [type: string]: string } = {
    [EGitSyncType.PACKAGE_JSON]: 'Project files',
    [EGitSyncType.AGENTS_MD]: 'AGENTS.md',
    [EGitSyncType.AGENTS_SKILLS]: 'Skills (.agents)',
    [EGitSyncType.CLAUDE_SKILLS]: 'Skills (.claude)',
};

/**
 * The kinds whose files are listed by the folder of their skill : every commit writes the skills for AI agents of the
 * server, a few hundred files, and a list of them one by one read as noise. No item of the database stands behind them.
 */
const SKILL_KINDS: string[] = [EGitSyncType.AGENTS_SKILLS, EGitSyncType.CLAUDE_SKILLS];

type TStatusFilter = 'ALL' | 'ADDED' | 'MODIFIED' | 'DELETED';
type TOpenMenu = '' | 'PULL';

/** One kind of item in the line which says what the commit carries, with how many of its changes are picked. */
interface ICommitPart {
    label: string;
    count: number;
}

/** The branches Auto Increments are meant to be committed to : they are specific to an environment. */
const ENVIRONMENT_BRANCHES = ['dev', 'qa', 'uat', 'prod'];

/** Why Git would refuse `name` as a branch, or '' when it is fine (the rules of git check-ref-format which matter here). */
function branchNameError(name: string): string {
    if (!name) return '';
    if (/\s/.test(name)) return 'A branch name can not contain spaces.';
    if (/[~^:?*[\\]/.test(name)) return 'A branch name can not contain ~ ^ : ? * [ or \\';
    // eslint-disable-next-line no-control-regex -- control characters are what the rule is about
    if (/[\x00-\x1f\x7f]/.test(name)) return 'A branch name can not contain control characters.';
    if (name.includes('..')) return 'A branch name can not contain two dots in a row.';
    if (name.includes('@{')) return 'A branch name can not contain @{';
    if (name.includes('//')) return 'A branch name can not contain two slashes in a row.';
    if (name === '@') return '@ alone is not a branch name.';
    if (name.startsWith('-')) return 'A branch name can not start with a dash.';
    if (name.startsWith('/') || name.endsWith('/')) return 'A branch name can not start or end with a slash.';
    if (name.endsWith('.')) return 'A branch name can not end with a dot.';
    if (name.split('/').some(part => part.startsWith('.') || part.endsWith('.lock'))) return 'No part of a branch name can start with a dot or end with .lock';
    return '';
}

/**
 * The Git page : the repository of the account, its branches, what changed since the last commit, the commit and the
 * pull, on one screen.
 *
 * The database is the working copy. "Commit" writes what differs from the working branch to that branch and pushes
 * it ; "Pull" replaces the code of the account with the branch (GitPullS runs it, GitPullPanelC shows it live).
 * Nothing here asks Git for more than the old dialog did : the status is only read on demand, and what the page
 * adds about a branch comes from data the browser already has (GitInsightsS).
 */
@Component({
    selector: 'app-git-page',
    templateUrl: './git-page.c.html',
    styleUrls: ['./git-page.c.scss'],
    providers: [GitPullS, GitInsightsS],
    host: { class: 'pt-1 pl-1 pr-1 overflow-hidden' },
})
export class GitPageC implements OnInit, OnDestroy {
    EGitSyncMode = EGitSyncMode;
    docsUrl = 'https://docs.apimaker.dev/v4/docs/Git/git.html';

    // ── Repository ──
    isGitConfigured = false;
    repo: IGitRepo = null;
    commitEmail = '';
    /** The Git URL of the account this page was built from, the way `gUser` holds it : as the database stores it. */
    private gitUrlOfPage = '';

    loading = {
        page: false,
        branches: false,
        status: false,
        revert: false,
        commit: false,
    };

    lastError: any;
    modalTitle = 'Error info';

    // ── Branches ──
    branchList: IGitBranch[] = [];
    /** The last read of the branch list did not go through : the Git URL or its token is the usual reason. */
    branchesFailed = false;
    branchRows: IGitBranchRow[] = [];
    visibleBranchRows: IGitBranchRow[] = [];
    branchFilter = '';
    /** The branch this account commits to and pulls from. */
    workingBranch = '';
    workingRow: IGitBranchRow = null;
    /** The working branch is not in the list : it was deleted on the remote. */
    workingBranchMissing = false;
    workingBranchUrl = '';
    pullRequestUrl = '';
    /** The branch being saved as the working one, or being deleted : its row shows a spinner. */
    switchingTo = '';
    deletingBranch = '';
    lastPulledBranch = '';
    lastPulledLabel = '';
    lastPulledTitle = '';
    /** How long ago the newest pull of the history failed. Empty when it went through. */
    lastPullFailedLabel = '';
    pullHistory: IGitPullHistory = null;
    private newBranchNames = new Set<string>();

    newBranch = {
        open: false,
        name: '',
        from: '',
        switchTo: true,
        error: '',
        saving: false,
    };

    // ── Changes ──
    gitStatus: IGitStatus[] = [];
    /** The branch the status on screen was compared with. Empty until the status is asked for. */
    statusBranch = '';
    statusCheckedLabel = '';
    groupedGitStatus: IGitStatusGroup[] = [];
    gitStatusSummary = {
        added: 0,
        modified: 0,
        deleted: 0,
    };

    filterText = '';
    statusFilter: TStatusFilter = 'ALL';
    collapsedGroups = new Set<string>();

    // ── The changes picked : what a commit carries, and what "Revert selected" takes back ──
    /** Keys of `keyOf`. A filter hides rows, it does not unpick them. */
    selectedKeys = new Set<string>();
    selectedFiles: IGitStatus[] = [];
    /** The picked changes which can be put back from here. */
    selectedRevertable: IGitStatus[] = [];
    revertTooltip = '';
    /** The checkbox of the filter bar : every listed change is picked, or some are. */
    allListedSelected = false;
    someListedSelected = false;
    /** What the commit carries, by kind of item, in the order of the list. */
    commitParts: ICommitPart[] = [];
    /** The changes of Auto Increments which are not picked : they belong to one environment. */
    autoIncrementsLeftOut = 0;
    /** The whole line which says what the commit carries, for its tooltip when the room cuts it. */
    commitSummaryTitle = '';

    // ── Commit ──
    commitMessage = '';
    /** The key which commits along with Enter, the way this keyboard names it. */
    commitKey = /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘' : 'Ctrl';

    openMenu: TOpenMenu = '';

    editorOptionsMonacoEditorModal: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        language: 'plaintext',
        contextmenu: true,
    };

    private subscriptions: Subscription[] = [];
    private isDestroyed = false;

    @ViewChild('monacoEditorModalC') monacoEditorModalC: MonacoEditorModalC;
    @ViewChild('gitUnifiedDiffC') gitUnifiedDiffC: GitUnifiedDiffC;
    @ViewChild('testCaseViewResultCompareC') testCaseViewResultCompareC: TestCaseViewResultCompareC;
    @ViewChild('newBranchInput') newBranchInput: ElementRef<HTMLInputElement>;
    @ViewChild('branchListEl') branchListEl: ElementRef<HTMLElement>;
    @ViewChild('commitInput') commitInput: ElementRef<HTMLTextAreaElement>;

    constructor(
        public pull: GitPullS,
        public authCS: AuthCS<IUser>,
        private insightsS: GitInsightsS,
        private generalS: GeneralCS,
        private eventCenterCS: EventCenterCS,
        private cs: ConstantsS,
        private constantsCS: ConstantsCS,
        private ns: NotificationCS,
        private confirmationService: ConfirmationService,
        private gitS: GitS,
        private userS: UserS,
    ) {
    }

    async ngOnInit() {
        this.generalS.setNewTitle('Git Integration');
        // The Git URL is set in the User info dialog : once it is saved there, this page has a repository to show.
        this.subscriptions.push(this.eventCenterCS.gUser.subscribe(data => {
            if (data?.action === EFormAction.REFRESH_G_USER) this.onUserInfoSaved().then();
        }));

        this.applyUser(this.authCS.gUser);
        if (this.isGitConfigured) await this.loadPage();
    }

    /** Something is running which the other actions of the page must wait for : a pull, the status, a revert, a commit. */
    get isBusy(): boolean {
        return this.pull.isRunning || this.loading.status || this.loading.revert || this.loading.commit;
    }

    get hasStatus(): boolean {
        return !!this.statusBranch;
    }

    get changesCount(): number {
        return this.gitStatus.length;
    }

    // ══════════════════════════ Repository ══════════════════════════

    private applyUser(user: IUser) {
        this.gitUrlOfPage = user?.gitUrlWithCredentials || '';
        this.isGitConfigured = !!this.gitUrlOfPage;
        this.repo = null; // `user` holds a Git URL the browser can not decrypt : readAccount() fills the repository in.
        this.commitEmail = user?.gitCommitUserEmail || '';
        this.workingBranch = user?.gitBranch || '';
        this.lastPulledBranch = user?.gitBranchLastPull || '';
    }

    private async loadPage() {
        this.loading.page = true;
        this.resetStatus();
        // Not waited for : the pull history fills in when it arrives.
        this.loadPullHistory().then();
        await this.readAccount();
        await this.loadBranches(false);
        this.loading.page = false;
    }

    /**
     * The user info was saved, maybe with another Git URL. `authCS.gUser` is refreshed by UserS at the same moment,
     * so the saved user is read here on its own and compared with the URL this page was built from.
     */
    private async onUserInfoSaved() {
        try {
            const user: IUser = await this.userS.getUserInfo<IUser>(this.authCS.gUser._id);
            if (this.isDestroyed || !user) return;
            this.commitEmail = user.gitCommitUserEmail || '';
            if (this.insightsS.isSameGitUrl(user.gitUrlWithCredentials, this.gitUrlOfPage)) return;

            this.applyUser(user);
            this.branchList = [];
            this.buildBranchRows();
            if (this.isGitConfigured) await this.loadPage();
        } catch (e) {
            console.log(e);
        }
    }

    /** The dialog which holds the Git URL and the email of the commits : it opens with its Git section brought forward. */
    openGitSettings() {
        this.eventCenterCS.userInfo.next({
            action: EFormAction.OPEN_FORM_IN_EDIT_MODE,
            data: this.authCS.gUser,
            focus: 'git',
        });
    }

    openPullHistory() {
        const headerC = this.eventCenterCS.headerC;
        const defaultSelect = headerC?.systemLogsModelC?.systemLogsListC?.filterOptions?.find((o: IBaseDropdown) => o.value === EAmSystemLogType.GIT_PULL_HISTORY);
        headerC?.showSystemLogsModal(defaultSelect);
    }

    viewError() {
        this.modalTitle = 'Error info';
        this.monacoEditorModalC.showModal(this.generalS.stringify(this.lastError), EMonacoLanguage.json);
    }

    async copyText(text: string, what: string) {
        if (await this.generalS.copyToClipboard(text)) this.ns.showSuccess(`${what} copied to the clipboard.`);
        else this.ns.showWarning('The browser did not allow the copy.');
    }

    // ══════════════════════════ Branches ══════════════════════════

    /**
     * The account as the server has it : its working branch, which can have been changed from another browser, and
     * its repository. The users API is the one answer which carries the Git URL in a form the browser can decrypt.
     */
    private async readAccount() {
        try {
            const usrObj = await this.userS.getById<IUser>(this.authCS.gUser._id, { gitBranch: 1 }).toPromise();
            this.authCS.gUser.gitBranch = usrObj?.data?.gitBranch;
            this.workingBranch = this.authCS.gUser.gitBranch || '';
            this.repo = this.insightsS.getRepo(usrObj?.data?.gitUrlWithCredentials);
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to read the working branch.');
            this.lastError = e.error;
        }
    }

    reloadBranches() {
        this.loadBranches(true).then();
    }

    /**
     * @param takeFresh Read the branches from the remote instead of the list the server keeps for a while.
     * @param mode What has just happened : a branch was deleted (the working branch may be gone), or `created` was made.
     */
    private async loadBranches(takeFresh: boolean, mode?: EFormMode, created?: string) {
        this.loading.branches = true;
        this.lastError = undefined;
        this.branchesFailed = false;
        try {
            this.branchList = await this.gitS.getBranchList(takeFresh);
            const names = new Set(this.branchList.map(o => o.value));
            if (mode === EFormMode.DELETE && !names.has(this.workingBranch)) {
                await this.saveWorkingBranch(this.branchList[0]?.value);
            } else if (mode === EFormMode.ADD && created && names.has(created)) {
                await this.saveWorkingBranch(created);
            }
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to get branch list.');
            this.lastError = e.error;
            this.branchesFailed = true;
        }
        this.buildBranchRows();
        this.loading.branches = false;
        if (!mode) this.showLastPulledBranch();
    }

    /** Rebuilds the rows of the list from the branches, the working branch and the pull history. */
    private buildBranchRows() {
        const dateTimeFormat = this.cs.DATETIME_FORMAT_USER;
        this.branchRows = this.branchList.map((branch): IGitBranchRow => {
            const name = branch.value;
            const slash = name.lastIndexOf('/');
            const created = branch.createdAt ? moment(branch.createdAt) : null;
            const pulls = this.pullHistory?.byBranch[name];
            const pulled = pulls ? moment(pulls.lastAt) : null;
            return {
                name,
                prefix: slash >= 0 ? name.substring(0, slash + 1) : '',
                leaf: slash >= 0 ? name.substring(slash + 1) : name,
                isWorking: name === this.workingBranch,
                isLastPulled: name === this.lastPulledBranch,
                isEnvironment: ENVIRONMENT_BRANCHES.includes(name.toLowerCase()),
                isNew: this.newBranchNames.has(name),
                createdLabel: created?.isValid() ? created.format('DD MMM YYYY') : '',
                createdTitle: created?.isValid() ? `Created on ${created.format(dateTimeFormat)} (${created.fromNow()})` : '',
                pulledLabel: pulled ? pulled.fromNow() : '',
                pulledTitle: pulled ? `Last pulled into this account on ${pulled.format(dateTimeFormat)} · ${pulls.count} pull${pulls.count === 1 ? '' : 's'} in the history` : '',
                webUrl: this.insightsS.branchUrl(this.repo, name),
            };
        });
        this.workingRow = this.branchRows.find(row => row.isWorking) || null;
        this.workingBranchMissing = !!this.workingBranch && this.branchRows.length > 0 && !this.workingRow;
        this.workingBranchUrl = this.workingRow?.webUrl || '';
        this.pullRequestUrl = this.workingRow ? this.insightsS.pullRequestUrl(this.repo, this.workingBranch) : '';

        const lastPulled = this.pullHistory?.byBranch[this.lastPulledBranch];
        this.lastPulledLabel = lastPulled ? moment(lastPulled.lastAt).fromNow() : '';
        this.lastPulledTitle = lastPulled ? `Pulled on ${moment(lastPulled.lastAt).format(dateTimeFormat)}` : '';
        const lastPull = this.pullHistory?.last;
        this.lastPullFailedLabel = lastPull && !lastPull.success ? moment(lastPull.at).fromNow() : '';
        this.filterBranches();
    }

    filterBranches() {
        const filter = this.branchFilter.trim().toLowerCase();
        this.visibleBranchRows = filter ? this.branchRows.filter(row => row.name.toLowerCase().includes(filter)) : this.branchRows;
    }

    trackByBranch(index: number, row: IGitBranchRow): string {
        return row.name;
    }

    /** Scrolls the list to the branch pulled last (what the account runs now), which a long list can hold far down. */
    private showLastPulledBranch() {
        // The rows are drawn by the change detection which follows.
        setTimeout(() => {
            const list = this.branchListEl?.nativeElement;
            const row = list?.querySelector<HTMLElement>('.br-row.is-last-pulled');
            if (!row) return;
            const listBox = list.getBoundingClientRect();
            const rowBox = row.getBoundingClientRect();
            if (rowBox.top >= listBox.top && rowBox.bottom <= listBox.bottom) return;
            list.scrollTop += rowBox.top - listBox.top - (list.clientHeight - rowBox.height) / 2;
        });
    }

    /** Makes `row` the branch this account commits to and pulls from. */
    async switchBranch(row: IGitBranchRow) {
        if (row.isWorking || this.switchingTo || this.deletingBranch || this.isBusy) return;
        this.switchingTo = row.name;
        await this.saveWorkingBranch(row.name);
        this.switchingTo = '';
        this.buildBranchRows();
    }

    private async saveWorkingBranch(newBranch: string) {
        try {
            this.lastError = undefined;
            await this.userS.put<IUser>(this.authCS.gUser._id, { gitBranch: newBranch }, {
                select: IModelBaseProps._id,
                publishClusterEvent: false,
            }).toPromise();
            this.authCS.gUser.gitBranch = newBranch || null;
            this.authCS.setUserToLocalStorage(this.authCS.gUser);
            this.workingBranch = newBranch || '';
            this.resetStatus(); // what was listed is what differed from the previous branch.
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save branch change.');
            this.lastError = e.error;
        }
    }

    // ── New branch ──

    openNewBranch(from?: string) {
        this.newBranch = {
            open: true,
            name: '',
            from: from || this.workingRow?.name || this.branchList[0]?.value || '',
            switchTo: true,
            error: '',
            saving: false,
        };
        setTimeout(() => this.newBranchInput?.nativeElement.focus());
    }

    closeNewBranch() {
        if (this.newBranch.saving) return;
        this.newBranch.open = false;
    }

    validateNewBranch() {
        const name = this.newBranch.name.trim();
        if (this.branchList.some(o => o.value === name)) this.newBranch.error = this.cs.git.branchExists;
        else this.newBranch.error = branchNameError(name);
    }

    get canCreateBranch(): boolean {
        return !!this.newBranch.name.trim() && !!this.newBranch.from && !this.newBranch.error && !this.newBranch.saving;
    }

    async createBranch() {
        this.validateNewBranch();
        if (!this.canCreateBranch) return;
        const name = this.newBranch.name.trim();
        const switchTo = this.newBranch.switchTo;

        this.newBranch.saving = true;
        this.lastError = undefined;
        try {
            await this.gitS.createBranch(this.newBranch.from, name);
            this.ns.showSuccess(this.cs.git.createBranchSuccess);
            this.newBranchNames.add(name);
            this.newBranch.saving = false;
            this.newBranch.open = false;
            await this.loadBranches(true, switchTo ? EFormMode.ADD : undefined, name);
        } catch (e) {
            this.newBranch.saving = false;
            this.lastError = e.error;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save git branch.');
        }
    }

    // ── Delete branch ──

    deleteBranch(event: Event, row: IGitBranchRow) {
        event.stopPropagation();
        if (this.deletingBranch || this.isBusy) return;
        this.confirmationService.confirm({
            message: this.cs.git.deleteBranchConfirmation(row.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                this.deletingBranch = row.name;
                this.lastError = undefined;
                try {
                    await this.gitS.deleteBranch(row.name);
                    this.ns.showSuccess(this.cs.git.deleteBranchSuccess);
                    this.newBranchNames.delete(row.name);
                    await this.loadBranches(true, EFormMode.DELETE);
                } catch (e) {
                    this.lastError = e.error;
                    this.ns.showErrorFromResponse(e.error || e, 'Unable to delete git branch.');
                }
                this.deletingBranch = '';
            },
        });
    }

    onRowAction(event: Event) {
        event.stopPropagation();
    }

    // ── Pull history : when a branch was last pulled ──

    private async loadPullHistory() {
        try {
            const history = await this.insightsS.loadPullHistory();
            if (this.isDestroyed) return;
            this.pullHistory = history;
            // The server knows every pull, also the ones of a deployment hook or of another browser : the branch
            // pulled last is the one of its newest pull which went through, not what this browser remembers.
            const newest = Object.entries(history.byBranch).sort(([, a], [, b]) => b.lastAt.getTime() - a.lastAt.getTime())[0];
            if (newest && newest[0] !== this.lastPulledBranch) {
                this.lastPulledBranch = newest[0];
                this.authCS.gUser.gitBranchLastPull = newest[0];
                this.authCS.setUserToLocalStorage(this.authCS.gUser);
            }
            this.buildBranchRows();
        } catch (e) {
            console.log(e); // the page works without it : the rows only lose their "pulled" line.
        }
    }

    // ══════════════════════════ Pull ══════════════════════════

    confirmPull(syncMode: EGitSyncMode) {
        this.openMenu = '';
        if (this.isBusy || !this.workingBranch) return;
        const branch = this.workingBranch;
        this.confirmationService.confirm({
            message: syncMode === EGitSyncMode.SYNC_WITHOUT_SECRET
                ? this.cs.git.syncConfirmationWithPullWithoutSecret(branch)
                : this.cs.git.syncConfirmation(branch),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.pull.run(syncMode, branch);
                if (this.isDestroyed) return;
                // Either way the history has a new line, and a pull which went through is now the last one.
                this.lastPulledBranch = this.authCS.gUser?.gitBranchLastPull || '';
                this.loadPullHistory().then(() => this.showLastPulledBranch());
                if (this.pull.phase === 'DONE') this.refreshAfterPull();
            },
        });
    }

    /**
     * The pull wrote the branch over the code of the account and gave every item a new `_id`. The page does not
     * reload for it : what it holds of the old items is read again or dropped here.
     */
    private refreshAfterPull() {
        this.resetStatus(); // the changes on screen were the ones the pull has just overwritten.
    }

    viewSyncErrors() {
        const syncErrors = this.pull.syncErrors;
        if (!syncErrors) return;
        const finalStrArr = [];

        try {
            for (const type in syncErrors) {
                finalStrArr.push(`🟧 ${type}`);

                const customApis = syncErrors[type];
                if (typeof customApis !== 'object') { // it will be true for normal error and not import error.
                    finalStrArr.length = 0;
                    finalStrArr.push(...JSON.stringify(syncErrors, null, 4).split('\n'));
                    break;
                }
                for (const customApi of customApis) {
                    if (customApi.name) {
                        finalStrArr.push(`    👉 ${customApi.name}`);
                        for (const error of customApi.errors || []) finalStrArr.push(`        ▶︎ ${error.message}`);
                    } else {
                        for (const errorLine of JSON.stringify(customApi, null, 4).split('\n')) {
                            finalStrArr.push(`    ${errorLine}`);
                        }
                    }
                }
            }
        } catch (e) {
            console.log(e);
        }

        this.modalTitle = 'Sync errors';
        this.monacoEditorModalC.showModal(finalStrArr.join('\n'), EMonacoLanguage.plaintext);
    }

    // ══════════════════════════ Changes ══════════════════════════

    private resetStatus() {
        this.gitStatus = [];
        this.statusBranch = '';
        this.statusCheckedLabel = '';
        this.filterText = '';
        this.statusFilter = 'ALL';
        this.clearSelection();
        this.computeGroupedStatus();
    }

    /** Compares the code of the account with the working branch. The server clones the branch for it : only on demand. */
    async loadStatus() {
        if (this.isBusy || !this.workingBranch) return;
        this.pull.dismiss(); // the log of a pull which is over sits where the changes go.
        const branch = this.workingBranch;
        this.loading.status = true;
        this.lastError = undefined;
        this.resetStatus();
        try {
            this.gitStatus = await this.gitS.getGitStatus();
            this.statusBranch = branch;
            this.statusCheckedLabel = moment().format('hh:mm A');
            this.selectDefault();
            this.computeGroupedStatus();
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to get git status.');
            this.lastError = e.error;
        }
        this.loading.status = false;
    }

    setStatusFilter(filter: TStatusFilter) {
        this.statusFilter = filter;
        this.computeGroupedStatus();
    }

    clearFileFilter() {
        this.filterText = '';
        this.statusFilter = 'ALL';
        this.computeGroupedStatus();
    }

    private matchesStatusFilter(item: IGitStatus): boolean {
        switch (this.statusFilter) {
        case 'ADDED':
            return item.gitStatus === EGitStatus.ADDED_STAGED;
        case 'MODIFIED':
            return item.gitStatus === EGitStatus.MODIFIED_STAGED;
        case 'DELETED':
            return item.gitStatus === EGitStatus.DELETED_STAGED;
        default:
            return true;
        }
    }

    /** Groups the changed files by kind of item, then by item, keeping the ones the filters let through. */
    computeGroupedStatus(): void {
        const filter = (this.filterText || '').toLowerCase().trim();

        this.gitStatusSummary = {
            added: 0,
            modified: 0,
            deleted: 0,
        };
        for (const item of this.gitStatus) {
            if (item.gitStatus === EGitStatus.ADDED_STAGED) this.gitStatusSummary.added++;
            else if (item.gitStatus === EGitStatus.MODIFIED_STAGED) this.gitStatusSummary.modified++;
            else if (item.gitStatus === EGitStatus.DELETED_STAGED) this.gitStatusSummary.deleted++;
        }

        // A name typed as the account has it ("Daily report") finds the files of its folder ("Daily_report") too.
        const filterAsFolder = gitFolderName(filter);
        const matchesFilter = (path: string): boolean => {
            const lower = (path || '').toLowerCase();
            return lower.includes(filter) || (!!filterAsFolder && lower.includes(filterAsFolder));
        };

        const byType: { [type: string]: IGitStatus[] } = {};
        for (const item of this.gitStatus) {
            if (!this.matchesStatusFilter(item)) continue;
            if (filter && !matchesFilter(item.filePathOriginal) && !matchesFilter(item.filePath)) continue;
            const type = item.gitSyncTypeMain || 'Other';
            if (!byType[type]) byType[type] = [];
            byType[type].push(item);
        }

        this.groupedGitStatus = Object.entries(byType).map(([type, items]): IGitStatusGroup => {
            const byId: { [id: string]: IGitStatus[] } = {};
            const bySkill = SKILL_KINDS.includes(type);
            for (const item of items) {
                const standalone = '__standalone__' + (item.filePathOriginal || item.filePath);
                const id = item.itemObjectIdMain || (bySkill ? '__skill__' + this.getGitSubGroupName(item) : standalone);
                if (!byId[id]) byId[id] = [];
                byId[id].push(item);
            }
            const subGroups = Object.entries(byId).map(([id, files]): IGitStatusSubGroup => {
                const isStandalone = id.startsWith('__standalone__');
                const name = this.getGitSubGroupName(files[0]);
                return {
                    id,
                    name,
                    isStandalone,
                    files: files.map(file => this.toFileRow(file, isStandalone ? null : name)),
                    allSelected: false,
                    someSelected: false,
                };
            });
            return {
                type,
                label: KIND_LABELS[type] || type,
                count: items.length,
                subGroups,
                rows: subGroups.reduce((list, sub) => list.concat(sub.files), <IGitFileRow[]>[]),
                allSelected: false,
                someSelected: false,
            };
        });
        this.refreshSelection();
    }

    private toFileRow(file: IGitStatus, subGroupName: string): IGitFileRow {
        let letter = '?';
        let letterClass = 'is-other';
        let statusLabel = 'Changed';
        if (file.gitStatus === EGitStatus.ADDED_STAGED) {
            letter = 'A';
            letterClass = 'is-added';
            statusLabel = 'Added';
        } else if (file.gitStatus === EGitStatus.MODIFIED_STAGED) {
            letter = 'M';
            letterClass = 'is-modified';
            statusLabel = 'Modified';
        } else if (file.gitStatus === EGitStatus.DELETED_STAGED) {
            letter = 'D';
            letterClass = 'is-deleted';
            statusLabel = 'Deleted';
        }
        return {
            file,
            key: this.keyOf(file),
            path: this.getDisplayPath(file, subGroupName),
            fullPath: file.filePathOriginal || file.filePath || '',
            letter,
            letterClass,
            statusLabel,
        };
    }

    private keyOf(file: IGitStatus): string {
        return `${file.filePathOriginal || ''}|${file.filePath || ''}`;
    }

    private getGitSubGroupName(item: IGitStatus): string {
        const path = (item.filePathOriginal || item.filePath || '').replace(/^(\/repo\/)?src\//, '');
        const inKind = withoutGitKindFolder(path, item.gitSyncTypeMain || '');
        return inKind.split('/')[0] || inKind;
    }

    private getDisplayPath(item: IGitStatus, subGroupName?: string): string {
        let path = (item.filePathOriginal || item.filePath || '').replace(/^(\/repo\/)?src\//, '');
        if (!item.itemObjectIdMain && !SKILL_KINDS.includes(item.gitSyncTypeMain || '')) return path;
        path = withoutGitKindFolder(path, item.gitSyncTypeMain || '');
        if (subGroupName && path.startsWith(subGroupName + '/')) path = path.substring(subGroupName.length + 1);
        return path;
    }

    // ── The changes picked : a commit carries them, "Revert selected" puts them back ──

    private clearSelection() {
        this.selectedKeys = new Set<string>();
        this.refreshSelection();
    }

    /**
     * A new status picks every change, except those of Auto Increments : they belong to one environment, so they are
     * only committed on purpose.
     */
    private selectDefault() {
        const picked = this.gitStatus.filter(file => file.gitSyncTypeMain !== EGitSyncType.AUTO_INCREMENTS);
        this.selectedKeys = new Set(picked.map(file => this.keyOf(file)));
    }

    /** Every row the filters let through. */
    private listedRows(): IGitFileRow[] {
        return this.groupedGitStatus.reduce((list, group) => list.concat(group.rows), <IGitFileRow[]>[]);
    }

    private setSelected(rows: IGitFileRow[], select: boolean) {
        for (const row of rows) {
            if (select) this.selectedKeys.add(row.key);
            else this.selectedKeys.delete(row.key);
        }
        this.refreshSelection();
    }

    /** What the checkboxes, the revert button and the line above the commit message show of the changes picked. */
    private refreshSelection() {
        const mark = (target: { allSelected: boolean; someSelected: boolean }, rows: IGitFileRow[]) => {
            const picked = rows.filter(row => this.selectedKeys.has(row.key)).length;
            target.allSelected = rows.length > 0 && picked === rows.length;
            target.someSelected = picked > 0 && !target.allSelected;
        };
        for (const group of this.groupedGitStatus) {
            mark(group, group.rows);
            for (const sub of group.subGroups) mark(sub, sub.files);
        }
        const listed = {
            allSelected: false,
            someSelected: false,
        };
        mark(listed, this.listedRows());
        this.allListedSelected = listed.allSelected;
        this.someListedSelected = listed.someSelected;

        this.selectedFiles = this.gitStatus.filter(file => this.selectedKeys.has(this.keyOf(file)));
        this.selectedRevertable = this.selectedFiles.filter(file => file.isRevertSupported);
        const notRevertable = this.selectedFiles.length - this.selectedRevertable.length;
        this.revertTooltip = `Put the ${this.selectedRevertable.length} selected ${this.selectedRevertable.length === 1 ? 'item' : 'items'} back to their version in Git`
            + (notRevertable ? ` · ${notRevertable} other selected ${notRevertable === 1 ? 'change' : 'changes'} can not be reverted from here` : '');

        const parts = new Map<string, ICommitPart>();
        for (const file of this.selectedFiles) {
            const type = file.gitSyncTypeMain || 'Other';
            if (!parts.has(type)) {
                parts.set(type, {
                    label: KIND_SHORT_LABELS[type] || KIND_LABELS[type] || type,
                    count: 0,
                });
            }
            parts.get(type).count++;
        }
        this.commitParts = [...parts.values()];
        this.autoIncrementsLeftOut = this.gitStatus.filter(file => file.gitSyncTypeMain === EGitSyncType.AUTO_INCREMENTS && !this.selectedKeys.has(this.keyOf(file))).length;
        this.commitSummaryTitle = this.selectedFiles.length
            ? `${this.commitCountLabel} : ${this.commitParts.map(part => `${part.label} ${part.count}`).join(' · ')}`
            + (this.autoIncrementsLeftOut ? ' · Auto Increments left out : they belong to one environment' : '')
            : '';
    }

    /** "Commits all 10 changes", "Commits 9 of 10 changes". */
    get commitCountLabel(): string {
        const total = this.changesCount;
        const picked = this.selectedFiles.length;
        return `Commits ${picked === total ? 'all' : picked + ' of'} ${total} ${total === 1 ? 'change' : 'changes'}`;
    }

    toggleRowSelection(row: IGitFileRow): void {
        this.setSelected([row], !this.selectedKeys.has(row.key));
    }

    toggleGroupSelection(group: IGitStatusGroup, event: Event): void {
        event.stopPropagation();
        this.setSelected(group.rows, !group.allSelected);
    }

    /** The files of one item (a custom API, a schema…) : picked or left out together. */
    toggleSubSelection(sub: IGitStatusSubGroup): void {
        this.setSelected(sub.files, !sub.allSelected);
    }

    /** Every listed change : the checkbox of the filter bar. */
    toggleListedSelection(): void {
        this.setSelected(this.listedRows(), !this.allListedSelected);
    }

    toggleGroup(type: string): void {
        if (this.collapsedGroups.has(type)) this.collapsedGroups.delete(type);
        else this.collapsedGroups.add(type);
    }

    expandAll(): void {
        this.collapsedGroups.clear();
    }

    collapseAll(): void {
        this.groupedGitStatus.forEach(g => this.collapsedGroups.add(g.type));
    }

    trackByType(index: number, group: IGitStatusGroup): string {
        return group.type;
    }

    trackBySubId(index: number, sub: IGitStatusSubGroup): string {
        return sub.id;
    }

    trackByFile(index: number, row: IGitFileRow): string {
        return row.key;
    }

    // ── Revert, compare ──

    revertChange(event: Event, item: IGitStatus) {
        event.stopPropagation();
        if (this.isBusy) return;
        this.confirmationService.confirm({
            message: this.cs.git.revertConfirmation(item?.filePath),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.revert([item], `Reverted: ${item.filePath}`);
            },
        });
    }

    /** Puts back the selected changes which can be put back from here : the others stay picked for the commit. */
    bulkRevert() {
        const items = [...this.selectedRevertable];
        if (!items.length || this.isBusy) return;
        this.confirmationService.confirm({
            message: this.cs.git.revertConfirmationAll(items.length),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.revert(items, `${items.length} items reverted.`);
            },
        });
    }

    /** Puts `items` back to their version in Git, then reads the status again : what depends on them changed with them. */
    private async revert(items: IGitStatus[], successMessage: string) {
        this.loading.revert = true;
        this.lastError = undefined;
        try {
            await this.gitS.revertGitChanges(items);
            this.ns.showSuccess(successMessage);
            this.loading.revert = false;
            await this.loadStatus();
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Revert operation failed.');
            this.lastError = e.error;
        }
        this.loading.revert = false;
    }

    compareChange(event: Event, item: IGitStatus) {
        event?.stopPropagation();
        setTimeout(() => {
            this.lastError = undefined;
            try {
                const dataItem: ITestCaseFail = <any>{};
                dataItem.actual = item.oldContent || '';
                dataItem.expected = item.newContent || '';
                dataItem.name = item.filePath;
                this.testCaseViewResultCompareC.showModal();

                setTimeout(() => {
                    if (typeof dataItem.actual === 'string' && typeof dataItem.expected === 'string') {
                        this.testCaseViewResultCompareC.compareData(<any>dataItem, item.monacoLanguage);
                    } else {
                        this.testCaseViewResultCompareC.compareDataOneFile(<any>dataItem, item.monacoLanguage);
                    }
                }, 200);
            } catch (e) {
                this.ns.showErrorFromResponse(e.error || e, 'Compare operation failed.');
                this.lastError = e.error;
            }
        }, 100);
    }

    /**
     * Opens every change of the current git status in one GitHub style diff dialog.
     * The files respect the current filter, so what is listed is what gets compared.
     */
    viewUnifiedDiff() {
        const files: IGitStatus[] = [];
        for (const group of this.groupedGitStatus) {
            for (const sub of group.subGroups) files.push(...sub.files.map(row => row.file));
        }
        if (!files.length) {
            this.ns.showInfo('No changes found.');
            return;
        }
        this.gitUnifiedDiffC.showModal(files, (item: IGitStatus) => this.compareChange(null, item));
    }

    // ══════════════════════════ Commit ══════════════════════════

    onCommitKeydown(event: KeyboardEvent) {
        if ((event.ctrlKey || event.metaKey) && event.key === 'Enter') {
            event.preventDefault();
            this.confirmCommit();
        }
    }

    confirmCommit() {
        this.openMenu = '';
        if (this.isBusy) return;
        const message = this.commitMessage?.trim();
        if (!message) {
            this.ns.showWarning('Please provide commit message.');
            this.commitInput?.nativeElement.focus();
            return;
        }
        const files = [...this.selectedFiles];
        if (!files.length) {
            this.ns.showWarning(this.hasStatus ? 'Tick the changes to commit.' : 'Check the status, then tick the changes to commit.');
            return;
        }
        if (files.some(file => file.gitSyncTypeMain === EGitSyncType.AUTO_INCREMENTS) && !ENVIRONMENT_BRANCHES.includes((this.workingBranch || '').toLowerCase())) {
            this.ns.showInfo('Commit of [Auto Increments] is only recommended in [dev, qa, uat, prod] environments.');
        }

        const what = files.length === this.changesCount
            ? `every change (${files.length})`
            : `the ${cmCount(files.length, 'selected change', 'selected changes')}`;
        this.confirmationService.confirm({
            message: confirmMessage({
                tone: 'warning',
                question: `${cmAction('Commit')} ${what} to ${cmTarget('branch', this.workingBranch)}?`,
                details: [files.length < this.changesCount ? 'The changes which are not ticked stay out of the commit, and stay listed.' : ''],
            }),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.commit(message, files);
            },
        });
    }

    /** Commits the changes `files` of the status : the server writes them over the branch, the other changes stay out. */
    private async commit(message: string, files: IGitStatus[]) {
        const branch = this.workingBranch;
        this.loading.commit = true;
        this.lastError = undefined;
        try {
            const resp = await this.gitS.commitChangesToBranch(message, [], files.map(file => file.filePathOriginal));
            if (typeof resp === 'string') this.ns.showInfo(resp);
            else {
                this.ns.showSuccess(`${cmCount(files.length, 'change is', 'changes are')} committed to branch '${branch}'.`);
                this.commitMessage = '';
            }
            this.loading.commit = false;
            await this.loadStatus();
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to push branch.');
            this.lastError = e.error;
        }
        this.loading.commit = false;
    }

    // ══════════════════════════ Menus ══════════════════════════

    toggleMenu(menu: TOpenMenu, event: Event) {
        event.stopPropagation();
        this.openMenu = this.openMenu === menu ? '' : menu;
    }

    /** A click anywhere outside an open menu closes it. */
    @HostListener('document:click', ['$event'])
    onDocumentClick(event: MouseEvent) {
        if (!this.openMenu) return;
        if ((<HTMLElement>event.target)?.closest?.('[data-gt-menu]')) return;
        this.openMenu = '';
    }

    @HostListener('document:keydown.escape')
    onEscape() {
        if (this.openMenu) this.openMenu = '';
        else if (this.newBranch.open) this.closeNewBranch();
    }

    ngOnDestroy(): void {
        this.isDestroyed = true;
        this.subscriptions.forEach(sub => sub.unsubscribe());
    }
}
