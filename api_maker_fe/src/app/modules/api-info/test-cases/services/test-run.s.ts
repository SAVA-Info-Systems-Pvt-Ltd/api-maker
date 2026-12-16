import { Injectable } from '@angular/core';
import { BehaviorSubject } from 'rxjs';
import { ELocalStorage } from '../../../../../../common/app/enums/ELocalStorage';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { FEStoreCS } from '../../../../../../common/app/services/fe-store-c.s';
import { GeneralCS } from '../../../../../../common/app/services/general-c.s';
import { environment } from '../../../../../environments/environment';
import { ETestRunEventType, ETestRunSource, ETestRunStatus } from '../../../../enums/shared/ETestRun';
import { ETestCaseType } from '../../../../enums/shared/ETestCaseType';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { ICoverageFile, ICoverageReport, ITestRunOptions, ITestRunPlanItem, ITestRunProgress, ITestRunResult, ITestRunSmallTestResult, ITestRunSummary, ITestRunTestCaseResult } from '../../../../interfaces/shared/test-run/ITestRun';

export type TFileState = 'queued' | 'running' | 'passed' | 'failed' | 'skipped';

/** One test case file of a run, as the page shows it while the run goes on and after it. */
export interface ITestRunFileView {
    _id: string;
    name: string;
    testCaseType: ETestCaseType;
    target: string;
    state: TFileState;
    smallTests: ITestRunSmallView[];
    result?: ITestRunTestCaseResult;
    planError?: string;
    durationMS?: number;
    /** Open in the results tree. */
    open: boolean;
}

export interface ITestRunSmallView {
    name: string;
    state: 'queued' | 'passed' | 'failed';
    result?: ITestRunSmallTestResult;
}

/** The run the page shows : the one going on, or the last one of the account. */
export interface ITestRunView {
    runId: string | null;
    status: ETestRunStatus | 'IDLE';
    source?: ETestRunSource;
    startedBy?: string;
    serverName?: string;
    startedAt?: number;
    finishedAt?: number;
    durationMS?: number;
    files: ITestRunFileView[];
    /** Small tests done and planned, for the progress bar. */
    done: number;
    total: number;
    summary?: ITestRunSummary;
    coverage?: ICoverageReport;
    error?: string;
    /** Started by this tab. */
    isMine: boolean;
    /** The plan is not known : the page came while a run was going on. */
    isPartial: boolean;
}

/**
 * The runs of the test cases, for the Test Cases page : starts them, cancels them, follows their steps as the server
 * pushes them (BROWSER_TEST_RUN_PROGRESS, see WebSocketClientCS), and keeps the last run of the account. The steps
 * of a run started elsewhere (another tab, the local client with `npm run test`) are shown the same way.
 */
@Injectable()
export class TestRunS {
    view$ = new BehaviorSubject<ITestRunView>(this.idleView());
    /** The last result of every test case, by id, from the last run and the runs since. */
    resultsByTestCaseId: Map<string, ITestRunTestCaseResult> = new Map();
    hostAndPort = environment.BE_HOST_PORT;
    running = false;
    private myRunId: string | null = null;

    constructor(
        private feStoreCS: FEStoreCS,
        private authCS: AuthCS<IUser>,
        private generalCS: GeneralCS,
    ) {
    }

    get view(): ITestRunView {
        return this.view$.value;
    }

    // <editor-fold desc="Settings kept in the browser">

    get coverageEnabled(): boolean {
        try {
            return localStorage.getItem(ELocalStorage.TEST_CASES_COVERAGE) !== 'false';
        } catch (e) {
            return true;
        }
    }

    set coverageEnabled(value: boolean) {
        try {
            localStorage.setItem(ELocalStorage.TEST_CASES_COVERAGE, value ? 'true' : 'false');
        } catch (e) {
        }
    }

    // </editor-fold>

    /** The last run of the account, and whether one is going on right now. */
    async loadLast(): Promise<void> {
        const res = await this.feStoreCS.getLastTestRun(this.hostAndPort, this.authCS.getUserPath()).toPromise();
        const last = res?.data?.last;
        if (last) this.publish(this.viewOfResult(last, false));
        if (res?.data?.running && !this.running) {
            this.running = true;
            this.publish({
                ...this.idleView(),
                runId: null,
                status: ETestRunStatus.RUNNING,
                isPartial: true,
                files: [],
            });
        }
    }

    /**
     * Starts a run. The steps come on the socket and shape the view meanwhile ; the answer of the route is the whole
     * run, and wins when the socket missed something. Resolves with the run, or with null when it could not start.
     */
    async start(options: ITestRunOptions): Promise<ITestRunResult | null> {
        const runId = `web-${this.generalCS.generateMongoObjectId()}`;
        this.myRunId = runId;
        this.running = true;
        this.publish({
            ...this.idleView(),
            runId,
            status: ETestRunStatus.RUNNING,
            source: ETestRunSource.BROWSER,
            startedAt: Date.now(),
            startedBy: this.authCS.gUser?.email || this.authCS.gUser?.name,
            isMine: true,
        });
        try {
            const res = await this.feStoreCS.runTestCases(this.hostAndPort, this.authCS.getUserPath(), {
                ...options,
                runId,
                coverage: options.coverage ?? this.coverageEnabled,
                source: ETestRunSource.BROWSER,
            }).toPromise();
            const result = res?.data;
            if (result) this.publish(this.viewOfResult(result, true));
            return result || null;
        } finally {
            if (this.myRunId === runId) this.myRunId = null;
            this.running = false;
        }
    }

    async cancel(): Promise<void> {
        const runId = this.view.runId;
        if (!runId) return;
        await this.feStoreCS.cancelTestRun(this.hostAndPort, this.authCS.getUserPath(), runId).toPromise();
    }

    /**
     * Clears the last run : its results and its coverage, or only its coverage. The server forgets it too, so a reload
     * does not bring it back. The server refuses it while a run is going on : that run becomes the last one.
     */
    async clear(coverageOnly: boolean): Promise<void> {
        await this.feStoreCS.clearLastTestRun(this.hostAndPort, this.authCS.getUserPath(), coverageOnly).toPromise();
        if (this.view.status === ETestRunStatus.RUNNING) return; // a run began meanwhile : it is what the page shows now.
        if (coverageOnly) {
            this.publish({
                ...this.view,
                coverage: undefined,
            });
            return;
        }
        this.resultsByTestCaseId.clear();
        this.publish(this.idleView());
    }

    /** One step of a run, from the socket. */
    onProgress(progress: ITestRunProgress) {
        if (!progress?.runId) return;
        const current = this.view;
        // A run of this tab is followed by its answer : its steps shape the view meanwhile. A run of someone else
        // (another tab, the local client) replaces whatever is shown, unless a run of this tab is going on.
        if (this.myRunId && progress.runId !== this.myRunId) return;
        const isSameRun = current.runId === progress.runId;
        let view: ITestRunView = isSameRun
            ? { ...current }
            : {
                ...this.idleView(),
                runId: progress.runId,
                status: ETestRunStatus.RUNNING,
                source: progress.source,
                startedBy: progress.startedBy,
                serverName: progress.serverName,
                startedAt: progress.at,
                isMine: progress.runId === this.myRunId,
            };
        if (progress.source) view.source = progress.source;
        if (progress.startedBy) view.startedBy = progress.startedBy;
        if (progress.serverName) view.serverName = progress.serverName;
        if (typeof progress.totalSmallTests === 'number') view.total = progress.totalSmallTests;
        if (typeof progress.done === 'number') view.done = progress.done;

        if (progress.eventType === ETestRunEventType.PLAN) {
            view.files = (progress.plan || []).map(item => this.fileOfPlan(item));
            view.isPartial = false;
            view.status = ETestRunStatus.RUNNING;
            this.running = true;
        } else if (progress.eventType === ETestRunEventType.TEST_CASE_STARTED) {
            view.files = this.withFile(view.files, progress.testCaseId, progress.testCaseName, file => ({
                ...file,
                state: 'running',
            }));
            this.running = true;
        } else if (progress.eventType === ETestRunEventType.TEST_CASE_FINISHED && progress.result) {
            this.resultsByTestCaseId.set(progress.result._id, progress.result);
            view.files = this.withFile(view.files, progress.result._id, progress.result.name, file => this.fileOfResult(file, progress.result));
        } else if (progress.eventType === ETestRunEventType.FINISHED) {
            view = this.finish(view, progress.status, progress.summary, progress.coverage, progress.error, progress.at);
            if (progress.runId !== this.myRunId) this.running = false;
        }
        this.publish(view);
    }

    /** The view of a whole run (the answer of the route, or the last run of the account). */
    viewOfResult(result: ITestRunResult, isMine: boolean): ITestRunView {
        const files = (result.plan || []).map(item => this.fileOfPlan(item));
        for (const item of result.results || []) {
            this.resultsByTestCaseId.set(item._id, item);
            const index = files.findIndex(file => file._id === item._id);
            const file = this.fileOfResult(index >= 0
                ? files[index]
                : this.fileOfPlan({
                    _id: item._id,
                    name: item.name,
                    testCaseType: item.testCaseType,
                    target: item.target,
                    smallTests: item.smallTestCases.map(test => test.name),
                }), item);
            if (index >= 0) files[index] = file;
            else files.push(file);
        }
        // What the run never reached (cancelled, bail) stays as it was planned.
        for (const file of files) if (file.state === 'queued' || file.state === 'running') file.state = result.status === ETestRunStatus.RUNNING ? file.state : 'skipped';
        const view: ITestRunView = {
            runId: result.runId,
            status: result.status,
            source: result.source,
            startedBy: result.startedBy,
            serverName: result.serverName,
            startedAt: result.startedAt,
            finishedAt: result.finishedAt,
            durationMS: result.durationMS,
            files,
            done: result.summary?.total || 0,
            total: files.reduce((sum, file) => sum + file.smallTests.length, 0),
            summary: result.summary,
            coverage: result.coverage,
            error: result.error,
            isMine,
            isPartial: false,
        };
        return view;
    }

    private finish(view: ITestRunView, status: ETestRunStatus, summary: ITestRunSummary, coverage: ICoverageReport, error: string, at: number): ITestRunView {
        const files = view.files.map(file => (file.state === 'queued' || file.state === 'running')
            ? {
                ...file,
                state: <TFileState>'skipped',
            }
            : file);
        return {
            ...view,
            files,
            status: status || ETestRunStatus.PASSED,
            summary: summary || view.summary,
            coverage: coverage || view.coverage,
            error,
            finishedAt: at,
            durationMS: summary?.durationMS ?? view.durationMS,
            done: summary ? summary.total : view.done,
        };
    }

    private fileOfPlan(item: ITestRunPlanItem): ITestRunFileView {
        return {
            _id: item._id,
            name: item.name,
            testCaseType: item.testCaseType,
            target: item.target,
            state: item.planError ? 'failed' : 'queued',
            planError: item.planError,
            smallTests: (item.smallTests || []).map(name => ({
                name,
                state: 'queued',
            })),
            open: !!item.planError,
        };
    }

    private fileOfResult(file: ITestRunFileView, result: ITestRunTestCaseResult): ITestRunFileView {
        const smallTests: ITestRunSmallView[] = result.smallTestCases.length
            ? result.smallTestCases.map(test => ({
                name: test.name,
                state: test.testCasePass ? 'passed' : 'failed',
                result: test,
            }))
            : file.smallTests.map(test => ({
                ...test,
                state: <'passed' | 'failed'>'failed',
            }));
        return {
            ...file,
            state: result.testCasePass ? 'passed' : 'failed',
            smallTests,
            result,
            planError: file.planError || (result.smallTestCases.length ? undefined : result.message),
            durationMS: result.durationMS,
            open: file.open || !result.testCasePass,
        };
    }

    private withFile(files: ITestRunFileView[], id: string, name: string, change: (file: ITestRunFileView) => ITestRunFileView): ITestRunFileView[] {
        const index = files.findIndex(file => file._id === id);
        if (index === -1) { // the plan was missed : the file is added as it comes.
            return [...files, change(this.fileOfPlan({
                _id: id,
                name,
                testCaseType: <any>undefined,
                target: '',
                smallTests: [],
            }))];
        }
        const copy = [...files];
        copy[index] = change(copy[index]);
        return copy;
    }

    private idleView(): ITestRunView {
        return {
            runId: null,
            status: 'IDLE',
            files: [],
            done: 0,
            total: 0,
            isMine: false,
            isPartial: false,
        };
    }

    private publish(view: ITestRunView) {
        this.view$.next(view);
    }

    /** The coverage of one item of the account in the run shown, if it was covered. */
    coverageFileOf(name: string, kind: string): ICoverageFile | undefined {
        return (this.view.coverage?.files || []).find(file => file.kind === kind && file.name === name);
    }
}
