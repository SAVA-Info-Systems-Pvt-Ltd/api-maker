import { ChangeDetectionStrategy, ChangeDetectorRef, Component, HostListener, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { ActivatedRoute, Router } from '@angular/router';
import { AuthCS } from 'common/app/services/auth-c.s';
import { ConstantsCS } from 'common/app/services/constants-c.s';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ThemeCS } from 'common/app/services/theme-c.s';
import { EThemeType } from 'common/app/enums/EThemeType';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EAPICategory } from '../../../../enums/shared/EAPICategory';
import { ILog } from '../../../../interfaces/shared/models/ILog';
import {
    ELogFilterField,
    ILogFacet,
    ILogFacetValue,
    ILogFieldFilter,
    ILogHistogram,
    ILogHistogramBucket,
    ILogQueryRequest,
    ILogSearchCursor,
    ILogSearchFilter,
    ILogSummary,
    TLogSort,
} from '../../../../interfaces/shared/models/ILogSearch';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { InstanceS } from '../../../../services/models/instance.s';
import { LogS } from '../../../../services/models/log.s';
import { ConstantsS } from '../../../../services/utils/constants.s';
import { LogDetailC } from './log-detail/log-detail.c';
import { themeToken } from '../../../../shared/theme-tokens';
import {
    categoryColor,
    categoryLabel,
    DEFAULT_FOCUS_COLUMNS,
    DEFAULT_VISIBLE_COLUMNS,
    decodeState,
    downloadFile,
    encodeState,
    fieldIcon,
    fieldLabel,
    FOCUS_RANGE_MINUTES,
    formatBytes,
    formatMs,
    formatNumber,
    ILogColumn,
    ILogExplorerFocus,
    ILogExplorerState,
    ISavedLogSearch,
    ITimeRangePreset,
    LOG_COLUMNS,
    methodClass,
    SORT_OPTIONS,
    STATUS_COLORS,
    statusClassOf,
    timeAgo,
    TIME_RANGE_PRESETS,
    toCsv,
} from './log-explorer.helpers';

declare let ApexCharts: any;
declare let moment: any;

/** Where the per-browser preferences of this screen live. */
enum ELogExplorerStorage {
    COLUMNS = 'am.logExplorer.columns',
    /** Columns of the focused view, kept per category : the logs of a scheduler and of an instance API differ. */
    FOCUS_COLUMNS = 'am.logExplorer.focusColumns',
    SAVED = 'am.logExplorer.savedSearches',
    DENSITY = 'am.logExplorer.density',
    PAGE_SIZE = 'am.logExplorer.pageSize',
}

/**
 * Log Explorer — the screen behind `/utility/log-table/main`.
 *
 * A log search UI in the shape people already know from Kibana Discover: pick a window, narrow it with
 * facets, read the events, open one. Everything that decides *what* is on screen lives in `state()` and
 * round-trips through the URL, so a filtered view is a link someone can send.
 *
 * How it stays fast, whatever the collection size:
 *
 *  - **The server does the searching.** No "load 10,000 rows and filter in the browser" — one bundled
 *    request returns exactly one page of events plus the histogram, facets and tiles for that filter.
 *  - **Paging is a cursor, not an offset**, so the hundredth page costs what the first one did.
 *  - **Only rows are re-fetched while paging or tailing.** The `include` flags mean a scroll to the
 *    bottom does not recompute facets that did not change.
 *  - **The table virtualises**, so the number of rows loaded stops mattering to the DOM.
 *  - **OnPush everywhere**: this component decides when it re-renders, which keeps a live tail at one
 *    change detection per tick instead of one per mouse move.
 */
@Component({
    selector: 'app-log-explorer',
    templateUrl: './log-explorer.c.html',
    styleUrls: ['./log-explorer.c.scss'],
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class LogExplorerC implements OnInit, OnDestroy {
    // Template-facing helpers.
    readonly ELogFilterField = ELogFilterField;
    readonly presets = TIME_RANGE_PRESETS;
    readonly sortOptions = SORT_OPTIONS;
    readonly allColumns = LOG_COLUMNS;
    readonly categoryColor = categoryColor;
    readonly categoryLabel = categoryLabel;
    readonly fieldLabel = fieldLabel;
    readonly fieldIcon = fieldIcon;
    readonly methodClass = methodClass;
    readonly statusClassOf = statusClassOf;
    readonly fmtNum = formatNumber;
    readonly fmtBytes = formatBytes;
    readonly fmtMs = formatMs;
    readonly timeAgo = timeAgo;

    /** Undefined until the setup check answers, so the page shows nothing rather than the wrong thing. */
    isLogsSetupDone: boolean = undefined;

    /**
     * Set when the page was opened for the logs of one item (the log button of a grid). Its clauses are part
     * of every query, and the screen drops what makes no sense for a single item : the category and API
     * facets, the saved searches, the button which deletes every log of the account.
     */
    focus: ILogExplorerFocus = null;

    // ── query state ──
    /** Relative window in minutes. `0` means the absolute range below is in force. */
    rangeMinutes = 60;
    absoluteRange: Date[] = null;
    searchText = '';
    /** The text actually applied — the box only takes effect on Enter, like a search engine. */
    appliedText = '';
    fields: ILogFieldFilter[] = [];
    minDurationMS: number = null;
    maxDurationMS: number = null;
    sort: TLogSort = 'newest';
    pageSize = 100;

    // ── results ──
    rows: ILog[] = [];
    facets: ILogFacet[] = [];
    summary: ILogSummary = null;
    histogram: ILogHistogram = null;
    nextCursor: ILogSearchCursor = null;
    hasMore = false;
    tookMS = 0;
    facetSampleSize = 0;

    loading = false;
    loadingMore = false;
    /** Set when a query fails, so the screen can explain itself instead of just showing nothing. */
    errorMessage: string = null;

    /** Rows kept in the browser. Past this, paging stops and the UI asks for a narrower filter. */
    readonly maxLoadedRows = 5000;

    // ── live tail ──
    liveTail = false;
    liveIntervalSec = 5;
    private liveTimer: any = null;
    private liveBusy = false;
    /**
     * The chart and the tiles are moved by every tick from the events that arrived (`applyLiveTick`);
     * this is how often that local arithmetic is replaced by a full server answer, so a session that
     * tails for an hour cannot accumulate drift. Also refreshes the facet sidebar, which is not merged
     * locally because it is counted over a sample rather than over the window.
     */
    private liveTickCount = 0;
    private readonly liveFullRefreshEvery = 6;

    // ── presentation ──
    visibleColumns: string[] = [...DEFAULT_VISIBLE_COLUMNS];
    density: 'compact' | 'cosy' = 'compact';
    showFacets = true;
    showColumnPicker = false;
    showDurationPicker = false;
    savedSearches: ISavedLogSearch[] = [];
    /** Facet fields the user collapsed in the sidebar. */
    collapsedFacets: { [field: string]: boolean } = {};
    /** Facet fields showing all values rather than the first five. */
    expandedFacets: { [field: string]: boolean } = {};

    @ViewChild('logDetail') logDetail: LogDetailC;

    /**
     * PrimeNG hands `options` straight to its scroller and calls anything on it that looks like an
     * event handler, so this is how the virtualised table tells us it is near the end. Built once —
     * a fresh object literal per change detection would re-initialise the scroller on every tick.
     */
    readonly virtualScrollOptions = {
        onScrollIndexChange: (event: { first: number, last: number }) => this.onScrollIndexChange(event),
    };

    private chart: any = null;
    private chartEl: HTMLElement = null;
    /**
     * What the chart on screen is currently drawing.
     *
     * ApexCharts has no "patch the bars" path : `updateOptions` and `updateSeries` both clear the SVG and
     * mount a freshly built one, so every call blanks the chart for as long as that mount takes. The screen
     * asks for a render far more often than the picture actually changes — a live tail ticks every few
     * seconds whether or not anything arrived, and a reconcile tick renders twice — which is what made the
     * histogram visibly flash empty and fill back in. Comparing this signature is what turns those calls
     * into no-ops; a render only happens when the bars would actually look different.
     */
    private chartSignature: string = null;
    /** A mount is in flight. A second render during one would tear down the SVG it is still building. */
    private chartRendering = false;
    /** A render asked for while one was in flight, replayed once it settles so nothing is lost. */
    private chartPending = false;
    private subscriptions: ISubscription[] = [];
    /** Guards against two overlapping full queries when someone clicks around quickly. */
    private queryToken = 0;

    constructor(
        private logS: LogS,
        private instanceS: InstanceS,
        private authCS: AuthCS<IUser>,
        private notificationS: NotificationCS,
        private confirmationService: ConfirmationService,
        private themeCS: ThemeCS,
        private router: Router,
        private route: ActivatedRoute,
        public generalS: GeneralCS,
        public constantsS: ConstantsS,
        public constantsCS: ConstantsCS,
        private cd: ChangeDetectorRef,
    ) {
    }

    ngOnInit(): void {
        this.restorePreferences();
        this.restoreStateFromUrl();
        this.enterFocusLayout();
        this.checkSetupAndLoad();

        // Charts are coloured at build time, so a theme flip has to redraw the histogram.
        this.subscriptions.push(this.themeCS.theme.subscribe(() => this.renderHistogram()));
    }

    ngOnDestroy(): void {
        this.stopLiveTail();
        this.destroyChart();
        this.generalS.unsubscribe(this.subscriptions);
    }

    // ────────────────────────────── setup gate ──────────────────────────────

    private async checkSetupAndLoad() {
        try {
            const data = (await this.instanceS.getExternalSetupStatus().toPromise()).data;
            this.isLogsSetupDone = data?.isLogsSetupDone === true;
        } catch (e) {
            this.isLogsSetupDone = false;
        }
        this.cd.detectChanges();
        if (this.isLogsSetupDone) await this.search();
    }

    // ────────────────────────────── state ⇄ url ──────────────────────────────

    private state(): ILogExplorerState {
        return {
            focus: this.focus || undefined,
            text: this.appliedText || undefined,
            fields: this.fields.length ? this.fields : undefined,
            minDurationMS: this.minDurationMS ?? undefined,
            maxDurationMS: this.maxDurationMS ?? undefined,
            rangeMinutes: this.rangeMinutes || undefined,
            from: this.rangeMinutes ? undefined : this.absoluteRange?.[0]?.toISOString(),
            to: this.rangeMinutes ? undefined : this.absoluteRange?.[1]?.toISOString(),
            sort: this.sort,
        };
    }

    private applyState(state: ILogExplorerState) {
        if (!state) return;
        if ('focus' in state) this.focus = this.readFocus(state.focus);
        this.appliedText = state.text || '';
        this.searchText = this.appliedText;
        this.fields = state.fields || [];
        this.minDurationMS = state.minDurationMS ?? null;
        this.maxDurationMS = state.maxDurationMS ?? null;
        this.sort = state.sort || 'newest';
        if (state.from && state.to) {
            this.rangeMinutes = 0;
            this.absoluteRange = [new Date(state.from), new Date(state.to)];
        } else {
            this.rangeMinutes = state.rangeMinutes || (this.focus ? FOCUS_RANGE_MINUTES : 60);
            this.absoluteRange = null;
        }
    }

    private restoreStateFromUrl() {
        this.applyState(decodeState(this.route.snapshot.queryParamMap.get('s')));
    }

    // ────────────────────────────── focus on one item ──────────────────────────────

    /**
     * The focus as it came out of the URL, or `null` when it is not one.
     *
     * A link can be edited by hand, so only the parts the screen uses are kept, as text. The clauses need no
     * check here : the backend drops any field which is not on its list.
     */
    private readFocus(focus: ILogExplorerFocus): ILogExplorerFocus {
        if (!focus || !Array.isArray(focus.fields) || !focus.fields.length) return null;
        return {
            kind: `${focus.kind || 'Item'}`,
            label: `${focus.label || focus.kind || 'this item'}`,
            trail: Array.isArray(focus.trail) ? focus.trail.filter(o => !!o).map(o => `${o}`) : undefined,
            fields: focus.fields.filter(clause => clause?.field && Array.isArray(clause.values)),
        };
    }

    /** Category the focus is locked on, if it is locked on one. */
    private get focusCategory(): string {
        const clause = this.focus?.fields.find(f => f.field === ELogFilterField.category && !f.negate && f.values.length === 1);
        return clause ? `${clause.values[0]}` : '';
    }

    /** Sets the screen up for the mode it is in : title, sidebar and columns. */
    private enterFocusLayout() {
        this.generalS.setNewTitle(this.focus ? `Logs · ${this.focus.label}` : 'Log Explorer');
        if (!this.focus) return;

        // One item has one category and one API : the sidebar starts closed and gives its width to the events.
        this.showFacets = false;
        this.visibleColumns = this.readStoredColumns(this.columnsKey) || this.defaultFocusColumns();
    }

    /** "Rows" only means something for an instance API, "API user" only where somebody calls the item. */
    private defaultFocusColumns(): string[] {
        const category = this.focusCategory;
        return DEFAULT_FOCUS_COLUMNS.filter(key => {
            if (key === 'rows') return category === EAPICategory.INSTANCES;
            if (key === 'apiUser') return category !== EAPICategory.SCHEDULERS && category !== EAPICategory.WEB_SOCKET_EVENT;
            return true;
        });
    }

    private get columnsKey(): string {
        return this.focus ? `${ELogExplorerStorage.FOCUS_COLUMNS}.${this.focusCategory || 'any'}` : ELogExplorerStorage.COLUMNS;
    }

    private readStoredColumns(key: string): string[] {
        try {
            const columns = JSON.parse(localStorage.getItem(key) || 'null');
            return Array.isArray(columns) && columns.length ? columns : null;
        } catch (e) {
            return null;
        }
    }

    /** Leaves the logs of the one item for the whole explorer. The filters the user added stay. */
    exitFocus() {
        this.focus = null;
        this.showFacets = true;
        this.visibleColumns = this.readStoredColumns(ELogExplorerStorage.COLUMNS) || [...DEFAULT_VISIBLE_COLUMNS];
        this.generalS.setNewTitle('Log Explorer');
        this.search();
    }

    /**
     * Every row of the focused view is the same API, so its main column says what differs between the rows (what
     * was called, what went wrong) instead of repeating the name. Not so when the focus is wider than one API
     * ("Emit event" : every event it emitted) : there the name of the API is the difference.
     */
    get focusIsOneApi(): boolean {
        return !!this.focus && this.focus.fields.some(f => f.field === ELogFilterField.apiIdentity && !f.negate && f.values.length === 1);
    }

    /** The windows wider than the one on screen : what there is left to try when it holds no log of the item. */
    get widerPresets(): ITimeRangePreset[] {
        return this.presets.filter(preset => !this.rangeMinutes || preset.minutes > this.rangeMinutes);
    }

    /** The facets worth showing : in the focused view, not the ones which have a single value by definition. */
    get shownFacets(): ILogFacet[] {
        if (!this.focus) return this.facets;
        const fixed = new Set<string>([ELogFilterField.category, ELogFilterField.apiIdentity, ELogFilterField.instanceName]);
        for (const clause of this.focus.fields) fixed.add(clause.field);
        return this.facets.filter(facet => !fixed.has(facet.field));
    }

    /**
     * Mirrors the current filter into the URL without adding a history entry — the back button should
     * leave the screen, not step through every facet click.
     */
    private syncUrl() {
        const encoded = encodeState(this.state());
        this.router.navigate([], {
            relativeTo: this.route,
            queryParams: { s: encoded || null },
            queryParamsHandling: 'merge',
            replaceUrl: true,
        });
    }

    private restorePreferences() {
        try {
            const columns = this.readStoredColumns(ELogExplorerStorage.COLUMNS);
            if (columns) this.visibleColumns = columns;

            const saved = JSON.parse(localStorage.getItem(ELogExplorerStorage.SAVED) || 'null');
            if (Array.isArray(saved)) this.savedSearches = saved;

            const density = localStorage.getItem(ELogExplorerStorage.DENSITY);
            if (density === 'compact' || density === 'cosy') this.density = density;

            const pageSize = parseInt(localStorage.getItem(ELogExplorerStorage.PAGE_SIZE) || '', 10);
            if (!isNaN(pageSize) && pageSize > 0) this.pageSize = pageSize;
        } catch (e) {
            // A corrupt preference is not worth breaking the screen over — defaults stand.
        }
    }

    private savePreference(key: string, value: any) {
        try {
            localStorage.setItem(key, typeof value === 'string' ? value : JSON.stringify(value));
        } catch (e) {
            // Private mode / quota — preferences simply do not persist.
        }
    }

    // ────────────────────────────── querying ──────────────────────────────

    /** The window, resolved at call time so a relative range always means "until now". */
    private resolveWindow(): { from: Date, to: Date } {
        if (!this.rangeMinutes && this.absoluteRange?.[0] && this.absoluteRange?.[1]) {
            return {
                from: this.absoluteRange[0],
                to: this.absoluteRange[1],
            };
        }
        const to = new Date();
        return {
            from: new Date(to.getTime() - (this.rangeMinutes || 60) * 60_000),
            to,
        };
    }

    private buildFilter(): ILogSearchFilter {
        const { from, to } = this.resolveWindow();
        return {
            from: from.toISOString(),
            to: to.toISOString(),
            text: this.appliedText || undefined,
            // The clauses of the focus come first and are always there, the ones of the user narrow them further.
            fields: this.focus ? [...this.focus.fields, ...this.fields] : this.fields,
            minDurationMS: this.minDurationMS ?? undefined,
            maxDurationMS: this.maxDurationMS ?? undefined,
        };
    }

    /** Full reload: rows from the top plus everything around them. */
    async search() {
        if (this.isLogsSetupDone === false) return;
        this.loading = true;
        this.errorMessage = null;
        this.cd.detectChanges();

        const token = ++this.queryToken;
        try {
            const body: ILogQueryRequest = {
                filter: this.buildFilter(),
                sort: this.sort,
                limit: this.pageSize,
                include: {
                    rows: true,
                    histogram: true,
                    facets: true,
                    summary: true,
                },
            };
            const response = (await this.logS.explorerQuery(body)).data;
            if (token !== this.queryToken) return; // a newer search already answered.

            this.rows = response.rows || [];
            this.nextCursor = response.nextCursor;
            this.hasMore = !!response.hasMore;
            this.facets = response.facets || [];
            this.summary = response.summary;
            this.histogram = response.histogram;
            this.tookMS = response.tookMS;
            this.facetSampleSize = response.facetSampleSize || 0;
            this.syncUrl();
        } catch (e) {
            if (token !== this.queryToken) return;
            this.errorMessage = this.readError(e, 'Unable to search logs.');
        } finally {
            if (token === this.queryToken) {
                this.loading = false;
                this.cd.detectChanges();
                this.renderHistogram();
                // Warm the detail panel's editors while the user reads the results, so the first row
                // they open does not wait on a Monaco iframe booting.
                if (this.rows.length) this.logDetail?.preMount();
            }
        }
    }

    /**
     * Next page. Rows only — the facets and the histogram describe the whole filter, not the part of it
     * that has been scrolled to, so re-computing them here would be work with no visible effect.
     */
    async loadMore() {
        if (!this.hasMore || this.loadingMore || this.loading || !this.nextCursor) return;
        if (this.rows.length >= this.maxLoadedRows) return;

        this.loadingMore = true;
        this.cd.detectChanges();
        try {
            const body: ILogQueryRequest = {
                filter: this.buildFilter(),
                sort: this.sort,
                limit: this.pageSize,
                cursor: this.nextCursor,
                include: { rows: true },
            };
            const response = (await this.logS.explorerQuery(body)).data;
            this.rows = [...this.rows, ...(response.rows || [])];
            this.nextCursor = response.nextCursor;
            this.hasMore = !!response.hasMore;
        } catch (e) {
            this.notificationS.showError(this.readError(e, 'Unable to load more logs.'));
        } finally {
            this.loadingMore = false;
            this.cd.detectChanges();
        }
    }

    /** Infinite scroll: start the next page while the last loaded rows are still on screen. */
    private onScrollIndexChange(event: { first: number, last: number }) {
        if (!event || (this.sort !== 'newest' && this.sort !== 'oldest')) return;
        if (event.last >= this.rows.length - 15) this.loadMore();
    }

    // ────────────────────────────── live tail ──────────────────────────────

    toggleLiveTail() {
        this.liveTail = !this.liveTail;
        if (this.liveTail) this.startLiveTail();
        else this.stopLiveTail();
        this.cd.detectChanges();
    }

    private startLiveTail() {
        this.stopLiveTail();

        // Tailing means "newest first, up to now": an older window would never show anything new, and in
        // any other order there is no position for an arriving event to be inserted at. Both are
        // corrected rather than refused, because the user asked to follow the logs.
        const needsReload = !this.rangeMinutes || this.sort !== 'newest';
        if (!this.rangeMinutes) {
            this.rangeMinutes = 15;
            this.absoluteRange = null;
        }
        this.sort = 'newest';
        if (needsReload) this.search();

        this.liveTickCount = 0;
        this.liveTimer = setInterval(() => this.pollLiveTail(), Math.max(2, this.liveIntervalSec) * 1000);
    }

    private stopLiveTail() {
        if (!this.liveTimer) return;
        clearInterval(this.liveTimer);
        this.liveTimer = null;
    }

    onLiveIntervalChange() {
        if (this.liveTail) this.startLiveTail();
    }

    /**
     * An exact window and a live tail contradict each other: following new events only means anything
     * while the window ends at "now". Picking one — from the calendar, or by dragging/clicking the
     * histogram — therefore stops the tail, the same way choosing a duration sort does, instead of
     * leaving it polling a window nothing new can ever land in.
     */
    private stopTailForAbsoluteRange() {
        if (!this.liveTail) return;
        this.liveTail = false;
        this.stopLiveTail();
    }

    /**
     * One tail tick: everything strictly newer than the newest row on screen, prepended.
     *
     * Only the newest sort can tail — in any other order "newer" has no position to be inserted at.
     */
    private async pollLiveTail() {
        if (this.liveBusy || this.loading || this.sort !== 'newest') return;
        const newest = this.rows[0];
        if (!newest) {
            this.search();
            return;
        }

        this.liveBusy = true;
        try {
            const tailFilter = this.buildFilter();
            tailFilter.newerThan = {
                createdAt: new Date(newest.createdAt).toISOString(),
                _id: `${newest._id}`,
            };

            const response = (await this.logS.explorerQuery({
                filter: tailFilter,
                sort: 'newest',
                limit: this.pageSize,
                include: { rows: true },
            })).data;
            const fresh = response.rows || [];

            if (fresh.length) {
                for (const row of this.rows) row.isNewInGrid = false;
                for (const row of fresh) row.isNewInGrid = true;
                this.rows = [...fresh, ...this.rows];
                // Tailing for an hour must not grow the browser's heap without bound.
                if (this.rows.length > this.maxLoadedRows) this.rows.length = this.maxLoadedRows;
            }

            // The chart and the tiles move with the table, on this tick, from the events that just
            // arrived — see `applyLiveTick` for why that is done here instead of by asking the server.
            this.applyLiveTick(fresh);
            this.cd.detectChanges();

            // A tick that filled its page saw only part of what arrived, so the merge above is short by
            // whatever did not fit: reconcile now rather than showing an undercount until the next
            // scheduled refresh. Otherwise the server is asked every few ticks — it is the expensive half
            // of the request, and it is only correcting drift now, not producing the movement.
            const reconcile = fresh.length >= this.pageSize || ++this.liveTickCount % this.liveFullRefreshEvery === 0;
            // Drawing the merged buckets only to replace them with the server's a moment later is one
            // redraw too many, and a redraw is a full teardown in ApexCharts. Let the reconcile draw.
            if (!reconcile) this.renderHistogram();
            else {
                this.liveTickCount = 0;
                await this.refreshAggregates();
            }
        } catch (e) {
            // A failed tick is not worth a toast every few seconds; the next one will try again.
        } finally {
            this.liveBusy = false;
        }
    }

    /**
     * Folds one tail tick into the histogram and the tiles, without going back to the server.
     *
     * The tail response already carries every event that arrived, and a tailing window is always relative
     * (`startLiveTail` makes sure of it), so both blocks can be moved forward from here: buckets that fell
     * off the back of the window are dropped, buckets are appended until "now" has one, and the arrivals
     * are counted into the bucket they belong to. That is what makes the chart move at the tail interval —
     * asking the server instead would mean a `$group` over the whole window every few seconds, which on a
     * 24 hour window is exactly the query this screen is built to avoid running in a loop.
     *
     * What it costs: the counts are exact (what arrived is added, what left is subtracted from the buckets
     * being dropped), but the sampled numbers — averages, payload, cache hits — only ever grow between
     * refreshes, because the events leaving the sample are not on screen to be subtracted. That is what
     * `liveFullRefreshEvery` is for. The one case that is not self-correcting on the next tick is a full
     * tail page, and `pollLiveTail` reconciles immediately when it sees one.
     */
    private applyLiveTick(fresh: ILog[]) {
        const histogram = this.histogram;
        if (!histogram?.bucketMS || !histogram.buckets?.length) return;
        // Only a relative window can be rolled forward — for an exact one there is no "now" to roll to.
        // Nothing should get here with one (`stopTailForAbsoluteRange`), so this is the safety net.
        if (!this.rangeMinutes) return;

        const bucketMS = histogram.bucketMS;
        // `createdAt` is stamped by the server and the window is measured by the browser, so a clock that
        // is a little ahead would otherwise put an arrival past the end of the axis.
        const newest = fresh.reduce((max, row) => Math.max(max, new Date(row.createdAt).getTime() || 0), 0);
        const to = Math.max(Date.now(), newest);
        const from = to - this.rangeMinutes * 60_000;

        // Back edge: a bucket whose whole span is behind the window start is no longer being shown, so its
        // events leave the tiles with it. The last bucket is never dropped — an empty chart has nothing to
        // align the remaining ones against.
        let dropped = 0;
        let droppedTotal = 0;
        let droppedSuccess = 0;
        while (dropped < histogram.buckets.length - 1 && histogram.buckets[dropped].t + bucketMS <= from) {
            droppedTotal += histogram.buckets[dropped].total;
            droppedSuccess += histogram.buckets[dropped].success;
            dropped++;
        }
        const buckets: ILogHistogramBucket[] = histogram.buckets.slice(dropped).map(b => ({ ...b }));

        // Front edge: append empty buckets until the present has one to land in. Bucket starts stay aligned
        // to the original window start, so an arrival's bucket is still plain arithmetic below.
        let lastT = buckets[buckets.length - 1].t;
        while (lastT + bucketMS <= to) {
            lastT += bucketMS;
            buckets.push({
                t: lastT,
                total: 0,
                success: 0,
                fail: 0,
            });
        }

        const firstT = buckets[0].t;
        let freshCount = 0;
        let freshSuccess = 0;
        for (const row of fresh) {
            const at = new Date(row.createdAt).getTime();
            if (isNaN(at) || at < firstT) continue; // older than the axis — it is not in this window.
            const bucket = buckets[Math.min(Math.floor((at - firstT) / bucketMS), buckets.length - 1)];
            bucket.total++;
            if (row.success) bucket.success++;
            bucket.fail = bucket.total - bucket.success;
            freshCount++;
            if (row.success) freshSuccess++;
        }

        this.histogram = {
            ...histogram,
            buckets,
            from: firstT,
            to,
        };
        this.mergeIntoSummary(fresh, freshCount, freshSuccess, droppedTotal, droppedSuccess);
    }

    /**
     * The tiles, moved by the same tick.
     *
     * Event and failure counts stay exact the way the server reports them — what arrived is added and what
     * left the window is subtracted — so the "Events" tile keeps meaning the same thing while tailing. The
     * rest are sampled numbers to begin with (the asterisk on the tile says so): they are carried forward
     * as a running mean weighted by the sample the server computed them over, and replaced outright by the
     * next full refresh.
     */
    private mergeIntoSummary(fresh: ILog[], freshCount: number, freshSuccess: number, droppedTotal: number, droppedSuccess: number) {
        if (!this.summary) return;
        const next: ILogSummary = { ...this.summary };

        // A capped total already reads as "at least this many", so moving it would only make it wrong.
        if (!next.totalCapped) {
            next.total = Math.max(0, next.total + freshCount - droppedTotal);
            next.successCount = Math.max(0, Math.min(next.total, next.successCount + freshSuccess - droppedSuccess));
            next.failCount = next.total - next.successCount;
            next.errorRate = next.total ? Math.round((next.failCount / next.total) * 1000) / 10 : 0;
        }

        // The average covers the most recent `sampleSize` matching events, so that — not the window total —
        // is the weight the running mean has to use once the window is bigger than the sample.
        let durationCount = Math.max(0, Math.min(this.summary.total, this.summary.sampleSize));
        let durationSum = next.avgDurationMS * durationCount;

        for (const row of fresh) {
            const ms = Number(row.executionTimeMS);
            if (!isNaN(ms) && ms >= 0) {
                durationSum += ms;
                durationCount++;
                if (ms > next.maxDurationMS) next.maxDurationMS = Math.round(ms);
                if (ms >= next.slowThresholdMS) next.slowCount++;
            }
            next.bytesIn += Number(row.reqSize) || 0;
            next.bytesOut += Number(row.resSize) || 0;
            next.rowCount += Number(row.rowCount) || 0;
            if (row.isCachedResponse) next.cacheHitCount++;
        }
        if (durationCount) next.avgDurationMS = Math.round(durationSum / durationCount);

        this.summary = next;
    }

    /** Tiles, histogram and facets for the current filter, without touching the rows on screen. */
    private async refreshAggregates() {
        const response = (await this.logS.explorerQuery({
            filter: this.buildFilter(),
            include: {
                rows: false,
                summary: true,
                histogram: true,
                facets: true,
            },
        })).data;

        if (response.summary) this.summary = response.summary;
        if (response.facets) this.facets = response.facets;
        if (response.histogram) this.histogram = response.histogram;
        this.cd.detectChanges();
        // Unconditional : a tail tick hands its locally merged buckets to this call to draw, so skipping the
        // render when the server sent no histogram would leave that merge invisible. It is free when the
        // bars are unchanged.
        this.renderHistogram();
    }

    // ────────────────────────────── filters ──────────────────────────────

    applySearchText() {
        this.appliedText = (this.searchText || '').trim();
        this.search();
    }

    clearSearchText() {
        this.searchText = '';
        if (this.appliedText) {
            this.appliedText = '';
            this.search();
        }
    }

    onPresetChange(preset: ITimeRangePreset) {
        this.onRangeMinutesChange(preset?.minutes);
    }

    /** Picking a relative window drops any absolute range a histogram drag left behind. */
    onRangeMinutesChange(minutes: number) {
        if (!minutes) return;
        this.rangeMinutes = minutes;
        this.absoluteRange = null;
        this.search();
    }

    onAbsoluteRangeChange() {
        if (!this.absoluteRange?.[0] || !this.absoluteRange?.[1]) return;
        this.rangeMinutes = 0;
        this.stopTailForAbsoluteRange();
        this.search();
    }

    onSortChange(sort: TLogSort) {
        this.sort = sort;
        // Only a time ordered list can be tailed, so switching to "slowest" stops following.
        if (sort !== 'newest' && this.liveTail) {
            this.liveTail = false;
            this.stopLiveTail();
        }
        this.search();
    }

    onPageSizeChange(size: number) {
        this.pageSize = size;
        this.savePreference(ELogExplorerStorage.PAGE_SIZE, `${size}`);
        this.search();
    }

    /** True when this exact value is already filtered on (used to light up the facet row). */
    isFilterActive(field: ELogFilterField, value: any, negate: boolean): boolean {
        return this.fields.some(f => f.field === field && !!f.negate === !!negate && f.values.some(v => `${v}` === `${value}`));
    }

    /**
     * Facet click: add the value, or take it away if it was already there.
     *
     * Values of the same field and polarity collapse into one clause, so picking three categories is
     * "is one of those three" rather than three contradictory clauses.
     */
    toggleFilter(field: ELogFilterField, value: any, negate = false) {
        const existing = this.fields.find(f => f.field === field && !!f.negate === !!negate);
        if (existing) {
            const index = existing.values.findIndex(v => `${v}` === `${value}`);
            if (index >= 0) {
                existing.values.splice(index, 1);
                if (!existing.values.length) this.fields = this.fields.filter(f => f !== existing);
            } else existing.values.push(value);
        } else {
            this.fields = [...this.fields, {
                field,
                values: [value],
                negate,
            }];
        }
        // The opposite polarity of the same value cannot also hold, so drop it.
        const opposite = this.fields.find(f => f.field === field && !!f.negate === !negate);
        if (opposite) {
            opposite.values = opposite.values.filter(v => `${v}` !== `${value}`);
            if (!opposite.values.length) this.fields = this.fields.filter(f => f !== opposite);
        }
        this.search();
    }

    removeFilterValue(clause: ILogFieldFilter, value: any) {
        clause.values = clause.values.filter(v => `${v}` !== `${value}`);
        if (!clause.values.length) this.fields = this.fields.filter(f => f !== clause);
        this.search();
    }

    removeFilterClause(clause: ILogFieldFilter) {
        this.fields = this.fields.filter(f => f !== clause);
        this.search();
    }

    /** Flips a clause between "is" and "is not" in place — the same gesture Kibana calls invert. */
    negateFilterClause(clause: ILogFieldFilter) {
        clause.negate = !clause.negate;
        this.search();
    }

    clearAllFilters() {
        this.fields = [];
        this.searchText = '';
        this.appliedText = '';
        this.minDurationMS = null;
        this.maxDurationMS = null;
        this.search();
    }

    get hasActiveFilters(): boolean {
        return !!(this.fields.length || this.appliedText || this.minDurationMS || this.maxDurationMS);
    }

    /** Duration window. `null, null` clears it — the same button does both. */
    applyDurationFilter(min: number, max: number) {
        this.minDurationMS = min === null || min === undefined || isNaN(min) ? null : Number(min);
        this.maxDurationMS = max === null || max === undefined || isNaN(max) ? null : Number(max);
        this.showDurationPicker = false;
        this.search();
    }

    /** The one-click "only failures" shortcut in the toolbar. */
    toggleErrorsOnly() {
        this.toggleFilter(ELogFilterField.success, false, false);
    }

    get errorsOnly(): boolean {
        return this.isFilterActive(ELogFilterField.success, false, false);
    }

    /** Row action: narrow to everything that looks like this row. */
    filterByRow(row: ILog, field: ELogFilterField, event?: MouseEvent) {
        event?.stopPropagation();
        const value = field === ELogFilterField.statusClass ? statusClassOf(row.statusCode) : (<any>row)[field];
        if (value === undefined || value === null || value === '') return;
        this.toggleFilter(field, value);
    }

    // ────────────────────────────── facets ──────────────────────────────

    toggleFacetCollapse(field: string) {
        this.collapsedFacets[field] = !this.collapsedFacets[field];
    }

    toggleFacetExpand(field: string, event: MouseEvent) {
        event.stopPropagation();
        this.expandedFacets[field] = !this.expandedFacets[field];
    }

    facetValues(facet: ILogFacet): ILogFacetValue[] {
        return this.expandedFacets[facet.field] ? facet.values : facet.values.slice(0, 5);
    }

    /** Share of the facet's own top value, so the bars in the sidebar are comparable within a field. */
    facetBarWidth(facet: ILogFacet, value: ILogFacetValue): number {
        const top = facet.values[0]?.count || 0;
        return top ? Math.max(3, Math.round((value.count / top) * 100)) : 0;
    }

    facetValueLabel(field: ELogFilterField, value: any): string {
        if (field === ELogFilterField.category) return categoryLabel(`${value}`);
        if (value === true) return 'Yes';
        if (value === false) return 'No';
        return `${value}`;
    }

    // ────────────────────────────── histogram ──────────────────────────────

    private isLight(): boolean {
        return this.themeCS.theme.value === EThemeType.LIGHT;
    }

    private destroyChart() {
        try {
            this.chart?.destroy();
        } catch (e) {
            // already detached
        }
        this.chart = null;
        this.chartEl = null;
        this.chartSignature = null;
    }

    /**
     * Everything about the current state that the drawn chart depends on.
     *
     * Bucket starts are in it as well as counts : a tail tick that rolls the window forward moves the bars
     * even when no event arrived, and that is a real change worth redrawing for. A tick that changes
     * neither is not.
     */
    private histogramSignature(buckets: ILogHistogramBucket[]): string {
        const parts = new Array(buckets.length + 1);
        parts[0] = `${this.isLight() ? 'l' : 'd'}:${this.histogram.bucketMS}`;
        for (let i = 0; i < buckets.length; i++) {
            const b = buckets[i];
            parts[i + 1] = `${b.t},${b.success},${b.fail}`;
        }
        return parts.join('|');
    }

    /**
     * Events over time, success under failures.
     *
     * The chart is also a control: dragging across it sets the time range, and clicking one bar zooms
     * to that bucket — the fastest way from "there is a spike" to "these are the events in it".
     */
    private renderHistogram() {
        if (typeof ApexCharts === 'undefined') return;
        const el = document.getElementById('logExplorerHistogram');
        if (!el || !this.histogram) return;

        // A mount is still building the SVG. Replacing it now is what leaves the card empty, so wait and
        // replay once — the signature check below then decides whether there is still anything to draw.
        if (this.chartRendering) {
            this.chartPending = true;
            return;
        }

        const buckets = this.histogram.buckets || [];
        const signature = this.histogramSignature(buckets);
        // Nothing about the picture changed, and every ApexCharts update blanks the chart to redraw it.
        if (signature === this.chartSignature && this.chart && this.chartEl === el) return;

        const success = buckets.map(b => [b.t, b.success]);
        const fail = buckets.map(b => [b.t, b.fail]);
        const light = this.isLight();

        const options = {
            chart: {
                type: 'bar',
                height: 132,
                stacked: true,
                background: 'transparent',
                foreColor: themeToken('--chart-axis-muted'),
                fontFamily: 'inherit',
                toolbar: { show: false },
                zoom: { enabled: false },
                animations: { enabled: false }, // it repaints on every refresh; a tween would only flicker.
                selection: {
                    enabled: true,
                    type: 'x',
                },
                events: {
                    selected: (chart: any, { xaxis }: any) => this.onHistogramSelection(xaxis?.min, xaxis?.max),
                    dataPointSelection: (event: any, chart: any, config: any) => this.onHistogramBarClick(config?.dataPointIndex),
                },
            },
            theme: { mode: light ? 'light' : 'dark' },
            series: [
                {
                    name: 'Success',
                    data: success,
                },
                {
                    name: 'Failed',
                    data: fail,
                },
            ],
            colors: [STATUS_COLORS.good, STATUS_COLORS.critical],
            dataLabels: { enabled: false },
            plotOptions: {
                bar: {
                    columnWidth: '92%',
                    borderRadius: 1,
                },
            },
            grid: {
                borderColor: themeToken('--chart-grid'),
                strokeDashArray: 4,
                padding: {
                    top: -18,
                    right: 6,
                    bottom: -8,
                    left: 6,
                },
            },
            legend: { show: false },
            xaxis: {
                type: 'datetime',
                labels: { datetimeUTC: false },
                axisTicks: { show: false },
            },
            yaxis: {
                labels: {
                    formatter: (v: number) => formatNumber(v),
                    style: { fontSize: '10px' },
                },
                tickAmount: 3,
            },
            tooltip: {
                theme: light ? 'light' : 'dark',
                x: { format: 'dd MMM HH:mm' },
            },
        };

        this.chartSignature = signature;
        this.chartRendering = true;

        // Reuse the instance while its host element is the same node, so a refresh redraws in place instead
        // of tearing the whole chart down and building a new one.
        let done: Promise<any>;
        if (this.chart && this.chartEl === el) {
            done = this.chart.updateOptions(options, false, false);
        } else {
            this.destroyChart();
            this.chartSignature = signature;
            this.chart = new ApexCharts(el, options);
            this.chartEl = <HTMLElement>el;
            done = this.chart.render();
        }

        Promise.resolve(done).catch(() => {
            // A chart that failed to mount must not be trusted to be showing this signature.
            this.chartSignature = null;
        }).then(() => {
            this.chartRendering = false;
            if (!this.chartPending) return;
            this.chartPending = false;
            this.renderHistogram();
        });
    }

    private onHistogramSelection(min: number, max: number) {
        if (!min || !max || max <= min) return;
        this.rangeMinutes = 0;
        this.absoluteRange = [new Date(Math.round(min)), new Date(Math.round(max))];
        this.stopTailForAbsoluteRange();
        this.search();
    }

    private onHistogramBarClick(index: number) {
        const bucket = this.histogram?.buckets?.[index];
        if (!bucket) return;
        this.rangeMinutes = 0;
        this.absoluteRange = [new Date(bucket.t), new Date(bucket.t + this.histogram.bucketMS)];
        this.stopTailForAbsoluteRange();
        this.search();
    }

    /** "Zoom out" — back to a relative window from wherever a drag-selection left us. */
    resetZoom() {
        this.rangeMinutes = this.focus ? FOCUS_RANGE_MINUTES : 60;
        this.absoluteRange = null;
        this.search();
    }

    // ────────────────────────────── columns, density, saved searches ──────────────────────────────

    isColumnVisible(key: string): boolean {
        return this.visibleColumns.indexOf(key) >= 0;
    }

    toggleColumn(column: ILogColumn) {
        if (column.always) return;
        this.visibleColumns = this.isColumnVisible(column.key)
            ? this.visibleColumns.filter(k => k !== column.key)
            : [...this.visibleColumns, column.key];
        this.savePreference(this.columnsKey, this.visibleColumns);
    }

    resetColumns() {
        this.visibleColumns = this.focus ? this.defaultFocusColumns() : [...DEFAULT_VISIBLE_COLUMNS];
        this.savePreference(this.columnsKey, this.visibleColumns);
    }

    toggleDensity() {
        this.density = this.density === 'compact' ? 'cosy' : 'compact';
        this.savePreference(ELogExplorerStorage.DENSITY, this.density);
    }

    saveCurrentSearch() {
        const name = (prompt('Name this search', this.describeFilter()) || '').trim();
        if (!name) return;
        const search: ISavedLogSearch = {
            id: `${Date.now()}`,
            name,
            filter: {
                text: this.appliedText || undefined,
                fields: this.fields,
                minDurationMS: this.minDurationMS ?? undefined,
                maxDurationMS: this.maxDurationMS ?? undefined,
            },
            sort: this.sort,
            rangeMinutes: this.rangeMinutes || 60,
            createdAt: Date.now(),
        };
        this.savedSearches = [search, ...this.savedSearches].slice(0, 20);
        this.savePreference(ELogExplorerStorage.SAVED, this.savedSearches);
        this.cd.detectChanges();
    }

    applySavedSearch(search: ISavedLogSearch) {
        this.applyState({
            text: search.filter?.text,
            fields: search.filter?.fields,
            minDurationMS: search.filter?.minDurationMS,
            maxDurationMS: search.filter?.maxDurationMS,
            rangeMinutes: search.rangeMinutes,
            sort: search.sort,
        });
        this.search();
    }

    deleteSavedSearch(search: ISavedLogSearch, event: MouseEvent) {
        event.stopPropagation();
        this.savedSearches = this.savedSearches.filter(s => s.id !== search.id);
        this.savePreference(ELogExplorerStorage.SAVED, this.savedSearches);
        this.cd.detectChanges();
    }

    /** Short human summary of the filter — the default name offered for a saved search. */
    describeFilter(): string {
        const parts: string[] = [];
        if (this.appliedText) parts.push(`"${this.appliedText}"`);
        for (const clause of this.fields) {
            parts.push(`${fieldLabel(clause.field)} ${clause.negate ? '≠' : '='} ${clause.values.map(v => this.facetValueLabel(clause.field, v)).join('/')}`);
        }
        return parts.join(' · ') || 'All logs';
    }

    // ────────────────────────────── row actions ──────────────────────────────

    openDetail(row: ILog) {
        this.logDetail?.show(row);
    }

    rowTrackBy(index: number, row: ILog) {
        return row._id;
    }

    /** The name of the API a row belongs to, ready to display. */
    rowApiName(row: ILog): string {
        if (row.apiIdentity) return row.apiIdentity;
        // Logs written before `apiIdentity` existed still have to read well, so rebuild it from parts.
        const parts = [
            row.instanceName,
            row.databaseName,
            row.collectionName,
            row.instanceApiName,
            row.customApiName,
            row.systemApiName,
            row.eventName,
            row.schedulerName,
            row.webSocketEventName,
        ].filter(o => !!o);
        return parts.join(' → ') || row.url || '—';
    }

    formatTime(value: any): string {
        if (!value) return '';
        return moment(value).format(this.constantsCS.DATETIME_FORMAT_USER_WITH_SECONDS);
    }

    /**
     * What the starred tiles mean.
     *
     * Event and failure counts are exact; the averages come from a bounded sample of recent events,
     * because an exact answer would mean reading every matching document. Saying so on the tile is the
     * point — a number that is nearly right is only useful when you know that is what it is.
     */
    get sampleNote(): string {
        if (!this.summary?.sampled) return 'Computed over every event that matches this filter.';
        return `Averaged over the ${formatNumber(this.summary.sampleSize)} most recent matching events — event and failure counts above are exact.`;
    }

    /** Duration colouring: healthy / watch / slow. */
    durationClass(ms: number): string {
        if (ms == null) return '';
        if (ms >= 2000) return 'txt-crit';
        if (ms >= 500) return 'txt-warn';
        return '';
    }

    // ────────────────────────────── export & clear ──────────────────────────────

    /**
     * Download what the filter matches — not what is on screen.
     *
     * The rows are re-fetched with the export ceiling so a download is the whole result set, and it
     * carries the list columns only: exporting stored request/response bodies would be a very effective
     * way to move a database into a browser tab.
     */
    async exportRows(format: 'csv' | 'json') {
        this.loading = true;
        this.cd.detectChanges();
        try {
            const rows = (await this.logS.explorerExport({
                filter: this.buildFilter(),
                sort: this.sort,
                format,
            })).data || [];

            const stamp = moment().format('YYYY-MM-DD_HH-mm-ss');
            if (format === 'json') {
                downloadFile(JSON.stringify(rows, null, 2), `am-logs_${stamp}.json`, 'application/json');
            } else {
                const csv = toCsv(rows, [
                    {
                        key: 'time',
                        label: 'Time',
                        value: r => this.formatTime(r.createdAt),
                    },
                    {
                        key: 'outcome',
                        label: 'Outcome',
                        value: r => (r.success ? 'Success' : 'Failed'),
                    },
                    {
                        key: 'statusCode',
                        label: 'Status code',
                        value: r => r.statusCode,
                    },
                    {
                        key: 'method',
                        label: 'Method',
                        value: r => r.requestMethod,
                    },
                    {
                        key: 'category',
                        label: 'Category',
                        value: r => categoryLabel(r.category),
                    },
                    {
                        key: 'api',
                        label: 'API',
                        value: r => this.rowApiName(r),
                    },
                    {
                        key: 'duration',
                        label: 'Duration (ms)',
                        value: r => r.executionTimeMS,
                    },
                    {
                        key: 'rows',
                        label: 'Rows',
                        value: r => r.rowCount,
                    },
                    {
                        key: 'reqSize',
                        label: 'Request bytes',
                        value: r => r.reqSize,
                    },
                    {
                        key: 'resSize',
                        label: 'Response bytes',
                        value: r => r.resSize,
                    },
                    {
                        key: 'apiUser',
                        label: 'API user',
                        value: r => r.apiUserName,
                    },
                    {
                        key: 'server',
                        label: 'Server',
                        value: r => r.server,
                    },
                    {
                        key: 'url',
                        label: 'URL',
                        value: r => r.url,
                    },
                    {
                        key: 'error',
                        label: 'Error',
                        value: r => r.errorMessage,
                    },
                    {
                        key: 'requestId',
                        label: 'Request id',
                        value: r => r.requestId,
                    },
                ]);
                downloadFile(csv, `am-logs_${stamp}.csv`, 'text/csv;charset=utf-8');
            }
            this.notificationS.showSuccess(`Exported ${formatNumber(rows.length)} log(s).`);
        } catch (e) {
            this.notificationS.showError(this.readError(e, 'Unable to export logs.'));
        } finally {
            this.loading = false;
            this.cd.detectChanges();
        }
    }

    clearAllLogsDialog() {
        this.confirmationService.confirm({
            message: this.constantsS.logTable.clearAllLogsConfirm,
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                try {
                    await this.logS.clearUserLogs(this.authCS.getUserId()).toPromise();
                    await this.search();
                } catch (e) {
                    this.notificationS.showError(this.readError(e, 'Unable to clear logs.'));
                }
            },
        });
    }

    // ────────────────────────────── keyboard ──────────────────────────────

    /**
     * `/` focuses the search box and `r` refreshes — the two shortcuts every log tool has. Both are
     * ignored while the user is typing somewhere, so they never eat a keystroke meant for an input.
     */
    /** Popovers close on any click that lands outside one, the way a menu is expected to behave. */
    @HostListener('document:click', ['$event'])
    onDocumentClick(event: MouseEvent) {
        if (!this.showColumnPicker && !this.showDurationPicker) return;
        const target: any = event.target;
        if (target?.closest && target.closest('.lx-menu-host')) return;
        this.showColumnPicker = false;
        this.showDurationPicker = false;
        this.cd.detectChanges();
    }

    @HostListener('document:keydown', ['$event'])
    onKeyDown(event: KeyboardEvent) {
        const target: any = event.target;
        const isTyping = target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable);
        if (isTyping) return;

        if (event.key === '/') {
            event.preventDefault();
            document.getElementById('logExplorerSearchInput')?.focus();
        } else if (event.key === 'r') {
            event.preventDefault();
            this.search();
        }
    }

    private readError(e: any, fallback: string): string {
        return e?.error?.errors?.[0]?.message || e?.errors?.[0]?.message || e?.message || fallback;
    }
}
