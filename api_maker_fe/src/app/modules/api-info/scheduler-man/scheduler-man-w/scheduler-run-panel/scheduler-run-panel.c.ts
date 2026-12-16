import { ChangeDetectionStrategy, ChangeDetectorRef, Component, Input, NgZone, OnChanges, OnDestroy, SimpleChanges } from '@angular/core';
import { ConstantsCS } from 'common/app/services/constants-c.s';
import { ESchedulerInterval } from 'src/app/enums/shared/ESchedulerInterval';
import { ESchedulerRunOn } from 'src/app/enums/shared/ESchedulerRunOn';
import { ISchedulerIntervalRuns, ISchedulerRun, ISchedulerRunInfoInterval, ISchedulerRunInfoResponse, ISchedulerRunInProgress } from 'src/app/interfaces/shared/models/ISchedulerRunInfo';
import { DataProviderS } from 'src/app/services/data-provider.s';
import { SchedulerS } from 'src/app/services/models/scheduler.s';
import {
    agoFromNow,
    cadenceOf,
    countdownParts,
    elapsedClock,
    ICountdownParts,
    offsetLabel,
    relativeFromNow,
    runDuration,
    timeInZone,
    zoneOffsetMinutes,
} from './scheduler-run-panel.helpers';

declare let moment: any;

/** One upcoming run of an interval, worded for the list. */
interface IUpcomingRow {
    at: number;
    day: string;
    time: string;
    /** The same instant on the clock of the time zone of the interval, when that is not the clock of the browser. */
    zoneTime: string;
    relative: string;
    /** The run the big countdown counts to. */
    isNext: boolean;
}

/** One interval of the form with its upcoming runs. `index` is the number the grid of intervals shows for it. */
interface IIntervalCard {
    index: number;
    label: string;
    cron: string;
    isCustom: boolean;
    timeZone: string;
    offset: string;
    active: boolean;
    valid: boolean;
    error: string;
    cadence: string;
    /** Every run the server answered, soonest first. Runs which passed are dropped from the front. */
    pending: number[];
    rows: IUpcomingRow[];
}

type THeroState = 'counting' | 'switchedOff' | 'noInterval' | 'allOff' | 'invalid';

interface IHero {
    state: THeroState;
    at?: number;
    parts?: ICountdownParts;
    day?: string;
    time?: string;
    zoneTime?: string;
    timeZone?: string;
    cardIndex?: number;
    label?: string;
    /** 0-100 : how far the wait for this run has got, counted from the run before it. */
    progress?: number;
}

interface IRecentRow {
    startedAt: number;
    day: string;
    time: string;
    ago: string;
    duration: string;
    success: boolean;
    errorMessage: string;
    label: string;
    server: string;
    /** Where it ran among the runs of its moment, for a scheduler of every server : its server, and its runner. */
    where: string;
}

interface IInProgressRow {
    startedAt: number;
    time: string;
    elapsed: string;
    label: string;
    server: string;
    where: string;
}

/**
 * The "Schedule" panel of the scheduler form : a countdown to the next run, the next runs of every interval and
 * the runs which happened.
 *
 * - **The times come from the backend** (`POST /schedulers/run-info`), which asks the cron package the scheduler
 *   runs on. The panel sends the intervals of the form, so an interval shows its runs while it is edited.
 * - **The countdown follows the clock of the server** : every answer carries it, and the difference to the clock
 *   of the browser is applied to "now".
 * - **It ticks on its own.** The timer runs outside the Angular zone and the panel is OnPush, so one tick is one
 *   change detection of this panel, not of the page behind the dialog.
 * - **It only works while it is on screen** (`visible`) : no request and no timer behind a closed dialog.
 */
@Component({
    selector: 'app-scheduler-run-panel',
    templateUrl: './scheduler-run-panel.c.html',
    styleUrls: ['./scheduler-run-panel.c.scss'],
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class SchedulerRunPanelC implements OnChanges, OnDestroy {
    /** `_id` of the scheduler in the form. None while one is added : there is nothing which ran yet. */
    @Input() schedulerId: string;
    /** Its saved name : the logs of its runs are filed under it. */
    @Input() name: string;
    /** The intervals as they are in the form, in the order of its grid. A new array whenever one changes. */
    @Input() intervals: ISchedulerRunInfoInterval[] = [];
    /** The "Active" checkbox of the form. */
    @Input() active = false;
    /** The form differs from what is saved : the scheduler still runs what is saved. */
    @Input() unsaved = false;
    /** The panel is on screen. */
    @Input() visible = false;

    /** Upcoming runs listed per interval. */
    readonly showRuns = 5;
    /** Runs asked per interval : the ones listed plus spares, so a fast interval does not need a request per run. */
    private readonly askRuns = 12;
    /** Recent runs listed before "Show all". */
    readonly showRecent = 5;

    info: ISchedulerRunInfoResponse = null;
    cards: IIntervalCard[] = [];
    hero: IHero = { state: 'noInterval' };
    recent: IRecentRow[] = [];
    inProgress: IInProgressRow[] = [];
    showAllRecent = false;

    loading = false;
    errorMessage: string = null;

    /** Server clock minus browser clock, from the last answer. */
    private clockOffset = 0;
    private timer: any = null;
    private loadTimer: any = null;
    /** Guards against an older answer landing on top of a newer one. */
    private loadToken = 0;
    /** Browser clock. */
    private lastLoadAt = 0;
    private nextLoadAt = 0;

    /** A request is not sent more often than this, however fast the intervals fire. */
    private readonly minLoadSpacingMS = 4000;
    /** A run is given this long to be written down before the panel asks about it. */
    private readonly afterRunMS = 1500;
    /** While a run is going, how often its end is looked for. */
    private readonly inProgressPollMS = 3000;
    /** With nothing due, how often the state of the scheduler is read again. */
    private readonly heartbeatMS = 30000;

    private readonly intervalNames: { [cron: string]: string } = {};

    constructor(
        private schedulerS: SchedulerS,
        private dataProviderS: DataProviderS,
        private constantsCS: ConstantsCS,
        private zone: NgZone,
        private cd: ChangeDetectorRef,
    ) {
        for (const item of this.dataProviderS.getSchedulerIntervals()) this.intervalNames[item.id] = item.name;
    }

    ngOnChanges(changes: SimpleChanges): void {
        if (changes.visible) {
            if (this.visible) this.start();
            else {
                // Nothing of this scheduler stays behind : the dialog opens next for another one, and what is
                // shown until its own data arrives must not be the countdown of the previous one.
                this.stop();
                this.reset();
            }
            return;
        }
        if (!this.visible) return;

        if (changes.schedulerId) {
            // Another scheduler : nothing of the previous one may stay on screen while its own data loads.
            this.reset();
            this.load();
        } else if (changes.intervals) this.loadSoon();
        else this.render(); // "active" / "unsaved" only change the wording.
    }

    ngOnDestroy(): void {
        this.stop();
    }

    // ────────────────────────────── life cycle ──────────────────────────────

    private start() {
        this.stop();
        this.reset();
        this.load();
        this.zone.runOutsideAngular(() => this.scheduleTick());
    }

    private stop() {
        clearTimeout(this.timer);
        clearTimeout(this.loadTimer);
        this.timer = null;
        this.loadTimer = null;
        this.loadToken++; // an answer still on its way belongs to a panel which is no longer shown.
        this.loading = false;
    }

    private reset() {
        this.info = null;
        this.cards = [];
        this.recent = [];
        this.inProgress = [];
        this.hero = { state: 'noInterval' };
        this.errorMessage = null;
        this.showAllRecent = false;
    }

    /** Ticks on the second of the server clock, so the countdown and the list change together with it. */
    private scheduleTick() {
        const untilNextSecond = 1000 - (this.now() % 1000);
        this.timer = setTimeout(() => {
            this.tick();
            if (this.timer !== null) this.scheduleTick();
        }, untilNextSecond + 10);
    }

    private now(): number {
        return Date.now() + this.clockOffset;
    }

    private tick() {
        const passed = this.dropPassedRuns();
        // A run just started : its record and the next times are worth a request, but not one per second.
        if (passed) this.nextLoadAt = Math.min(this.nextLoadAt, Math.max(this.lastLoadAt + this.minLoadSpacingMS, Date.now() + this.afterRunMS));
        if (!this.loading && this.nextLoadAt && Date.now() >= this.nextLoadAt) this.load();
        this.render();
    }

    // ────────────────────────────── loading ──────────────────────────────

    /** An interval was added, edited or removed : wait a moment, several changes often come together. */
    private loadSoon() {
        clearTimeout(this.loadTimer);
        this.loadTimer = setTimeout(() => this.load(), 250);
    }

    refresh() {
        this.load();
    }

    private async load() {
        if (!this.visible) return;
        const token = ++this.loadToken;
        this.loading = true;
        this.paint();

        try {
            const response = (await this.schedulerS.runInfo({
                schedulerId: this.schedulerId || undefined,
                intervals: (this.intervals || []).map(interval => ({
                    timeInterval: interval.timeInterval,
                    customInterval: interval.customInterval,
                    timeZone: interval.timeZone,
                    active: interval.active,
                })),
                count: this.askRuns,
            })).data;
            if (token !== this.loadToken) return;

            this.clockOffset = response.serverTime - Date.now();
            this.info = response;
            this.errorMessage = null;
            this.buildCards(response.intervals || []);
        } catch (e) {
            if (token !== this.loadToken) return;
            this.errorMessage = e?.error?.errors?.[0]?.message || 'The schedule could not be read from the server.';
        } finally {
            if (token === this.loadToken) {
                this.loading = false;
                this.lastLoadAt = Date.now();
                this.nextLoadAt = this.lastLoadAt + (this.info?.inProgress?.length ? this.inProgressPollMS : this.heartbeatMS);
                this.render();
            }
        }
    }

    // ────────────────────────────── view model ──────────────────────────────

    private labelOf(timeInterval: string): string {
        if (timeInterval === ESchedulerInterval.CUSTOM) return 'Custom';
        return this.intervalNames[timeInterval] ? `Every ${this.intervalNames[timeInterval]}` : timeInterval;
    }

    private buildCards(answers: ISchedulerIntervalRuns[]) {
        const now = this.now();
        this.cards = answers.map((answer, i) => {
            const interval = this.intervals?.[i];
            const offset = zoneOffsetMinutes(now, answer.timeZone);
            return {
                index: i + 1,
                label: this.labelOf(interval?.timeInterval || answer.cron),
                cron: answer.cron,
                isCustom: interval?.timeInterval === ESchedulerInterval.CUSTOM,
                timeZone: answer.timeZone,
                offset: offsetLabel(offset),
                active: answer.active,
                valid: answer.valid,
                error: answer.error,
                cadence: cadenceOf(answer.nextRuns),
                pending: [...(answer.nextRuns || [])],
                rows: [],
            };
        });
    }

    /** Takes the runs which are behind "now" off every interval. True when one of them belonged to a run that counts. */
    private dropPassedRuns(): boolean {
        const now = this.now();
        let passed = false;
        for (const card of this.cards) {
            while (card.pending.length && card.pending[0] <= now) {
                card.pending.shift();
                if (card.active && this.active) passed = true;
            }
        }
        return passed;
    }

    /** Rebuilds what the template binds and paints it. Called once per tick and after every answer. */
    private render() {
        const now = this.now();
        this.dropPassedRuns();

        // The run the countdown counts to : the soonest one of an interval which is switched on.
        let nextAt = 0;
        let nextCard: IIntervalCard = null;
        for (const card of this.cards) {
            if (!card.valid || !card.active || !card.pending.length) continue;
            if (!nextAt || card.pending[0] < nextAt) {
                nextAt = card.pending[0];
                nextCard = card;
            }
        }

        for (const card of this.cards) {
            const isOtherZone = this.isOtherZone(now, card.timeZone);
            card.rows = card.pending.slice(0, this.showRuns).map(at => ({
                at,
                ...this.dayAndTime(at, now),
                zoneTime: isOtherZone ? timeInZone(at, card.timeZone) : '',
                relative: relativeFromNow(at - now),
                isNext: card === nextCard && at === nextAt,
            }));
        }

        this.hero = this.buildHero(now, nextAt, nextCard);
        this.recent = (this.info?.recentRuns || []).map(run => ({
            startedAt: run.startedAt,
            ...this.dayAndTime(run.startedAt, now),
            ago: agoFromNow(now - run.startedAt),
            duration: runDuration(run.durationMS),
            success: run.success,
            errorMessage: run.errorMessage,
            label: run.cron ? this.labelOf(run.cron) : '',
            server: this.serverOf(run.serverName, run.server),
            where: this.whereOf(run),
        }));
        this.inProgress = (this.info?.inProgress || []).map(run => ({
            startedAt: run.startedAt,
            time: this.dayAndTime(run.startedAt, now).time,
            elapsed: elapsedClock(now - run.startedAt),
            label: run.cron ? this.labelOf(run.cron) : '',
            server: this.serverOf(run.serverName, run.server),
            where: this.whereOf(run),
        }));

        this.paint();
    }

    /**
     * Where a run of a scheduler of every server ran : its server, and its runner when it runs in every runner
     * ("server-b · runner 3 of 8"). Nothing for a scheduler of one server : its server is in the tooltip.
     */
    private whereOf(run: ISchedulerRun | ISchedulerRunInProgress): string {
        if (!run.runOn || run.runOn === ESchedulerRunOn.ONE_SERVER) return '';
        const server = run.serverName || run.serverId || '';
        if (run.runnerIndex === undefined || run.runnerIndex === null) return server;
        return `${server} · runner ${run.runnerIndex + 1} of ${run.runners}`;
    }

    /** Where the scheduler runs now, in words : its server, or the servers which run a scheduler of every server. */
    get runningOnText(): string {
        const servers = this.info?.runningOnServers;
        if (servers?.length) return servers.length === 1 ? servers[0].serverName : `every server (${servers.length})`;
        return this.info?.runningOn?.serverName || 'a server';
    }

    /** The servers which run the scheduler, with their ids and addresses. */
    get runningOnTip(): string {
        const servers = this.info?.runningOnServers;
        if (servers?.length) {
            const each = this.info.runOn === ESchedulerRunOn.EVERY_RUNNER ? 'once in each runner of each' : 'once on each';
            const said = servers.map(server => `${server.serverName} (${server.serverId}${server.address ? ' · ' + server.address : ''})`);
            return `Every server runs it at each moment, ${each} : ${said.join(', ')}.`;
        }
        const on = this.info?.runningOn;
        if (!on) return 'A server holds this scheduler and fires its intervals.';
        return `Server ${on.serverId}${on.address ? ' (' + on.address + ')' : ''} holds this scheduler and fires its intervals.`;
    }

    /** No server runs it yet : for a scheduler of every server, every server starts it ; else one server takes it. */
    get waitingTip(): string {
        if (this.info?.runOn && this.info.runOn !== ESchedulerRunOn.ONE_SERVER) {
            return 'No server runs this scheduler yet. Every server starts it within a few seconds of a save.';
        }
        return 'No server holds this scheduler yet. The servers share the schedulers : one takes it within a few seconds of a save, and within twenty seconds when its server went away.';
    }

    /** The server a run ran on, as a person reads it : its name, and its address. */
    private serverOf(name: string, address: string): string {
        if (name && address) return `${name} (${address})`;
        return name || address || '';
    }

    /**
     * Inside the Angular zone a change detection is on its way and only needs to know about this panel. Outside
     * of it (the timer, and an answer to a request the timer sent) nothing is, so the panel checks itself.
     */
    private paint() {
        if (NgZone.isInAngularZone()) this.cd.markForCheck();
        else this.cd.detectChanges();
    }

    private buildHero(now: number, nextAt: number, nextCard: IIntervalCard): IHero {
        if (!this.cards.length) return { state: 'noInterval' };
        if (!nextCard) return { state: this.cards.some(card => card.active) ? 'invalid' : 'allOff' };

        // How far the wait has got : from the run before this one, which is one step of the interval back.
        const step = nextCard.pending.length > 1 ? nextCard.pending[1] - nextCard.pending[0] : 0;
        const progress = step > 0 ? Math.min(100, Math.max(0, (1 - (nextAt - now) / step) * 100)) : 0;

        return {
            state: this.active ? 'counting' : 'switchedOff',
            at: nextAt,
            parts: countdownParts(nextAt - now),
            ...this.dayAndTime(nextAt, now),
            zoneTime: this.isOtherZone(now, nextCard.timeZone) ? timeInZone(nextAt, nextCard.timeZone) : '',
            timeZone: nextCard.timeZone,
            cardIndex: nextCard.index,
            label: nextCard.label,
            progress,
        };
    }

    /** The clock of this time zone reads differently from the clock of the browser. */
    private isOtherZone(now: number, timeZone: string): boolean {
        const offset = zoneOffsetMinutes(now, timeZone);
        return offset !== null && offset !== -new Date(now).getTimezoneOffset();
    }

    /** "Today" / "Tomorrow" / "Yesterday" / "Sat, 04-10-2026" and the time, on the clock of the browser. */
    private dayAndTime(at: number, now: number): { day: string, time: string } {
        const when = moment(at);
        const days = moment(at).startOf('day').diff(moment(now).startOf('day'), 'days');
        let day = `${when.format('ddd')}, ${when.format(this.constantsCS.DATE_FORMAT_USER)}`;
        if (days === 0) day = 'Today';
        else if (days === 1) day = 'Tomorrow';
        else if (days === -1) day = 'Yesterday';
        return {
            day,
            time: when.format('hh:mm:ss A'),
        };
    }

    // ────────────────────────────── template helpers ──────────────────────────────

    get recentRows(): IRecentRow[] {
        return this.showAllRecent ? this.recent : this.recent.slice(0, this.showRecent);
    }

    get failedCount(): number {
        return this.recent.filter(run => !run.success).length;
    }

    toggleRecent() {
        this.showAllRecent = !this.showAllRecent;
    }

    cardTrackBy(index: number, card: IIntervalCard) {
        return card.index;
    }

    rowTrackBy(index: number, row: { at?: number, startedAt?: number }) {
        return row.at || row.startedAt;
    }
}
