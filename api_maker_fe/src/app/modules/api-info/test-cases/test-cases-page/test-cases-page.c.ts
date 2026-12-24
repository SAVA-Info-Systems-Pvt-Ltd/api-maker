import { ChangeDetectionStrategy, ChangeDetectorRef, Component, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { ConfirmationService } from 'primeng/api';
import { Subscription } from 'rxjs';
import { debounceTime } from 'rxjs/operators';
import { InsertCodeModalC } from '../../../../../../common/app/components/insert-code-modal/insert-code-modal.c';
import { MonacoEditorModalC } from '../../../../../../common/app/components/monaco-editor-modal/monaco-editor-modal.c';
import { DEFAULT_TEST_CASE_CODE, TestCaseNewAddModelC } from '../../../../../../common/app/components/am-test-cases/test-case-new-add-model/test-case-new-add-model.c';
import { TestCaseViewResultCompareC } from '../../../../../../common/app/components/am-test-cases/test-case-view-result-compare/test-case-view-result-compare.c';
import { EQueryParam } from '../../../../../../common/app/enums/EQueryParam';
import { EMonacoLanguage } from '../../../../../../common/app/enums/shared/EMonacoLanguage';
import { CodeLanguageBinding, CodeLanguagesS, DEFAULT_CODE_LANGUAGE, ICodeWritten } from '../../../../services/utils/code-languages.s';
import { MonacoEditorProxy } from '../../../../../../common/app/interfaces/shared/MonacoEditorProxy';
import { EDocsEventType, IDocsEventData } from '../../../../../../common/app/interfaces/shared/monaco-types/IEditorTypesLoadRequest';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { ConstantsCS } from '../../../../../../common/app/services/constants-c.s';
import { EventCenterCS } from '../../../../../../common/app/services/event-center-c.s';
import { FEStoreCS } from '../../../../../../common/app/services/fe-store-c.s';
import { GeneralCS } from '../../../../../../common/app/services/general-c.s';
import { MonacoCS } from '../../../../../../common/app/services/monaco-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { NotificationCS } from '../../../../../../common/app/services/notification-c.s';
import { WebSocketClientCS } from '../../../../../../common/app/services/web-socket-client-c.s';
import { environment } from '../../../../../environments/environment';
import { EComponentNames } from '../../../../enums/shared/fe/EComponentNames';
import { EAPICategory } from '../../../../enums/shared/EAPICategory';
import { ECoverageFileKind, ETestRunEventType, ETestRunStatus } from '../../../../enums/shared/ETestRun';
import { ETestCaseType } from '../../../../enums/shared/ETestCaseType';
import { EGitSyncType } from '../../../../enums/shared/git/EGitSyncType';
import { targetOfTestCase } from '../../../../../../common/app/components/am-test-cases/test-item';
import { IAmTestCase, IAmTestCase_P } from '../../../../interfaces/shared/models/IAmTestCase';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { ICoverageFile, ITestRunTestCaseResult } from '../../../../interfaces/shared/test-run/ITestRun';
import { LocalClientSyncUtilsS } from '../../../../services/utils/local-client-sync-utils.s';
import { CoverageViewerC } from '../coverage-viewer/coverage-viewer.c';
import { ITestRunFileView, ITestRunSmallView, TestRunS } from '../services/test-run.s';
import { TEST_CASES_TOKENS } from '../test-cases.styles';

type TRowState = 'none' | 'queued' | 'running' | 'passed' | 'failed';
type TStatusFilter = 'all' | 'failed' | 'passed' | 'notrun';

/** One line of the list : the test case, and what its last run made of it. */
interface ITestCaseRow {
    testCase: IAmTestCase;
    state: TRowState;
    /** "3 / 4" passed, of the last run. */
    counts?: string;
    durationMS?: number;
}

interface IRowGroup {
    key: ETestCaseType;
    title: string;
    icon: string;
    rows: ITestCaseRow[];
}

/**
 * The Test Cases page. Left : every test case of the account, with the state its last run gave it. Middle : the code
 * of the selected one, with the lines of its failures and its coverage marked after a run. Right : the run going on
 * or the last one, test by test, and the coverage of everything it ran (TestRunPanelC).
 *
 * A run started here follows the same road as `npm run test` from a terminal (TestCaseRunUtils on the server), and
 * the steps of a run started anywhere show here as they happen (BROWSER_TEST_RUN_PROGRESS).
 */
@Component({
    selector: 'app-test-cases-page',
    templateUrl: './test-cases-page.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
    styles: [TEST_CASES_TOKENS, `
        :host { display: block; }
        /* Ends where the card of a grid page (Custom APIs, Schedulers...) ends : 1px above the bottom of the window. */
        .tc-layout { display: flex; gap: 8px; height: calc(100vh - 52px); }
        .tc-list { width: 320px; min-width: 260px; }
        .tc-editor { flex: 1; min-width: 0; }
        .tc-run { width: 400px; min-width: 340px; display: flex; flex-direction: column; min-height: 0; }

        /* list */
        .tc-toolbar { display: flex; flex-direction: column; gap: 8px; padding: 10px 12px; border-bottom: 1px solid var(--tc-hairline); }
        .tc-search { position: relative; }
        .tc-search input { width: 100%; height: 30px; padding: 0 26px 0 28px; border-radius: 8px; border: 1px solid var(--tc-hairline); background: var(--surface-inset); color: var(--content-primary); font-size: 12px; outline: none; }
        .tc-search input::placeholder { color: var(--content-muted); }
        .tc-search input:focus { border-color: var(--border-brand); box-shadow: 0 0 0 3px rgba(var(--am-blue-66-rgb), .12); }
        .tc-search > .fa-search { position: absolute; left: 10px; top: 50%; transform: translateY(-50%); font-size: 11px; color: var(--content-muted); }
        .tc-search-clear { position: absolute; right: 9px; top: 50%; transform: translateY(-50%); color: var(--content-muted); cursor: pointer; font-size: 12px; }
        /* the kit tabs, narrowed to the width of the list */
        .tc-seg { display: flex; }
        .tc-seg .dlg-seg__btn { flex: 1; justify-content: center; gap: .3rem; padding: .3rem .4rem; font-size: .76rem; }
        .tc-rows { overflow: auto; flex: 1; min-height: 0; padding: 4px 8px 8px; outline: none; }
        .tc-rows:focus-visible .tc-row.selected { box-shadow: 0 0 0 2px rgba(var(--am-blue-66-rgb), .45); }
        .tc-group-head { display: flex; align-items: center; gap: 8px; padding: 8px 6px; font-size: 10.5px; font-weight: 800; letter-spacing: .08em; text-transform: uppercase; color: var(--content-secondary); position: sticky; top: 0; background: var(--surface-1); z-index: 1; }
        .tc-group-head i { width: 22px; height: 22px; border-radius: 7px; display: inline-flex; align-items: center; justify-content: center; background: rgba(var(--am-blue-66-rgb), .1); color: var(--content-link); font-size: 10.5px; }
        .tc-group-head small { font-weight: 600; color: var(--content-muted); letter-spacing: 0; text-transform: none; }
        .tc-row { display: flex; align-items: center; gap: 9px; padding: 7px 8px 7px 10px; margin: 2px 0; border-radius: 8px; cursor: pointer; position: relative; border: 1px solid transparent; }
        /*.tc-row::before { content: ''; position: absolute; left: 0; top: 9px; bottom: 9px; width: 3px; border-radius: 3px; background: var(--st); opacity: .9; }*/
        .tc-row.st-none::before { opacity: .25; }
        .tc-row:hover { background: var(--surface-hover); }
        .tc-row.selected { background: rgba(var(--am-blue-66-rgb), .1); border-color: rgba(var(--am-blue-66-rgb), .3); }
        .tc-row-mark { width: 18px; height: 18px; border-radius: 50%; display: inline-flex; align-items: center; justify-content: center; font-size: 9px; color: var(--content-on-brand); background: var(--st); flex: 0 0 auto; }
        .tc-row-mark.st-none, .tc-row-mark.st-queued { background: transparent; border: 2px solid var(--st); }
        .tc-row-mark.st-running { background: transparent; border: 2px solid var(--st); color: var(--st); }
        .tc-row-body { flex: 1; min-width: 0; }
        .tc-row-title { display: flex; align-items: center; gap: 6px; min-width: 0; }
        .tc-row-name { flex: 1; min-width: 0; font-size: 12.5px; color: var(--content-primary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
        .tc-row-target { font-size: 10.5px; color: var(--content-tertiary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
        .tc-row-counts { font-size: 10.5px; color: var(--st); font-weight: 700; font-variant-numeric: tabular-nums; white-space: nowrap; }
        .tc-row-actions { display: none; gap: 2px; }
        .tc-row:hover .tc-row-actions, .tc-row.selected .tc-row-actions { display: inline-flex; }
        .tc-row:hover .tc-row-counts, .tc-row.selected .tc-row-counts { display: none; }
        .tc-row-actions .tc-icon-btn { min-width: 24px; height: 24px; padding: 0 4px; font-size: 11px; }
        .tc-list-empty { padding: 34px 20px; text-align: center; color: var(--content-tertiary); font-size: 12.5px; line-height: 1.5; }
        .tc-list-empty .icon { width: 54px; height: 54px; border-radius: 16px; margin: 0 auto 12px; display: flex; align-items: center; justify-content: center; font-size: 22px; background: var(--surface-hover); color: var(--content-tertiary); }
        .tc-list-empty .t { font-size: 14px; font-weight: 700; color: var(--content-primary); margin-bottom: 4px; }
        .tc-list-foot { border-top: 1px solid var(--tc-hairline); padding: 8px 12px; display: flex; flex-direction: column; gap: 6px; }
        .tc-switch-row { display: flex; align-items: center; gap: 10px; margin: 0; font-size: 12px; color: var(--content-secondary); cursor: pointer; font-weight: 400; }
        .tc-term { display: flex; align-items: center; gap: 8px; padding: 6px 9px; border-radius: 7px; background: var(--surface-inset); border: 1px solid var(--tc-hairline); font-size: 11.5px; color: var(--content-tertiary); }
        .tc-term code { color: var(--content-link); font-size: 11.5px; }
        .tc-term .tc-icon-btn { min-width: 22px; height: 22px; padding: 0 4px; font-size: 10.5px; margin-left: auto; }

        /* editor */
        /* The tools of the editor go under the name when the column is too narrow for both : the name is never cut. */
        .tc-editor > .tc-head { flex-wrap: wrap; row-gap: 6px; }
        .tc-editor > .tc-head > .tc-head-title { flex: 1 1 200px; }
        .tc-editor > .tc-head > .tc-tools { margin-left: auto; }
        .tc-target { display: inline-flex; align-items: center; gap: 5px; font-size: 11px; font-weight: 500; padding: 1px 8px; border-radius: 999px; color: var(--content-secondary); background: var(--surface-inset); border: 1px solid var(--tc-hairline); white-space: nowrap; max-width: 260px; overflow: hidden; text-overflow: ellipsis; }
        .tc-target i { font-size: 10px; color: var(--content-link); }
        .tc-dirty { width: 8px; height: 8px; border-radius: 50%; background: var(--tc-warn); flex: 0 0 auto; }
        .tc-editor-body { flex: 1; min-height: 0; padding: 6px; display: flex; flex-direction: column; }
        .tc-editor-frame { flex: 1; min-height: 0; overflow: hidden; border-radius: 8px; border: 1px solid var(--tc-hairline); }
        .tc-status { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; padding: 6px 12px; border-bottom: 1px solid var(--tc-hairline); font-size: 11.5px; color: var(--content-tertiary); }
        .tc-chip { display: inline-flex; align-items: center; gap: 5px; padding: 1px 8px; border-radius: 999px; font-size: 11px; color: var(--st); background: rgba(var(--st-rgb), .12); border: 1px solid rgba(var(--st-rgb), .3); white-space: nowrap; max-width: 260px; overflow: hidden; text-overflow: ellipsis; }
        .tc-chip.clickable { cursor: pointer; }
        .tc-chip.clickable:hover { background: rgba(var(--st-rgb), .22); }
        .tc-welcome { flex: 1; overflow: auto; padding: 28px 30px; display: flex; flex-direction: column; align-items: center; text-align: center; color: var(--content-tertiary); font-size: 12.5px; line-height: 1.55; }
        .tc-welcome-icon { width: 64px; height: 64px; margin-bottom: 14px; border-radius: 18px; display: flex; align-items: center; justify-content: center; font-size: 28px; color: var(--content-on-brand); background-image: var(--am-grad-brand); box-shadow: 0 6px 20px rgba(var(--am-blue-35-rgb), .3); }
        .tc-welcome-title { font-size: 16px; font-weight: 700; color: var(--content-primary); }
        .tc-welcome-text { margin: 6px 0 18px; max-width: 520px; }
        .tc-steps { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 10px; max-width: 760px; width: 100%; text-align: left; }
        .tc-step { padding: 12px 14px; border-radius: 10px; background: var(--surface-inset); border: 1px solid var(--tc-hairline); }
        .tc-step > b:first-child { display: block; font-size: 12.5px; color: var(--content-primary); margin-bottom: 4px; }
        .tc-step b { color: var(--content-primary); }
        .tc-step i { color: var(--content-link); margin-right: 6px; }
        .tc-step code { color: var(--content-link); font-size: 11px; }
        .tc-example { margin-top: 16px; max-width: 760px; width: 100%; text-align: left; border-radius: 10px; border: 1px solid var(--tc-hairline); background: var(--surface-inset); padding: 12px 14px; font-family: 'JetBrains Mono', Menlo, monospace; font-size: 11px; line-height: 1.5; color: var(--content-secondary); white-space: pre; overflow: auto; }
        .tc-example .k { color: var(--content-link); }
        .tc-example .s { color: var(--tc-pass); }
        .tc-example .c { color: var(--content-muted); }
    `],
})
export class TestCasesPageC implements OnInit, OnDestroy {
    /**
     * The language and the runtime of the test case which is open : the editor follows the language, and a test case
     * nobody wrote in yet becomes the default test case of the language which is picked.
     */
    code: CodeLanguageBinding;

    /** The language and the runtime the open test case was loaded or saved with : another one is a change to save. */
    private savedLanguage = '';

    hostAndPort = environment.BE_HOST_PORT;
    docsHostAndPort = environment.DOCS_HOST_PORT;
    /** The keys of the editor are the Cmd keys on a Mac (`KeyMod.CtrlCmd`) : the Run button names the one of this machine. */
    readonly mac = /Mac|iPhone|iPad/.test(navigator.platform);
    /** The example of the welcome screen. Bound as HTML : its braces would be ICU messages in a template. */
    exampleHtml = [
        '<span class="c">// a test file : one object per test, mocks next to the code which needs them</span>',
        '<span class="k">import</span> * <span class="k">as</span> T <span class="k">from</span> <span class="s">\'types\'</span>;',
        '<span class="k">import</span> * <span class="k">as</span> assert <span class="k">from</span> <span class="s">\'node:assert\'</span>;',
        '',
        'module.exports = [{',
        '    name: <span class="s">\'counts the orders of a customer\'</span>,',
        '    mocks: [{',
        '        method: <span class="s">\'db.getAll\'</span>, when: [{ collection: <span class="s">\'orders\'</span> }],',
        '        return: [{ id: 1 }, { id: 2 }],',
        '    }],',
        '    code: <span class="k">async</span> (g: T.IAMGlobal) =&gt; {',
        '        <span class="k">const</span> out = <span class="k">await</span> g.sys.test.runCustomApi({',
        '            name: <span class="s">\'orderCount\'</span>, query: { customer: 7 },',
        '        });',
        '        assert.strictEqual(out.count, 2);',
        '        assert.strictEqual(g.sys.test.calls(<span class="s">\'db.getAll\'</span>).length, 1);',
        '    },',
        '}];',
    ].join('\n');

    EGitSyncType = EGitSyncType;
    ETestCaseType = ETestCaseType;

    rows: ITestCaseRow[] = [];
    /** The language and the runtime of each test case, by its `_id` : the run panel shows them next to its files. */
    writtenById: { [_id: string]: ICodeWritten } = {};
    groups: IRowGroup[] = [];
    search = '';
    statusFilter: TStatusFilter = 'all';
    counts = {
        all: 0,
        failed: 0,
        passed: 0,
        notrun: 0,
    };

    visibleCount = 0;

    selected: IAmTestCase | null = null;
    selectedRow: ITestCaseRow | null = null;
    dirty = false;
    lastSaveError: any = null;
    loading = {
        list: false,
        form: false,
        save: false,
    };

    editor: MonacoEditorProxy;
    editorOptions = {
        readOnly: false,
        language: 'typescript',
        contextmenu: true,
    };

    errorEditorOptions = {
        readOnly: true,
        language: 'json',
        contextmenu: true,
    };

    private failureDecorations: string[] = [];
    private coverageDecorations: string[] = [];
    private pendingCode: string | null = null;
    /**
     * The code as the editor holds it since the last load, save or write of the local client : the file is dirty
     * when the editor differs from it. The iframe reports every change after the fact, our own setValue included,
     * so a change event alone says nothing.
     */
    private savedCode: string | null = null;
    private subscriptions: Subscription[] = [];
    private listReload$ = new Subscription();

    @ViewChild('testCaseNewAddModelC') testCaseNewAddModelC: TestCaseNewAddModelC;
    @ViewChild('compareC') compareC: TestCaseViewResultCompareC;
    @ViewChild('insertCodeModalC') insertCodeModalC: InsertCodeModalC;
    @ViewChild('errorModalC') errorModalC: MonacoEditorModalC;
    @ViewChild('coverageViewerC') coverageViewerC: CoverageViewerC;

    constructor(
        public testRunS: TestRunS,
        private feStoreCS: FEStoreCS,
        private authCS: AuthCS<IUser>,
        private generalCS: GeneralCS,
        private ns: NotificationCS,
        public constantsCS: ConstantsCS,
        private navigationCS: NavigationCS,
        private eventCenterCS: EventCenterCS,
        private monacoCS: MonacoCS,
        private webSocketClientCS: WebSocketClientCS,
        private localClientSyncUtilsS: LocalClientSyncUtilsS,
        private confirmationService: ConfirmationService,
        private cd: ChangeDetectorRef,
        private codeLanguagesS: CodeLanguagesS,
    ) {
        this.code = this.codeLanguagesS.bind({
            editor: () => this.editor,
            category: EAPICategory.AM_TEST_CASE,
            defaultCode: language => language === DEFAULT_CODE_LANGUAGE ? Promise.resolve(DEFAULT_TEST_CASE_CODE) : this.codeLanguagesS.defaultCode(EAPICategory.AM_TEST_CASE, language),
            changed: () => this.onLanguageChanged(),
        });
    }

    private languageKey(): string {
        return `${this.code.language}|${this.code.runtime}`;
    }

    /** The language or the runtime was picked : a change of the test case, as a change of its code is. */
    private onLanguageChanged() {
        if (!this.selected) return;
        if (this.languageKey() !== this.savedLanguage) this.dirty = true;
        else this.onEditorChanged();
        this.cd.detectChanges();
    }

    async ngOnInit() {
        this.generalCS.setNewTitle('Test Cases');
        this.subscriptions.push(this.eventCenterCS.testRunProgress.subscribe(progress => {
            this.testRunS.onProgress(progress);
            if (progress.eventType === ETestRunEventType.FINISHED) this.eventCenterCS.testCases.refreshGrid.next([]);
        }));
        this.subscriptions.push(this.testRunS.view$.subscribe(() => {
            this.refreshRowStates();
            this.applyEditorMarks();
            this.cd.detectChanges();
        }));
        this.subscriptions.push(this.eventCenterCS.dataChangedInDatabase.subscribe(res => this.onDataChangedByLocalClient(res)));
        this.subscriptions.push(this.eventCenterCS.testCases.refreshGrid.pipe(debounceTime(300)).subscribe(() => this.loadList(this.selected?._id)));
        this.subscriptions.push(this.generalCS.messageReceived.subscribe((eventData: IDocsEventData) => {
            if (eventData?.type === EDocsEventType.TEXT_COPIED && eventData.componentName === EComponentNames.TestCaseFormC && this.editor) this.monacoCS.insertAtCursor(this.editor, eventData.selectedText);
        }));
        await Promise.all([
            this.loadList(this.navigationCS.getQueryParam(EQueryParam.am_test_cases)),
            this.testRunS.loadLast().catch(() => undefined),
        ]);
        this.refreshRowStates();
        this.cd.detectChanges();
    }

    ngOnDestroy(): void {
        this.generalCS.unsubscribe(<any>this.subscriptions);
    }

    // <editor-fold desc="List">

    async loadList(selectId?: string) {
        this.loading.list = true;
        this.cd.detectChanges();
        try {
            const res = await this.feStoreCS.queryTestCases<IAmTestCase[]>(this.hostAndPort, {
                find: <IAmTestCase_P>{
                    user: <any>this.authCS.getUserId(),
                    active: true,
                },
                select: <any>{
                    name: 1,
                    guid: 1,
                    testCaseType: 1,
                    customApiName: 1,
                    utilityClassName: 1,
                    utilityClassFolderPath: 1,
                    updatedAt: 1,
                    codeLanguage: 1,
                    codeRuntime: 1,
                },
                sort: <any>{ name: 1 },
            }).toPromise();
            const testCases: IAmTestCase[] = res?.data || [];
            this.rows = testCases.map(testCase => ({
                testCase,
                state: 'none',
            }));
            this.writtenById = testCases.reduce((byId, testCase) => {
                byId[testCase._id] = {
                    codeLanguage: testCase.codeLanguage,
                    codeRuntime: testCase.codeRuntime,
                };
                return byId;
            }, <{ [_id: string]: ICodeWritten }>{});
            this.refreshRowStates();
            const wanted = selectId ? this.rows.find(row => row.testCase._id === selectId) : undefined;
            if (wanted && this.selectedRow && this.selected?._id === wanted.testCase._id) {
                // The list was read again (a run ended, a file changed elsewhere) and the open test case is still in
                // it : it stays as it is in the editor, with what was typed and not saved yet.
                this.selectedRow = wanted;
            } else if (wanted) await this.select(wanted, false);
            else if (this.selected && !this.rows.some(row => row.testCase._id === this.selected._id)) this.clearSelection();
            else if (!this.selected && this.rows.length && !selectId) await this.select(this.rows[0], false);
        } catch (e) {
            this.ns.showErrorFromResponse((<any>e)?.error || e, 'Unable to load the test cases.');
        }
        this.loading.list = false;
        this.cd.detectChanges();
    }

    /** The state of every row from the run shown and the results kept since, then the groups of the list. */
    refreshRowStates() {
        const view = this.testRunS.view;
        const liveFiles: Map<string, ITestRunFileView> = new Map((view.files || []).map(file => [file._id, file]));
        for (const row of this.rows) {
            const live = liveFiles.get(row.testCase._id);
            const result: ITestRunTestCaseResult | undefined = this.testRunS.resultsByTestCaseId.get(row.testCase._id);
            if (live && (live.state === 'running' || live.state === 'queued') && view.status === ETestRunStatus.RUNNING) {
                row.state = live.state;
                row.counts = undefined;
            } else if (result) {
                row.state = result.testCasePass ? 'passed' : 'failed';
                const passed = result.smallTestCases.filter(test => test.testCasePass).length;
                row.counts = `${passed} / ${result.smallTestCases.length || (live?.smallTests.length ?? 0)}`;
                row.durationMS = result.durationMS;
            } else {
                row.state = 'none';
                row.counts = undefined;
            }
        }
        this.counts = {
            all: this.rows.length,
            failed: this.rows.filter(row => row.state === 'failed').length,
            passed: this.rows.filter(row => row.state === 'passed').length,
            notrun: this.rows.filter(row => row.state === 'none').length,
        };
        this.buildGroups();
    }

    buildGroups() {
        const search = this.search.trim().toLowerCase();
        const visible = this.rows.filter(row => {
            if (this.statusFilter === 'failed' && row.state !== 'failed') return false;
            if (this.statusFilter === 'passed' && row.state !== 'passed') return false;
            if (this.statusFilter === 'notrun' && row.state !== 'none') return false;
            if (search && `${row.testCase.name} ${this.targetOf(row.testCase)}`.toLowerCase().indexOf(search) === -1) return false;
            return true;
        });
        this.visibleCount = visible.length;
        const groups: IRowGroup[] = [{
            key: ETestCaseType.CUSTOM_APIS,
            title: 'Custom APIs',
            icon: 'fas fa-code',
            rows: visible.filter(row => row.testCase.testCaseType !== ETestCaseType.UTILITY_CLASS),
        }, {
            key: ETestCaseType.UTILITY_CLASS,
            title: 'Utility classes',
            icon: 'fas fa-cubes',
            rows: visible.filter(row => row.testCase.testCaseType === ETestCaseType.UTILITY_CLASS),
        }];
        this.groups = groups.filter(group => group.rows.length);
    }

    filtersChanged() {
        this.buildGroups();
        this.cd.detectChanges();
    }

    setStatusFilter(filter: TStatusFilter) {
        this.statusFilter = filter;
        this.filtersChanged();
    }

    clearFilters() {
        this.search = '';
        this.statusFilter = 'all';
        this.filtersChanged();
    }

    /** The rows of every group, in the order of the list. */
    visibleRows(): ITestCaseRow[] {
        const rows: ITestCaseRow[] = [];
        for (const group of this.groups) rows.push(...group.rows);
        return rows;
    }

    targetOf(testCase: IAmTestCase): string {
        return targetOfTestCase(testCase);
    }

    trackByRow(_index: number, row: ITestCaseRow) {
        return row.testCase._id;
    }

    /** Up and down move the selection, Enter runs it. */
    onListKey(event: KeyboardEvent) {
        const visible = this.visibleRows();
        if (!visible.length) return;
        const index = visible.findIndex(row => row === this.selectedRow);
        if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
            event.preventDefault();
            const next = event.key === 'ArrowDown' ? Math.min(visible.length - 1, index + 1) : Math.max(0, index - 1);
            this.select(visible[next], true).then();
        } else if (event.key === 'Enter' && this.selectedRow) {
            event.preventDefault();
            this.runSelected().then();
        }
    }

    // </editor-fold>

    // <editor-fold desc="Selection and the editor">

    async select(row: ITestCaseRow, fromUser: boolean) {
        if (this.selectedRow === row && this.selected) return;
        if (this.dirty && fromUser && !await this.confirmLeaveDirty()) return;
        this.selectedRow = row;
        this.selected = null;
        this.dirty = false;
        this.lastSaveError = null;
        this.loading.form = true;
        this.cd.detectChanges();
        try {
            const testCase = await this.feStoreCS.queryOneTestCase<IAmTestCase>(this.hostAndPort, {
                find: <IAmTestCase_P>{
                    guid: row.testCase.guid,
                    user: <any>this.authCS.getUserId(),
                },
            });
            if (this.selectedRow !== row) return; // another row was picked meanwhile.
            this.selected = testCase || null;
            if (this.selected) {
                this.setEditorValue(this.selected.testCaseCode || '');
                await this.code.load(this.selected);
                this.savedLanguage = this.languageKey();
                this.dirty = false;
                this.generalCS.setNewTitle(this.selected.name, EAPICategory.AM_TEST_CASE);
                await this.navigationCS.setQueryParam(EQueryParam.am_test_cases, this.selected._id);
            }
        } catch (e) {
            this.ns.showErrorFromResponse((<any>e)?.error || e, 'Unable to load the test case.');
        }
        this.loading.form = false;
        this.applyEditorMarks();
        this.cd.detectChanges();
    }

    clearSelection() {
        this.selected = null;
        this.selectedRow = null;
        this.dirty = false;
        this.setEditorValue('');
        this.generalCS.setNewTitle('Test Cases');
        this.navigationCS.setQueryParam(EQueryParam.am_test_cases, null).then();
    }

    private confirmLeaveDirty(): Promise<boolean> {
        return new Promise(resolve => {
            this.confirmationService.confirm({
                message: this.constantsCS.testCases.unsavedChanges,
                header: 'Unsaved changes',
                icon: 'pi pi-exclamation-triangle',
                accept: () => resolve(true),
                reject: () => resolve(false),
            });
        });
    }

    private setEditorValue(code: string) {
        this.pendingCode = code;
        if (!this.editor) return;
        this.editor.setValue(code);
        this.savedCode = this.editor.getValue(); // as the editor normalizes it, so its own change event is not a change.
        this.pendingCode = null;
        this.dirty = false;
    }

    async editorGenerated(editor: MonacoEditorProxy) {
        this.editor = editor;
        await this.monacoCS.loadSchemaEditorSettings(this.hostAndPort, this.authCS.getUserId(), null);
        this.monacoCS.addSaveCodeKeyBinding(editor, () => {
            if (this.selected) this.save().then();
        });
        this.monacoCS.addInsertCodeKeyBinding(editor, () => this.showInsertCodeModal());
        this.monacoCS.addRunCodeKeyBinding(editor, () => {
            if (this.selected) this.runSelected().then();
        });
        if (this.pendingCode !== null) this.setEditorValue(this.pendingCode);
        await this.code.applyEditor();
        this.applyEditorMarks();
    }

    onEditorChanged() {
        if (this.pendingCode !== null || !this.selected || !this.editor) return;
        const dirty = this.savedCode === null || this.editor.getValue() !== this.savedCode || this.languageKey() !== this.savedLanguage;
        if (dirty !== this.dirty) {
            this.dirty = dirty;
            this.cd.detectChanges();
        }
    }

    showInsertCodeModal() {
        this.insertCodeModalC.showModal(EComponentNames.TestCaseFormC);
    }

    viewSaveError() {
        this.errorModalC.showModal(this.generalCS.stringify(this.lastSaveError), EMonacoLanguage.json);
    }

    async save(): Promise<boolean> {
        if (!this.selected || !this.editor) return false;
        this.loading.save = true;
        this.lastSaveError = null;
        this.cd.detectChanges();
        try {
            const code = this.editor.getValue();
            const body: IAmTestCase = {
                ...this.selected,
                testCaseCode: code,
            };
            this.code.save(body);
            await this.feStoreCS.putTestCases<IAmTestCase>(this.hostAndPort, this.selected._id, body, { select: '_id' }).toPromise();
            this.selected.testCaseCode = code;
            this.selected.codeLanguage = body.codeLanguage;
            this.selected.codeRuntime = body.codeRuntime;
            if (this.selectedRow) this.selectedRow.testCase.codeLanguage = body.codeLanguage;
            this.savedLanguage = this.languageKey();
            this.savedCode = code;
            this.dirty = false;
            this.ns.showSuccess(this.constantsCS.testCases.editSuccess);
            this.loading.save = false;
            this.cd.detectChanges();
            return true;
        } catch (e) {
            this.lastSaveError = (<any>e)?.error || e;
            this.ns.showErrorFromResponse(this.lastSaveError, 'Unable to save the test case.');
            this.loading.save = false;
            this.cd.detectChanges();
            return false;
        }
    }

    /** The lines of the failures of the selected file, and the lines its coverage marks. */
    applyEditorMarks() {
        if (!this.editor) return;
        this.monacoCS.clearEditorDecorations(this.editor, this.failureDecorations);
        if (this.coverageDecorations.length) {
            this.editor.deltaDecorations(this.coverageDecorations, []);
            this.coverageDecorations = [];
        }
        if (!this.selected) return;
        const result = this.testRunS.resultsByTestCaseId.get(this.selected._id);
        const view = this.testRunS.view;
        const isCurrentRun = !!view.files.find(file => file._id === this.selected._id);
        if (result && isCurrentRun) {
            const errors = result.smallTestCases.filter(test => !test.testCasePass && test.stack).map(test => ({
                message: test.message,
                stack: test.stack,
            }));
            if (result.message && result.stack) {
                errors.push({
                    message: result.message,
                    stack: result.stack,
                });
            }
            if (errors.length) this.monacoCS.highlightErrorInMonacoEditor(this.editor, <any>{ axiosResponse: { data: { errors } } }, 'MainSandbox.ts', this.failureDecorations);
        }
        const coverage = isCurrentRun ? this.testRunS.coverageFileOf(this.selected.name, ECoverageFileKind.TEST_CASE) : undefined;
        if (coverage) {
            const decorations: any[] = [];
            for (const line of Object.keys(coverage.lines)) {
                const lineNumber = Number(line);
                const hit = coverage.lines[lineNumber] > 0;
                decorations.push({
                    range: {
                        startLineNumber: lineNumber,
                        startColumn: 1,
                        endLineNumber: lineNumber,
                        endColumn: 1,
                    },
                    options: {
                        isWholeLine: true,
                        linesDecorationsClassName: hit ? 'amCovGutterHit' : 'amCovGutterMiss',
                    },
                });
            }
            this.coverageDecorations = this.editor.deltaDecorations([], decorations) || [];
        }
    }

    // </editor-fold>

    // <editor-fold desc="Create, edit, delete">

    addNew() {
        const before = new Set(this.rows.map(row => row.testCase._id));
        this.testCaseNewAddModelC.showModal('', async (success: boolean) => {
            if (!success) return;
            await this.loadList();
            const created = this.rows.find(row => !before.has(row.testCase._id));
            if (created) await this.select(created, false);
            this.cd.detectChanges();
        }).then();
    }

    editInfo(row: ITestCaseRow, tab: number = 0, event?: Event) {
        event?.stopPropagation();
        this.testCaseNewAddModelC.showModal(row.testCase, async (success: boolean) => {
            if (!success) return;
            const id = row.testCase._id;
            // The dialog does not save the code : what the editor holds and was not saved yet stays in the editor.
            const unsaved = this.dirty && this.selected?._id === id && this.editor ? this.editor.getValue() : null;
            this.selectedRow = null; // the document changed (its name, its mocks) : loaded again.
            await this.loadList(id);
            if (unsaved !== null && this.selected?._id === id) {
                this.editor.setValue(unsaved);
                this.dirty = unsaved !== this.savedCode;
            }
            this.cd.detectChanges();
        }, tab).then();
    }

    confirmDelete(row: ITestCaseRow, event?: Event) {
        event?.stopPropagation();
        this.confirmationService.confirm({
            message: this.constantsCS.testCases.removePermanentConfirm(row.testCase.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                try {
                    await this.feStoreCS.permanentDeleteTestCases<IAmTestCase>(this.hostAndPort, row.testCase._id).toPromise();
                    this.ns.showSuccess(this.constantsCS.testCases.removePermanent);
                    if (this.selected?._id === row.testCase._id) this.clearSelection();
                    await this.loadList(this.selected?._id);
                } catch (e) {
                    this.ns.showErrorFromResponse((<any>e)?.error || e, this.constantsCS.testCases.removePermanentError);
                }
                this.cd.detectChanges();
            },
        });
    }

    // </editor-fold>

    // <editor-fold desc="Runs">

    get isRunning(): boolean {
        return this.testRunS.view.status === ETestRunStatus.RUNNING;
    }

    async runSelected() {
        if (!this.selectedRow) return;
        await this.run([this.selectedRow.testCase._id]);
    }

    async runRow(row: ITestCaseRow, event?: Event) {
        event?.stopPropagation();
        if (this.selectedRow !== row) await this.select(row, true);
        if (this.selectedRow === row) await this.run([row.testCase._id]);
    }

    async runAll() {
        await this.run([]);
    }

    async runVisible() {
        await this.run(this.visibleRows().map(row => row.testCase._id));
    }

    private async run(testCaseIds: string[]) {
        if (this.isRunning) {
            this.ns.showWarning('A run is going on. Wait for it, or cancel it.');
            return;
        }
        if (this.dirty && !await this.save()) return;
        try {
            const result = await this.testRunS.start({
                testCaseIds,
                coverage: this.testRunS.coverageEnabled,
            });
            if (result?.error) this.ns.showWarning(result.error);
        } catch (e) {
            this.ns.showErrorFromResponse((<any>e)?.error || e, 'Unable to run the test cases.');
            this.testRunS.running = false;
            await this.testRunS.loadLast().catch(() => undefined);
        }
        this.refreshRowStates();
        this.applyEditorMarks();
        this.cd.detectChanges();
    }

    setCoverageEnabled(value: boolean) {
        this.testRunS.coverageEnabled = value;
        this.cd.detectChanges();
    }

    /** Clears the last run, once confirmed : its results and its coverage ('run'), or only its coverage. */
    confirmClear(what: 'run' | 'coverage') {
        const coverageOnly = what === 'coverage';
        this.confirmationService.confirm({
            message: coverageOnly ? this.constantsCS.testCases.clearCoverageConfirm : this.constantsCS.testCases.clearRunConfirm,
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                try {
                    await this.testRunS.clear(coverageOnly);
                    this.ns.showSuccess(coverageOnly ? this.constantsCS.testCases.clearCoverageSuccess : this.constantsCS.testCases.clearRunSuccess);
                } catch (e) {
                    this.ns.showErrorFromResponse((<any>e)?.error || e, this.constantsCS.testCases.clearError);
                }
                this.cd.detectChanges();
            },
        });
    }

    /** A file of the run panel : the same test case in the list. */
    async onPanelSelectFile(file: ITestRunFileView) {
        const row = this.rows.find(item => item.testCase._id === file._id);
        if (row) await this.select(row, true);
    }

    /** A failed test of the run panel : its file in the editor, its line in view, what it expected and what it got. */
    async onPanelShowFailure(failure: { file: ITestRunFileView; test: ITestRunSmallView; }) {
        await this.onPanelSelectFile(failure.file);
        const result = failure.test.result;
        if (!result) return;
        this.revealLineOf(result.stack);
        this.compareC.showModal();
        setTimeout(() => this.compareC.compareData(<any>result, 'plaintext'), 200);
    }

    /** The failures of the selected file, from its status strip. */
    showFailure(test: { name: string; testCasePass: boolean; stack?: any; }) {
        if (test.testCasePass) return;
        this.revealLineOf(test.stack);
        this.compareC.showModal();
        setTimeout(() => this.compareC.compareData(<any>test, 'plaintext'), 200);
    }

    private revealLineOf(stack: any) {
        if (!this.editor || !stack) return;
        const text = Array.isArray(stack) ? stack.join('\n') : String(stack);
        const match = text.match(/MainSandbox\.ts:(\d+):(\d+)/);
        if (!match) return;
        const line = parseInt(match[1], 10);
        this.editor.revealLineInCenter(line);
        this.editor.setPosition({
            lineNumber: line,
            column: parseInt(match[2], 10) + 1,
        });
    }

    selectedResult(): ITestRunTestCaseResult | undefined {
        return this.selected ? this.testRunS.resultsByTestCaseId.get(this.selected._id) : undefined;
    }

    openCoverageFile(file: ICoverageFile) {
        this.coverageViewerC.show(file).then();
    }

    openSelectedCoverage() {
        const file = this.selected ? this.testRunS.coverageFileOf(this.selected.name, ECoverageFileKind.TEST_CASE) : undefined;
        if (file) this.openCoverageFile(file);
    }

    selectedCoverage(): ICoverageFile | undefined {
        return this.selected ? this.testRunS.coverageFileOf(this.selected.name, ECoverageFileKind.TEST_CASE) : undefined;
    }

    // </editor-fold>

    /** The local client wrote a test case file (`src/test_cases/<name>/<name>.ts`) : the editor follows it, the list too. */
    private onDataChangedByLocalClient(res: any) {
        if (!res) return;
        let listChanged = false;
        for (const filePath in res) {
            if (this.webSocketClientCS.getCategoryOfPath(filePath) !== EGitSyncType.TEST_CASES) continue;
            listChanged = true;
            if (!this.selected || !this.editor) continue;
            const contentObj: { encoding: 'base64', content: string } = res[filePath];
            const utf8Content = this.generalCS.getUtf8FromBase64String(contentObj.content);
            const before = this.editor.getValue();
            this.localClientSyncUtilsS.dataChangedInTestCases(filePath, utf8Content, this.selected, this.editor);
            if (this.editor.getValue() !== before) { // the file on the disk is what the editor shows now.
                this.savedCode = this.editor.getValue();
                this.dirty = false;
            }
        }
        if (listChanged) this.eventCenterCS.testCases.refreshGrid.next([]);
        this.cd.detectChanges();
    }

    async copyTerminalCommand() {
        try {
            await navigator.clipboard.writeText('npm run test');
            this.ns.showSuccess('Copied : npm run test');
        } catch (e) {
            this.ns.showWarning('Unable to copy. The command is : npm run test');
        }
    }

    duration(millis: number): string {
        const ms = Math.max(0, Math.round(Number(millis) || 0));
        if (ms < 1000) return `${ms} ms`;
        if (ms < 60_000) return `${(ms / 1000).toFixed(ms < 10_000 ? 2 : 1)} s`;
        return `${Math.floor(ms / 60_000)} min ${Math.round((ms % 60_000) / 1000)} s`;
    }
}
