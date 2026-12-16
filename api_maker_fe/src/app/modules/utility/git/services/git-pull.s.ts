import { Injectable, OnDestroy } from '@angular/core';
import { Subscription } from 'rxjs';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { EventCenterCS } from '../../../../../../common/app/services/event-center-c.s';
import { FEStoreCS } from '../../../../../../common/app/services/fe-store-c.s';
import { NotificationCS } from '../../../../../../common/app/services/notification-c.s';
import { EGitPullEventType, EGitPullStage, EGitSyncMode, IGitPullProgress } from '../../../../../assets/schema-types/types';
import { IGitSyncError } from '../../../../interfaces/shared/git/IGitSyncError';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { DatabasesMigrationS } from '../../../../services/models/databases-migration.s';
import { ConstantsS } from '../../../../services/utils/constants.s';
import { GitS } from '../../../../services/utils/git.s';

export type TGitPullPhase = 'IDLE' | 'RUNNING' | 'DONE' | 'FAILED';

/** One row of the stage timeline of a running pull. */
export interface IGitPullStep {
    stage: EGitPullStage;
    /** Short label for the rail. The full sentence the server sent goes into the log instead. */
    label: string;
    /** `SKIPPED` : the pull failed before it got there, the row stays so the list keeps its shape. */
    status: 'PENDING' | 'RUNNING' | 'DONE' | 'FAILED' | 'SKIPPED';
    /** Wall clock time the stage started, `HH:mm:ss`. Empty while it is still pending, and for a stage the pull went
     *  past whose event never reached this tab. */
    startedLabel?: string;
    /** `Date.now()` when it started, kept so the duration can be worked out when the next stage lands. */
    startedAt?: number;
    /** How long it took, once the following stage started it. */
    durationLabel?: string;
}

/** One line of the live log of a running pull. */
export interface IGitPullLogLine {
    id: number;
    /** `HH:mm:ss` of when the line was produced. */
    time: string;
    text: string;
    /** Something went wrong : rendered in the error colour. */
    err?: boolean;
    /** A stage milestone rather than a detail line : rendered brighter. */
    stage?: boolean;
}

/**
 * The pull which is on the Git page : the request, the stages the server reports while it works and the
 * live log. GitPullPanelC draws it.
 *
 * A pull is a minute or more of server side work, so the state outlives the run finishing : the log is at its most
 * useful once it is complete. It lives as long as the page does (GitPageC provides it).
 *
 * A pull which went through does not reload this tab : the Git page keeps nothing of what the pull replaced that
 * it can not read again (GitPageC does, once `run` is back), so the log stays until it is closed. Every other tab
 * of the account still reloads, see `gitPullOwnedByThisTab`.
 */
@Injectable()
export class GitPullS implements OnDestroy {
    /** Correlates this page with the progress events of the pull it started. */
    pullId = '';
    phase: TGitPullPhase = 'IDLE';
    /** True when the pull on screen was started by another session and this page is only watching. */
    isForeign = false;
    branch = '';
    serverName = '';
    startedBy = '';
    headline = '';
    subHeadline = '';
    percent = 0;
    attempt = 1;
    /** `Date.now()` when the run started, on this clock : the elapsed label must not depend on the server's. */
    startedAt = 0;
    elapsedLabel = '0:00';
    totalLabel = '';
    /** Seconds since the last event arrived. Shown once it gets long enough to be worth saying. */
    sinceUpdateSec = 0;
    error = '';
    errorCount = 0;
    /** Set when the pull left pending data migration scripts behind : the dialog of the navbar runs them. */
    needsMigration = false;
    /** What failed in the last pull, by kind of item. Kept after the panel is closed, for the "Sync errors" viewer. */
    syncErrors: { [syncType: string]: IGitSyncError[] } = undefined;
    /**
     * What else the server did for the branch, one sentence each : an item which got a guid of its own (the branch
     * gave its guid to another item of its part).
     */
    notes: string[] = [];

    steps: IGitPullStep[] = [];
    logLines: IGitPullLogLine[] = [];
    follow = true;
    unseenLines = 0;
    /** Lines were added while the log is being followed : the panel scrolls once they are in the DOM. */
    scrollPending = false;

    /**
     * The stages of a pull started from here, in order, so the timeline can show what is still to come
     * rather than growing a row at a time. The same rows stay from the first frame to the last : the end
     * of the pull marks them, it never drops or adds one. Stages which only happen sometimes (the data
     * migration scripts, which this screen never asks for) are inserted when they actually turn up.
     */
    private readonly stageLabels: { stage: EGitPullStage; label: string }[] = [
        {
            stage: EGitPullStage.QUEUED,
            label: 'Request accepted',
        },
        {
            stage: EGitPullStage.SANDBOX_WARMUP,
            label: 'Sandbox warm-up',
        },
        {
            stage: EGitPullStage.LOCK,
            label: 'Deployment lock',
        },
        {
            stage: EGitPullStage.CLONING,
            label: 'Clone branch',
        },
        {
            stage: EGitPullStage.TRANSACTION_START,
            label: 'Open transaction',
        },
        {
            stage: EGitPullStage.ADMIN_USER,
            label: 'Admin user',
        },
        {
            stage: EGitPullStage.CORE_APIS,
            label: 'Instances & APIs',
        },
        {
            stage: EGitPullStage.UTILITY_CLASSES,
            label: 'Utility classes',
        },
        {
            stage: EGitPullStage.EVENTS_AND_MASTERS,
            label: 'Events',
        },
        {
            stage: EGitPullStage.SETTINGS_AND_HOOKS,
            label: 'Settings & hooks',
        },
        {
            // The SSR websites : after the tables and the auth providers they read.
            stage: 'SSR_WEBSITES' as unknown as EGitPullStage,
            label: 'SSR websites',
        },
        {
            stage: EGitPullStage.API_USERS,
            label: 'API users',
        },
        {
            stage: EGitPullStage.COMMITTING,
            label: 'Commit transaction',
        },
        {
            stage: EGitPullStage.CACHE_RESET,
            label: 'Reset caches',
        },
        {
            stage: EGitPullStage.POST_PROCESSING,
            label: 'Type definitions',
        },
        {
            // The end of the pull : on the list from the start, so finishing does not add a row.
            stage: EGitPullStage.COMPLETED,
            label: 'Done',
        },
    ];

    /** Labels for the stages which are not part of the roster above. */
    private readonly extraStageLabels: { [stage: string]: string } = {
        [EGitPullStage.MIGRATION_SCRIPTS]: 'Migration scripts',
        [EGitPullStage.FAILED]: 'Failed',
    };

    /** Oldest lines are dropped past this : a pull cannot produce many, but the cap costs nothing. */
    private readonly MAX_LOG_LINES = 3000;
    /** How long after the answer of a pull its "pull happened" event can still be on its way. */
    private readonly HAND_BACK_AFTER_MS = 5000;
    private lineIdSeq = 0;
    /**
     * The end of the pull is on the rail. The answer of the request and the websocket events are not ordered : a
     * stage event which lands after it only goes to the log, the rail keeps the shape it ended with.
     */
    private timelineClosed = false;
    private pendingLines: IGitPullLogLine[] = [];
    private lastEventAt = 0;
    private renderTimer: any;
    private tickTimer: any;
    private handBackTimer: any;
    private isDestroyed = false;
    private readonly subscription: Subscription;

    constructor(
        private gitS: GitS,
        private authCS: AuthCS<IUser>,
        private ns: NotificationCS,
        private cs: ConstantsS,
        private dbMigrationS: DatabasesMigrationS,
        private eventCenterCS: EventCenterCS,
        private feStoreCS: FEStoreCS,
    ) {
        // Every admin tab of the account receives these, including pulls this page did not start.
        this.subscription = this.eventCenterCS.gitPullProgress.subscribe(progress => this.onProgress(progress));
    }

    /** The panel is on screen from the moment a pull starts until it is dismissed or the page reloads. */
    get isVisible(): boolean {
        return this.phase !== 'IDLE';
    }

    /** A pull is replacing the code of the account : nothing else of the page can be trusted until it is over. */
    get isRunning(): boolean {
        return this.phase === 'RUNNING';
    }

    /** Pulls `branch` into the database and stays with the run until it is over. A failed pull is not tried again. */
    async run(syncMode: EGitSyncMode, branch: string): Promise<void> {
        this.syncErrors = undefined;
        this.begin(syncMode, branch);
        try {
            const output = await this.gitS.syncBranch(syncMode, this.pullId);

            if (!output) {
                this.end('FAILED', 'The pull did not complete');
                return;
            }

            this.authCS.gUser.gitBranchLastPull = branch || null;
            this.authCS.setUserToLocalStorage(this.authCS.gUser);
            // The npm packages of the account came with the branch : the editors ask for their types again.
            this.feStoreCS.cachedCommonTypes.clear();
            // The page was left while the pull ran : the websocket reloads this tab now, nothing here is on screen.
            if (this.isDestroyed) return;

            this.ns.showSuccess(this.cs.git.syncSuccess);
            this.end('DONE', `Branch '${this.branch}' is now live in the database`);

            const remainMigrationList = await this.dbMigrationS.listOfRemainDataMigration();
            if (this.isDestroyed) return;
            if (remainMigrationList.length > 0) {
                // The migration dialog reloads the page itself once the scripts have run.
                this.needsMigration = true;
                this.appendLog(`⚠ ${remainMigrationList.length} data migration script(s) are still pending.`);
                this.showMigrationScripts(remainMigrationList);
            }
        } catch (e) {
            console.log(JSON.parse(JSON.stringify(e)));
            this.syncErrors = e.error?.errors?.[0];
            if (this.isDestroyed) return;
            this.ns.showError('Sync completed with some errors.');
            this.ns.showInfo('You can try pull without secret from pull dropdown.', 10000);
            this.end('FAILED', 'The pull did not complete', this.firstErrorMessage(e));
        }
    }

    /** The dialog of the navbar which runs the pending scripts, opened on the list this pull left behind. */
    private showMigrationScripts(remainMigrationList: any[]) {
        const headerC = this.eventCenterCS.headerC;
        if (!headerC?.gitPullMigrationScriptModelC) return;
        headerC.remainMigrationList = remainMigrationList; // the navbar shows its "Database migration" icon from this.
        headerC.gitPullMigrationScriptModelC.showModal(remainMigrationList);
    }

    /** Puts the page into its live state and claims the events of the run it is about to start. */
    private begin(syncMode: EGitSyncMode, branch: string) {
        const cryptoObj: any = window.crypto;
        this.pullId = cryptoObj?.randomUUID
            ? cryptoObj.randomUUID()
            : `${Date.now()}-${Math.random().toString(36).substring(2)}`;

        this.isForeign = false;
        this.attempt = 1;
        this.notes = [];
        this.branch = branch || this.authCS.gUser?.gitBranch || '';
        this.serverName = '';
        this.startedBy = '';
        this.error = '';
        this.errorCount = 0;
        this.needsMigration = false;
        this.totalLabel = '';
        this.logLines = [];
        this.pendingLines = [];
        this.follow = true;
        this.unseenLines = 0;

        this.headline = `Pulling '${this.branch}'`;
        this.subHeadline = syncMode === EGitSyncMode.SYNC_WITHOUT_SECRET
            ? 'Waiting for the server — secrets will be left untouched'
            : 'Waiting for the server to accept the request…';
        this.startAttempt(Date.now());

        // The websocket reloads every tab of the account the moment the pull succeeds. This one is
        // showing the log of it and reads what changed again by itself, so it opts out.
        clearTimeout(this.handBackTimer);
        this.eventCenterCS.gitPullOwnedByThisTab = true;

        this.appendLog(`Git pull of branch '${this.branch}' requested at ${new Date().toLocaleTimeString()}.`, false, true);
        this.flushLines();
    }

    /** Resets the timeline for one attempt. A retry keeps the log but starts the stages over. */
    private startAttempt(startedAt: number) {
        this.phase = 'RUNNING';
        this.percent = 0;
        this.startedAt = startedAt;
        this.lastEventAt = Date.now();
        this.sinceUpdateSec = 0;
        // A pull which is joined halfway started a while ago : its clock says so from the first frame.
        this.elapsedLabel = this.formatElapsed(Date.now() - startedAt);
        this.timelineClosed = false;
        this.steps = this.stageLabels.map(o => ({
            stage: o.stage,
            label: o.label,
            status: <'PENDING'>'PENDING',
        }));

        clearInterval(this.tickTimer);
        this.tickTimer = setInterval(() => {
            this.elapsedLabel = this.formatElapsed(Date.now() - this.startedAt);
            this.sinceUpdateSec = Math.floor((Date.now() - this.lastEventAt) / 1000);
        }, 500);
    }

    /**
     * Events of every pull of this account arrive here, including ones started in another browser or by
     * the deployment API. A run this page did not start is worth showing rather than hiding — somebody
     * is replacing the data under this tab — but it is marked as somebody else's and never acted on.
     */
    private onProgress(progress: IGitPullProgress) {
        if (!progress?.pullId) return;

        if (progress.pullId !== this.pullId) {
            if (this.phase !== 'IDLE') return; // a run of our own is on the panel, live or being read.
            if (progress.eventType === EGitPullEventType.FINISHED) return; // nothing to adopt from an ending we never saw.
            this.adoptForeignPull(progress);
        } else if (progress.eventType === EGitPullEventType.STAGE && progress.stage === EGitPullStage.QUEUED
            && this.steps.some(o => o.status !== 'PENDING')) {
            // QUEUED is always the first stage of an attempt, and a retry reuses the same id : a
            // timeline which has already been somewhere therefore belongs to the previous attempt. The
            // log is deliberately kept, it is one run as far as the user is concerned.
            this.startAttempt(Date.now());
        }

        this.lastEventAt = Date.now();
        this.sinceUpdateSec = 0;
        if (progress.branch) this.branch = progress.branch;
        if (progress.serverName) this.serverName = progress.serverName;
        if (progress.startedBy) this.startedBy = progress.startedBy;

        if (progress.eventType === EGitPullEventType.STAGE) this.applyStageEvent(progress);
        else if (progress.eventType === EGitPullEventType.LOG) {
            for (const line of progress.logLines || []) this.appendLog(line, progress.isErrorLog);
        } else if (progress.eventType === EGitPullEventType.FINISHED) {
            // Informational only for our own run : the HTTP response is what ends it, and that one
            // carries the sync errors. For a foreign run it is the only ending there is.
            this.subHeadline = progress.message || this.subHeadline;
            this.takeNotes(progress);
            if (this.isForeign) {
                this.end(progress.success ? 'DONE' : 'FAILED', progress.message, progress.error, progress.errorCount);
            }
        }
        this.scheduleRender();
    }

    /**
     * Takes over the panel to watch a pull somebody else started. Read-only : this tab does not own it, so the
     * websocket handler reloads it when the pull goes through, like every other tab of the account.
     */
    private adoptForeignPull(progress: IGitPullProgress) {
        this.pullId = progress.pullId;
        this.isForeign = true;
        this.attempt = 1;
        this.notes = [];
        this.error = '';
        this.errorCount = 0;
        this.needsMigration = false;
        this.totalLabel = '';
        this.logLines = [];
        this.pendingLines = [];
        this.follow = true;
        this.unseenLines = 0;

        this.branch = progress.branch || '';
        this.headline = `Pulling '${this.branch}'`;
        this.subHeadline = 'Started from another session';
        // The event says how long the run has been going, so the clock is right even when this page
        // only joined halfway through it.
        this.startAttempt(Date.now() - (progress.elapsedMS || 0));
        this.appendLog(`A git pull of this account is running${progress.startedBy ? ` (started by ${progress.startedBy})` : ''}. Watching it live.`, false, true);
    }

    private applyStageEvent(progress: IGitPullProgress) {
        this.percent = Math.min(100, Math.max(this.percent, progress.percent || 0));
        if (progress.message) this.subHeadline = progress.message;
        if (progress.error) this.error = progress.error;

        if (progress.stage === EGitPullStage.COMPLETED || progress.stage === EGitPullStage.FAILED) {
            this.closeTimeline(progress.stage, progress.message);
        } else if (this.phase === 'RUNNING' && !this.timelineClosed) {
            this.markStepRunning(progress.stage, this.extraStageLabels[progress.stage] || this.humanize(progress.stage));
        }
        this.appendLog(`── ${progress.message || progress.stage}`, progress.stage === EGitPullStage.FAILED, true);
    }

    /**
     * Moves the timeline onto `stage`. Everything above it is finished by definition, which is also
     * what keeps the rail honest if an event is ever lost on the way here.
     */
    private markStepRunning(stage: EGitPullStage, fallbackLabel: string) {
        let index = this.steps.findIndex(o => o.stage === stage);
        if (index < 0) {
            // A stage which is not part of the usual roster, such as the data migration scripts. It
            // belongs where it happened : just before whatever has not started yet.
            index = this.steps.findIndex(o => o.status === 'PENDING');
            if (index < 0) index = this.steps.length;
            this.steps.splice(index, 0, {
                stage,
                label: fallbackLabel,
                status: 'PENDING',
            });
        }

        const at = Date.now();
        for (let i = 0; i < index; i++) {
            if (this.steps[i].status === 'PENDING' || this.steps[i].status === 'RUNNING') this.finishStep(this.steps[i], at);
        }
        const step = this.steps[index];
        if (step.status === 'PENDING') {
            step.status = 'RUNNING';
            step.startedAt = at;
            step.startedLabel = new Date(at).toLocaleTimeString();
        }
        this.steps = [...this.steps];
    }

    private finishStep(step: IGitPullStep, at: number) {
        step.status = 'DONE';
        if (!step.startedAt) {
            step.startedAt = at;
            step.startedLabel = new Date(at).toLocaleTimeString();
        } else {
            step.durationLabel = this.formatShortDuration(at - step.startedAt);
        }
    }

    /**
     * Closes the rail on a terminal stage. The rows stay as they were : on success every stage is done (the server
     * went through all of them, even one whose event never reached this tab), on failure the stage which was
     * running failed and what never started is marked as not run. Called by both the stage event and the answer of
     * the request : the second call only updates the sub headline.
     */
    private closeTimeline(stage: EGitPullStage, message: string) {
        if (message) this.subHeadline = message;
        if (this.timelineClosed || !this.steps.length) return;
        this.timelineClosed = true;

        const at = Date.now();
        const success = stage === EGitPullStage.COMPLETED;
        const last = this.steps[this.steps.length - 1];
        let failedOne = false;
        for (const step of this.steps) {
            if (step === last) continue;
            if (step.status === 'RUNNING') {
                this.finishStep(step, at);
                if (!success) {
                    step.status = 'FAILED';
                    failedOne = true;
                }
            } else if (step.status === 'PENDING') {
                step.status = success ? 'DONE' : 'SKIPPED';
            }
        }

        if (success) {
            last.status = 'DONE';
            last.startedAt = at;
            last.startedLabel = new Date(at).toLocaleTimeString();
            this.percent = 100;
        } else if (failedOne) {
            last.status = 'SKIPPED';
        } else {
            // Refused before any stage started (another pull running, the lock taken) : the last row says so.
            last.status = 'FAILED';
            last.label = this.extraStageLabels[EGitPullStage.FAILED];
            last.startedAt = at;
            last.startedLabel = new Date(at).toLocaleTimeString();
        }
        this.steps = [...this.steps];
    }

    /** `CACHE_RESET` → `Cache reset`, for a stage this page has no label for. */
    private humanize(stage: string): string {
        const text = `${stage || ''}`.toLowerCase().replace(/_/g, ' ');
        return text.charAt(0).toUpperCase() + text.slice(1);
    }

    /** What else the server did for the branch : the panel lists it once the pull is over. */
    private takeNotes(progress: IGitPullProgress) {
        this.notes = (progress.notes || []).filter(o => !!o);
    }

    /** Puts the panel into its finished state. Called by whichever of the response or the event lands first. */
    private end(phase: 'DONE' | 'FAILED', message?: string, error?: string, errorCount?: number) {
        if (this.phase !== 'RUNNING') return;
        clearInterval(this.tickTimer);

        this.phase = phase;
        this.percent = 100;
        this.totalLabel = this.formatElapsed(Date.now() - this.startedAt);
        this.elapsedLabel = this.totalLabel;
        this.sinceUpdateSec = 0;
        if (message) this.subHeadline = message;
        if (error) this.error = error;
        if (errorCount) this.errorCount = errorCount;
        this.headline = phase === 'DONE'
            ? `Pulled '${this.branch}' in ${this.totalLabel}`
            : `Pull of '${this.branch}' failed after ${this.totalLabel}`;

        // A failed pull changed nothing, so there is no reload to hold back : let the ordinary handler take
        // over again in case another session pulls while this log is still on screen.
        if (phase === 'FAILED') this.eventCenterCS.gitPullOwnedByThisTab = false;
        else if (!this.isForeign) this.handBackReloadSoon();

        this.closeTimeline(phase === 'DONE' ? EGitPullStage.COMPLETED : EGitPullStage.FAILED, undefined);
        this.appendLog(`${phase === 'FAILED' ? '✖' : '✔'} ${message || phase}${error ? ` — ${error}` : ''} · total ${this.totalLabel}`, phase === 'FAILED', true);
        this.flushLines();
    }

    /** Nothing on screen is worth keeping once the run is over and the user has read it. */
    dismiss() {
        if (this.phase === 'RUNNING') return;
        clearInterval(this.tickTimer);
        this.phase = 'IDLE';
        this.pullId = '';
        this.logLines = [];
        this.steps = [];
    }

    /**
     * The server tells every tab of the account that a pull went through, and the websocket handler reloads the
     * tab on it. The event of the pull of this page usually lands before the answer of the request, but nothing
     * orders the two : the tab keeps ignoring it for a moment after the answer. Then the handler is on its own
     * again, so the next pull of the account, started anywhere else, reloads this tab like the others.
     */
    private handBackReloadSoon() {
        clearTimeout(this.handBackTimer);
        this.handBackTimer = setTimeout(() => {
            this.eventCenterCS.gitPullOwnedByThisTab = false;
        }, this.HAND_BACK_AFTER_MS);
    }

    // ── Log ─────────────────────────────────────────────────────────────────

    /** Queues one line. Nothing renders yet : the writers settle in bursts, one render each is waste. */
    private appendLog(text: string, err?: boolean, stage?: boolean) {
        if (!text) return;
        this.pendingLines.push({
            id: this.lineIdSeq++,
            time: new Date().toLocaleTimeString(),
            text,
            err,
            stage,
        });
        this.scheduleRender();
    }

    private scheduleRender() {
        if (this.renderTimer) return;
        this.renderTimer = setTimeout(() => {
            this.renderTimer = null;
            this.flushLines();
        }, 180);
    }

    /**
     * Moves the queued lines into the rendered array and decides what the scroll should do about it :
     * tail if the user is parked at the bottom, otherwise count them as unseen and leave the view
     * exactly where they put it. Reading the middle of a log must never be yanked away by new output.
     */
    private flushLines() {
        clearTimeout(this.renderTimer);
        this.renderTimer = null;
        if (!this.pendingLines.length) return;

        const added = this.pendingLines;
        this.pendingLines = [];

        this.logLines = this.logLines.concat(added);
        if (this.logLines.length > this.MAX_LOG_LINES) {
            this.logLines = this.logLines.slice(this.logLines.length - this.MAX_LOG_LINES);
        }

        if (this.follow) this.scrollPending = true;
        else this.unseenLines += added.length;
    }

    /** The whole log as text, for pasting into a bug report. */
    logAsText(): string {
        return this.logLines.map(o => `${o.time}  ${o.text}`).join('\n');
    }

    // ── Formatting ──────────────────────────────────────────────────────────

    /** `m:ss` for the running clock, which is read at a glance and should not jump width. */
    private formatElapsed(ms: number): string {
        const totalSeconds = Math.max(0, Math.floor(ms / 1000));
        const minutes = Math.floor(totalSeconds / 60);
        return `${minutes}:${`${totalSeconds % 60}`.padStart(2, '0')}`;
    }

    /** `1.4s` / `12s` / `2m 05s` for a stage which is over. */
    private formatShortDuration(ms: number): string {
        if (ms < 1000) return `${Math.max(0, ms)}ms`;
        if (ms < 10000) return `${(ms / 1000).toFixed(1)}s`;
        const totalSeconds = Math.round(ms / 1000);
        if (totalSeconds < 60) return `${totalSeconds}s`;
        return `${Math.floor(totalSeconds / 60)}m ${`${totalSeconds % 60}`.padStart(2, '0')}s`;
    }

    private firstErrorMessage(e: any): string {
        const first = e?.error?.errors?.[0];
        if (typeof first === 'string') return first;
        return first?.message || e?.error?.message || e?.message || '';
    }

    ngOnDestroy(): void {
        this.isDestroyed = true;
        this.subscription.unsubscribe();
        clearInterval(this.tickTimer);
        clearTimeout(this.handBackTimer);
        clearTimeout(this.renderTimer);
        this.eventCenterCS.gitPullOwnedByThisTab = false;
    }
}
