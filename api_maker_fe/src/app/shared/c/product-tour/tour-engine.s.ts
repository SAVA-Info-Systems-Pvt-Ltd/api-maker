import { Injectable, OnDestroy } from '@angular/core';
import { NavigationEnd, Router } from '@angular/router';
import { Subject, Subscription } from 'rxjs';
import { AuthCS } from '../../../../../common/app/services/auth-c.s';
import { EventCenterCS } from '../../../../../common/app/services/event-center-c.s';
import { IPanelCall, PanelCallsCS } from '../../../../../common/app/services/panel-calls-c.s';
import { EUserType } from '../../../enums/shared/EUserType';
import { IUser } from '../../../interfaces/shared/models/IUser';
import { DASH_PAGES, dashSectionOf, IDashPage, pageOfUrl, visiblePages, supabaseShown } from '../../../modules/dashboard/am-welcome/page-registry';
import { dashBandNameOf } from '../../../modules/dashboard/am-welcome/dash-bands';
import { ProductTourS } from '../../../services/models/product-tour.s';
import { AuthS } from '../../../services/utils/auth.s';
import { TourStateS } from '../../../services/utils/product-tour.s';
import { ROOT_MENUS } from '../header/header-menus';
import { PANEL_GUIDES } from './guides/index';
import { PANEL_PATHS, PANEL_SECTIONS } from './content/index';
import {
    allSteps,
    callPattern,
    earnedByFacts,
    factHolds,
    factOf,
    factSays,
    instanceForTourData,
    isDone,
    isLookOnly,
    isSamplePick,
    isTourPick,
    ITourSuggestion,
    nextStep,
    onPageOf,
    opensInstead,
    ownTableKeys,
    pickOf,
    progressOf,
    routeOf,
    searchSteps,
    sectionOf,
    sectionsFor,
    startsAgainHeld,
    stepAfter,
    stepFor,
    stepsOfPage,
    suggestion,
    tableKey,
    tableWithRelation,
    TOUR_RELATION_TABLE,
    TOUR_TABLE,
    tourTable,
    wayLines,
    wayOf,
    withInstead,
    withPick,
} from './tour-logic';
import { ITourFacts, ITourGuide, ITourPath, ITourPerson, ITourPick, ITourSection, ITourStep, ITourWay, ITourWayPage, TTourMark } from './tour-types';
import { ITourVideo, TOUR_VIDEOS } from './tour-videos';

/** The step on screen, for this tab : a reload of the page brings the coach back. */
export const RUNNING_STEP = 'am-tour-running-step';
/** The step on screen runs its other way : a reload keeps it there. */
export const RUNNING_INSTEAD = 'am-tour-running-instead';
/** The tables the person designed in the tour, in this tab : a step may write on them. Every other own table is read only. */
export const MADE_TABLES = 'am-tour-made-tables';

/** How often the facts are read again while a step waits for one. */
const FACTS_EVERY_MS = 6000;
/** A moment after a change, so what the panel saved is there. */
const AFTER_A_WRITE_MS = 700;
/** The dashboards : the boxes of every page are there. */
const ADMIN_HOME = '/dashboard/welcome';
const ROOT_HOME = '/dashboard/root';

/** A step on screen, in the coach. */
export interface ITourRun {
    /** The step as this server words it. */
    step: ITourStep;
    /** The step as it is written : what starts it again with another pick. */
    raw: ITourStep;
    /** The line of `doIt` the person is at. */
    line: number;
    /** The step can only be looked at : it would change the person's own table. */
    lookOnly: boolean;
    /** The step ticked : the coach says so, then offers the next one. */
    done: boolean;
    /** Why it ticked, when the account already holds it. */
    why?: string;
    /** The pick has no relation : the table this step can use instead, when there is one. */
    relationTable?: ITourPick;
    /** The pick has no relation, and no sample table has one. */
    noRelation?: boolean;
    /** The step can only be looked at on the pick : the table of the tour data it can write on instead. */
    writeTable?: ITourPick;
    /** The step has no table to do it on, and the account has no tour data yet : the coach offers to add it. */
    wantsTourData?: boolean;
    /** The step to go back to once this one is done : the one which sent the person to add tour data. */
    returnTo?: ITourStep;
    /** The account held the fact of the step when it started : its card answers it (keep, or remove), the tour does not. */
    factHeld?: boolean;
    /** The table this step runs on, when it is not the pick. */
    table?: ITourPick;
    /** The person is not on the page of the step yet : the dashboard and the box which lead there. */
    way?: ITourWay;
    /** The step runs its other way (`instead` of the step). */
    instead?: boolean;
    /** The tables of the person's own when the step which makes a table started : what it made is the rest. */
    ownBefore?: string[];
}

/** The step which adds tour data. */
export const TOUR_DATA_STEP = 'tour-data';
/** The step which makes a table : the table it makes becomes the pick. */
export const MAKE_TABLE_STEP = 'make-table';

/**
 * The tour once it is loaded : the sections this person sees, what is true of the account, the step which runs, and how
 * a step finishes. The components only draw this.
 */
@Injectable()
export class TourEngineS implements OnDestroy {
    sections: ITourSection[] = [];
    paths: ITourPath[] = PANEL_PATHS;
    facts?: ITourFacts;
    pick?: ITourPick;
    /** The tables a person can pick : kept, a dropdown given new objects at every drawing loses its clicks. */
    tables: { label: string; value: ITourPick; sample: boolean }[] = [];
    loading = false;

    /** What shows. */
    asking = false;
    dialogOpen = false;
    /** The step the dialog opens on. */
    focusStep?: string;
    run?: ITourRun;
    explaining = false;
    finished?: ITourSection;

    /** Something changed : the parts draw again. */
    changed = new Subject<void>();

    private person: ITourPerson = {
        root: false,
        pages: [],
    };

    private pageLabels = DASH_PAGES.map((page) => page.label);
    private pages: IDashPage[] = [];
    /** The boxes of the dashboard of this person, and the way to the page of each step : kept, the dialog asks at every drawing. */
    private wayPages: ITourWayPage[] = [];
    private ways = new Map<string, ITourWay | null>();
    private videos = new Map<string, ITourVideo>(TOUR_VIDEOS.map((video) => [video.slug, video]));
    private subscriptions: Subscription[] = [];
    private factsTimer?: ReturnType<typeof setInterval>;
    private writeTimer?: ReturnType<typeof setTimeout>;
    /** The tables a step just made, being noted : the next step waits for it. */
    private noting?: Promise<void>;

    constructor(
        public tourS: TourStateS,
        private productTourS: ProductTourS,
        private router: Router,
        private authCS: AuthCS<IUser>,
        private authS: AuthS,
        private calls: PanelCallsCS,
        private eventCenterCS: EventCenterCS,
    ) {
        this.readPerson();
        this.subscriptions.push(
            this.router.events.subscribe((event) => {
                if (event instanceof NavigationEnd) this.onNavigation();
            }),
            this.calls.called.subscribe((call) => this.onCall(call)),
            this.eventCenterCS.localClients.subscribe((clients) => this.onLocalClients(clients.length > 0)),
        );
    }

    ngOnDestroy(): void {
        this.subscriptions.forEach((subscription) => subscription.unsubscribe());
        this.stopWatching();
    }

    // ---- What is there ----

    /** The sections and pages of this person : the settings which decide them can arrive after the panel started. */
    private readPerson(): void {
        const userType = this.authCS.gUser?.userType;
        this.pages = visiblePages({
            extensions: !!this.authS.backendSettings?.extensions,
            userType,
            supabase: supabaseShown(this.authS.backendSettings, this.authCS.getUserPath()),
        });
        const person = {
            root: userType === EUserType.ROOT,
            pages: this.pages.map((page) => page.label),
            container: !!this.authS.backendSettings?.selfUpdateRefusal,
        };
        // A dialog on screen holds the section it shows : the sections change only when the person does.
        const same = person.root === this.person.root && person.container === this.person.container && person.pages.join() === this.person.pages.join();
        if (this.sections.length && same) return;
        this.person = person;
        this.sections = sectionsFor(PANEL_SECTIONS, this.person, this.pageLabels);
        this.wayPages = this.boxesOf(person.root);
        this.ways.clear();
    }

    /**
     * The boxes of the dashboard : the root user has its own dashboard, with the pages of its menus. A box of an admin
     * names its column of the dashboard, the menu of the top bar of the same name (Development…).
     */
    private boxesOf(root: boolean): ITourWayPage[] {
        const boxes = root
            ? ROOT_MENUS.reduce((all, menu) => all.concat([...menu.tiles, ...menu.more].map((page) => ({
                label: page.label,
                menu: menu.key,
                route: page.route,
            }))), <ITourWayPage[]>[])
            : this.pages.map((page) => ({
                label: page.label,
                menu: dashBandNameOf(page) ?? dashSectionOf(page),
                route: page.route,
            }));
        return boxes.filter((box) => !!box.route);
    }

    private get home(): string {
        return this.person.root ? ROOT_HOME : ADMIN_HOME;
    }

    /** What the server says of the account. */
    private readFacts(facts: ITourFacts | undefined): void {
        // A server Launchpad started words some steps its own way, and opens other pages.
        this.ways.clear();
        this.facts = {
            ...facts,
            localClient: this.facts?.localClient,
        };
        this.tables = (this.facts.tables || []).map((table) => ({
            label: `${table.table} · ${table.database}`,
            value: {
                instance: table.instance,
                database: table.database,
                table: table.table,
            },
            sample: table.sample,
        }));
    }

    /** Reads the state and the facts, and earns what the account already holds. */
    async refresh(): Promise<void> {
        this.readPerson();
        try {
            const answer = await this.productTourS.state(true);
            const state = answer.data?.productTour;
            if (state) this.tourS.state = state;
            this.readFacts(answer.data?.facts);
        } catch (e) {
            console.log(e);
        }
        this.pick = pickOf(this.facts, this.tourS.state);
        await this.earn();
        this.changed.next();
    }

    private async earn(): Promise<void> {
        const earned = earnedByFacts(allSteps(this.sections), this.facts, this.tourS.state);
        if (earned.length) await this.mark(earned, 'DONE');
    }

    /** Saves marks of steps, with how far the person is now. */
    private async mark(steps: ITourStep[], mark: TTourMark, current?: string | null): Promise<void> {
        const marks: { [id: string]: TTourMark } = {};
        steps.forEach((step) => (marks[step.id] = mark));
        const state = {
            ...this.tourS.state,
            steps: {
                ...this.tourS.state.steps,
                ...marks,
            },
        };
        const changes: any = {
            steps: marks,
            percent: this.ringOf(state),
        };
        if (current !== undefined) changes.current = current;
        await this.tourS.save(changes);
    }

    /** How far the ring says the person is : the small circle first, then the whole tour. */
    private ringOf(state = this.tourS.state): number {
        const first = this.sections[0]?.steps || [];
        const small = progressOf(first, state);
        return small.done < small.total ? small.percent : progressOf(allSteps(this.sections), state).percent;
    }

    get path(): ITourPath | undefined {
        return this.paths.find((path) => path.id === this.tourS.state.goal);
    }

    /** The step the tour suggests next. */
    get next(): ITourStep | undefined {
        return nextStep(this.sections, this.tourS.state, this.path);
    }

    /** What this account would gain most from, read from what it has. */
    get suggested(): ITourSuggestion | undefined {
        return suggestion(this.sections, this.facts, this.tourS.state);
    }

    /** The page on screen, when it is one of the registry. */
    get page(): IDashPage | undefined {
        return pageOfUrl(this.router.url, this.pages);
    }

    /** The steps about the page on screen. */
    get pageSteps(): ITourStep[] {
        return stepsOfPage(this.sections, this.page?.label);
    }

    /** The hand-written guide of the page on screen. */
    get guide(): ITourGuide | undefined {
        const path = this.router.url.split(/[?#]/)[0];
        return PANEL_GUIDES.find((guide) => path.startsWith(guide.route));
    }

    search(query: string): ITourStep[] {
        return searchSteps(this.sections, query);
    }

    /** A step as this server words it, with the values of the pick : on its other way when `instead` says so. */
    shown(step: ITourStep, instead = false): ITourStep {
        const formed = stepFor(step, this.facts);
        const made = instead ? withInstead(formed) : formed;
        return {
            ...made,
            what: withPick(made.what, this.pick),
            doIt: made.doIt.map((line) => withPick(line, this.pick)),
            lookOnly: made.lookOnly ? withPick(made.lookOnly, this.pick) : undefined,
        };
    }

    /** The way to the page of a step, from the dashboard : the dialog shows it. */
    wayTo(step: ITourStep): ITourWay | undefined {
        if (!this.ways.has(step.id)) this.ways.set(step.id, wayOf(stepFor(step, this.facts).route, this.wayPages, this.home) || null);
        return this.ways.get(step.id) || undefined;
    }

    /** The lines of the way of the step on screen, and the one the person is at. */
    get wayNow(): { lines: string[]; at: number; onHome: boolean } | undefined {
        const way = this.run?.way;
        if (!way) return undefined;
        const onHome = onPageOf(this.router.url, this.home);
        return {
            ...wayLines(way, onHome),
            onHome,
        };
    }

    videoOf(slug: string): ITourVideo | undefined {
        return this.videos.get(slug);
    }

    /** Why a step ticked itself, when it did. */
    whyDone(step: ITourStep): string {
        const fact = factOf(step);
        if (!fact || !isDone(step, this.tourS.state) || !factHolds(fact, this.facts)) return '';
        return factSays(fact, this.facts, this.pick);
    }

    /** The pick is the sample table. */
    get pickIsSample(): boolean {
        return isSamplePick(this.pick, this.facts);
    }

    /** The pick is a table of the tour data. */
    get pickIsTour(): boolean {
        return isTourPick(this.pick, this.facts);
    }

    // ---- The answers of the person ----

    /** The first question : asked once. */
    async ask(): Promise<void> {
        this.asking = true;
        this.changed.next();
    }

    /** `start` opens the first step, `later` leaves the tour on, `off` switches it off. */
    async answer(what: 'start' | 'later' | 'off'): Promise<void> {
        this.asking = false;
        this.changed.next();
        await this.tourS.save(what === 'off'
            ? {
                ask: false,
                off: true,
            }
            : { ask: false });
        if (what !== 'start') return;
        await this.refresh();
        const first = this.next;
        if (first) await this.start(first);
    }

    async openDialog(stepId?: string): Promise<void> {
        this.focusStep = stepId;
        this.dialogOpen = true;
        this.changed.next();
        this.loading = true;
        await this.refresh();
        this.loading = false;
        this.changed.next();
    }

    closeDialog(): void {
        this.dialogOpen = false;
        this.focusStep = undefined;
        this.changed.next();
    }

    async setOff(off: boolean): Promise<void> {
        await this.tourS.save({ off });
        this.changed.next();
    }

    async setGoal(id: string | null): Promise<void> {
        await this.tourS.save({ goal: id });
        this.changed.next();
    }

    async setPick(pick: ITourPick): Promise<void> {
        this.pick = pick;
        await this.tourS.save({ pick });
        // The step starts again on the new table, on the way the person is on. A way which only reads rows of the person
        // is chosen again for the new table : a table of the person never takes a row because the last one did.
        if (this.run) await this.start(this.run.raw, true, undefined, this.run.raw.instead?.ownRows ? undefined : this.run.instead);
        this.changed.next();
    }

    /** The person closed a suggestion : it does not show again, the next one that holds does. */
    async dismiss(suggested: ITourSuggestion): Promise<void> {
        await this.tourS.save({ dismissed: { [suggested.id]: true } });
        this.changed.next();
    }

    async skip(step: ITourStep): Promise<void> {
        await this.mark([step], 'SKIPPED');
        this.changed.next();
    }

    /**
     * Starts some steps again : a section, a goal, or the whole tour. Their ticks go. The account keeps what the person
     * made. What the account holds does not tick them back : each ticks once the person does it. Then the first one
     * opens, unless `opensFirst` is false.
     */
    async startAgain(steps: ITourStep[], opensFirst = true): Promise<void> {
        if (!steps.length) return;
        if (this.run && steps.some((step) => step.id === this.run?.raw.id)) this.stop();
        this.finished = undefined;
        const current = this.tourS.state.current;
        await this.mark(steps, 'OPEN', steps.some((step) => step.id === current) ? null : undefined);
        this.changed.next();
        if (opensFirst) await this.start(steps[0]);
    }

    /** The whole tour again, from its first step : the tour is switched on too. */
    async startAllAgain(): Promise<void> {
        if (this.tourS.state.off) await this.tourS.save({ off: false });
        await this.startAgain(allSteps(this.sections));
    }

    /** The step on screen is skipped : the tour goes on as after a step done, to the step which sent the person, else the next one. */
    async skipRun(): Promise<void> {
        const run = this.run;
        if (!run) return;
        run.done = true;
        this.remember();
        this.stopWatching();
        const after = stepAfter(run.step.id, this.sections);
        await this.mark([run.raw], 'SKIPPED', run.returnTo ? run.returnTo.id : after?.id ?? null);
        await this.goOn();
    }

    // ---- A step on screen ----

    /** A reload of the page : the step goes on where the person is. */
    async resume(id: string): Promise<void> {
        await this.refresh();
        const step = allSteps(this.sections).find((one) => one.id === id);
        if (step) await this.start(step, false, undefined, this.readTab(RUNNING_INSTEAD) === id);
    }

    /**
     * Starts a step : the dialog closes and the coach shows it. Another page is not opened for the person : the coach marks
     * the dashboard and the box of the page, and the step goes on once the person is there. `instead` : on its other way.
     * Unsaid, a step which offers to only read opens that way on a table holding rows of the person.
     */
    async start(step: ITourStep, opensPage = true, returnTo?: ITourStep, instead?: boolean): Promise<void> {
        const onInstead = !!step.instead && (instead ?? opensInstead(step, this.pick, this.facts, this.made()));
        const made = this.shown(step, onInstead);
        if (opensPage) this.closeDialog();
        this.finished = undefined;
        const relation = made.needsRelation ? tableWithRelation(this.pick, this.facts) : undefined;
        const lacksRelation = !!made.needsRelation && relation?.table !== this.pick?.table;
        const lookOnly = isLookOnly(made, this.pick, this.facts);
        // A step which would only be looked at writes on the tour data instead, when there is some : on the orders when
        // it needs a relation.
        const writeTable = lookOnly && !lacksRelation ? tourTable(this.facts, made.needsRelation ? TOUR_RELATION_TABLE : TOUR_TABLE) : undefined;
        // Nothing to do it on : the tour data would give it a table, for a person with a database of its own.
        const tableless = (lacksRelation && !isTourPick(relation, this.facts)) || (!made.needsRelation && lookOnly);
        const wantsTourData = tableless && !writeTable && !!instanceForTourData(this.facts) && step.id !== TOUR_DATA_STEP;
        const route = routeOf(made, this.pick, this.facts, this.authCS.gUser?._id);
        // A page without a box is opened by the tour, as before.
        const way = route && !onPageOf(this.router.url, route) ? wayOf(route, this.wayPages, this.home) : undefined;
        this.run = {
            step: made,
            raw: step,
            line: 0,
            lookOnly,
            done: false,
            relationTable: lacksRelation ? relation : undefined,
            noRelation: !!made.needsRelation && !relation,
            writeTable,
            wantsTourData,
            returnTo,
            // Tour data there already : the card shows where, to keep it or to remove it. A step done again whose fact
            // holds already : the person walks its lines, else it would tick at once.
            factHeld: step.id === TOUR_DATA_STEP ? factHolds('tourData', this.facts) : startsAgainHeld(step, this.facts, this.tourS.state),
            way,
            instead: onInstead,
            // Only from facts the server gave : else a table of before would look made, and take rows.
            ownBefore: step.id === MAKE_TABLE_STEP && this.facts?.tables ? ownTableKeys(this.facts) : undefined,
        };
        this.watch();
        this.remember(step.id, onInstead);
        this.changed.next();
        this.tourS.save({ current: step.id }).then();
        // On the page already, the address picks the table of the step there.
        if (opensPage && route && !way) await this.router.navigateByUrl(route);
        this.onNavigation();
        this.checkFact();
    }

    /** The step needs a relation : it runs on a table which has one, of the tour data or of the sample, for this step only. */
    async useRelationTable(): Promise<void> {
        await this.useTable(this.run?.relationTable);
    }

    /** The step writes : it runs on a table of the tour data rather than the person's own, for this step only. */
    async useWriteTable(): Promise<void> {
        await this.useTable(this.run?.writeTable);
    }

    /** The step runs on another table than the pick, for this step only. */
    private async useTable(table: ITourPick | undefined): Promise<void> {
        if (!table || !this.run) return;
        this.run.relationTable = undefined;
        this.run.writeTable = undefined;
        this.run.wantsTourData = false;
        this.run.lookOnly = false;
        this.run.table = table;
        const route = routeOf(this.run.step, table, this.facts, this.authCS.gUser?._id);
        // On the way there, the box leads to the page with this table.
        if (route && this.run.way) this.run.way.route = route;
        else if (route) await this.router.navigateByUrl(route);
        this.changed.next();
    }

    /**
     * The person switched the step on screen to its other way, or back : the lines start over, on the page of that way.
     * Nothing is saved for it but in this tab.
     */
    async useInstead(on: boolean): Promise<void> {
        const run = this.run;
        if (!run || run.done || !run.raw.instead || !!run.instead === on) return;
        const step = this.shown(run.raw, on);
        run.step = step;
        run.instead = on;
        run.line = 0;
        this.remember(run.raw.id, on);
        const route = routeOf(step, run.table || this.pick, this.facts, this.authCS.gUser?._id);
        if (route && run.way) {
            // On the way to the page : the box leads to the page of this way.
            run.way = wayOf(route, this.wayPages, this.home) || run.way;
            run.way.route = route;
        } else if (route) {
            // On the page already : only an address which picks something there (an API, a table) opens again, so
            // what the person chose on the page stays.
            const [path, query] = route.split('?');
            if (query || !this.router.url.split(/[?#]/)[0].startsWith(path)) await this.router.navigateByUrl(route);
        }
        this.changed.next();
        this.checkFact();
    }

    /** What this tab keeps under a key : nothing when the browser keeps nothing. */
    private readTab(key: string): string | null {
        try {
            return sessionStorage.getItem(key);
        } catch (e) {
            return null;
        }
    }

    private writeTab(key: string, value: string | null): void {
        try {
            if (value === null) sessionStorage.removeItem(key);
            else sessionStorage.setItem(key, value);
        } catch (e) {
            console.log(e);
        }
    }

    /** The tables the person designed in the tour, in this tab. */
    private made(): string[] {
        return (this.readTab(MADE_TABLES) || '').split('\n').filter(Boolean);
    }

    /**
     * The step which makes a table is done : the table it made becomes the pick, so the next steps run on it. A table
     * designed the first way takes rows. Tables given their schema the other way hold rows of the person : read only.
     */
    private async noteMadeTables(run: ITourRun): Promise<void> {
        try {
            const answer = await this.productTourS.state(true);
            this.readFacts(answer.data?.facts);
        } catch (e) {
            console.log(e);
            return;
        }
        const fresh = ownTableKeys(this.facts).filter((key) => !run.ownBefore?.includes(key));
        if (!fresh.length) return;
        if (!run.instead) this.writeTab(MADE_TABLES, [...this.made(), ...fresh].join('\n'));
        const table = (this.facts?.tables || []).find((one) => tableKey(one) === fresh[0]);
        if (!table) return;
        this.pick = {
            instance: table.instance,
            database: table.database,
            table: table.table,
        };
        await this.tourS.save({ pick: this.pick });
        this.changed.next();
    }

    /** Notes the step on screen in this tab, and its way, or that none is. */
    private remember(id?: string, instead = false): void {
        this.writeTab(RUNNING_STEP, id || null);
        this.writeTab(RUNNING_INSTEAD, id && instead ? id : null);
    }

    /** Closes the coach : the step stays where it was. */
    stop(): void {
        this.run = undefined;
        this.remember();
        this.stopWatching();
        this.changed.next();
    }

    /** The person pressed Next : the next line, and past the last one the step is done. */
    async nextLine(): Promise<void> {
        const run = this.run;
        if (!run) return;
        if (run.line < run.step.doIt.length - 1) {
            run.line++;
            this.changed.next();
            return;
        }
        await this.finish();
    }

    backLine(): void {
        if (!this.run || this.run.line === 0) return;
        this.run.line--;
        this.changed.next();
    }

    /** A line the person did, by clicking its control : the ring moves on. */
    lineDone(line: number): void {
        if (!this.run || line < this.run.line || this.run.line >= this.run.step.doIt.length - 1) return;
        this.run.line = line + 1;
        this.changed.next();
    }

    /** The step ticked : by itself, or by Mark done. */
    async finish(why?: string): Promise<void> {
        const run = this.run;
        if (!run || run.done) return;
        run.done = true;
        run.why = why;
        this.remember();
        this.stopWatching();
        this.changed.next();
        if (run.ownBefore) {
            this.noting = this.noteMadeTables(run);
            await this.noting;
        }
        const after = stepAfter(run.step.id, this.sections);
        await this.mark([run.step], 'DONE', after?.id ?? null);
        this.changed.next();
    }

    /** After the step : the step which sent the person here, else the next one of the section, or the finish card of the section. */
    async goOn(): Promise<void> {
        const run = this.run;
        if (!run) return;
        // The table the step made becomes the pick first : the next step runs on it.
        await this.noting;
        if (run.returnTo) {
            // The person added tour data for that step : it runs on it now.
            const back = run.returnTo;
            await this.start(back);
            if (this.run?.raw === back && isTourPick(this.run.relationTable, this.facts)) await this.useRelationTable();
            else if (this.run?.raw === back && this.run.writeTable) await this.useWriteTable();
            return;
        }
        const after = stepAfter(run.step.id, this.sections);
        if (after) {
            await this.start(after);
            return;
        }
        this.run = undefined;
        this.finished = sectionOf(run.step.id, this.sections);
        this.changed.next();
    }

    closeFinish(): void {
        this.finished = undefined;
        this.changed.next();
    }

    /** The step of the shown step's section, for the coach : "2 of 5". */
    get runSection(): ITourSection | undefined {
        return sectionOf(this.run?.step.id, this.sections);
    }

    /** The clean start card changed the account. */
    async sampleChanged(): Promise<void> {
        await this.refresh();
        const fact = this.run && !this.run.done ? factOf(this.run.step) : undefined;
        if (fact && factHolds(fact, this.facts)) await this.finish(factSays(fact, this.facts, this.pick));
    }

    /** The tour data card added or removed tour data : the tables and the pick follow, and its step ticks once there is some. */
    async tourDataChanged(why?: string): Promise<void> {
        await this.refresh();
        const run = this.run;
        if (!run || run.done || run.step.id !== TOUR_DATA_STEP) return;
        // Tour data made by the card ticks the step ; tour data removed leaves the card to make it anew.
        if (why && factHolds('tourData', this.facts)) {
            await this.finish(why);
            return;
        }
        run.factHeld = false;
        this.changed.next();
    }

    /** Adds tour data on the way of a step which needs it : the step comes back once the tour data is there. */
    async addTourDataFor(): Promise<void> {
        const step = allSteps(this.sections).find((one) => one.id === TOUR_DATA_STEP);
        const back = this.run?.raw;
        if (step) await this.start(step, true, back && back.id !== TOUR_DATA_STEP ? back : undefined);
    }

    /** Explain mode : on a page, and over the coach. */
    explain(on = true): void {
        this.explaining = on;
        if (on) this.dialogOpen = false;
        this.changed.next();
    }

    /** Explain mode ran : the step about it ticks. */
    async explained(): Promise<void> {
        const step = allSteps(this.sections).find((one) => one.id === 'explain-page');
        if (step && !isDone(step, this.tourS.state)) await this.mark([step], 'DONE');
        if (this.run?.step.id === 'explain-page') await this.finish();
    }

    // ---- How a step finishes by itself ----

    private watch(): void {
        this.calls.listening = true;
        clearInterval(this.factsTimer);
        this.factsTimer = setInterval(() => this.checkFact(), FACTS_EVERY_MS);
    }

    private stopWatching(): void {
        this.calls.listening = false;
        clearInterval(this.factsTimer);
        clearTimeout(this.writeTimer);
    }

    private onNavigation(): void {
        const way = this.run?.way;
        if (way) {
            this.changed.next();
            if (!onPageOf(this.router.url, way.route)) return;
            // The person opened the page : its address picks the view and the table of the step, on that same page.
            this.run.way = undefined;
            const [path, query] = way.route.split('?');
            if (query || !this.router.url.split(/[?#]/)[0].startsWith(path)) {
                this.router.navigateByUrl(way.route).then();
                return;
            }
        }
        const tick = this.run?.step.tick;
        if (tick?.kind === 'route' && !this.run.done && this.router.url.startsWith(tick.route)) this.finish().then();
    }

    /** The coach saw a control appear. */
    seen(): void {
        if (this.run?.step.tick?.kind === 'seen' && !this.run.done) this.finish().then();
    }

    private onCall(call: IPanelCall): void {
        const run = this.run;
        if (!run || run.done) return;
        const tick = run.step.tick;
        const table = run.table || this.pick;
        const matches = (pattern: string, method?: string) => (!method || method === call.method) && callPattern(pattern, table).test(call.url);
        if (tick?.kind === 'call' && run.line >= (tick.fromLine || 0) && matches(tick.call, tick.method)) {
            this.finish().then();
            return;
        }
        // The call the line waits for worked : the ring moves on.
        const spot = (run.step.spots || []).find((one) => one.line === run.line && one.call);
        if (spot && matches(spot.call, spot.method)) {
            this.lineDone(run.line);
            return;
        }
        // What the person saved can be what the step waits for.
        if (factOf(run.step) && call.method !== 'GET' && !call.url.includes('/product-tour/')) {
            clearTimeout(this.writeTimer);
            this.writeTimer = setTimeout(() => this.checkFact(), AFTER_A_WRITE_MS);
        }
    }

    private onLocalClients(connected: boolean): void {
        if (this.facts) this.facts.localClient = connected;
        this.checkLocal();
    }

    private checkLocal(): void {
        if (this.run && factOf(this.run.step) === 'localClient' && this.facts?.localClient) this.finish(factSays('localClient', this.facts)).then();
    }

    /** Reads the facts again while a step waits for one. */
    private async checkFact(): Promise<void> {
        const run = this.run;
        const fact = run ? factOf(run.step) : undefined;
        if (!run || run.done || !fact || run.factHeld) return;
        try {
            const answer = await this.productTourS.state(true);
            this.readFacts(answer.data?.facts);
        } catch (e) {
            console.log(e);
            return;
        }
        if (this.run === run && !run.done && factHolds(fact, this.facts)) {
            this.pick = pickOf(this.facts, this.tourS.state);
            await this.finish(factSays(fact, this.facts, this.pick));
        }
    }
}
