import { ChangeDetectionStrategy, ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit, Output } from '@angular/core';
import { Subscription } from 'rxjs';
import { ELocalStorage } from '../../../../../../common/app/enums/ELocalStorage';
import { ECoverageFileKind, ETestRunSource, ETestRunStatus } from '../../../../enums/shared/ETestRun';
import { ICoverageFile } from '../../../../interfaces/shared/test-run/ITestRun';
import { ICodeWritten } from '../../../../services/utils/code-languages.s';
import { ITestRunFileView, ITestRunSmallView, ITestRunView, TestRunS } from '../services/test-run.s';
import { TEST_CASES_TOKENS } from '../test-cases.styles';

type TPanelTab = 'results' | 'coverage';

/**
 * The right side of the Test Cases page : the run going on or the last one, file by file and test by test as the
 * server reports them, then the totals and the code coverage of everything which ran.
 */
@Component({
    selector: 'app-test-run-panel',
    templateUrl: './test-run-panel.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
    styles: [TEST_CASES_TOKENS, `
        :host { display: flex; flex-direction: column; min-height: 0; height: 100%; }
        .rp-card { flex: 1; min-height: 0; }
        .rp-state { display: flex; flex-direction: column; gap: 8px; padding: 10px 14px; border-bottom: 1px solid var(--tc-hairline); }
        .rp-state-row { display: flex; align-items: center; gap: 8px; min-width: 0; }
        .rp-state-text { flex: 1; min-width: 0; font-size: 12px; color: var(--content-secondary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
        .rp-state-text b { color: var(--content-primary); font-weight: 600; }
        .rp-bar { height: 8px; border-radius: 999px; background: var(--surface-inset); overflow: hidden; display: flex; }
        .rp-bar span { display: block; height: 100%; transition: width .25s ease; }
        .rp-bar .ok { background: var(--tc-pass); }
        .rp-bar .ko { background: var(--tc-fail); }
        /* one square tile holds a whole stripe period : moving it by exactly one tile loops without a jump */
        .rp-bar .go { background-image: linear-gradient(45deg, rgba(var(--tc-run-rgb), .45) 25%, rgba(var(--tc-run-rgb), .2) 25%, rgba(var(--tc-run-rgb), .2) 50%, rgba(var(--tc-run-rgb), .45) 50%, rgba(var(--tc-run-rgb), .45) 75%, rgba(var(--tc-run-rgb), .2) 75%); background-size: 22px 22px; animation: rp-move .8s linear infinite; }
        @keyframes rp-move { from { background-position: 0 0; } to { background-position: 22px 0; } }
        .rp-counts { display: flex; flex-wrap: wrap; gap: 6px 12px; font-size: 11.5px; color: var(--content-tertiary); font-variant-numeric: tabular-nums; }
        .rp-counts b { font-weight: 700; }
        .rp-counts .pass { color: var(--tc-pass); }
        .rp-counts .fail { color: var(--tc-fail); }
        .rp-tabs { display: flex; align-items: center; justify-content: space-between; gap: 8px; margin: 8px 12px 0; }
        .rp-clear { height: 26px; font-size: 11.5px; color: var(--content-tertiary); }
        .rp-list { overflow: auto; flex: 1; min-height: 0; padding: 6px 8px 10px; }

        /* files */
        .rp-file { border-radius: 8px; margin-bottom: 4px; border: 1px solid transparent; }
        .rp-file.selected { border-color: rgba(var(--am-blue-66-rgb), .3); background: rgba(var(--am-blue-66-rgb), .06); }
        .rp-file-head { display: flex; align-items: center; gap: 8px; padding: 7px 8px 7px 6px; cursor: pointer; border-radius: 8px; }
        .rp-file-head:hover { background: var(--surface-hover); }
        .rp-caret { font-size: 9px; color: var(--content-muted); width: 10px; transition: transform .15s; text-align: center; }
        .rp-caret.open { transform: rotate(90deg); }
        .rp-mark { width: 20px; height: 20px; border-radius: 50%; display: inline-flex; align-items: center; justify-content: center; font-size: 10px; color: var(--content-on-brand); background: var(--st); flex: 0 0 auto; }
        .rp-mark.st-queued, .rp-mark.st-none { background: transparent; border: 2px solid var(--st); }
        .rp-mark.st-running { background: transparent; border: 2px solid var(--st); color: var(--st); }
        .rp-mark.st-skipped { background: transparent; border: 2px solid var(--st); color: var(--st); }
        .rp-file-name { flex: 1; min-width: 0; font-size: 12.5px; font-weight: 600; color: var(--content-primary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
        .rp-file-lang { flex: none; }
        .cv-file-name app-code-language-badge { margin-right: 5px; }
        .rp-file-name small { font-weight: 400; color: var(--content-tertiary); margin-left: 6px; }
        .rp-file-meta { font-size: 11px; color: var(--content-tertiary); white-space: nowrap; font-variant-numeric: tabular-nums; }
        .rp-file-meta.fail { color: var(--tc-fail); font-weight: 700; }
        .rp-file-error { margin: 0 8px 8px 34px; padding: 6px 9px; border-radius: 7px; font-size: 11.5px; color: var(--tc-fail); background: rgba(var(--tc-fail-rgb), .08); border: 1px solid rgba(var(--tc-fail-rgb), .25); white-space: pre-wrap; word-break: break-word; }
        .rp-tests { padding: 0 4px 6px 24px; }
        .rp-test { display: flex; align-items: center; gap: 8px; padding: 4px 8px 4px 6px; border-radius: 6px; font-size: 12px; color: var(--content-secondary); cursor: default; }
        .rp-test.failed { cursor: pointer; }
        .rp-test.failed:hover { background: rgba(var(--tc-fail-rgb), .08); }
        .rp-test .rp-mark { width: 16px; height: 16px; font-size: 8px; }
        .rp-test-name { flex: 1; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
        .rp-test.failed .rp-test-name { color: var(--content-primary); }
        .rp-test-ms { font-size: 10.5px; color: var(--content-muted); font-variant-numeric: tabular-nums; }
        .rp-test-ms.slow { color: var(--tc-warn); }
        .rp-test-msg { margin: 0 8px 6px 46px; font-size: 11.5px; color: var(--tc-fail); white-space: pre-wrap; word-break: break-word; line-height: 1.4; }
        .rp-mocks { font-size: 9.5px; padding: 0 5px; border-radius: 4px; color: var(--content-tertiary); background: var(--surface-inset); white-space: nowrap; }

        /* empty states */
        .rp-empty { padding: 34px 20px; text-align: center; color: var(--content-tertiary); font-size: 12.5px; line-height: 1.5; }
        .rp-empty .icon { width: 54px; height: 54px; border-radius: 16px; margin: 0 auto 12px; display: flex; align-items: center; justify-content: center; font-size: 22px; background: var(--surface-hover); color: var(--content-tertiary); }
        .rp-empty .t { font-size: 14px; font-weight: 700; color: var(--content-primary); margin-bottom: 4px; }
        .rp-empty code { font-size: 11.5px; color: var(--content-link); }

        /* coverage */
        .cv-total { display: flex; align-items: center; gap: 14px; padding: 12px 14px 8px; }
        .cv-ring { position: relative; width: 74px; height: 74px; flex: 0 0 auto; }
        .cv-ring svg { width: 100%; height: 100%; transform: rotate(-90deg); overflow: visible; }
        .cv-ring circle { fill: none; stroke-width: 9; }
        .cv-ring .track { stroke: rgba(var(--st-rgb), .15); }
        .cv-ring .value { stroke: var(--st); stroke-linecap: round; transition: stroke-dasharray .6s ease; }
        .cv-ring-txt { position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; font-size: 17px; font-weight: 800; color: var(--content-primary); font-variant-numeric: tabular-nums; }
        .cv-ring-txt small { font-size: 9px; font-weight: 600; color: var(--content-tertiary); margin-left: 1px; }
        .cv-total-text { flex: 1; min-width: 0; }
        .cv-total-title { font-size: 14px; font-weight: 700; color: var(--content-primary); }
        .cv-total-sub { font-size: 11.5px; color: var(--content-tertiary); margin-top: 3px; line-height: 1.45; }
        .cv-total-sub code { font-size: 11px; color: var(--content-link); }
        .cv-file { display: grid; grid-template-columns: 1fr auto; grid-template-areas: "name pct" "bar bar"; row-gap: 5px; column-gap: 8px; padding: 7px 10px; margin: 2px 4px; border-radius: 8px; cursor: pointer; border: 1px solid transparent; }
        .cv-file:hover { background: var(--surface-hover); }
        .cv-file-name { grid-area: name; min-width: 0; font-size: 12px; color: var(--content-primary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
        .cv-file-name i { width: 16px; font-size: 10.5px; color: var(--content-tertiary); margin-right: 3px; }
        .cv-file-name small { color: var(--content-muted); }
        .cv-file-pct { grid-area: pct; font-size: 11.5px; font-weight: 700; color: var(--st); font-variant-numeric: tabular-nums; white-space: nowrap; }
        .cv-file-pct small { font-weight: 400; color: var(--content-muted); margin-left: 4px; }
        .cv-bar { grid-area: bar; height: 5px; border-radius: 999px; background: rgba(var(--st-rgb), .15); overflow: hidden; }
        .cv-bar span { display: block; height: 100%; background: var(--st); border-radius: 999px; }
        .cv-warn { margin: 6px 12px; padding: 7px 10px; border-radius: 7px; font-size: 11.5px; line-height: 1.45; color: var(--tc-warn); background: rgba(var(--tc-warn-rgb), .09); border: 1px solid rgba(var(--tc-warn-rgb), .25); }
        .cv-legend { display: flex; gap: 12px; padding: 0 14px 8px; font-size: 11px; color: var(--content-tertiary); }
        .cv-legend i { display: inline-block; width: 9px; height: 9px; border-radius: 2px; margin-right: 4px; vertical-align: -1px; }

        .rp-foot { display: flex; align-items: center; gap: 6px; padding: 7px 14px; border-top: 1px solid var(--tc-hairline); font-size: 11px; color: var(--content-tertiary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
        .rp-foot i { margin-right: 4px; }
        .rp-foot .term { color: var(--content-secondary); }
    `],
})
export class TestRunPanelC implements OnInit, OnDestroy {
    @Input() selectedId: string | null = null;
    /** The language and the runtime of each test case, by its `_id` : shown before the name of its file. */
    @Input() written: { [_id: string]: ICodeWritten } = {};
    @Output() selectFile = new EventEmitter<ITestRunFileView>();
    @Output() showFailure = new EventEmitter<{ file: ITestRunFileView; test: ITestRunSmallView; }>();
    @Output() openCoverage = new EventEmitter<ICoverageFile>();
    @Output() runAll = new EventEmitter<void>();
    /** Clear the run shown ('run' : its results and its coverage) or only its coverage. */
    @Output() clear = new EventEmitter<'run' | 'coverage'>();

    view: ITestRunView;
    tab: TPanelTab = 'results';
    ringCircumference = 2 * Math.PI * 30;
    ETestRunStatus = ETestRunStatus;
    ETestRunSource = ETestRunSource;
    ECoverageFileKind = ECoverageFileKind;
    private subscriptions: Subscription[] = [];

    constructor(
        public testRunS: TestRunS,
        private cd: ChangeDetectorRef,
    ) {
    }

    ngOnInit(): void {
        try {
            const tab = localStorage.getItem(ELocalStorage.TEST_CASES_PANEL_TAB);
            if (tab === 'coverage') this.tab = 'coverage';
        } catch (e) {
        }
        this.subscriptions.push(this.testRunS.view$.subscribe(view => {
            this.view = view;
            if (this.tab === 'coverage' && !view.coverage && view.status !== ETestRunStatus.RUNNING) this.tab = 'results';
            this.cd.detectChanges();
        }));
    }

    ngOnDestroy(): void {
        for (const subscription of this.subscriptions) subscription.unsubscribe();
    }

    setTab(tab: TPanelTab) {
        if (tab === 'coverage' && !this.view?.coverage) return;
        this.tab = tab;
        try {
            localStorage.setItem(ELocalStorage.TEST_CASES_PANEL_TAB, tab);
        } catch (e) {
        }
        this.cd.detectChanges();
    }

    toggleFile(file: ITestRunFileView, event?: Event) {
        event?.stopPropagation();
        file.open = !file.open;
        this.cd.detectChanges();
    }

    onFileClick(file: ITestRunFileView) {
        this.selectFile.emit(file);
    }

    onTestClick(file: ITestRunFileView, test: ITestRunSmallView) {
        if (test.state !== 'failed') return;
        this.showFailure.emit({
            file,
            test,
        });
    }

    trackByFile(_index: number, file: ITestRunFileView) {
        return file._id;
    }

    get isRunning(): boolean {
        return this.view?.status === ETestRunStatus.RUNNING;
    }

    get percent(): number {
        if (!this.view?.total) return this.isRunning ? 0 : 100;
        return Math.min(100, Math.round((this.view.done / this.view.total) * 100));
    }

    /** Small tests passed and failed so far, from the files : the summary only exists at the end. */
    get liveCounts(): { passed: number; failed: number; files: number; filesDone: number; } {
        const counts = {
            passed: 0,
            failed: 0,
            files: this.view?.files.length || 0,
            filesDone: 0,
        };
        for (const file of this.view?.files || []) {
            if (file.state === 'passed' || file.state === 'failed') counts.filesDone++;
            for (const test of file.smallTests) {
                if (test.state === 'passed') counts.passed++;
                else if (test.state === 'failed') counts.failed++;
            }
        }
        return counts;
    }

    stateLabel(): string {
        const view = this.view;
        if (!view || view.status === 'IDLE') return 'No run yet';
        if (view.status === ETestRunStatus.RUNNING) return view.isPartial ? 'A run is going on' : 'Running';
        if (view.status === ETestRunStatus.PASSED) return 'Passed';
        if (view.status === ETestRunStatus.FAILED) return 'Failed';
        if (view.status === ETestRunStatus.CANCELLED) return 'Cancelled';
        return 'Did not run';
    }

    stateClass(): string {
        const view = this.view;
        if (!view || view.status === 'IDLE') return 'st-none';
        if (view.status === ETestRunStatus.RUNNING) return 'st-running';
        if (view.status === ETestRunStatus.PASSED) return 'st-passed';
        if (view.status === ETestRunStatus.CANCELLED) return 'st-cancelled';
        return 'st-failed';
    }

    sourceLabel(): string {
        const view = this.view;
        if (!view?.runId) return '';
        const who = view.startedBy ? ` by ${view.startedBy}` : '';
        if (view.source === ETestRunSource.LOCAL_CLIENT) return `started from a terminal (npm run test)${who}`;
        if (view.source === ETestRunSource.API) return `started through the API${who}`;
        return view.isMine ? 'started from this tab' : `started from another tab${who}`;
    }

    fileMeta(file: ITestRunFileView): string {
        const total = file.smallTests.length;
        if (file.state === 'queued') return total ? `${total} test${total === 1 ? '' : 's'}` : '';
        if (file.state === 'running') return 'running';
        if (file.state === 'skipped') return 'not run';
        if (!total && file.planError) return 'could not load';
        const failed = file.smallTests.filter(test => test.state === 'failed').length;
        const duration = typeof file.durationMS === 'number' ? ` · ${this.duration(file.durationMS)}` : '';
        if (failed) return `${failed} of ${total} failed${duration}`;
        return `${total} passed${duration}`;
    }

    duration(millis: number): string {
        const ms = Math.max(0, Math.round(Number(millis) || 0));
        if (ms < 1000) return `${ms} ms`;
        if (ms < 60_000) return `${(ms / 1000).toFixed(ms < 10_000 ? 2 : 1)} s`;
        return `${Math.floor(ms / 60_000)} min ${Math.round((ms % 60_000) / 1000)} s`;
    }

    firstLine(message: string): string {
        return (message || '').split('\n')[0];
    }

    ringDash(percent: number): string {
        const filled = (Math.max(0, Math.min(100, percent)) / 100) * this.ringCircumference;
        return `${filled} ${this.ringCircumference - filled}`;
    }

    coverageClass(percent: number): string {
        if (percent >= 80) return 'st-passed';
        if (percent >= 50) return 'st-cancelled';
        return 'st-failed';
    }

    coverageFiles(): ICoverageFile[] {
        return [...(this.view?.coverage?.files || [])].sort((a, b) => (a.totals.percent - b.totals.percent) || a.path.localeCompare(b.path));
    }

    kindIcon(kind: ECoverageFileKind): string {
        if (kind === ECoverageFileKind.CUSTOM_API) return 'fas fa-code';
        if (kind === ECoverageFileKind.UTILITY_CLASS) return 'fas fa-cubes';
        return 'fas fa-vial';
    }

    kindLabel(kind: ECoverageFileKind): string {
        if (kind === ECoverageFileKind.CUSTOM_API) return 'custom API';
        if (kind === ECoverageFileKind.UTILITY_CLASS) return 'utility class';
        return 'test case';
    }

    trackByPath(_index: number, file: ICoverageFile) {
        return file.path;
    }
}
